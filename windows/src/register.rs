//! Registers Tipe with COM and TSF, and adds it to the user's keyboard list.

use windows::core::{w, Result, GUID, HSTRING, PCWSTR};
use windows::Win32::Foundation::{BOOL, ERROR_SUCCESS, E_FAIL, MAX_PATH};
use windows::Win32::Globalization::LocaleNameToLCID;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
};
use windows::Win32::System::LibraryLoader::{GetModuleFileNameW, GetProcAddress, LoadLibraryW};
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegGetValueW, RegSetValueExW, HKEY,
    HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ,
    RRF_RT_REG_MULTI_SZ,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayoutList, HKL};
use windows::Win32::UI::TextServices::{
    CLSID_TF_CategoryMgr, CLSID_TF_InputProcessorProfiles, ITfCategoryMgr,
    ITfInputProcessorProfileMgr, ITfInputProcessorProfiles, GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT,
    GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT, GUID_TFCAT_TIP_KEYBOARD,
};

use crate::com::{clsid, dll_instance, profile_guid};

const CATEGORIES: [GUID; 3] = [
    GUID_TFCAT_TIP_KEYBOARD,
    GUID_TFCAT_TIPCAP_IMMERSIVESUPPORT,
    GUID_TFCAT_TIPCAP_SYSTRAYSUPPORT,
];

fn dll_path() -> Vec<u16> {
    let mut buf = vec![0u16; MAX_PATH as usize * 4];
    let len = unsafe { GetModuleFileNameW(dll_instance(), &mut buf) } as usize;
    buf.truncate(len);
    buf
}

fn clsid_string() -> String {
    format!("{{{:?}}}", clsid())
}

fn set_value(key: HKEY, name: PCWSTR, value: &[u16]) -> Result<()> {
    let mut data: Vec<u16> = value.to_vec();
    data.push(0);
    let bytes = unsafe { std::slice::from_raw_parts(data.as_ptr() as *const u8, data.len() * 2) };
    let r = unsafe { RegSetValueExW(key, name, 0, REG_SZ, Some(bytes)) };
    if r == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(r.to_hresult().into())
    }
}

fn create_key(parent: HKEY, path: &str) -> Result<HKEY> {
    let mut key = HKEY::default();
    let r = unsafe {
        RegCreateKeyExW(
            parent,
            &HSTRING::from(path),
            0,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut key,
            None,
        )
    };
    if r == ERROR_SUCCESS {
        Ok(key)
    } else {
        Err(r.to_hresult().into())
    }
}

fn register_com_server() -> Result<()> {
    let base = format!("CLSID\\{}", clsid_string());
    let key = create_key(HKEY_CLASSES_ROOT, &base)?;
    let name: Vec<u16> = crate::DISPLAY_NAME.encode_utf16().collect();
    let r = set_value(key, PCWSTR::null(), &name);
    unsafe {
        let _ = RegCloseKey(key);
    }
    r?;
    let key = create_key(HKEY_CLASSES_ROOT, &format!("{base}\\InprocServer32"))?;
    let threading: Vec<u16> = "Apartment".encode_utf16().collect();
    let r = set_value(key, PCWSTR::null(), &dll_path())
        .and_then(|_| set_value(key, w!("ThreadingModel"), &threading));
    unsafe {
        let _ = RegCloseKey(key);
    }
    r
}

fn init_com() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
}

pub fn register() -> Result<()> {
    init_com();
    register_com_server()?;
    let profiles: ITfInputProcessorProfileMgr =
        unsafe { CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER)? };
    let name: Vec<u16> = crate::DISPLAY_NAME.encode_utf16().collect();
    let icon = dll_path();
    for lang in crate::LANG_IDS {
        unsafe {
            profiles.RegisterProfile(
                &clsid(),
                lang,
                &profile_guid(),
                &name,
                &icon,
                0,
                HKL::default(),
                0,
                BOOL(1),
                0,
            )?;
        }
    }
    let categories: ITfCategoryMgr =
        unsafe { CoCreateInstance(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER)? };
    for cat in CATEGORIES {
        unsafe { categories.RegisterCategory(&clsid(), &cat, &clsid())? };
    }
    Ok(())
}

pub fn unregister() -> Result<()> {
    init_com();
    if let Ok(categories) = unsafe {
        CoCreateInstance::<_, ITfCategoryMgr>(&CLSID_TF_CategoryMgr, None, CLSCTX_INPROC_SERVER)
    } {
        for cat in CATEGORIES {
            unsafe {
                let _ = categories.UnregisterCategory(&clsid(), &cat, &clsid());
            }
        }
    }
    if let Ok(profiles) = unsafe {
        CoCreateInstance::<_, ITfInputProcessorProfileMgr>(
            &CLSID_TF_InputProcessorProfiles,
            None,
            CLSCTX_INPROC_SERVER,
        )
    } {
        for lang in crate::LANG_IDS {
            unsafe {
                let _ = profiles.UnregisterProfile(&clsid(), lang, &profile_guid(), 0);
            }
        }
    }
    // Removes the whole TSF record for Tipe, including any leftover profile keys.
    if let Ok(old) = unsafe {
        CoCreateInstance::<_, ITfInputProcessorProfiles>(
            &CLSID_TF_InputProcessorProfiles,
            None,
            CLSCTX_INPROC_SERVER,
        )
    } {
        unsafe {
            let _ = old.Unregister(&clsid());
        }
    }
    let path = HSTRING::from(format!("CLSID\\{}", clsid_string()));
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CLASSES_ROOT, &path);
    }
    Ok(())
}

/// Adds Tipe to (or removes it from) the signed-in user's keyboard list, so it shows in
/// the Win + Space switcher without a trip to Settings.
pub fn install_for_user(remove: bool) -> Result<()> {
    type InstallLayoutOrTip = unsafe extern "system" fn(PCWSTR, u32) -> BOOL;
    const ILOT_UNINSTALL: u32 = 0x1;
    unsafe {
        let module = LoadLibraryW(w!("input.dll"))?;
        let Some(proc_) = GetProcAddress(module, windows::core::s!("InstallLayoutOrTip")) else {
            return Err(E_FAIL.into());
        };
        let install: InstallLayoutOrTip = std::mem::transmute(proc_);
        // Only use languages in the user's Windows language list, so Tipe never adds a new
        // language. (Loaded keyboard layouts are not enough: Windows often has the US
        // layout loaded even when English (US) is not one of the user's languages.)
        let mut user_langs = user_language_ids();
        if user_langs.is_empty() {
            let mut layouts = [HKL::default(); 64];
            let n = GetKeyboardLayoutList(Some(&mut layouts)) as usize;
            user_langs = layouts[..n]
                .iter()
                .map(|h| (h.0 as usize & 0xffff) as u16)
                .collect();
        }
        let langs: Vec<u16> = if remove {
            // Take Tipe off every English it may be listed under.
            crate::LANG_IDS.to_vec()
        } else {
            // Add it once, under the user's own first English, in their order.
            let first = user_langs
                .iter()
                .copied()
                .find(|l| crate::LANG_IDS.contains(l));
            vec![first
                .or(user_langs.first().copied())
                .unwrap_or(crate::LANG_IDS[0])]
        };
        let mut ok = true;
        for lang in langs {
            let spec = HSTRING::from(format!(
                "{lang:04X}:{}{{{:?}}}",
                clsid_string(),
                profile_guid()
            ));
            ok &= install(
                PCWSTR(spec.as_ptr()),
                if remove { ILOT_UNINSTALL } else { 0 },
            )
            .as_bool();
        }
        if ok {
            Ok(())
        } else {
            Err(E_FAIL.into())
        }
    }
}

/// Language ids from the user's Windows language list (Settings > Language & region), in order.
fn user_language_ids() -> Vec<u16> {
    let mut buf = vec![0u16; 2048];
    let mut bytes = (buf.len() * 2) as u32;
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Control Panel\\International\\User Profile"),
            w!("Languages"),
            RRF_RT_REG_MULTI_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut core::ffi::c_void),
            Some(&mut bytes),
        )
    };
    if r != ERROR_SUCCESS {
        return Vec::new();
    }
    buf.truncate(bytes as usize / 2);
    buf.split(|c| *c == 0)
        .filter(|name| !name.is_empty())
        .filter_map(|name| {
            let mut z = name.to_vec();
            z.push(0);
            let lcid = unsafe { LocaleNameToLCID(PCWSTR(z.as_ptr()), 0) };
            (lcid != 0).then_some((lcid & 0xffff) as u16)
        })
        .collect()
}
