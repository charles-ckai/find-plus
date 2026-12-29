//! Windows Explorer shell integration for find+.

#[cfg(windows)]
mod activation;
#[cfg(windows)]
pub mod registration;

#[cfg(windows)]
use std::ffi::c_void;
#[cfg(windows)]
use std::path::PathBuf;

#[cfg(windows)]
use windows::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;
#[cfg(windows)]
use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
#[cfg(windows)]
use windows::core::{GUID, HRESULT};

#[cfg(windows)]
pub(crate) const CONTEXT_MENU_CLSID: GUID = GUID::from_u128(0x63c58e48_6d45_49a7_9b4f_39d76c75c2a1);
#[cfg(windows)]
pub(crate) const CONTEXT_MENU_CONFIG_KEY: &str = r"Software\Classes\FindPlus.ContextMenu";

#[cfg(windows)]
pub(crate) fn shell_state_dir() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .map(|profile| PathBuf::from(profile).join(".find-plus").join("shell-menu"))
}

#[cfg(windows)]
pub(crate) fn read_shell_state(name: &str) -> Option<String> {
    let directory = shell_state_dir()?;
    std::fs::read_to_string(directory.join(name))
        .ok()
        .filter(|value| !value.trim().is_empty())
}

#[cfg(windows)]
pub(crate) fn has_package_identity() -> bool {
    let mut package_full_name_length = 0u32;
    // SAFETY: the length pointer is valid for writes, and passing None asks
    // Windows for the required buffer size without writing package data.
    let status = unsafe { GetCurrentPackageFullName(&mut package_full_name_length, None) };
    status == ERROR_INSUFFICIENT_BUFFER
}

/// Quotes one command-line argument using the `CommandLineToArgvW` rules.
#[cfg(any(windows, test))]
fn quote_command_line_argument(value: &[u16]) -> Vec<u16> {
    if value
        .iter()
        .all(|unit| !matches!(*unit, 0x20 | 0x09 | 0x22))
        && !value.is_empty()
    {
        return value.to_vec();
    }

    let mut quoted = Vec::with_capacity(value.len() + 2);
    quoted.push(u16::from(b'"'));
    let mut backslashes = 0usize;
    for &unit in value {
        if unit == u16::from(b'\\') {
            backslashes += 1;
            continue;
        }
        if unit == u16::from(b'"') {
            quoted.extend(std::iter::repeat_n(u16::from(b'\\'), backslashes * 2 + 1));
            quoted.push(u16::from(b'"'));
        } else {
            quoted.extend(std::iter::repeat_n(u16::from(b'\\'), backslashes));
            quoted.push(unit);
        }
        backslashes = 0;
    }
    quoted.extend(std::iter::repeat_n(u16::from(b'\\'), backslashes * 2));
    quoted.push(u16::from(b'"'));
    quoted
}

#[cfg(windows)]
/// Provides the COM class factory for the folder context-menu command.
///
/// # Safety
///
/// `class_id`, `interface_id`, and `object` must be valid pointers supplied by
/// the COM loader. `object` must be writable for one interface pointer.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllGetClassObject(
    class_id: *const GUID,
    interface_id: *const GUID,
    object: *mut *mut c_void,
) -> HRESULT {
    // SAFETY: the COM loader passes valid out-pointers and interface IDs.
    unsafe { activation::get_class_object(class_id, interface_id, object) }
}

#[cfg(windows)]
#[unsafe(no_mangle)]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    windows::Win32::Foundation::S_FALSE
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().collect()
    }

    fn string(value: &[u16]) -> String {
        String::from_utf16(value).expect("valid UTF-16")
    }

    #[test]
    fn quote_command_line_argument_preserves_unquoted_paths() {
        assert_eq!(
            string(&quote_command_line_argument(&wide(r"C:\folder\find+"))),
            r"C:\folder\find+"
        );
    }

    #[test]
    fn quote_command_line_argument_handles_spaces_and_drive_roots() {
        assert_eq!(
            string(&quote_command_line_argument(&wide(
                r"C:\Program Files\find+"
            ))),
            r#""C:\Program Files\find+""#
        );
        assert_eq!(string(&quote_command_line_argument(&wide(r"C:\"))), r"C:\");
        assert_eq!(
            string(&quote_command_line_argument(&wide(
                r"C:\Program Files\find+\"
            ))),
            r#""C:\Program Files\find+\\""#
        );
    }

    #[test]
    fn quote_command_line_argument_escapes_embedded_quotes() {
        assert_eq!(
            string(&quote_command_line_argument(&wide(r#"C:\a "b"\c"#))),
            r#""C:\a \"b\"\c""#
        );
    }
}
