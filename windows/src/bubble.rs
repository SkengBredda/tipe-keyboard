//! The floating bubble: a small always-on-top window that never takes focus, drawn with GDI.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    AlphaBlend, BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW,
    CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect, GetDC,
    GetMonitorInfoW, GetTextExtentPoint32W, InvalidateRect, MonitorFromPoint, ReleaseDC,
    SelectObject, SetBkMode, SetStretchBltMode, SetTextColor, StretchBlt, AC_SRC_OVER,
    BLENDFUNCTION, CLEARTYPE_QUALITY, DEFAULT_CHARSET, DT_CALCRECT, DT_END_ELLIPSIS, DT_LEFT,
    DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, DT_WORDBREAK, FW_NORMAL, FW_SEMIBOLD, HALFTONE, HBRUSH,
    HDC, HFONT, MONITORINFO, MONITOR_DEFAULTTONEAREST, PAINTSTRUCT, SRCCOPY, TRANSPARENT,
};
use windows::Win32::System::Pipes::CallNamedPipeW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetWindowLongPtrW, IsWindowVisible,
    LoadCursorW, PostMessageW, RegisterClassExW, SetCursor, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, CS_DROPSHADOW, GWLP_USERDATA, HTCLIENT, HWND_TOPMOST, IDC_ARROW, IDC_HAND,
    MA_NOACTIVATE, SWP_NOACTIVATE, SW_HIDE, SW_SHOWNOACTIVATE, WM_APP, WM_LBUTTONDOWN,
    WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_NCDESTROY, WM_PAINT, WM_SETCURSOR, WNDCLASSEXW,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

use crate::com::dll_instance;
use crate::picture::{self, Picture};
use tipe_settings::Palette;

const CLASS: PCWSTR = w!("TipeBubble");
static CLASS_READY: AtomicBool = AtomicBool::new(false);

/// The bubble's look: theme colours and an optional background picture.
struct Style {
    palette: Palette,
    picture: Option<Picture>,
    /// The settings' background version the picture was loaded for (None: no picture).
    picture_key: Option<u32>,
    /// Percent of the theme colour laid over the picture.
    fade: u32,
}

/// What a line in the bubble is.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A writing form of the current word's Japanese; `big` for the first one.
    Form { big: bool },
    /// A suggested English word (the label) with its Japanese.
    Suggestion,
}

/// What a click on a line puts the Japanese in place of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Replace {
    /// Nothing: insert at the cursor.
    Nothing,
    /// The English word (or two-word phrase) before the cursor.
    Word,
    /// This many UTF-16 units just before the cursor: the typed sentence.
    Back(usize),
    /// The selected text.
    Selection,
}

/// One clickable line.
#[derive(Clone)]
pub struct Line {
    pub label: String,
    pub insert: String,
    pub kind: Kind,
    pub replace: Replace,
}

impl Line {
    fn big(&self) -> bool {
        self.kind == Kind::Form { big: true }
    }
}

#[derive(Default)]
struct Content {
    header: String,
    lines: Vec<Line>,
    footer: String,
    /// Row rectangles in client pixels, matching `lines`.
    rows: Vec<RECT>,
    header_rect: RECT,
    footer_rect: RECT,
    /// Width of the label column, and where the suggestions start (for a divider line).
    label_w: i32,
    divider_y: Option<i32>,
    /// Lines too long for one row, drawn wrapped.
    wraps: Vec<bool>,
    width: i32,
    height: i32,
}

pub struct Bubble {
    hwnd: Cell<HWND>,
    content: RefCell<Content>,
    hover: Cell<Option<usize>>,
    tracking: Cell<bool>,
    on_pick: RefCell<Option<PickFn>>,
    style: RefCell<Style>,
    /// Where the bubble was last shown, to show it again with a translation added.
    anchor: Cell<Option<RECT>>,
    /// The sentence translation the bubble is waiting for (0: none).
    waiting: Cell<u64>,
    /// What a click on the translation replaces.
    translation_replace: Cell<Replace>,
}

/// Translations that came back from the tray app, by request id.
static RESULTS: std::sync::Mutex<Vec<(u64, String)>> = std::sync::Mutex::new(Vec::new());
static NEXT_REQUEST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
const WM_TRANSLATED: u32 = WM_APP + 21;

/// Asks the tray app's offline translator for the Japanese of `english`.
fn ask_translator(english: &str) -> Option<String> {
    let input = english.as_bytes();
    let mut out = vec![0u8; 16 * 1024];
    let mut read = 0u32;
    unsafe {
        CallNamedPipeW(
            w!("\\\\.\\pipe\\TipeTranslate"),
            Some(input.as_ptr() as *const core::ffi::c_void),
            input.len() as u32,
            Some(out.as_mut_ptr() as *mut core::ffi::c_void),
            out.len() as u32,
            &mut read,
            2000,
        )
        .ok()
        .ok()?;
    }
    let text = String::from_utf8_lossy(&out[..read as usize])
        .trim()
        .to_string();
    (!text.is_empty()).then_some(text)
}

type PickFn = Box<dyn Fn(String, Replace)>;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

struct Fonts {
    header: HFONT,
    big: HFONT,
    normal: HFONT,
    label: HFONT,
}

impl Fonts {
    fn new(scale: f32) -> Fonts {
        let make = |px: f32, weight: i32| unsafe {
            CreateFontW(
                -(px * scale).round() as i32,
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET.0 as u32,
                0,
                0,
                CLEARTYPE_QUALITY.0 as u32,
                0,
                w!("Yu Gothic UI"),
            )
        };
        Fonts {
            header: make(13.0, FW_SEMIBOLD.0 as i32),
            big: make(28.0, FW_NORMAL.0 as i32),
            normal: make(19.0, FW_NORMAL.0 as i32),
            label: make(11.0, FW_SEMIBOLD.0 as i32),
        }
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        unsafe {
            for f in [self.header, self.big, self.normal, self.label] {
                let _ = DeleteObject(f);
            }
        }
    }
}

fn measure(dc: HDC, font: HFONT, text: &str) -> SIZE {
    let mut size = SIZE::default();
    unsafe {
        let old = SelectObject(dc, font);
        let _ = GetTextExtentPoint32W(dc, &wide(text), &mut size);
        SelectObject(dc, old);
    }
    size
}

impl Bubble {
    pub fn new() -> Option<Rc<Bubble>> {
        unsafe {
            if !CLASS_READY.swap(true, Ordering::SeqCst) {
                let class = WNDCLASSEXW {
                    cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    style: CS_DROPSHADOW,
                    lpfnWndProc: Some(wnd_proc),
                    hInstance: dll_instance(),
                    hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
                    lpszClassName: CLASS,
                    ..Default::default()
                };
                RegisterClassExW(&class);
            }
            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                CLASS,
                w!("Tipe"),
                WS_POPUP,
                0,
                0,
                10,
                10,
                None,
                None,
                dll_instance(),
                None,
            )
            .ok()?;
            let pref = DWMWCP_ROUND;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &pref as *const _ as *const core::ffi::c_void,
                std::mem::size_of_val(&pref) as u32,
            );
            let bubble = Rc::new(Bubble {
                hwnd: Cell::new(hwnd),
                content: RefCell::new(Content::default()),
                hover: Cell::new(None),
                tracking: Cell::new(false),
                on_pick: RefCell::new(None),
                style: RefCell::new(Style {
                    palette: tipe_settings::THEMES[0].1,
                    picture: None,
                    picture_key: None,
                    fade: 60,
                }),
                anchor: Cell::new(None),
                waiting: Cell::new(0),
                translation_replace: Cell::new(Replace::Nothing),
            });
            // The window keeps its own reference, released in WM_NCDESTROY.
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Rc::into_raw(bubble.clone()) as _);
            Some(bubble)
        }
    }

    /// Sets the colours, and the background picture by its settings version (None: no
    /// picture). The picture file is only read again when the version changes.
    pub fn set_style(&self, palette: Palette, picture: Option<u32>, fade: u32) {
        let mut st = self.style.borrow_mut();
        st.palette = palette;
        st.fade = fade.min(90);
        if st.picture_key != picture {
            st.picture_key = picture;
            st.picture = picture
                .and_then(|_| tipe_settings::background_path())
                .and_then(|p| picture::load(&p));
        }
    }

    /// Asks for a grammatical translation of `english` in the background; when it comes
    /// back and the bubble still shows that sentence, it is added as the first line.
    pub fn translate_sentence(&self, english: String, replace: Replace) {
        let id = NEXT_REQUEST.fetch_add(1, Ordering::SeqCst);
        self.waiting.set(id);
        self.translation_replace.set(replace);
        let hwnd = self.hwnd.get().0 as isize;
        std::thread::spawn(move || {
            if let Some(text) = ask_translator(&english) {
                if let Ok(mut r) = RESULTS.lock() {
                    r.retain(|(i, _)| *i + 20 > id);
                    r.push((id, text));
                }
                unsafe {
                    let _ = PostMessageW(
                        HWND(hwnd as *mut core::ffi::c_void),
                        WM_TRANSLATED,
                        WPARAM(id as usize),
                        LPARAM(0),
                    );
                }
            }
        });
    }

    fn translation_arrived(&self, id: u64) {
        let text = RESULTS.lock().ok().and_then(|mut r| {
            let i = r.iter().position(|(x, _)| *x == id)?;
            Some(r.remove(i).1)
        });
        let Some(text) = text else { return };
        if self.waiting.get() != id || !unsafe { IsWindowVisible(self.hwnd.get()) }.as_bool() {
            return;
        }
        // The word key only helps when there is more than one word.
        let footer = Some(self.content.borrow().footer.clone())
            .filter(|f| f.contains(";  "))
            .unwrap_or_default();
        // The reply is the Japanese, then (when known) its kana and romaji. Only those
        // three lines are shown, each once; the word-by-word key stays at the bottom.
        let mut lines: Vec<Line> = Vec::new();
        for (label, part) in ["sentence", "reading", "romaji"]
            .into_iter()
            .zip(text.lines())
        {
            let part = part.trim();
            if part.is_empty() || lines.iter().any(|l| l.insert == part) {
                continue;
            }
            lines.push(Line {
                label: label.into(),
                insert: part.to_string(),
                kind: Kind::Form {
                    big: lines.is_empty(),
                },
                replace: self.translation_replace.get(),
            });
        }
        if lines.is_empty() {
            return;
        }
        self.show("Translation".to_string(), lines, footer, self.anchor.get());
    }

    pub fn set_on_pick(&self, f: PickFn) {
        *self.on_pick.borrow_mut() = Some(f);
    }

    fn scale(&self) -> f32 {
        let dpi = unsafe { GetDpiForWindow(self.hwnd.get()) };
        if dpi == 0 {
            1.0
        } else {
            dpi as f32 / 96.0
        }
    }

    /// Shows the bubble just below `anchor` (screen pixels), or near the mouse without one.
    pub fn show(&self, header: String, lines: Vec<Line>, footer: String, anchor: Option<RECT>) {
        let hwnd = self.hwnd.get();
        if hwnd.0.is_null() {
            return;
        }
        self.anchor.set(anchor);
        self.waiting.set(0);
        let s = self.scale();
        let px = |v: f32| (v * s).round() as i32;
        let fonts = Fonts::new(s);
        let pad = px(12.0);
        let gap = px(4.0);
        let mut c = Content {
            header,
            lines,
            footer,
            ..Default::default()
        };
        unsafe {
            let dc = GetDC(None);
            let mut label_w = px(52.0);
            for line in &c.lines {
                label_w = label_w.max(measure(dc, fonts.label, &line.label).cx + px(12.0));
            }
            label_w = label_w.min(px(140.0));
            c.label_w = label_w;
            let hs = measure(dc, fonts.header, &c.header);
            let mut width = hs.cx;
            let mut y = pad;
            c.header_rect = RECT {
                left: pad,
                top: y,
                right: 0,
                bottom: y + hs.cy,
            };
            y += hs.cy + gap;
            for i in 0..c.lines.len() {
                let line = &c.lines[i];
                if line.kind == Kind::Suggestion && i > 0 && c.lines[i - 1].kind != Kind::Suggestion
                {
                    y += gap;
                    c.divider_y = Some(y);
                    y += gap;
                }
                let line = &c.lines[i];
                let font = if line.big() { fonts.big } else { fonts.normal };
                let ts = measure(dc, font, &line.insert);
                // A long line (a whole sentence) wraps instead of being cut off.
                // The width the text gets when drawn: the bubble at its widest (420), minus the
                // row's inset (pad / 2 on the right) and the label column.
                let max_text = px(420.0) - pad - pad / 2 - label_w;
                let mut text_h = ts.cy;
                let wraps = ts.cx > max_text;
                if wraps {
                    let mut calc = RECT {
                        left: 0,
                        top: 0,
                        right: max_text,
                        bottom: 0,
                    };
                    let old = SelectObject(dc, font);
                    let mut t = wide(&line.insert);
                    DrawTextW(
                        dc,
                        &mut t,
                        &mut calc,
                        DT_LEFT | DT_WORDBREAK | DT_NOPREFIX | DT_CALCRECT,
                    );
                    SelectObject(dc, old);
                    text_h = calc.bottom.max(ts.cy);
                }
                c.wraps.push(wraps);
                width = width.max(label_w + ts.cx.min(max_text + pad / 2));
                let h = text_h + px(6.0);
                c.rows.push(RECT {
                    left: pad / 2,
                    top: y,
                    right: 0,
                    bottom: y + h,
                });
                y += h;
            }
            if !c.footer.is_empty() {
                // Long "Also" lines wrap onto more lines instead of being cut off.
                let fs = measure(dc, fonts.label, &c.footer);
                let fw = fs.cx.min(px(360.0));
                width = width.max(fw);
                let mut calc = RECT {
                    left: 0,
                    top: 0,
                    right: fw,
                    bottom: 0,
                };
                let old = SelectObject(dc, fonts.label);
                let mut t = wide(&c.footer);
                DrawTextW(
                    dc,
                    &mut t,
                    &mut calc,
                    DT_LEFT | DT_WORDBREAK | DT_NOPREFIX | DT_CALCRECT,
                );
                SelectObject(dc, old);
                let fh = calc.bottom.max(fs.cy);
                y += gap;
                c.footer_rect = RECT {
                    left: pad,
                    top: y,
                    right: 0,
                    bottom: y + fh,
                };
                y += fh;
            }
            ReleaseDC(None, dc);
            c.width = (width + pad * 2).clamp(px(180.0), px(420.0));
            c.height = y + pad;
            c.header_rect.right = c.width - pad;
            c.footer_rect.right = c.width - pad;
            for r in &mut c.rows {
                r.right = c.width - pad / 2;
            }
        }
        let (w, h) = (c.width, c.height);
        *self.content.borrow_mut() = c;
        self.hover.set(None);

        let anchor = anchor.unwrap_or_else(|| {
            let mut p = POINT::default();
            unsafe {
                let _ = windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut p);
            }
            RECT {
                left: p.x,
                top: p.y,
                right: p.x,
                bottom: p.y + px(16.0),
            }
        });
        let (x, y) = place(anchor, w, h, px(6.0));
        unsafe {
            let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, w, h, SWP_NOACTIVATE);
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let _ = InvalidateRect(hwnd, None, false);
        }
    }

    pub fn hide(&self) {
        let hwnd = self.hwnd.get();
        if !hwnd.0.is_null() {
            unsafe {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
    }

    pub fn destroy(&self) {
        *self.on_pick.borrow_mut() = None;
        let hwnd = self.hwnd.replace(HWND::default());
        if !hwnd.0.is_null() {
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
        }
    }

    fn row_at(&self, x: i32, y: i32) -> Option<usize> {
        self.content
            .borrow()
            .rows
            .iter()
            .position(|r| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
    }

    fn paint(&self, hwnd: HWND) {
        let c = self.content.borrow();
        let st = self.style.borrow();
        let p = &st.palette;
        let [bg_c, hover_c, border_c, text_c, muted_c, label_c, suggest_c] = [
            p.background,
            p.hover,
            p.border,
            p.text,
            p.muted,
            p.label,
            p.suggest,
        ]
        .map(COLORREF);
        let s = self.scale();
        let fonts = Fonts::new(s);
        let pad = (12.0 * s).round() as i32;
        let label_w = c.label_w;
        unsafe {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            let mem = CreateCompatibleDC(dc);
            let bmp = CreateCompatibleBitmap(dc, c.width.max(1), c.height.max(1));
            let old_bmp = SelectObject(mem, bmp);
            let full = RECT {
                left: 0,
                top: 0,
                right: c.width,
                bottom: c.height,
            };
            let border = CreateSolidBrush(border_c);
            FillRect(mem, &full, border);
            let bg = CreateSolidBrush(bg_c);
            let inner = RECT {
                left: 1,
                top: 1,
                right: c.width - 1,
                bottom: c.height - 1,
            };
            FillRect(mem, &inner, bg);
            if let Some(pic) = &st.picture {
                draw_picture(mem, pic, inner, bg, st.fade);
            }
            SetBkMode(mem, TRANSPARENT);

            // Over a picture, text gets a soft outline in the theme colour so it stays
            // readable on bright and dark parts alike.
            let halo = st.picture.is_some();
            // Small grey text reads better in the main text colour over a picture.
            let muted_c = if halo { text_c } else { muted_c };
            let text_at = |text: &str, font: HFONT, color: COLORREF, rect: RECT, flags| {
                let old = SelectObject(mem, font);
                let t = wide(text);
                if halo {
                    SetTextColor(mem, bg_c);
                    for (dx, dy) in [
                        (-1, 0),
                        (1, 0),
                        (0, -1),
                        (0, 1),
                        (-1, -1),
                        (1, 1),
                        (-1, 1),
                        (1, -1),
                    ] {
                        let mut r = RECT {
                            left: rect.left + dx,
                            right: rect.right + dx,
                            top: rect.top + dy,
                            bottom: rect.bottom + dy,
                        };
                        let mut t = t.clone();
                        DrawTextW(mem, &mut t, &mut r, flags);
                    }
                }
                SetTextColor(mem, color);
                let mut r = rect;
                let mut t = t;
                DrawTextW(mem, &mut t, &mut r, flags);
                SelectObject(mem, old);
            };
            let draw = |text: &str, font: HFONT, color: COLORREF, rect: RECT| {
                text_at(
                    text,
                    font,
                    color,
                    rect,
                    DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS,
                );
            };
            draw(&c.header, fonts.header, muted_c, c.header_rect);
            if let Some(y) = c.divider_y {
                let line = RECT {
                    left: pad,
                    top: y,
                    right: c.width - pad,
                    bottom: y + 1,
                };
                FillRect(mem, &line, border);
            }
            for (i, (line, row)) in c.lines.iter().zip(&c.rows).enumerate() {
                if self.hover.get() == Some(i) {
                    let hb = CreateSolidBrush(hover_c);
                    FillRect(mem, row, hb);
                    let _ = DeleteObject(hb);
                }
                let label = RECT {
                    left: pad,
                    right: pad + label_w,
                    ..*row
                };
                let label_color = if line.kind == Kind::Suggestion {
                    suggest_c
                } else {
                    label_c
                };
                draw(&line.label, fonts.label, label_color, label);
                let text = RECT {
                    left: pad + label_w,
                    right: row.right,
                    ..*row
                };
                let font = if line.big() { fonts.big } else { fonts.normal };
                if c.wraps.get(i).copied().unwrap_or(false) {
                    let inset = RECT {
                        top: text.top + (3.0 * self.scale()).round() as i32,
                        ..text
                    };
                    text_at(
                        &line.insert,
                        font,
                        text_c,
                        inset,
                        DT_LEFT | DT_WORDBREAK | DT_NOPREFIX,
                    );
                } else {
                    draw(&line.insert, font, text_c, text);
                }
            }
            if !c.footer.is_empty() {
                text_at(
                    &c.footer,
                    fonts.label,
                    muted_c,
                    c.footer_rect,
                    DT_LEFT | DT_WORDBREAK | DT_NOPREFIX | DT_END_ELLIPSIS,
                );
            }
            let _ = BitBlt(dc, 0, 0, c.width, c.height, mem, 0, 0, SRCCOPY);
            SelectObject(mem, old_bmp);
            let _ = DeleteObject(bmp);
            let _ = DeleteObject(bg);
            let _ = DeleteObject(border);
            let _ = DeleteDC(mem);
            let _ = EndPaint(hwnd, &ps);
        }
    }
}

/// Fills `area` with the picture, cropped to cover it, then lays the theme colour over
/// it at `fade` percent so the text stays readable.
unsafe fn draw_picture(dc: HDC, pic: &Picture, area: RECT, bg: HBRUSH, fade: u32) {
    let (aw, ah) = (area.right - area.left, area.bottom - area.top);
    if aw <= 0 || ah <= 0 {
        return;
    }
    let src = CreateCompatibleDC(dc);
    let old = SelectObject(src, pic.bitmap);
    // The largest part of the picture with the bubble's shape, centred.
    let (pw, ph) = (pic.width as f32, pic.height as f32);
    let k = (pw / aw as f32).min(ph / ah as f32);
    let (sw, sh) = ((aw as f32 * k) as i32, (ah as f32 * k) as i32);
    let (sx, sy) = ((pic.width - sw) / 2, (pic.height - sh) / 2);
    SetStretchBltMode(dc, HALFTONE);
    let _ = StretchBlt(
        dc,
        area.left,
        area.top,
        aw,
        ah,
        src,
        sx,
        sy,
        sw.max(1),
        sh.max(1),
        SRCCOPY,
    );
    SelectObject(src, old);
    let _ = DeleteDC(src);
    if fade > 0 {
        let tint = CreateCompatibleDC(dc);
        let bmp = CreateCompatibleBitmap(dc, aw, ah);
        let old = SelectObject(tint, bmp);
        let _ = FillRect(
            tint,
            &RECT {
                left: 0,
                top: 0,
                right: aw,
                bottom: ah,
            },
            bg,
        );
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: (fade.min(90) * 255 / 100) as u8,
            AlphaFormat: 0,
        };
        let _ = AlphaBlend(dc, area.left, area.top, aw, ah, tint, 0, 0, aw, ah, blend);
        SelectObject(tint, old);
        let _ = DeleteObject(bmp);
        let _ = DeleteDC(tint);
    }
}

/// Below the text if it fits on that monitor, otherwise above it.
fn place(anchor: RECT, w: i32, h: i32, gap: i32) -> (i32, i32) {
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let work = unsafe {
        let mon = MonitorFromPoint(
            POINT {
                x: anchor.left,
                y: anchor.bottom,
            },
            MONITOR_DEFAULTTONEAREST,
        );
        if GetMonitorInfoW(mon, &mut info).as_bool() {
            info.rcWork
        } else {
            RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            }
        }
    };
    let mut x = anchor.left;
    let mut y = anchor.bottom + gap;
    if y + h > work.bottom {
        y = anchor.top - gap - h;
    }
    x = x.min(work.right - w).max(work.left);
    y = y.max(work.top);
    (x, y)
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Bubble;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    if msg == WM_NCDESTROY {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0 as _);
        drop(Rc::from_raw(ptr));
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let bubble = &*ptr;
    let x = (lparam.0 & 0xffff) as i16 as i32;
    let y = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
    match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_PAINT => {
            bubble.paint(hwnd);
            LRESULT(0)
        }
        WM_SETCURSOR => {
            if (lparam.0 & 0xffff) as u32 == HTCLIENT && bubble.hover.get().is_some() {
                SetCursor(LoadCursorW(None, IDC_HAND).unwrap_or_default());
                return LRESULT(1);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_MOUSEMOVE => {
            if !bubble.tracking.get() {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut tme);
                bubble.tracking.set(true);
            }
            let row = bubble.row_at(x, y);
            if row != bubble.hover.get() {
                bubble.hover.set(row);
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            bubble.tracking.set(false);
            bubble.hover.set(None);
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_TRANSLATED => {
            bubble.translation_arrived(wparam.0 as u64);
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let pick = bubble.row_at(x, y).and_then(|i| {
                bubble
                    .content
                    .borrow()
                    .lines
                    .get(i)
                    .map(|l| (l.insert.clone(), l.replace))
            });
            if let Some((text, replace)) = pick {
                if let Some(f) = bubble.on_pick.borrow().as_ref() {
                    f(text, replace);
                }
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
