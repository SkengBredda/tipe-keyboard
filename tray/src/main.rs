//! Tipe's tray icon: lives in the Windows notification area (the ^ overflow by default),
//! and opens a small settings window. Settings are saved in the registry, where every
//! app's copy of the Tipe input method picks them up within a second.

#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(not(windows))]
fn main() {
    eprintln!("tipe-tray runs on Windows only");
}

#[cfg(windows)]
fn main() {
    app::run();
}

#[cfg(windows)]
mod sentences;
#[cfg(windows)]
mod update;

#[cfg(windows)]
mod app {
    use crate::{sentences, update};
    use std::cell::RefCell;

    use tipe_settings::{FirstForm, Settings};
    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::Foundation::{
        GetLastError, COLORREF, ERROR_ALREADY_EXISTS, HINSTANCE, HWND, LPARAM, LRESULT, POINT,
        RECT, WPARAM,
    };
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateDIBSection, CreateFontW, DeleteDC, DeleteObject, DrawTextW,
        GetStockObject, SelectObject, SetBkMode, SetTextColor, BITMAPINFO, BITMAPINFOHEADER,
        BI_RGB, CLEARTYPE_QUALITY, DEFAULT_CHARSET, DIB_RGB_COLORS, DT_CENTER, DT_NOPREFIX,
        DT_SINGLELINE, DT_VCENTER, FW_BOLD, FW_NORMAL, HBRUSH, HFONT, TRANSPARENT, WHITE_BRUSH,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_HIDEREADONLY, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };
    use windows::Win32::UI::Controls::{
        CheckDlgButton, IsDlgButtonChecked, BST_CHECKED, BST_UNCHECKED,
    };
    use windows::Win32::UI::HiDpi::{
        GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
    use windows::Win32::UI::Shell::{
        Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD,
        NIM_DELETE, NIM_MODIFY, NIM_SETVERSION, NOTIFYICONDATAW, NOTIFYICON_VERSION_4,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
        DestroyMenu, DestroyWindow, DispatchMessageW, FindWindowW, GetCursorPos, GetMessageW,
        IsWindow, KillTimer, LoadCursorW, MessageBoxW, PostMessageW, PostQuitMessage,
        RegisterClassExW, RegisterWindowMessageW, SendMessageW, SetForegroundWindow, SetTimer,
        SetWindowTextW, ShowWindow, TrackPopupMenu, TranslateMessage, BS_AUTOCHECKBOX,
        BS_AUTORADIOBUTTON, BS_PUSHBUTTON, CW_USEDEFAULT, HICON, HMENU, ICONINFO, IDC_ARROW, IDYES,
        MB_ICONQUESTION, MB_YESNO, MF_CHECKED, MF_SEPARATOR, MF_STRING, MSG, SW_RESTORE, SW_SHOW,
        TPM_BOTTOMALIGN, TPM_RIGHTBUTTON, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_CLOSE,
        WM_COMMAND, WM_CONTEXTMENU, WM_DESTROY, WM_LBUTTONUP, WM_RBUTTONUP, WM_SETFONT, WM_TIMER,
        WNDCLASSEXW, WS_CAPTION, WS_CHILD, WS_GROUP, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_SYSMENU,
        WS_TABSTOP, WS_VISIBLE,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetDlgItem, CBN_SELCHANGE, CBS_DROPDOWNLIST, CB_ADDSTRING, CB_GETCURSEL, CB_SETCURSEL,
        MB_ICONWARNING, MB_OK, WS_VSCROLL,
    };

    const TRAY_CLASS: PCWSTR = w!("TipeTrayWindow");
    const SETTINGS_CLASS: PCWSTR = w!("TipeSettingsWindow");
    const WM_TRAY: u32 = WM_APP + 1;
    const WM_OPEN_SETTINGS: u32 = WM_APP + 2;
    const TRAY_ID: u32 = 1;

    const MENU_SETTINGS: usize = 1;
    const MENU_PAUSE: usize = 2;
    const MENU_QUIT: usize = 3;

    const ID_KANA: i32 = 101;
    const ID_KANJI: i32 = 102;
    const ID_ROMAJI: i32 = 103;
    const ID_ALL_FORMS: i32 = 110;
    const ID_CONTEXT: i32 = 111;
    const ID_SUGGEST: i32 = 112;
    const ID_LEARN: i32 = 113;
    const ID_PAUSE: i32 = 114;
    const ID_SENTENCES: i32 = 115;
    const ID_MODEL_STATUS: i32 = 140;
    const ID_MODEL_GET: i32 = 141;
    const ID_UPDATE_STATUS: i32 = 150;
    const ID_UPDATE_CHECK: i32 = 151;
    const ID_UPDATE_INSTALL: i32 = 152;
    const UPDATE_TIMER: usize = 7;
    const WM_UPDATE_FOUND: u32 = WM_APP + 3;
    const ID_COUNT: i32 = 120;
    const COUNT_TIMER: usize = 1;
    const ID_CLEAR: i32 = 121;
    const ID_CLOSE: i32 = 122;
    const ID_THEME: i32 = 130;
    const ID_PICK: i32 = 131;
    const ID_NO_PICTURE: i32 = 132;
    const ID_FADE: i32 = 133;
    const FADES: [u32; 6] = [0, 30, 45, 60, 75, 90];

    struct App {
        instance: HINSTANCE,
        tray: HWND,
        settings_window: HWND,
        icon: HICON,
        font: HFONT,
        taskbar_created: u32,
    }

    thread_local! {
        static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    }

    fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
        APP.with(|a| a.borrow_mut().as_mut().map(f))
    }

    pub fn run() {
        unsafe {
            let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let open_now = std::env::args().any(|a| a == "--settings");
            // One tray icon per user: a second start just opens the first one's settings.
            let _mutex = CreateMutexW(None, true, w!("Local\\TipeTray"));
            if GetLastError() == ERROR_ALREADY_EXISTS {
                if let Ok(existing) = FindWindowW(TRAY_CLASS, None) {
                    if open_now {
                        let _ = PostMessageW(existing, WM_OPEN_SETTINGS, WPARAM(0), LPARAM(0));
                    }
                }
                return;
            }
            sentences::start_server();
            let instance: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
            let class = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(tray_proc),
                hInstance: instance,
                lpszClassName: TRAY_CLASS,
                ..Default::default()
            };
            RegisterClassExW(&class);
            let settings_class = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(settings_proc),
                hInstance: instance,
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                hbrBackground: HBRUSH(GetStockObject(WHITE_BRUSH).0),
                lpszClassName: SETTINGS_CLASS,
                ..Default::default()
            };
            RegisterClassExW(&settings_class);
            let Ok(tray) = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                TRAY_CLASS,
                w!("Tipe"),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                None,
                None,
                instance,
                None,
            ) else {
                return;
            };
            let icon = make_icon(32);
            APP.with(|a| {
                *a.borrow_mut() = Some(App {
                    instance,
                    tray,
                    settings_window: HWND::default(),
                    icon,
                    font: HFONT::default(),
                    taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
                })
            });
            add_icon();
            let _ = SetTimer(tray, UPDATE_TIMER, 60 * 1000, None);
            if open_now {
                open_settings();
            }
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            remove_icon();
        }
    }

    fn tooltip(paused: bool) -> [u16; 128] {
        let text = if paused {
            "Tipe (paused)"
        } else {
            "Tipe Japanese helper"
        };
        let mut tip = [0u16; 128];
        for (i, c) in text.encode_utf16().take(127).enumerate() {
            tip[i] = c;
        }
        tip
    }

    fn icon_data() -> Option<NOTIFYICONDATAW> {
        with_app(|app| NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: app.tray,
            uID: TRAY_ID,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: WM_TRAY,
            hIcon: app.icon,
            szTip: tooltip(tipe_settings::load().paused),
            ..Default::default()
        })
    }

    /// A Windows notification from the tray icon; clicking the icon opens settings.
    fn notify_update() {
        let Some(mut data) = icon_data() else { return };
        data.uFlags |= NIF_INFO;
        let title: Vec<u16> = "Tipe update available".encode_utf16().collect();
        let text: Vec<u16> = "Open Tipe settings and click Install update."
            .encode_utf16()
            .collect();
        data.szInfoTitle[..title.len()].copy_from_slice(&title);
        data.szInfo[..text.len()].copy_from_slice(&text);
        data.dwInfoFlags = NIIF_INFO;
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
        }
    }

    fn add_icon() {
        if let Some(mut data) = icon_data() {
            unsafe {
                let _ = Shell_NotifyIconW(NIM_ADD, &data);
                data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                let _ = Shell_NotifyIconW(NIM_SETVERSION, &data);
            }
        }
    }

    fn refresh_icon() {
        if let Some(data) = icon_data() {
            unsafe {
                let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
            }
        }
    }

    fn remove_icon() {
        if let Some(data) = icon_data() {
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &data);
            }
        }
    }

    /// Draws the tray icon: "あ" on a rounded square in Tipe's blue.
    fn make_icon(size: i32) -> HICON {
        unsafe {
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: size,
                    biHeight: -size,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let dc = CreateCompatibleDC(None);
            let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
            let Ok(color) = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
                let _ = DeleteDC(dc);
                return HICON::default();
            };
            let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, (size * size) as usize);
            let radius = size as f32 * 0.22;
            let inside = |x: i32, y: i32| {
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                let s = size as f32;
                let cx = fx.clamp(radius, s - radius);
                let cy = fy.clamp(radius, s - radius);
                (fx - cx).powi(2) + (fy - cy).powi(2) <= radius * radius
            };
            for y in 0..size {
                for x in 0..size {
                    pixels[(y * size + x) as usize] = if inside(x, y) { 0x002F_7AD9 } else { 0 };
                }
            }
            let old = SelectObject(dc, color);
            let font = CreateFontW(
                -(size as f32 * 0.78) as i32,
                0,
                0,
                0,
                FW_BOLD.0 as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET.0 as u32,
                0,
                0,
                CLEARTYPE_QUALITY.0 as u32,
                0,
                w!("Yu Gothic UI"),
            );
            let old_font = SelectObject(dc, font);
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, COLORREF(0x00FF_FFFF));
            let mut rect = RECT {
                left: 0,
                top: -(size / 16),
                right: size,
                bottom: size,
            };
            let mut text: Vec<u16> = "あ".encode_utf16().collect();
            DrawTextW(
                dc,
                &mut text,
                &mut rect,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
            SelectObject(dc, old_font);
            SelectObject(dc, old);
            let _ = DeleteObject(font);
            // GDI text leaves the alpha byte at 0: make every pixel of the square opaque.
            for y in 0..size {
                for x in 0..size {
                    let p = &mut pixels[(y * size + x) as usize];
                    if inside(x, y) {
                        *p |= 0xFF00_0000;
                    } else {
                        *p = 0;
                    }
                }
            }
            let mask = windows::Win32::Graphics::Gdi::CreateBitmap(size, size, 1, 1, None);
            let ii = ICONINFO {
                fIcon: true.into(),
                xHotspot: 0,
                yHotspot: 0,
                hbmMask: mask,
                hbmColor: color,
            };
            let icon = CreateIconIndirect(&ii).unwrap_or_default();
            let _ = DeleteObject(mask);
            let _ = DeleteObject(color);
            let _ = DeleteDC(dc);
            icon
        }
    }

    fn show_menu(hwnd: HWND) {
        unsafe {
            let Ok(menu) = CreatePopupMenu() else { return };
            let paused = tipe_settings::load().paused;
            let _ = AppendMenuW(menu, MF_STRING, MENU_SETTINGS, w!("Settings..."));
            let pause_flags = if paused {
                MF_STRING | MF_CHECKED
            } else {
                MF_STRING
            };
            let _ = AppendMenuW(menu, pause_flags, MENU_PAUSE, w!("Pause Tipe"));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(menu, MF_STRING, MENU_QUIT, w!("Quit tray icon"));
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            // Needed so the menu closes when the user clicks elsewhere.
            let _ = SetForegroundWindow(hwnd);
            let _ = TrackPopupMenu(
                menu,
                TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
                p.x,
                p.y,
                0,
                hwnd,
                None,
            );
            let _ = DestroyMenu(menu);
        }
    }

    fn set_paused(paused: bool) {
        let mut s = tipe_settings::load();
        s.paused = paused;
        let _ = tipe_settings::save(&s);
        refresh_icon();
        with_app(|app| {
            if unsafe { IsWindow(app.settings_window) }.as_bool() {
                let state = if paused { BST_CHECKED } else { BST_UNCHECKED };
                unsafe {
                    let _ = CheckDlgButton(app.settings_window, ID_PAUSE, state);
                }
            }
        });
    }

    unsafe extern "system" fn tray_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let taskbar_created = with_app(|a| a.taskbar_created).unwrap_or(0);
        if msg != 0 && msg == taskbar_created {
            // Explorer restarted: put the icon back.
            add_icon();
            return LRESULT(0);
        }
        match msg {
            WM_TRAY => {
                // NOTIFYICON_VERSION_4: the event is in the low word of lparam.
                match (lparam.0 & 0xffff) as u32 {
                    WM_LBUTTONUP => open_settings(),
                    WM_RBUTTONUP | WM_CONTEXTMENU => show_menu(hwnd),
                    _ => {}
                }
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == UPDATE_TIMER => {
                // First check a minute after start, then once a day.
                let _ = SetTimer(hwnd, UPDATE_TIMER, 24 * 60 * 60 * 1000, None);
                let tray = hwnd.0 as isize;
                std::thread::spawn(move || {
                    if update::check() && update::current() > 0 {
                        unsafe {
                            let _ = PostMessageW(
                                HWND(tray as *mut core::ffi::c_void),
                                WM_UPDATE_FOUND,
                                WPARAM(0),
                                LPARAM(0),
                            );
                        }
                    }
                });
                LRESULT(0)
            }
            WM_UPDATE_FOUND => {
                notify_update();
                LRESULT(0)
            }
            WM_OPEN_SETTINGS => {
                open_settings();
                LRESULT(0)
            }
            WM_COMMAND => {
                match wparam.0 & 0xffff {
                    MENU_SETTINGS => open_settings(),
                    MENU_PAUSE => set_paused(!tipe_settings::load().paused),
                    MENU_QUIT => {
                        let _ = DestroyWindow(hwnd);
                    }
                    _ => {}
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                remove_icon();
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    // ---- Settings window ----

    fn scale(hwnd: HWND) -> f32 {
        let dpi = unsafe { GetDpiForWindow(hwnd) };
        if dpi == 0 {
            1.0
        } else {
            dpi as f32 / 96.0
        }
    }

    fn open_settings() {
        let existing = with_app(|a| a.settings_window).unwrap_or_default();
        unsafe {
            if !existing.0.is_null() && IsWindow(existing).as_bool() {
                let _ = ShowWindow(existing, SW_RESTORE);
                update_count(existing);
                let _ = SetForegroundWindow(existing);
                return;
            }
            let instance = with_app(|a| a.instance).unwrap_or_default();
            let Ok(hwnd) = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                SETTINGS_CLASS,
                w!("Tipe settings"),
                WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                10,
                10,
                None,
                None,
                instance,
                None,
            ) else {
                return;
            };
            with_app(|a| a.settings_window = hwnd);
            build_settings(hwnd);
            // Keep the learned-words count current while the window is open.
            let _ = SetTimer(hwnd, COUNT_TIMER, 2000, None);
            let _ = ShowWindow(hwnd, SW_SHOW);
            let _ = SetForegroundWindow(hwnd);
        }
    }

    fn control(
        parent: HWND,
        class: PCWSTR,
        text: &str,
        style: WINDOW_STYLE,
        id: i32,
        rect: (i32, i32, i32, i32),
    ) -> HWND {
        unsafe {
            let instance = with_app(|a| a.instance).unwrap_or_default();
            let hwnd = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                &HSTRING::from(text),
                WS_CHILD | WS_VISIBLE | style,
                rect.0,
                rect.1,
                rect.2,
                rect.3,
                parent,
                HMENU(id as isize as *mut core::ffi::c_void),
                instance,
                None,
            )
            .unwrap_or_default();
            let font = with_app(|a| a.font).unwrap_or_default();
            SendMessageW(hwnd, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
            hwnd
        }
    }

    fn learned_words() -> usize {
        let Some(text) =
            tipe_settings::history_path().and_then(|p| std::fs::read_to_string(p).ok())
        else {
            return 0;
        };
        let mut words: Vec<&str> = text.lines().filter_map(|l| l.split('\t').nth(1)).collect();
        words.sort_unstable();
        words.dedup();
        words.len()
    }

    fn count_text() -> String {
        format!("Learned words: {} (kept only on this PC)", learned_words())
    }

    fn build_settings(hwnd: HWND) {
        let s = scale(hwnd);
        let px = |v: f32| (v * s).round() as i32;
        unsafe {
            let font = CreateFontW(
                -px(15.0),
                0,
                0,
                0,
                FW_NORMAL.0 as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET.0 as u32,
                0,
                0,
                CLEARTYPE_QUALITY.0 as u32,
                0,
                w!("Segoe UI"),
            );
            with_app(|a| {
                if !a.font.0.is_null() {
                    let _ = DeleteObject(a.font);
                }
                a.font = font;
            });
        }
        let settings = tipe_settings::load();
        let (left, width, row) = (px(20.0), px(380.0), px(30.0));
        let mut y = px(16.0);
        let static_class = w!("STATIC");
        let button = w!("BUTTON");
        control(
            hwnd,
            static_class,
            "Show this first in the bubble:",
            WINDOW_STYLE(0),
            0,
            (left, y, width, px(22.0)),
        );
        y += px(26.0);
        let radio = WINDOW_STYLE(BS_AUTORADIOBUTTON as u32) | WS_TABSTOP;
        control(
            hwnd,
            button,
            "Kana (あいう)",
            radio | WS_GROUP,
            ID_KANA,
            (left + px(12.0), y, px(120.0), px(24.0)),
        );
        control(
            hwnd,
            button,
            "Kanji (漢字)",
            radio,
            ID_KANJI,
            (left + px(136.0), y, px(110.0), px(24.0)),
        );
        control(
            hwnd,
            button,
            "Romaji (abc)",
            radio,
            ID_ROMAJI,
            (left + px(250.0), y, px(120.0), px(24.0)),
        );
        y += row + px(8.0);
        let check = WINDOW_STYLE(BS_AUTOCHECKBOX as u32) | WS_TABSTOP | WS_GROUP;
        let checks = [
            (ID_ALL_FORMS, "Show all three forms", settings.all_forms),
            (
                ID_CONTEXT,
                "Use the words before to pick the right meaning",
                settings.context,
            ),
            (ID_SUGGEST, "Suggest words as I type", settings.suggestions),
            (
                ID_LEARN,
                "Learn from what I type to improve suggestions",
                settings.learn,
            ),
            (
                ID_SENTENCES,
                "Show each sentence word by word when it ends",
                settings.sentences,
            ),
            (ID_PAUSE, "Pause Tipe", settings.paused),
        ];
        for (id, text, on) in checks {
            control(hwnd, button, text, check, id, (left, y, width, px(24.0)));
            unsafe {
                let _ = CheckDlgButton(hwnd, id, if on { BST_CHECKED } else { BST_UNCHECKED });
            }
            y += row;
        }
        let form_id = match settings.first_form {
            FirstForm::Kana => ID_KANA,
            FirstForm::Kanji => ID_KANJI,
            FirstForm::Romaji => ID_ROMAJI,
        };
        unsafe {
            let _ = CheckDlgButton(hwnd, form_id, BST_CHECKED);
        }
        // The offline sentence translator.
        control(
            hwnd,
            static_class,
            &sentences::status(),
            WINDOW_STYLE(0),
            ID_MODEL_STATUS,
            (left, y + px(2.0), width, px(40.0)),
        );
        y += px(42.0);
        let get = control(
            hwnd,
            button,
            "Download sentence translator",
            WINDOW_STYLE(BS_PUSHBUTTON as u32) | WS_TABSTOP | WS_GROUP,
            ID_MODEL_GET,
            (left, y, px(240.0), px(30.0)),
        );
        unsafe {
            let _ = EnableWindow(get, !sentences::installed());
        }
        y += px(38.0);
        // Updates.
        control(
            hwnd,
            static_class,
            &update::status(),
            WINDOW_STYLE(0),
            ID_UPDATE_STATUS,
            (left, y + px(2.0), width, px(40.0)),
        );
        y += px(42.0);
        control(
            hwnd,
            button,
            "Check for updates",
            WINDOW_STYLE(BS_PUSHBUTTON as u32) | WS_TABSTOP | WS_GROUP,
            ID_UPDATE_CHECK,
            (left, y, px(170.0), px(30.0)),
        );
        let install = control(
            hwnd,
            button,
            "Install update",
            WINDOW_STYLE(BS_PUSHBUTTON as u32) | WS_TABSTOP,
            ID_UPDATE_INSTALL,
            (left + px(180.0), y, px(150.0), px(30.0)),
        );
        unsafe {
            let _ = EnableWindow(install, update::available().is_some());
        }
        y += px(38.0);
        // Look: theme colours and a background picture.
        y += px(10.0);
        control(
            hwnd,
            static_class,
            "Bubble theme:",
            WINDOW_STYLE(0),
            0,
            (left, y + px(3.0), px(110.0), px(22.0)),
        );
        let dropdown = WINDOW_STYLE(CBS_DROPDOWNLIST as u32) | WS_VSCROLL | WS_TABSTOP | WS_GROUP;
        let themes = control(
            hwnd,
            w!("COMBOBOX"),
            "",
            dropdown,
            ID_THEME,
            (left + px(120.0), y, px(150.0), px(200.0)),
        );
        for (name, _) in tipe_settings::THEMES {
            add_item(themes, name);
        }
        select_item(themes, settings.theme as usize);
        y += row + px(6.0);
        let push = WINDOW_STYLE(BS_PUSHBUTTON as u32) | WS_TABSTOP | WS_GROUP;
        control(
            hwnd,
            button,
            "Choose picture...",
            push,
            ID_PICK,
            (left, y, px(150.0), px(30.0)),
        );
        let remove = control(
            hwnd,
            button,
            "Remove picture",
            push,
            ID_NO_PICTURE,
            (left + px(160.0), y, px(140.0), px(30.0)),
        );
        unsafe {
            let _ = EnableWindow(remove, settings.background);
        }
        y += px(38.0);
        control(
            hwnd,
            static_class,
            "Picture fade:",
            WINDOW_STYLE(0),
            0,
            (left, y + px(3.0), px(110.0), px(22.0)),
        );
        let fades = control(
            hwnd,
            w!("COMBOBOX"),
            "",
            dropdown,
            ID_FADE,
            (left + px(120.0), y, px(150.0), px(200.0)),
        );
        for f in FADES {
            add_item(fades, &format!("{f}%"));
        }
        let fade_index = FADES
            .iter()
            .position(|f| *f >= settings.background_fade)
            .unwrap_or(FADES.len() - 1);
        select_item(fades, fade_index);
        y += row + px(4.0);
        y += px(10.0);
        control(
            hwnd,
            static_class,
            &count_text(),
            WINDOW_STYLE(0),
            ID_COUNT,
            (left, y, width, px(22.0)),
        );
        y += px(28.0);
        control(
            hwnd,
            button,
            "Clear learned words",
            push,
            ID_CLEAR,
            (left, y, px(170.0), px(30.0)),
        );
        control(
            hwnd,
            button,
            "Close",
            push,
            ID_CLOSE,
            (left + width - px(100.0), y, px(100.0), px(30.0)),
        );
        y += px(44.0);
        control(
            hwnd,
            static_class,
            "Switch keyboards with Win + Space and pick \"Tipe Japanese helper\".",
            WINDOW_STYLE(0),
            0,
            (left, y, width, px(40.0)),
        );
        y += px(48.0);
        // Size the window so the client area fits the controls.
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: left * 2 + width,
            bottom: y,
        };
        unsafe {
            let _ = windows::Win32::UI::HiDpi::AdjustWindowRectExForDpi(
                &mut rect,
                WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
                false,
                WINDOW_EX_STYLE(0),
                GetDpiForWindow(hwnd),
            );
            let _ = windows::Win32::UI::WindowsAndMessaging::SetWindowPos(
                hwnd,
                None,
                0,
                0,
                rect.right - rect.left,
                rect.bottom - rect.top,
                windows::Win32::UI::WindowsAndMessaging::SWP_NOMOVE
                    | windows::Win32::UI::WindowsAndMessaging::SWP_NOZORDER,
            );
        }
    }

    fn add_item(combo: HWND, text: &str) {
        let t = HSTRING::from(text);
        unsafe {
            SendMessageW(combo, CB_ADDSTRING, WPARAM(0), LPARAM(t.as_ptr() as isize));
        }
    }

    fn select_item(combo: HWND, index: usize) {
        unsafe {
            SendMessageW(combo, CB_SETCURSEL, WPARAM(index), LPARAM(0));
        }
    }

    fn selected(hwnd: HWND, id: i32) -> Option<usize> {
        unsafe {
            let combo = GetDlgItem(hwnd, id).ok()?;
            let i = SendMessageW(combo, CB_GETCURSEL, WPARAM(0), LPARAM(0)).0;
            (i >= 0).then_some(i as usize)
        }
    }

    /// Lets the user pick a picture, then keeps a copy of it for the bubble.
    fn choose_picture(hwnd: HWND) {
        let mut file = [0u16; 1024];
        let filter: Vec<u16> =
            "Pictures\0*.png;*.jpg;*.jpeg;*.bmp;*.gif;*.webp;*.heic;*.tif;*.tiff\0All files\0*.*\0\0"
                .encode_utf16()
                .collect();
        let mut ofn = OPENFILENAMEW {
            lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
            hwndOwner: hwnd,
            lpstrFilter: PCWSTR(filter.as_ptr()),
            lpstrFile: windows::core::PWSTR(file.as_mut_ptr()),
            nMaxFile: file.len() as u32,
            lpstrTitle: w!("Choose a background picture for Tipe"),
            Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_HIDEREADONLY,
            ..Default::default()
        };
        if !unsafe { GetOpenFileNameW(&mut ofn) }.as_bool() {
            return;
        }
        let len = file.iter().position(|c| *c == 0).unwrap_or(file.len());
        let chosen = std::path::PathBuf::from(String::from_utf16_lossy(&file[..len]));
        let copied = (|| {
            let size = std::fs::metadata(&chosen).ok()?.len();
            if size > 30 * 1024 * 1024 {
                return None;
            }
            let dest = tipe_settings::background_path()?;
            std::fs::create_dir_all(dest.parent()?).ok()?;
            std::fs::copy(&chosen, &dest).ok()
        })();
        if copied.is_none() {
            unsafe {
                MessageBoxW(
                    hwnd,
                    w!("Tipe couldn't use that picture. Try a PNG or JPEG under 30 MB."),
                    w!("Tipe"),
                    MB_OK | MB_ICONWARNING,
                );
            }
            return;
        }
        let mut s = tipe_settings::load();
        s.background = true;
        s.background_version = s.background_version.wrapping_add(1);
        let _ = tipe_settings::save(&s);
        unsafe {
            if let Ok(remove) = GetDlgItem(hwnd, ID_NO_PICTURE) {
                let _ = EnableWindow(remove, true);
            }
        }
    }

    fn remove_picture(hwnd: HWND) {
        if let Some(p) = tipe_settings::background_path() {
            let _ = std::fs::remove_file(p);
        }
        let mut s = tipe_settings::load();
        s.background = false;
        s.background_version = s.background_version.wrapping_add(1);
        let _ = tipe_settings::save(&s);
        unsafe {
            if let Ok(remove) = GetDlgItem(hwnd, ID_NO_PICTURE) {
                let _ = EnableWindow(remove, false);
            }
        }
    }

    fn checked(hwnd: HWND, id: i32) -> bool {
        unsafe { IsDlgButtonChecked(hwnd, id) == BST_CHECKED.0 }
    }

    fn save_from(hwnd: HWND) {
        let old = tipe_settings::load();
        let s = Settings {
            first_form: if checked(hwnd, ID_KANJI) {
                FirstForm::Kanji
            } else if checked(hwnd, ID_ROMAJI) {
                FirstForm::Romaji
            } else {
                FirstForm::Kana
            },
            all_forms: checked(hwnd, ID_ALL_FORMS),
            context: checked(hwnd, ID_CONTEXT),
            suggestions: checked(hwnd, ID_SUGGEST),
            learn: checked(hwnd, ID_LEARN),
            sentences: checked(hwnd, ID_SENTENCES),
            paused: checked(hwnd, ID_PAUSE),
            history_version: old.history_version,
            theme: selected(hwnd, ID_THEME).map_or(old.theme, |i| i as u32),
            background: old.background,
            background_version: old.background_version,
            background_fade: selected(hwnd, ID_FADE)
                .and_then(|i| FADES.get(i).copied())
                .unwrap_or(old.background_fade),
        };
        let _ = tipe_settings::save(&s);
        refresh_icon();
    }

    fn clear_history(hwnd: HWND) {
        unsafe {
            let answer = MessageBoxW(
                hwnd,
                w!("Forget every word Tipe has learned from your typing?"),
                w!("Tipe"),
                MB_YESNO | MB_ICONQUESTION,
            );
            if answer != IDYES {
                return;
            }
        }
        if let Some(p) = tipe_settings::history_path() {
            let _ = std::fs::remove_file(p);
        }
        let mut s = tipe_settings::load();
        s.history_version = s.history_version.wrapping_add(1);
        let _ = tipe_settings::save(&s);
        update_count(hwnd);
    }

    fn update_count(hwnd: HWND) {
        set_label(hwnd, ID_COUNT, &count_text());
        set_label(hwnd, ID_MODEL_STATUS, &sentences::status());
        set_label(hwnd, ID_UPDATE_STATUS, &update::status());
        unsafe {
            if let Ok(b) = GetDlgItem(hwnd, ID_UPDATE_INSTALL) {
                let _ = EnableWindow(b, update::available().is_some() && !update::busy());
            }
            if let Ok(b) = GetDlgItem(hwnd, ID_UPDATE_CHECK) {
                let _ = EnableWindow(b, !update::busy());
            }
        }
        unsafe {
            if let Ok(get) = GetDlgItem(hwnd, ID_MODEL_GET) {
                let _ = EnableWindow(
                    get,
                    !sentences::installed() && !sentences::status().starts_with("Downloading"),
                );
            }
        }
    }

    fn set_label(hwnd: HWND, id: i32, label: &str) {
        let label = label.to_string();
        unsafe {
            if let Ok(count) = GetDlgItem(hwnd, id) {
                let mut buf = [0u16; 128];
                let n = windows::Win32::UI::WindowsAndMessaging::GetWindowTextW(count, &mut buf);
                if String::from_utf16_lossy(&buf[..n.max(0) as usize]) != label {
                    let _ = SetWindowTextW(count, &HSTRING::from(label));
                }
            }
        }
    }

    unsafe extern "system" fn settings_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        match msg {
            WM_COMMAND => {
                let id = (wparam.0 & 0xffff) as i32;
                let notify = ((wparam.0 >> 16) & 0xffff) as u32;
                match id {
                    ID_THEME | ID_FADE => {
                        if notify == CBN_SELCHANGE {
                            save_from(hwnd);
                        }
                    }
                    ID_PICK => choose_picture(hwnd),
                    ID_UPDATE_CHECK => {
                        std::thread::spawn(|| {
                            update::check();
                        });
                        update_count(hwnd);
                    }
                    ID_UPDATE_INSTALL => {
                        update::install();
                        update_count(hwnd);
                    }
                    ID_MODEL_GET => {
                        sentences::start_download();
                        update_count(hwnd);
                    }
                    ID_NO_PICTURE => remove_picture(hwnd),
                    ID_CLOSE => {
                        let _ = DestroyWindow(hwnd);
                    }
                    ID_CLEAR => clear_history(hwnd),
                    ID_KANA | ID_KANJI | ID_ROMAJI | ID_ALL_FORMS | ID_CONTEXT | ID_SUGGEST
                    | ID_LEARN | ID_SENTENCES | ID_PAUSE => save_from(hwnd),
                    _ => {}
                }
                LRESULT(0)
            }
            WM_CLOSE => {
                let _ = DestroyWindow(hwnd);
                LRESULT(0)
            }
            WM_TIMER if wparam.0 == COUNT_TIMER => {
                update_count(hwnd);
                LRESULT(0)
            }
            WM_DESTROY => {
                let _ = KillTimer(hwnd, COUNT_TIMER);
                with_app(|a| a.settings_window = HWND::default());
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}
