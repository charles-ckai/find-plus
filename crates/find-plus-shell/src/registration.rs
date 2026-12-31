use std::ffi::{OsStr, c_void};
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::Command;

use windows::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_WRITE, REG_DWORD, REG_OPTION_NON_VOLATILE,
    REG_SZ, RRF_RT_REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegGetValueW,
    RegSetValueExW,
};
use windows::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
use windows::core::PCWSTR;

use crate::{CONTEXT_MENU_CONFIG_KEY, has_package_identity, read_shell_state, shell_state_dir};

const CONTEXT_MENU_DLL: &str = "find_plus_shell.dll";
const CONTEXT_MENU_PACKAGE: &str = "find-plus-shell.msix";
const CONTEXT_MENU_MANIFEST: &str = "AppxManifest.xml";
const CONTEXT_MENU_PACKAGE_NAME: &str = "FindPlus.Desktop.Shell";
const CONTEXT_MENU_CLSID_KEY: &str =
    r"Software\Classes\CLSID\{63C58E48-6D45-49A7-9B4F-39D76C75C2A1}";
const CONTEXT_MENU_VERBS: [(&str, &str); 3] = [
    (
        r"Software\Classes\Directory\shell\FindPlus.OpenFolder",
        "%1",
    ),
    (
        r"Software\Classes\Directory\Background\shell\FindPlus.OpenFolder",
        "%V",
    ),
    (r"Software\Classes\Drive\shell\FindPlus.OpenFolder", "%1"),
];
const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

fn shell_package_fingerprint(executable: &Path) -> Option<String> {
    let mut hash = FNV_OFFSET_BASIS;
    let mut found = false;
    for name in [CONTEXT_MENU_PACKAGE, CONTEXT_MENU_MANIFEST] {
        let Ok(contents) = fs::read(executable.with_file_name(name)) else {
            continue;
        };
        found = true;
        for byte in name.bytes().chain([0]).chain(contents) {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(FNV_PRIME);
        }
    }
    found.then(|| format!("{hash:016x}"))
}

/// Registers the folder context-menu entries for the current user.
pub fn install(executable: &Path, label: &str, description: &str) -> Result<(), String> {
    let previous_location = read_shell_state("package-location");
    let previous_fingerprint = read_shell_state("package-fingerprint");
    let package_fingerprint = shell_package_fingerprint(executable).unwrap_or_default();
    write_shared_shell_state(executable, label, description, true, &package_fingerprint)?;

    if has_package_identity() {
        // Packaged apps register context-menu verbs through the package
        // manifest. The COM server reads this shared user state, so the app
        // does not need unvirtualized HKCU registry access.
        notify_shell_changed();
        return Ok(());
    }

    // Older portable builds registered an in-proc COM handler here. Removing
    // it prevents a stale per-user CLSID from shadowing a package COM server.
    delete_registry_tree(CONTEXT_MENU_CLSID_KEY)?;
    if activate_sparse_package(
        executable,
        previous_location.as_deref(),
        previous_fingerprint.as_deref(),
        &package_fingerprint,
    ) {
        let _ = write_registry_metadata(executable, label, description);
        remove_classic_commands()?;
    } else {
        write_registry_metadata(executable, label, description)?;
        install_classic_commands(executable, label)?;
    }
    notify_shell_changed();
    Ok(())
}

/// Removes all per-user folder context-menu registrations for find+.
pub fn uninstall() -> Result<(), String> {
    let mut first_error = write_shared_enabled(false).err();
    if has_package_identity() {
        notify_shell_changed();
        return first_error.map_or(Ok(()), Err);
    }
    for key in [CONTEXT_MENU_CONFIG_KEY, CONTEXT_MENU_CLSID_KEY]
        .into_iter()
        .chain(CONTEXT_MENU_VERBS.into_iter().map(|(verb, _)| verb))
    {
        if let Err(error) = delete_registry_tree(key) {
            first_error.get_or_insert(error);
        }
    }
    notify_shell_changed();
    match first_error {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

fn write_shared_shell_state(
    executable: &Path,
    label: &str,
    description: &str,
    enabled: bool,
    package_fingerprint: &str,
) -> Result<(), String> {
    let directory = shell_state_dir().ok_or_else(|| "USERPROFILE is not set".to_owned())?;
    fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
    let executable_text = executable.to_string_lossy();
    let icon_path = executable.with_file_name("find-plus.ico");
    let icon_text = if icon_path.is_file() {
        icon_path.to_string_lossy()
    } else {
        executable_text.clone()
    };
    let package_location = executable
        .parent()
        .map(|directory| directory.to_string_lossy().into_owned())
        .unwrap_or_default();
    write_state_file(&directory, "title", label)?;
    write_state_file(&directory, "description", description)?;
    write_state_file(&directory, "executable", &executable_text)?;
    write_state_file(&directory, "icon", &format!("{icon_text},0"))?;
    write_state_file(&directory, "package-location", &package_location)?;
    write_state_file(&directory, "package-fingerprint", package_fingerprint)?;
    write_state_file(&directory, "enabled", if enabled { "1" } else { "0" })
}

fn write_shared_enabled(enabled: bool) -> Result<(), String> {
    let directory = shell_state_dir().ok_or_else(|| "USERPROFILE is not set".to_owned())?;
    fs::create_dir_all(&directory).map_err(|error| error.to_string())?;
    write_state_file(&directory, "enabled", if enabled { "1" } else { "0" })
}

fn write_state_file(directory: &Path, name: &str, value: &str) -> Result<(), String> {
    fs::write(directory.join(name), value.as_bytes()).map_err(|error| error.to_string())
}

fn write_registry_metadata(
    executable: &Path,
    label: &str,
    description: &str,
) -> Result<(), String> {
    let executable_text = executable.to_string_lossy();
    let icon = format!("{executable_text},0");
    write_registry_string(CONTEXT_MENU_CONFIG_KEY, "Title", label)?;
    write_registry_string(CONTEXT_MENU_CONFIG_KEY, "Description", description)?;
    write_registry_string(CONTEXT_MENU_CONFIG_KEY, "Executable", &executable_text)?;
    write_registry_string(CONTEXT_MENU_CONFIG_KEY, "Icon", &icon)?;
    write_registry_dword(CONTEXT_MENU_CONFIG_KEY, "Enabled", 1)
}

fn remove_classic_commands() -> Result<(), String> {
    let mut first_error = None;
    for key in std::iter::once(CONTEXT_MENU_CLSID_KEY)
        .chain(CONTEXT_MENU_VERBS.into_iter().map(|(verb, _)| verb))
    {
        if let Err(error) = delete_registry_tree(key) {
            first_error.get_or_insert(error);
        }
    }
    match first_error {
        Some(error) => Err(error),
        None => Ok(()),
    }
}

fn install_classic_commands(executable: &Path, label: &str) -> Result<(), String> {
    let executable_text = executable.to_string_lossy();
    let quoted_executable = format!("\"{executable_text}\"");
    let icon = format!("{quoted_executable},0");

    for (verb, placeholder) in CONTEXT_MENU_VERBS {
        delete_registry_tree(verb)?;
        write_registry_string(verb, "", label)?;
        write_registry_string(verb, "NeverDefault", "")?;
        write_registry_string(verb, "Icon", &icon)?;
        write_registry_string(
            &format!(r"{verb}\command"),
            "",
            &format!("{quoted_executable} \"{placeholder}\""),
        )?;
    }
    Ok(())
}

fn activate_sparse_package(
    executable: &Path,
    previous_location: Option<&str>,
    previous_fingerprint: Option<&str>,
    current_fingerprint: &str,
) -> bool {
    if windows_build_number().unwrap_or(0) < 22_000
        || !executable.with_file_name(CONTEXT_MENU_DLL).is_file()
    {
        return false;
    }

    let package = executable.with_file_name(CONTEXT_MENU_PACKAGE);
    if package.is_file() {
        let Some(directory) = executable.parent() else {
            return false;
        };
        let command = package_registration_command(
            "Add-AppxPackage -Path $env:FIND_PLUS_SHELL_PACKAGE -ExternalLocation $env:FIND_PLUS_SHELL_LOCATION -ForceUpdateFromAnyVersion -ForceApplicationShutdown",
        );
        if run_powershell(
            &command,
            &[
                ("FIND_PLUS_SHELL_PACKAGE", package.as_os_str()),
                ("FIND_PLUS_SHELL_LOCATION", directory.as_os_str()),
                (
                    "FIND_PLUS_PREVIOUS_LOCATION",
                    OsStr::new(previous_location.unwrap_or_default()),
                ),
                (
                    "FIND_PLUS_PREVIOUS_FINGERPRINT",
                    OsStr::new(previous_fingerprint.unwrap_or_default()),
                ),
                (
                    "FIND_PLUS_CURRENT_FINGERPRINT",
                    OsStr::new(current_fingerprint),
                ),
            ],
        ) {
            return true;
        }
    }

    let manifest = executable.with_file_name(CONTEXT_MENU_MANIFEST);
    if manifest.is_file() {
        let Some(directory) = executable.parent() else {
            return false;
        };
        let command = package_registration_command(
            "Add-AppxPackage -Path $env:FIND_PLUS_SHELL_MANIFEST -Register -ExternalLocation $env:FIND_PLUS_SHELL_LOCATION -ForceUpdateFromAnyVersion -ForceApplicationShutdown",
        );
        return run_powershell(
            &command,
            &[
                ("FIND_PLUS_SHELL_MANIFEST", manifest.as_os_str()),
                ("FIND_PLUS_SHELL_LOCATION", directory.as_os_str()),
                (
                    "FIND_PLUS_PREVIOUS_LOCATION",
                    OsStr::new(previous_location.unwrap_or_default()),
                ),
                (
                    "FIND_PLUS_PREVIOUS_FINGERPRINT",
                    OsStr::new(previous_fingerprint.unwrap_or_default()),
                ),
                (
                    "FIND_PLUS_CURRENT_FINGERPRINT",
                    OsStr::new(current_fingerprint),
                ),
            ],
        );
    }

    false
}

fn package_registration_command(install_command: &str) -> String {
    format!(
        "$ErrorActionPreference = 'Stop'; $p = Get-AppxPackage -Name '{CONTEXT_MENU_PACKAGE_NAME}' -ErrorAction SilentlyContinue; $sameSource = [bool]$env:FIND_PLUS_PREVIOUS_LOCATION -and ([string]$env:FIND_PLUS_PREVIOUS_LOCATION -ieq [string]$env:FIND_PLUS_SHELL_LOCATION) -and [bool]$env:FIND_PLUS_PREVIOUS_FINGERPRINT -and ([string]$env:FIND_PLUS_PREVIOUS_FINGERPRINT -eq [string]$env:FIND_PLUS_CURRENT_FINGERPRINT); if ($p -and [string]$p.Status -eq 'Ok' -and $sameSource) {{ exit 0 }}; if ($p) {{ $p | Remove-AppxPackage -ErrorAction SilentlyContinue; $p = $null }}; if (-not $p) {{ {install_command} }}"
    )
}

fn windows_build_number() -> Option<u32> {
    let subkey = wide_null(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
    let value_name = wide_null("CurrentBuildNumber");
    let mut buffer = [0u16; 32];
    let mut byte_len = std::mem::size_of_val(&buffer) as u32;
    // SAFETY: all strings are null-terminated and buffer is writable for byte_len bytes.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(subkey.as_ptr()),
            PCWSTR(value_name.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast::<c_void>()),
            Some(&mut byte_len),
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let end = buffer
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..end]).trim().parse().ok()
}

fn run_powershell(command: &str, variables: &[(&str, &std::ffi::OsStr)]) -> bool {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let mut process = Command::new("powershell.exe");
    process
        .args([
            "-NoLogo",
            "-NoProfile",
            "-NonInteractive",
            "-WindowStyle",
            "Hidden",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            command,
        ])
        .creation_flags(CREATE_NO_WINDOW);
    for (name, value) in variables {
        process.env(name, value);
    }
    process.status().is_ok_and(|status| status.success())
}

fn write_registry_string(subkey: &str, value_name: &str, value: &str) -> Result<(), String> {
    let subkey = wide_null(subkey);
    let value_name = wide_null(value_name);
    let value = wide_null(value);
    let data = utf16_bytes(&value);
    let key = create_registry_key(&subkey)?;
    // SAFETY: key is open, value_name is null-terminated, and data is valid UTF-16 bytes.
    let status =
        unsafe { RegSetValueExW(key, PCWSTR(value_name.as_ptr()), None, REG_SZ, Some(&data)) };
    // SAFETY: key was returned by RegCreateKeyExW and has not been closed.
    let close_status = unsafe { RegCloseKey(key) };
    if status != ERROR_SUCCESS {
        return Err(registry_error("write registry string", status));
    }
    if close_status != ERROR_SUCCESS {
        return Err(registry_error("close registry key", close_status));
    }
    Ok(())
}

fn write_registry_dword(subkey: &str, value_name: &str, value: u32) -> Result<(), String> {
    let subkey = wide_null(subkey);
    let value_name = wide_null(value_name);
    let data = value.to_le_bytes();
    let key = create_registry_key(&subkey)?;
    // SAFETY: key is open, value_name is null-terminated, and data is a DWORD byte array.
    let status = unsafe {
        RegSetValueExW(
            key,
            PCWSTR(value_name.as_ptr()),
            None,
            REG_DWORD,
            Some(&data),
        )
    };
    // SAFETY: key was returned by RegCreateKeyExW and has not been closed.
    let close_status = unsafe { RegCloseKey(key) };
    if status != ERROR_SUCCESS {
        return Err(registry_error("write registry DWORD", status));
    }
    if close_status != ERROR_SUCCESS {
        return Err(registry_error("close registry key", close_status));
    }
    Ok(())
}

fn create_registry_key(subkey: &[u16]) -> Result<HKEY, String> {
    let mut key = HKEY::default();
    // SAFETY: subkey is null-terminated and key is a valid writable out-pointer.
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut key,
            None,
        )
    };
    (status == ERROR_SUCCESS)
        .then_some(key)
        .ok_or_else(|| registry_error("open registry key", status))
}

fn delete_registry_tree(subkey: &str) -> Result<(), String> {
    let subkey = wide_null(subkey);
    // SAFETY: subkey is null-terminated and the call only removes the named key tree.
    let status = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, PCWSTR(subkey.as_ptr())) };
    match status {
        ERROR_SUCCESS | ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Ok(()),
        _ => Err(registry_error("remove registry key", status)),
    }
}

fn wide_null(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn utf16_bytes(units: &[u16]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(units.len() * 2);
    for unit in units {
        bytes.extend_from_slice(&unit.to_le_bytes());
    }
    bytes
}

fn registry_error(action: &str, status: WIN32_ERROR) -> String {
    format!("{action} failed (Windows error 0x{:08X})", status.0)
}

fn notify_shell_changed() {
    // SAFETY: SHCNE_ASSOCCHANGED with SHCNF_IDLIST passes no pointer arguments.
    unsafe {
        SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None);
    }
}
