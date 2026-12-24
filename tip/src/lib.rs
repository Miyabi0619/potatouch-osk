//! potatouch as a Windows input method: a TSF text input processor (TIP).
//!
//! Windows loads this DLL into every app where potatouch is the active input
//! method. For now it does one thing: it takes text from the potatouch
//! keyboard (see `potatouch-link`) and inserts it into the focused text field
//! through TSF, instead of the keyboard faking key presses. Keys from a
//! physical keyboard pass through untouched.
//!
//! Register with `regsvr32` from an elevated prompt (both the 64-bit and the
//! 32-bit DLL); see `docs/tsf.md`.

#![allow(non_snake_case)]

mod factory;
mod register;
mod service;
mod sink;
mod trace;

use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::OnceLock;

use windows::core::{Interface, GUID, HRESULT, PCWSTR};
use windows::Win32::Foundation::{
    CLASS_E_CLASSNOTAVAILABLE, E_POINTER, HINSTANCE, HMODULE, S_FALSE, S_OK,
};
use windows::Win32::System::Com::IClassFactory;
use windows::Win32::System::LibraryLoader::{
    GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS,
    GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
};

/// CLSID of the text service.
pub const CLSID_TEXT_SERVICE: GUID = GUID::from_u128(0xc298189e_fed7_4ec4_ab29_fe0c3aa3294e);

/// The Japanese language profile of the text service.
pub const GUID_PROFILE: GUID = GUID::from_u128(0xe41017f2_018b_4117_92e6_592904c0bd2c);

/// Name shown in the input method lists ("日本語 - potatouch").
pub const DISPLAY_NAME: &str = "potatouch";

/// Live COM objects and server locks; the DLL may unload only at zero.
static REFERENCES: AtomicUsize = AtomicUsize::new(0);

/// Handle of this DLL, looked up from the address of this function.
pub(crate) fn module() -> HINSTANCE {
    static MODULE: OnceLock<isize> = OnceLock::new();
    let handle = *MODULE.get_or_init(|| {
        let mut found = HMODULE::default();
        let address = module as fn() -> HINSTANCE as *const u16;
        let _ = unsafe {
            GetModuleHandleExW(
                GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS
                    | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
                PCWSTR(address),
                &mut found,
            )
        };
        found.0 as isize
    });
    HINSTANCE(handle as *mut c_void)
}

pub(crate) fn add_reference() {
    REFERENCES.fetch_add(1, Ordering::SeqCst);
}

pub(crate) fn release_reference() {
    REFERENCES.fetch_sub(1, Ordering::SeqCst);
}

/// Counts one live object for [`DllCanUnloadNow`] while it exists.
pub(crate) struct ObjectCount;

impl ObjectCount {
    pub(crate) fn new() -> Self {
        add_reference();
        Self
    }
}

impl Drop for ObjectCount {
    fn drop(&mut self) {
        release_reference();
    }
}

/// # Safety
/// Called by COM with valid pointers.
#[no_mangle]
pub unsafe extern "system" fn DllGetClassObject(
    rclsid: *const GUID,
    riid: *const GUID,
    ppv: *mut *mut c_void,
) -> HRESULT {
    if rclsid.is_null() || riid.is_null() || ppv.is_null() {
        return E_POINTER;
    }
    unsafe {
        *ppv = std::ptr::null_mut();
        if *rclsid != CLSID_TEXT_SERVICE {
            return CLASS_E_CLASSNOTAVAILABLE;
        }
        let factory: IClassFactory = factory::ClassFactory::new().into();
        factory.query(riid, ppv)
    }
}

#[no_mangle]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    if REFERENCES.load(Ordering::SeqCst) == 0 {
        S_OK
    } else {
        S_FALSE
    }
}

#[no_mangle]
pub extern "system" fn DllRegisterServer() -> HRESULT {
    match register::register() {
        Ok(()) => S_OK,
        Err(error) => {
            // Leave nothing half registered behind.
            let _ = register::unregister();
            error.code()
        }
    }
}

#[no_mangle]
pub extern "system" fn DllUnregisterServer() -> HRESULT {
    match register::unregister() {
        Ok(()) => S_OK,
        Err(error) => error.code(),
    }
}
