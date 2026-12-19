//! Registers "Open with find+" entries in platform file browsers.

#[cfg(unix)]
use std::fs;
use std::path::Path;

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
#[cfg(target_os = "windows")]
use std::os::windows::process::CommandExt;
#[cfg(unix)]
use std::path::PathBuf;
#[cfg(any(target_os = "macos", target_os = "windows"))]
use std::process::Command;

use crate::i18n::{self, Language};

/// Installs the current executable's file-browser integration on a background thread.
pub fn install_in_background(language: Language) {
    let Ok(executable) = std::env::current_exe() else {
        return;
    };
    let label = i18n::open_with_find(language);
    let description = i18n::open_with_find_description(language);
    let _ = std::thread::Builder::new()
        .name("find-plus-shell-integration".to_owned())
        .spawn(move || {
            let _ = install(&executable, &label, &description);
        });
}

fn install(executable: &Path, label: &str, description: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        return install_windows(executable, label);
    }
    #[cfg(target_os = "macos")]
    {
        return install_macos(executable, label);
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        return install_linux(executable, label, description);
    }
    #[allow(unreachable_code)]
    Ok(())
}

#[cfg(target_os = "windows")]
fn install_windows(executable: &Path, label: &str) -> Result<(), String> {
    let executable = executable.to_string_lossy();
    let quoted_executable = format!("\"{executable}\"");
    let icon = format!("{quoted_executable},0");
    let entries = [
        (
            r"HKCU\Software\Classes\Directory\shell\FindPlus.OpenFolder",
            format!("{quoted_executable} \"%1\""),
        ),
        (
            r"HKCU\Software\Classes\Drive\shell\FindPlus.OpenFolder",
            format!("{quoted_executable} \"%1\""),
        ),
        (
            r"HKCU\Software\Classes\Directory\Background\shell\FindPlus.OpenFolder",
            format!("{quoted_executable} \"%V\""),
        ),
    ];

    for (key, command) in entries {
        run_reg(&["add", key, "/ve", "/t", "REG_SZ", "/d", label, "/f"])?;
        run_reg(&["add", key, "/v", "Icon", "/t", "REG_SZ", "/d", &icon, "/f"])?;
        run_reg(&[
            "add",
            &format!(r"{key}\command"),
            "/ve",
            "/t",
            "REG_SZ",
            "/d",
            &command,
            "/f",
        ])?;
    }
    Ok(())
}

#[cfg(target_os = "windows")]
fn run_reg(arguments: &[&str]) -> Result<(), String> {
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let output = Command::new("reg.exe")
        .args(arguments)
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map_err(|error| error.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_owned())
    }
}

#[cfg(target_os = "macos")]
fn install_macos(executable: &Path, label: &str) -> Result<(), String> {
    let home = home_directory()?;
    write_macos_bundle(&home, executable, label)?;
    let _ = Command::new("/System/Library/CoreServices/pbs")
        .arg("-flush")
        .status();
    Ok(())
}

#[cfg(any(target_os = "macos", all(test, unix)))]
fn write_macos_bundle(home: &Path, executable: &Path, label: &str) -> Result<(), String> {
    for language in Language::ALL {
        let stale_label = i18n::open_with_find(language);
        if stale_label != label {
            let _ = fs::remove_dir_all(
                home.join("Library/Services")
                    .join(format!("{stale_label}.workflow")),
            );
        }
    }
    let contents = home
        .join("Library/Services")
        .join(format!("{label}.workflow/Contents"));
    let launcher = home
        .join("Library/Application Support/find+")
        .join("open-with-find-plus.sh");

    write_file(&contents.join("Info.plist"), &macos_service_info(label))?;
    write_file(&contents.join("document.wflow"), macos_workflow())?;
    write_executable(&launcher, &macos_launcher(executable))
}

#[cfg(any(target_os = "macos", all(test, unix)))]
fn macos_service_info(label: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key>
  <string>com.findplus.desktop.open-folder</string>
  <key>CFBundleName</key>
  <string>Open with find+</string>
  <key>CFBundlePackageType</key>
  <string>BNDL</string>
  <key>CFBundleVersion</key>
  <string>1</string>
  <key>NSServices</key>
  <array>
    <dict>
      <key>NSMenuItem</key>
      <dict>
        <key>default</key>
        <string>{}</string>
      </dict>
      <key>NSMessage</key>
      <string>runWorkflowAsService</string>
      <key>NSRequiredContext</key>
      <dict>
        <key>NSApplicationIdentifier</key>
        <string>com.apple.finder</string>
      </dict>
      <key>NSSendFileTypes</key>
      <array>
        <string>public.folder</string>
      </array>
    </dict>
  </array>
</dict>
</plist>
"#,
        xml_escape(label)
    )
}

#[cfg(any(target_os = "macos", all(test, unix)))]
fn macos_workflow() -> &'static str {
    r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>AMApplicationBuild</key>
  <string>523</string>
  <key>AMApplicationVersion</key>
  <string>2.10</string>
  <key>AMDocumentVersion</key>
  <string>2</string>
  <key>actions</key>
  <array>
    <dict>
      <key>action</key>
      <dict>
        <key>AMAccepts</key>
        <dict>
          <key>Container</key>
          <string>List</string>
          <key>Optional</key>
          <true/>
          <key>Types</key>
          <array>
            <string>com.apple.cocoa.string</string>
          </array>
        </dict>
        <key>AMActionVersion</key>
        <string>2.0.3</string>
        <key>AMApplication</key>
        <array>
          <string>Automator</string>
        </array>
        <key>AMParameterProperties</key>
        <dict>
          <key>COMMAND_STRING</key>
          <dict/>
          <key>CheckedForUserDefaultShell</key>
          <dict/>
          <key>inputMethod</key>
          <dict/>
          <key>shell</key>
          <dict/>
          <key>source</key>
          <dict/>
        </dict>
        <key>AMProvides</key>
        <dict>
          <key>Container</key>
          <string>List</string>
          <key>Types</key>
          <array>
            <string>com.apple.cocoa.string</string>
          </array>
        </dict>
        <key>ActionBundlePath</key>
        <string>/System/Library/Automator/Run Shell Script.action</string>
        <key>ActionName</key>
        <string>Run Shell Script</string>
        <key>ActionParameters</key>
        <dict>
          <key>COMMAND_STRING</key>
          <string>"$HOME/Library/Application Support/find+/open-with-find-plus.sh" "$@"</string>
          <key>CheckedForUserDefaultShell</key>
          <true/>
          <key>inputMethod</key>
          <integer>1</integer>
          <key>shell</key>
          <string>/bin/sh</string>
          <key>source</key>
          <string></string>
        </dict>
        <key>BundleIdentifier</key>
        <string>com.apple.RunShellScript</string>
        <key>CFBundleVersion</key>
        <string>2.0.3</string>
        <key>CanShowSelectedItemsWhenRun</key>
        <false/>
        <key>CanShowWhenRun</key>
        <true/>
        <key>Category</key>
        <array>
          <string>AMCategoryUtilities</string>
        </array>
        <key>Class Name</key>
        <string>RunShellScriptAction</string>
        <key>InputUUID</key>
        <string>0B1C2D3E-4F50-4A61-B72C-8D9E0F1A2B3C</string>
        <key>OutputUUID</key>
        <string>1C2D3E4F-5061-4B72-C83D-9E0F1A2B3C4D</string>
        <key>UUID</key>
        <string>2D3E4F50-6172-4C83-D94E-0F1A2B3C4D5E</string>
        <key>arguments</key>
        <dict/>
        <key>isViewVisible</key>
        <integer>0</integer>
        <key>location</key>
        <string>309.000000:253.000000</string>
        <key>nibPath</key>
        <string>/System/Library/Automator/Run Shell Script.action/Contents/Resources/Base.lproj/main.nib</string>
      </dict>
      <key>isViewVisible</key>
      <integer>0</integer>
    </dict>
  </array>
  <key>connectors</key>
  <dict/>
  <key>workflowMetaData</key>
  <dict>
    <key>serviceInputTypeIdentifier</key>
    <string>com.apple.Automator.fileSystemObject.folder</string>
    <key>serviceOutputTypeIdentifier</key>
    <string>com.apple.Automator.nothing</string>
    <key>serviceProcessesInput</key>
    <integer>0</integer>
    <key>workflowTypeIdentifier</key>
    <string>com.apple.Automator.servicesMenu</string>
  </dict>
</dict>
</plist>
"#
}

#[cfg(any(target_os = "macos", all(test, unix)))]
fn macos_launcher(executable: &Path) -> String {
    format!(
        "#!/bin/sh\nset -eu\nfor target in \"$@\"; do\n  if [ -d \"$target\" ]; then\n    /usr/bin/nohup {} \"$target\" >/dev/null 2>&1 &\n  fi\ndone\n",
        shell_quote(executable)
    )
}

#[cfg(target_os = "macos")]
fn home_directory() -> Result<PathBuf, String> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "HOME is not set".to_owned())
}

#[cfg(all(unix, not(target_os = "macos")))]
fn install_linux(executable: &Path, label: &str, description: &str) -> Result<(), String> {
    let data_root = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .map(|home| home.join(".local/share"))
        })
        .ok_or_else(|| "neither XDG_DATA_HOME nor HOME is set".to_owned())?;
    write_linux_integration(&data_root, executable, label, description)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn write_linux_integration(
    data_root: &Path,
    executable: &Path,
    label: &str,
    description: &str,
) -> Result<(), String> {
    for language in Language::ALL {
        let stale_label = i18n::open_with_find(language);
        if stale_label != label {
            let _ = fs::remove_file(
                data_root
                    .join("nautilus/scripts")
                    .join(format!("{stale_label}.sh")),
            );
        }
    }
    let nautilus = data_root
        .join("nautilus/scripts")
        .join(format!("{label}.sh"));
    write_executable(&nautilus, &nautilus_script(executable))?;

    let dolphin = data_root.join("kio/servicemenus/find-plus-open-folder.desktop");
    write_executable(&dolphin, &dolphin_service(executable, label))?;

    let dolphin5 = data_root.join("kservices5/ServiceMenus/find-plus-open-folder.desktop");
    write_executable(&dolphin5, &dolphin_service(executable, label))?;

    let nemo = data_root.join("nemo/actions/find-plus-open-folder.nemo_action");
    write_file(&nemo, &nemo_action(executable, label, description))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn nautilus_script(executable: &Path) -> String {
    format!(
        r#"#!/bin/sh
set -eu
target=""
while IFS= read -r candidate; do
  if [ -n "$candidate" ]; then
    target="$candidate"
    break
  fi
done <<EOF
${{NAUTILUS_SCRIPT_SELECTED_FILE_PATHS:-}}
EOF
if [ -z "$target" ]; then
  target="${{PWD:-}}"
fi
if [ -n "$target" ] && [ ! -d "$target" ]; then
  target="$(/usr/bin/dirname -- "$target")"
fi
if [ -n "$target" ]; then
  /usr/bin/nohup {} "$target" >/dev/null 2>&1 &
fi
"#,
        shell_quote(executable)
    )
}

#[cfg(all(unix, not(target_os = "macos")))]
fn dolphin_service(executable: &Path, label: &str) -> String {
    format!(
        r#"[Desktop Entry]
Type=Service
ServiceTypes=KonqPopupMenu/Plugin
X-KDE-ServiceTypes=KonqPopupMenu/Plugin
MimeType=inode/directory;
Actions=openFolder;
X-KDE-Priority=TopLevel

[Desktop Action openFolder]
Name={label}
Icon=system-search
Exec={} %f
"#,
        desktop_exec_quote(executable)
    )
}

#[cfg(all(unix, not(target_os = "macos")))]
fn nemo_action(executable: &Path, label: &str, description: &str) -> String {
    format!(
        r#"[Nemo Action]
Active=true
Name={label}
Comment={description}
Exec={} %F
Icon-Name=system-search
Selection=Any
Extensions=dir;
Quote=double
"#,
        desktop_exec_quote(executable)
    )
}

#[cfg(any(target_os = "macos", all(test, unix)))]
fn xml_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(unix)]
fn shell_quote(path: &Path) -> String {
    format!("'{}'", path.to_string_lossy().replace('\'', "'\\''"))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn desktop_exec_quote(path: &Path) -> String {
    let escaped = path
        .to_string_lossy()
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('`', "\\`")
        .replace('$', "\\$");
    format!("\"{escaped}\"")
}

#[cfg(unix)]
fn write_file(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    if fs::read_to_string(path).is_ok_and(|existing| existing == content) {
        return Ok(());
    }
    fs::write(path, content).map_err(|error| error.to_string())
}

#[cfg(unix)]
fn write_executable(path: &Path, content: &str) -> Result<(), String> {
    write_file(path, content)?;
    let mut permissions = fs::metadata(path)
        .map_err(|error| error.to_string())?
        .permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(path, permissions).map_err(|error| error.to_string())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    #[cfg(unix)]
    fn macos_bundle_registers_a_folder_quick_action() {
        let home = tempfile::tempdir().expect("home");
        let executable = Path::new("/Applications/find+.app/Contents/MacOS/find-plus");
        let label = i18n::open_with_find(Language::English);
        write_macos_bundle(home.path(), executable, &label).expect("write macOS integration");

        let bundle = home
            .path()
            .join("Library/Services")
            .join(format!("{label}.workflow/Contents"));
        let info = fs::read_to_string(bundle.join("Info.plist")).expect("Info.plist");
        let workflow = fs::read_to_string(bundle.join("document.wflow")).expect("document.wflow");
        let launcher = home
            .path()
            .join("Library/Application Support/find+/open-with-find-plus.sh");
        let launcher = fs::read_to_string(launcher).expect("launcher");

        assert!(info.contains("<string>public.folder</string>"));
        assert!(info.contains("<string>com.apple.finder</string>"));
        assert!(info.contains("<string>Open with find+</string>"));
        assert!(workflow.contains("com.apple.Automator.fileSystemObject.folder"));
        assert!(workflow.contains("<integer>1</integer>"));
        assert!(launcher.contains("/Applications/find+.app/Contents/MacOS/find-plus"));
    }

    #[test]
    #[cfg(all(unix, not(target_os = "macos")))]
    fn linux_integration_installs_common_file_manager_actions() {
        let data = tempfile::tempdir().expect("data home");
        let executable = Path::new("/opt/find plus/find-plus");
        let label = i18n::open_with_find(Language::Spanish);
        let description = i18n::open_with_find_description(Language::Spanish);
        write_linux_integration(data.path(), executable, &label, &description)
            .expect("write Linux integration");

        let nautilus = data
            .path()
            .join("nautilus/scripts")
            .join(format!("{label}.sh"));
        let dolphin = data
            .path()
            .join("kio/servicemenus/find-plus-open-folder.desktop");
        let nemo = data
            .path()
            .join("nemo/actions/find-plus-open-folder.nemo_action");

        let nautilus_text = fs::read_to_string(&nautilus).expect("nautilus script");
        assert!(nautilus_text.contains("'/opt/find plus/find-plus'"));
        assert!(nautilus_text.contains("NAUTILUS_SCRIPT_SELECTED_FILE_PATHS"));
        assert!(
            fs::metadata(nautilus)
                .expect("nautilus metadata")
                .permissions()
                .mode()
                & 0o111
                != 0
        );

        let dolphin_text = fs::read_to_string(dolphin).expect("Dolphin service");
        assert!(dolphin_text.contains("MimeType=inode/directory;"));
        assert!(dolphin_text.contains("Name=Abrir con find+"));
        assert!(dolphin_text.contains("Exec=\"/opt/find plus/find-plus\" %f"));

        let nemo_text = fs::read_to_string(nemo).expect("Nemo action");
        assert!(nemo_text.contains("Name=Abrir con find+"));
        assert!(nemo_text.contains("Comment=Abre la carpeta actual para una búsqueda local"));
        assert!(nemo_text.contains("Extensions=dir;"));
        assert!(nemo_text.contains("Exec=\"/opt/find plus/find-plus\" %F"));
    }
}
