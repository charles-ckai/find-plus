use std::cell::RefCell;
use std::ffi::{OsStr, OsString, c_void};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::ptr;

use windows::Win32::Foundation::{
    CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_FAIL, E_NOTIMPL, E_POINTER,
    ERROR_INSUFFICIENT_BUFFER, ERROR_SUCCESS, HMODULE, S_OK,
};
use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFamilyName;
use windows::Win32::System::Com::{
    CLSCTX_LOCAL_SERVER, CoCreateInstance, CoTaskMemFree, IBindCtx, IClassFactory,
    IClassFactory_Impl, IServiceProvider,
};
use windows::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    GetModuleFileNameW, GetModuleHandleExW,
};
use windows::Win32::System::Ole::{IObjectWithSite, IObjectWithSite_Impl};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW,
};
use windows::Win32::UI::Shell::{
    AO_NONE, ApplicationActivationManager, ECF_DEFAULT, ECS_ENABLED, ECS_HIDDEN,
    IApplicationActivationManager, IExplorerCommand, IExplorerCommand_Impl, IFolderView,
    IPersistFolder2, IShellBrowser, IShellFolder, IShellItem, IShellItemArray,
    SHCreateItemFromIDList, SHStrDupW, SID_STopLevelBrowser, SIGDN_FILESYSPATH, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{BOOL, ComObject, GUID, HRESULT, IUnknown, Interface, PCWSTR, PWSTR, Ref};

use crate::quote_command_line_argument;
use crate::{CONTEXT_MENU_CLSID, CONTEXT_MENU_CONFIG_KEY};

const PACKAGED_APPLICATION_ID: &str = "FindPlus";

fn wide_null(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn wide_os_null(value: &OsStr) -> Vec<u16> {
    value.encode_wide().chain(std::iter::once(0)).collect()
}

fn registry_string(value_name: &str) -> Option<String> {
    let key = wide_null(CONTEXT_MENU_CONFIG_KEY);
    let name = wide_null(value_name);
    let mut byte_len = 0u32;
    // SAFETY: both strings are null-terminated and byte_len points to a writable u32.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(name.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut byte_len),
        )
    };
    if status != ERROR_SUCCESS || byte_len < 2 {
        return None;
    }

    let mut buffer = vec![0u16; (byte_len as usize).div_ceil(2)];
    // SAFETY: buffer is writable for at least byte_len bytes and the API writes UTF-16 data.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(name.as_ptr()),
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
    Some(String::from_utf16_lossy(&buffer[..end]))
}

fn registry_u32(value_name: &str) -> Option<u32> {
    let key = wide_null(CONTEXT_MENU_CONFIG_KEY);
    let name = wide_null(value_name);
    let mut value = 0u32;
    let mut byte_len = std::mem::size_of::<u32>() as u32;
    // SAFETY: value and byte_len are valid writable out-parameters for a DWORD read.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(key.as_ptr()),
            PCWSTR(name.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut value as *mut u32).cast::<c_void>()),
            Some(&mut byte_len),
        )
    };
    (status == ERROR_SUCCESS && byte_len == std::mem::size_of::<u32>() as u32).then_some(value)
}

fn shared_state_string(name: &str) -> Option<String> {
    crate::read_shell_state(name)
}

fn shared_state_enabled() -> Option<bool> {
    shared_state_string("enabled").map(|value| value.trim() == "1")
}

fn packaged_executable() -> Option<PathBuf> {
    let mut module = HMODULE::default();
    let module_address = PCWSTR::from_raw(packaged_executable as *const () as *const u16);
    // SAFETY: FROM_ADDRESS receives an address inside this DLL and the
    // UNCHANGED_REFCOUNT flag avoids requiring a matching FreeLibrary call.
    unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            module_address,
            &mut module,
        )
    }
    .ok()?;
    let mut buffer = vec![0u16; 32_768];
    // SAFETY: buffer is writable for its full length and module belongs to this DLL.
    let length = unsafe { GetModuleFileNameW(Some(module), &mut buffer) } as usize;
    if length == 0 || length >= buffer.len() {
        return None;
    }
    let module = PathBuf::from(OsString::from_wide(&buffer[..length]));
    let executable = module.parent()?.join("find-plus.exe");
    executable.is_file().then_some(executable)
}

fn command_executable() -> Option<PathBuf> {
    packaged_executable()
        .or_else(|| shared_state_string("executable").map(PathBuf::from))
        .or_else(|| registry_string("Executable").map(PathBuf::from))
}

fn command_title() -> String {
    shared_state_string("title")
        .or_else(|| registry_string("Title"))
        .unwrap_or_else(|| "Open with find+".to_owned())
}

fn command_description() -> String {
    shared_state_string("description")
        .or_else(|| registry_string("Description"))
        .unwrap_or_default()
}

fn command_icon() -> Option<String> {
    shared_state_string("icon")
        .or_else(|| registry_string("Icon"))
        .or_else(|| command_executable().map(|path| format!("{},0", path.to_string_lossy())))
}

fn is_command_enabled() -> bool {
    if let Some(enabled) = shared_state_enabled() {
        return enabled && command_executable().is_some();
    }
    if let Some(enabled) = registry_u32("Enabled") {
        return enabled != 0
            && registry_string("Executable").is_some_and(|path| !path.trim().is_empty());
    }
    packaged_executable().is_some()
}

fn sh_str_dup(value: &str) -> windows::core::Result<PWSTR> {
    if value.is_empty() {
        return Ok(PWSTR::null());
    }
    let value = wide_null(value);
    // SAFETY: value is a valid null-terminated UTF-16 string for the duration of the call.
    unsafe { SHStrDupW(PCWSTR(value.as_ptr())) }
}

fn shell_item_path(item: &IShellItem) -> Option<PathBuf> {
    // SAFETY: item is a live COM interface pointer provided by the shell.
    let name = unsafe { item.GetDisplayName(SIGDN_FILESYSPATH) }.ok()?;
    if name.is_null() {
        return None;
    }
    // SAFETY: the shell allocated a null-terminated UTF-16 string owned by this call.
    let wide = unsafe { name.as_wide() };
    let path = PathBuf::from(OsString::from_wide(wide));
    // SAFETY: name came from GetDisplayName and is freed exactly once.
    unsafe { CoTaskMemFree(Some(name.0.cast::<c_void>())) };
    Some(path)
}

fn current_folder_from_site(site: &RefCell<Option<IUnknown>>) -> Option<PathBuf> {
    let site = site.borrow().clone()?;
    let provider: IServiceProvider = site.cast().ok()?;
    // SAFETY: the shell site implements IServiceProvider for the top-level browser.
    let browser: IShellBrowser = unsafe { provider.QueryService(&SID_STopLevelBrowser) }.ok()?;
    // SAFETY: browser is a live shell browser interface.
    let view = unsafe { browser.QueryActiveShellView() }.ok()?;
    let folder_view: IFolderView = view.cast().ok()?;
    // SAFETY: folder_view is a live shell folder view.
    let folder: IShellFolder = unsafe { folder_view.GetFolder() }.ok()?;
    let persist: IPersistFolder2 = folder.cast().ok()?;
    // SAFETY: persist_folder returns a shell-owned PIDL that must be freed by the caller.
    let pidl = unsafe { persist.GetCurFolder() }.ok()?;
    if pidl.is_null() {
        return None;
    }

    // SAFETY: pidl is a valid shell PIDL for the duration of this block.
    let item = unsafe { SHCreateItemFromIDList::<IShellItem>(pidl) };
    let path = item.as_ref().ok().and_then(shell_item_path);
    // SAFETY: GetCurFolder allocated the PIDL and SHCreateItemFromIDList copied it.
    unsafe { CoTaskMemFree(Some(pidl.cast::<c_void>())) };
    path
}

fn selected_folders(items: Ref<IShellItemArray>, site: &RefCell<Option<IUnknown>>) -> Vec<PathBuf> {
    let mut folders = Vec::new();
    if let Some(items) = items.as_ref() {
        // SAFETY: items is a live COM interface array supplied by the shell.
        let count = unsafe { items.GetCount() }.unwrap_or(0);
        for index in 0..count {
            // SAFETY: index is within the count returned by the same array.
            let Ok(item) = (unsafe { items.GetItemAt(index) }) else {
                continue;
            };
            if let Some(path) = shell_item_path(&item).filter(|path| path.is_dir()) {
                folders.push(path);
            }
        }
    }

    if folders.is_empty()
        && let Some(folder) = current_folder_from_site(site)
    {
        folders.push(folder);
    }
    folders
}

fn packaged_app_user_model_id() -> Option<Vec<u16>> {
    let mut package_family_length = 0u32;
    // SAFETY: the length pointer is valid for writes, and passing None asks
    // Windows for the required buffer size without writing package data.
    let status = unsafe { GetCurrentPackageFamilyName(&mut package_family_length, None) };
    if status != ERROR_INSUFFICIENT_BUFFER || package_family_length == 0 {
        return None;
    }

    let mut package_family = vec![0u16; package_family_length as usize];
    // SAFETY: package_family has the size reported by the first call and is
    // writable for package_family_length UTF-16 units.
    let status = unsafe {
        GetCurrentPackageFamilyName(
            &mut package_family_length,
            Some(PWSTR(package_family.as_mut_ptr())),
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }

    let end = package_family
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(package_family.len());
    if end == 0 {
        return None;
    }

    let mut app_user_model_id = package_family[..end].to_vec();
    app_user_model_id.extend(format!("!{PACKAGED_APPLICATION_ID}").encode_utf16());
    app_user_model_id.push(0);
    Some(app_user_model_id)
}

fn activate_packaged_find_plus(folder: &Path) -> Option<windows::core::Result<()>> {
    let app_user_model_id = packaged_app_user_model_id()?;
    // SAFETY: the shell surrogate has initialized COM before loading this
    // in-process server, and the activation manager is an out-of-process COM class.
    let manager: IApplicationActivationManager =
        match unsafe { CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_LOCAL_SERVER) }
        {
            Ok(manager) => manager,
            Err(error) => return Some(Err(error)),
        };
    let folder_wide = folder.as_os_str().encode_wide().collect::<Vec<_>>();
    let mut arguments = quote_command_line_argument(&folder_wide);
    arguments.push(0);
    // SAFETY: both strings are null-terminated and remain live for this call.
    Some(unsafe {
        manager
            .ActivateApplication(
                PCWSTR(app_user_model_id.as_ptr()),
                PCWSTR(arguments.as_ptr()),
                AO_NONE,
            )
            .map(|_| ())
    })
}

fn launch_find_plus(executable: &Path, folder: &Path) -> windows::core::Result<()> {
    if let Some(result) = activate_packaged_find_plus(folder)
        && result.is_ok()
    {
        return Ok(());
    }

    let executable = wide_os_null(executable.as_os_str());
    let folder_wide = folder.as_os_str().encode_wide().collect::<Vec<_>>();
    let mut parameters = quote_command_line_argument(&folder_wide);
    parameters.push(0);
    let operation = wide_null("open");

    // SAFETY: all strings are null-terminated and live for the duration of the call.
    let result = unsafe {
        ShellExecuteW(
            None,
            PCWSTR(operation.as_ptr()),
            PCWSTR(executable.as_ptr()),
            PCWSTR(parameters.as_ptr()),
            None,
            SW_SHOWNORMAL,
        )
    };
    if (result.0 as isize) > 32 {
        Ok(())
    } else {
        Err(E_FAIL.into())
    }
}

fn set_site(site: &RefCell<Option<IUnknown>>, value: Ref<IUnknown>) -> windows::core::Result<()> {
    *site.borrow_mut() = value.cloned();
    Ok(())
}

fn get_site(
    site: &RefCell<Option<IUnknown>>,
    interface_id: *const GUID,
    object: *mut *mut c_void,
) -> windows::core::Result<()> {
    if interface_id.is_null() || object.is_null() {
        return Err(E_POINTER.into());
    }
    // SAFETY: both output-pointer arguments were checked for null.
    unsafe { *object = ptr::null_mut() };
    let site = site.borrow();
    let Some(site) = site.as_ref() else {
        return Err(E_FAIL.into());
    };
    // SAFETY: interface_id is valid and object is a writable out-pointer.
    unsafe { site.query(interface_id, object) }.ok()
}

#[windows_core::implement(IExplorerCommand, IObjectWithSite)]
struct ExplorerCommand {
    site: RefCell<Option<IUnknown>>,
}

impl IExplorerCommand_Impl for ExplorerCommand_Impl {
    fn GetTitle(&self, _items: Ref<IShellItemArray>) -> windows::core::Result<PWSTR> {
        let title = command_title();
        sh_str_dup(&title)
    }

    fn GetIcon(&self, _items: Ref<IShellItemArray>) -> windows::core::Result<PWSTR> {
        let icon = command_icon();
        sh_str_dup(icon.as_deref().unwrap_or_default())
    }

    fn GetToolTip(&self, _items: Ref<IShellItemArray>) -> windows::core::Result<PWSTR> {
        let description = command_description();
        sh_str_dup(&description)
    }

    fn GetCanonicalName(&self) -> windows::core::Result<GUID> {
        Ok(GUID::from_u128(0))
    }

    fn GetState(
        &self,
        _items: Ref<IShellItemArray>,
        _ok_to_be_slow: BOOL,
    ) -> windows::core::Result<u32> {
        Ok(if is_command_enabled() {
            ECS_ENABLED.0 as u32
        } else {
            ECS_HIDDEN.0 as u32
        })
    }

    fn Invoke(
        &self,
        items: Ref<IShellItemArray>,
        _bind_context: Ref<IBindCtx>,
    ) -> windows::core::Result<()> {
        if !is_command_enabled() {
            return Ok(());
        }
        let Some(executable) = command_executable() else {
            return Err(E_FAIL.into());
        };
        let folders = selected_folders(items, &self.site);
        if folders.is_empty() {
            return Err(E_FAIL.into());
        }
        for folder in folders {
            launch_find_plus(&executable, &folder)?;
        }
        Ok(())
    }

    fn GetFlags(&self) -> windows::core::Result<u32> {
        Ok(ECF_DEFAULT.0 as u32)
    }

    fn EnumSubCommands(
        &self,
    ) -> windows::core::Result<windows::Win32::UI::Shell::IEnumExplorerCommand> {
        Err(E_NOTIMPL.into())
    }
}

impl IObjectWithSite_Impl for ExplorerCommand_Impl {
    fn SetSite(&self, site: Ref<IUnknown>) -> windows::core::Result<()> {
        set_site(&self.site, site)
    }

    fn GetSite(
        &self,
        interface_id: *const GUID,
        object: *mut *mut c_void,
    ) -> windows::core::Result<()> {
        get_site(&self.site, interface_id, object)
    }
}

#[windows_core::implement(IClassFactory)]
struct ClassFactory;

impl IClassFactory_Impl for ClassFactory_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<IUnknown>,
        interface_id: *const GUID,
        object: *mut *mut c_void,
    ) -> windows::core::Result<()> {
        if object.is_null() {
            return Err(E_POINTER.into());
        }
        // SAFETY: object was checked for null and is a writable out-pointer.
        unsafe { *object = ptr::null_mut() };
        if !outer.is_null() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        if interface_id.is_null() {
            return Err(E_POINTER.into());
        }

        let command = ComObject::new(ExplorerCommand {
            site: RefCell::new(None),
        });
        let unknown: IUnknown = command.into_interface();
        // SAFETY: interface_id and object are valid and object is writable.
        unsafe { unknown.query(interface_id, object) }.ok()
    }

    fn LockServer(&self, _lock: BOOL) -> windows::core::Result<()> {
        Ok(())
    }
}

pub(super) unsafe fn get_class_object(
    class_id: *const GUID,
    interface_id: *const GUID,
    object: *mut *mut c_void,
) -> HRESULT {
    if object.is_null() {
        return E_POINTER;
    }
    // SAFETY: object was checked for null and is a writable out-pointer.
    unsafe { *object = ptr::null_mut() };
    if class_id.is_null() || interface_id.is_null() {
        return E_POINTER;
    }
    // SAFETY: class_id was checked for null.
    let requested_class = unsafe { *class_id };
    if requested_class != CONTEXT_MENU_CLSID {
        return CLASS_E_CLASSNOTAVAILABLE;
    }

    let unknown: IUnknown = ComObject::new(ClassFactory).into_interface();
    // SAFETY: interface_id and object were validated above.
    match unsafe { unknown.query(interface_id, object) }.ok() {
        Ok(()) => S_OK,
        Err(error) => error.code(),
    }
}
