//! `regsvr32` registration: the COM class under `HKLM\Software\Classes`, then
//! the TSF language profile and categories. Needs an elevated prompt.

use windows::core::{Error, Result, GUID, HSTRING, PCWSTR};
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, MAX_PATH};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
    COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::LibraryLoader::GetModuleFileNameW;
use windows::Win32::System::Registry::{
    RegDeleteTreeW, RegSetKeyValueW, HKEY_LOCAL_MACHINE, REG_SZ,
};
use windows::Win32::UI::Input::KeyboardAndMouse::HKL;
use windows::Win32::UI::TextServices::{
    CLSID_TF_CategoryMgr, CLSID_TF_InputProcessorProfiles, ITfCategoryMgr,
    ITfInputProcessorProfileMgr, GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT,
    GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT, GUID_TFCAT_TIP_KEYBOARD,
};

use crate::{CLSID_TEXT_SERVICE, DISPLAY_NAME, GUID_PROFILE};

/// Japanese (Japan).
const LANGID_JAPANESE: u16 = potatouch_link::PROFILE_LANGID;

/// Categories the text service belongs to. A keyboard TIP, offered in apps
/// with the immersive (Store) model, with an input-mode icon in the tray.
const CATEGORIES: [GUID; 3] = [
    GUID_TFCAT_TIP_KEYBOARD,
    GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT,
    GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT,
];

pub fn register() -> Result<()> {
    register_class()?;
    with_com(|| {
        let profiles: ITfInputProcessorProfileMgr = unsafe {
            CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)?
        };
        let name: Vec<u16> = DISPLAY_NAME.encode_utf16().collect();
        unsafe {
            profiles.RegisterProfile(
                &CLSID_TEXT_SERVICE,
                LANGID_JAPANESE,
                &GUID_PROFILE,
                &name,
                &[],
                0,
                HKL::default(),
                0,
                true,
                0,
            )?;
        }
        let categories: ITfCategoryMgr =
            unsafe { CoCreateInstance(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER)? };
        for category in &CATEGORIES {
            unsafe {
                categories.RegisterCategory(&CLSID_TEXT_SERVICE, category, &CLSID_TEXT_SERVICE)?
            };
        }
        Ok(())
    })
}

/// Removes everything [`register`] adds. Parts that are already gone are
/// skipped, so this also cleans up after a failed registration.
pub fn unregister() -> Result<()> {
    let tsf = with_com(|| {
        if let Ok(categories) = unsafe {
            CoCreateInstance::<_, ITfCategoryMgr>(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER)
        } {
            for category in &CATEGORIES {
                let _ = unsafe {
                    categories.UnregisterCategory(
                        &CLSID_TEXT_SERVICE,
                        category,
                        &CLSID_TEXT_SERVICE,
                    )
                };
            }
        }
        let profiles: ITfInputProcessorProfileMgr = unsafe {
            CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)?
        };
        let _ = unsafe {
            profiles.UnregisterProfile(&CLSID_TEXT_SERVICE, LANGID_JAPANESE, &GUID_PROFILE, 0)
        };
        Ok(())
    });
    let class = unregister_class();
    tsf.and(class)
}

fn class_key() -> String {
    format!("Software\\Classes\\CLSID\\{{{:?}}}", CLSID_TEXT_SERVICE)
}

fn register_class() -> Result<()> {
    let mut path = [0u16; MAX_PATH as usize * 4];
    let length = unsafe { GetModuleFileNameW(Some(crate::module().into()), &mut path) } as usize;
    if length == 0 || length >= path.len() {
        return Err(Error::from_thread());
    }
    let key = HSTRING::from(class_key());
    let server = HSTRING::from(format!("{}\\InprocServer32", class_key()));
    set_string(&key, PCWSTR::null(), DISPLAY_NAME)?;
    set_string(
        &server,
        PCWSTR::null(),
        &String::from_utf16_lossy(&path[..length]),
    )?;
    set_string(&server, windows::core::w!("ThreadingModel"), "Apartment")
}

fn unregister_class() -> Result<()> {
    let status = unsafe { RegDeleteTreeW(HKEY_LOCAL_MACHINE, &HSTRING::from(class_key())) };
    if status.is_ok() || status == ERROR_FILE_NOT_FOUND {
        Ok(())
    } else {
        Err(status.into())
    }
}

/// Writes a `REG_SZ` value under `HKEY_LOCAL_MACHINE\subkey`, creating the key.
fn set_string(subkey: &HSTRING, name: PCWSTR, value: &str) -> Result<()> {
    let data: Vec<u16> = value.encode_utf16().chain(Some(0)).collect();
    unsafe {
        RegSetKeyValueW(
            HKEY_LOCAL_MACHINE,
            subkey,
            name,
            REG_SZ.0,
            Some(data.as_ptr().cast()),
            (data.len() * 2) as u32,
        )
    }
    .ok()
}

/// Runs `body` with COM initialized on this thread. `regsvr32` usually has
/// done that already; a second, matching initialization is harmless.
fn with_com<T>(body: impl FnOnce() -> Result<T>) -> Result<T> {
    let initialized = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok();
    let result = body();
    if initialized {
        unsafe { CoUninitialize() };
    }
    result
}
