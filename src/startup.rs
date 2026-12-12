//! Start with Windows: the `potatouch` value under
//! `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
//!
//! The five advapi32 calls are declared by hand instead of enabling the
//! `Win32_System_Registry` feature of the `windows` crate: a feature change
//! recompiles the whole (huge) crate, which does not fit in the memory of the
//! low-end development machines this project targets.

use windows::core::{w, Error, Result, HRESULT, PCWSTR};
use windows::Win32::System::LibraryLoader::GetModuleFileNameW;

/// `HKEY_CURRENT_USER` (sign-extended, as the SDK defines it).
const HKEY_CURRENT_USER: isize = 0x8000_0001_u32 as i32 as isize;
/// `KEY_QUERY_VALUE | KEY_NOTIFY | STANDARD_RIGHTS_READ` (`KEY_READ`).
const KEY_READ: u32 = 0x0002_0019;
/// `KEY_SET_VALUE`.
const KEY_SET_VALUE: u32 = 0x0002;
/// `REG_SZ`.
const REG_SZ: u32 = 1;
/// `ERROR_SUCCESS`.
const ERROR_SUCCESS: u32 = 0;
/// `ERROR_FILE_NOT_FOUND`.
const ERROR_FILE_NOT_FOUND: u32 = 2;

/// Registry key that Windows scans at sign-in.
const RUN_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
/// Name of our value under [`RUN_KEY`].
const VALUE_NAME: PCWSTR = w!("potatouch");
/// Capacity for the exe path (long paths are rejected rather than truncated).
const PATH_CAPACITY: usize = 1024;

#[link(name = "advapi32")]
extern "system" {
    fn RegOpenKeyExW(
        key: isize,
        sub_key: *const u16,
        options: u32,
        access: u32,
        result: *mut isize,
    ) -> u32;
    fn RegQueryValueExW(
        key: isize,
        name: *const u16,
        reserved: *const u32,
        kind: *mut u32,
        data: *mut u8,
        len: *mut u32,
    ) -> u32;
    fn RegSetValueExW(
        key: isize,
        name: *const u16,
        reserved: u32,
        kind: u32,
        data: *const u8,
        len: u32,
    ) -> u32;
    fn RegDeleteValueW(key: isize, name: *const u16) -> u32;
    fn RegCloseKey(key: isize) -> u32;
}

/// Turns a Win32 error code into a `Result`.
fn check(status: u32) -> Result<()> {
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        // HRESULT_FROM_WIN32: facility 7 (Win32) with the code in the low word.
        Err(Error::from(HRESULT(0x8007_0000_u32 as i32 | status as i32)))
    }
}

/// Whether the Run value exists.
pub fn is_enabled() -> bool {
    let Ok(key) = open(KEY_READ) else {
        return false;
    };
    let status = unsafe {
        RegQueryValueExW(
            key,
            VALUE_NAME.0,
            core::ptr::null(),
            core::ptr::null_mut(),
            core::ptr::null_mut(),
            core::ptr::null_mut(),
        )
    };
    unsafe {
        RegCloseKey(key);
    }
    status == ERROR_SUCCESS
}

/// Adds (`true`) or removes (`false`) the Run value. Removing a value that is
/// not there succeeds.
pub fn set(enabled: bool) -> Result<()> {
    let key = open(KEY_SET_VALUE)?;
    let result = if enabled {
        write_value(key)
    } else {
        match unsafe { RegDeleteValueW(key, VALUE_NAME.0) } {
            ERROR_FILE_NOT_FOUND => Ok(()),
            status => check(status),
        }
    };
    unsafe {
        RegCloseKey(key);
    }
    result
}

/// Opens the Run key with `access`.
fn open(access: u32) -> Result<isize> {
    let mut key = 0isize;
    check(unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY.0, 0, access, &mut key) })?;
    Ok(key)
}

/// Writes `"<current exe>"` as the value.
fn write_value(key: isize) -> Result<()> {
    let mut buffer = [0u16; PATH_CAPACITY];
    let len = unsafe { GetModuleFileNameW(None, &mut buffer) } as usize;
    if len == 0 || len >= buffer.len() {
        return Err(Error::from_thread());
    }
    let path = String::from_utf16_lossy(&buffer[..len]);

    let mut data: Vec<u16> = run_value_for(&path).encode_utf16().collect();
    data.push(0);
    let bytes: Vec<u8> = data.iter().flat_map(|unit| unit.to_le_bytes()).collect();
    check(unsafe {
        RegSetValueExW(
            key,
            VALUE_NAME.0,
            0,
            REG_SZ,
            bytes.as_ptr(),
            bytes.len() as u32,
        )
    })
}

/// The Run value for an exe at `path`: the path in double quotes.
fn run_value_for(path: &str) -> String {
    format!("\"{path}\"")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_value_quotes_the_path() {
        assert_eq!(
            run_value_for(r"C:\Program Files\potatouch\potatouch.exe"),
            r#""C:\Program Files\potatouch\potatouch.exe""#
        );
    }
}
