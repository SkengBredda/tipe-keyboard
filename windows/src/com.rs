//! The DLL's COM entry points: class factory, registration and the "enable for me" helpers.

use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};

use windows::core::{implement, IUnknown, Interface, GUID, HRESULT};
use windows::Win32::Foundation::{
    BOOL, CLASS_E_CLASSNOTAVAILABLE, CLASS_E_NOAGGREGATION, E_POINTER, HINSTANCE, HWND, S_FALSE,
    S_OK,
};
use windows::Win32::System::Com::{IClassFactory, IClassFactory_Impl};
use windows::Win32::System::SystemServices::DLL_PROCESS_ATTACH;

use crate::service::TextService;

static DLL_INSTANCE: AtomicIsize = AtomicIsize::new(0);
static LOCKS: AtomicU32 = AtomicU32::new(0);
/// Live COM objects; the DLL stays loaded while any exist.
pub(crate) static OBJECTS: AtomicU32 = AtomicU32::new(0);

pub(crate) fn dll_instance() -> HINSTANCE {
    HINSTANCE(DLL_INSTANCE.load(Ordering::Relaxed) as *mut core::ffi::c_void)
}

pub(crate) fn clsid() -> GUID {
    GUID::try_from(crate::CLSID_TIPE_TEXT).expect("valid CLSID")
}

pub(crate) fn profile_guid() -> GUID {
    GUID::try_from(crate::GUID_TIPE_PROFILE).expect("valid profile GUID")
}

#[no_mangle]
extern "system" fn DllMain(
    instance: HINSTANCE,
    reason: u32,
    _reserved: *mut core::ffi::c_void,
) -> BOOL {
    if reason == DLL_PROCESS_ATTACH {
        DLL_INSTANCE.store(instance.0 as isize, Ordering::Relaxed);
    }
    BOOL(1)
}

#[implement(IClassFactory)]
struct ClassFactory;

impl IClassFactory_Impl for ClassFactory_Impl {
    fn CreateInstance(
        &self,
        outer: Option<&IUnknown>,
        iid: *const GUID,
        object: *mut *mut core::ffi::c_void,
    ) -> windows::core::Result<()> {
        if object.is_null() || iid.is_null() {
            return Err(E_POINTER.into());
        }
        unsafe { *object = std::ptr::null_mut() };
        if outer.is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let unknown: IUnknown = TextService::new().into();
        unsafe { unknown.query(iid, object).ok() }
    }

    fn LockServer(&self, lock: BOOL) -> windows::core::Result<()> {
        if lock.as_bool() {
            LOCKS.fetch_add(1, Ordering::SeqCst);
        } else {
            LOCKS.fetch_sub(1, Ordering::SeqCst);
        }
        Ok(())
    }
}

#[no_mangle]
unsafe extern "system" fn DllGetClassObject(
    rclsid: *const GUID,
    riid: *const GUID,
    ppv: *mut *mut core::ffi::c_void,
) -> HRESULT {
    if ppv.is_null() || rclsid.is_null() || riid.is_null() {
        return E_POINTER;
    }
    *ppv = std::ptr::null_mut();
    if *rclsid != clsid() {
        return CLASS_E_CLASSNOTAVAILABLE;
    }
    let factory: IClassFactory = ClassFactory.into();
    factory.query(riid, ppv)
}

#[no_mangle]
extern "system" fn DllCanUnloadNow() -> HRESULT {
    if LOCKS.load(Ordering::SeqCst) == 0 && OBJECTS.load(Ordering::SeqCst) == 0 {
        S_OK
    } else {
        S_FALSE
    }
}

/// Called by `regsvr32 tipe.dll` (run as administrator).
#[no_mangle]
extern "system" fn DllRegisterServer() -> HRESULT {
    match crate::register::register() {
        Ok(()) => S_OK,
        Err(e) => {
            let _ = crate::register::unregister();
            e.code()
        }
    }
}

/// Called by `regsvr32 /u tipe.dll` (run as administrator).
#[no_mangle]
extern "system" fn DllUnregisterServer() -> HRESULT {
    match crate::register::unregister() {
        Ok(()) => S_OK,
        Err(e) => e.code(),
    }
}

/// `rundll32 tipe.dll,EnableForUser` adds Tipe to the current user's keyboard list.
#[no_mangle]
extern "system" fn EnableForUser(_hwnd: HWND, _inst: HINSTANCE, _cmd: *const u8, _show: i32) {
    let _ = crate::register::install_for_user(false);
}

/// `rundll32 tipe.dll,DisableForUser` removes Tipe from the current user's keyboard list.
#[no_mangle]
extern "system" fn DisableForUser(_hwnd: HWND, _inst: HINSTANCE, _cmd: *const u8, _show: i32) {
    let _ = crate::register::install_for_user(true);
}
