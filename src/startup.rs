//! Start with Windows: the `potatouch` value under
//! `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.

use windows::core::{w, Error, Result, PCWSTR};
use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SAM_FLAGS,
    REG_SZ,
};

/// Registry key that Windows scans at sign-in.
const RUN_KEY: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
/// Name of our value under [`RUN_KEY`].
const VALUE_NAME: PCWSTR = w!("potatouch");
/// Capacity for the exe path (long paths are rejected rather than truncated).
const PATH_CAPACITY: usize = 1024;

/// Whether the Run value exists.
pub fn is_enabled() -> bool {
    let Ok(key) = open(KEY_READ) else {
        return false;
    };
    let status = unsafe { RegQueryValueExW(key, VALUE_NAME, None, None, None, None) };
    unsafe {
        let _ = RegCloseKey(key);
    }
    status.is_ok()
}

/// Adds (`true`) or removes (`false`) the Run value. Removing a value (or a
/// Run key) that is not there succeeds.
pub fn set(enabled: bool) -> Result<()> {
    let key = if enabled {
        create()?
    } else {
        match open(KEY_SET_VALUE) {
            Ok(key) => key,
            Err(error) if error.code() == ERROR_FILE_NOT_FOUND.to_hresult() => return Ok(()),
            Err(error) => return Err(error),
        }
    };
    let result = if enabled {
        write_value(key)
    } else {
        match unsafe { RegDeleteValueW(key, VALUE_NAME) } {
            ERROR_FILE_NOT_FOUND => Ok(()),
            status => status.ok(),
        }
    };
    unsafe {
        let _ = RegCloseKey(key);
    }
    result
}

/// Opens the Run key with `access`.
fn open(access: REG_SAM_FLAGS) -> Result<HKEY> {
    let mut key = HKEY::default();
    unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, RUN_KEY, None, access, &mut key) }.ok()?;
    Ok(key)
}

/// Opens the Run key for writing, creating it when a fresh profile has none.
fn create() -> Result<HKEY> {
    let mut key = HKEY::default();
    unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            RUN_KEY,
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut key,
            None,
        )
    }
    .ok()?;
    Ok(key)
}

/// Writes `"<current exe>"` as the value.
fn write_value(key: HKEY) -> Result<()> {
    let mut buffer = [0u16; PATH_CAPACITY];
    let len = unsafe { GetModuleFileNameW(None, &mut buffer) } as usize;
    if len == 0 || len >= buffer.len() {
        return Err(Error::from_thread());
    }
    let path = String::from_utf16_lossy(&buffer[..len]);

    let mut data: Vec<u16> = run_value_for(&path).encode_utf16().collect();
    data.push(0);
    let bytes: Vec<u8> = data.iter().flat_map(|unit| unit.to_le_bytes()).collect();
    unsafe { RegSetValueExW(key, VALUE_NAME, None, REG_SZ, Some(&bytes)) }.ok()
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

    /// Round-trips the real Run value. Ignored by default because it writes
    /// to the current user's registry; run with `cargo test -- --ignored`.
    #[test]
    #[ignore = "writes HKCU\\...\\Run"]
    fn set_and_clear_the_run_value() {
        let before = is_enabled();
        set(true).unwrap();
        assert!(is_enabled());
        set(false).unwrap();
        assert!(!is_enabled());
        set(false).unwrap();
        set(before).unwrap();
    }
}
