//! The settings window.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gtk::prelude::*;
use gtk::{glib, Align, Orientation};
use tipe_settings::{FirstForm, Settings, THEMES};

use crate::jobs;

fn css_colour(c: u32) -> String {
    // Palettes are Windows COLORREF values: 0x00BBGGRR.
    format!(
        "#{:02x}{:02x}{:02x}",
        c & 0xff,
        (c >> 8) & 0xff,
        (c >> 16) & 0xff
    )
}

fn css(settings: &Settings) -> String {
    let p = settings.palette();
    let (bg, hover, border, text, muted, label) = (
        css_colour(p.background),
        css_colour(p.hover),
        css_colour(p.border),
        css_colour(p.text),
        css_colour(p.muted),
        css_colour(p.label),
    );
    format!(
        r#"
window.tipe, window.tipe .page {{ background-color: {bg}; color: {text}; }}
window.tipe headerbar {{ background: {bg}; color: {text}; box-shadow: none; border-bottom: 1px solid {border}; }}
window.tipe headerbar button {{ background: none; border: none; color: {text}; }}
window.tipe headerbar button:hover {{ background: {hover}; }}
window.tipe label {{ color: {text}; }}
window.tipe .heading {{ color: {label}; }}
window.tipe .muted {{ color: {muted}; }}
window.tipe .tabs button {{ background: none; border: none; border-radius: 0; box-shadow: none;
    color: {muted}; padding: 6px 4px; min-width: 96px; border-bottom: 3px solid transparent; }}
window.tipe .tabs button label {{ color: {muted}; }}
window.tipe .tabs button:checked {{ background: {hover}; border-bottom-color: {label}; }}
window.tipe .tabs button:checked label {{ color: {text}; }}
window.tipe button.action {{ background: {hover}; color: {text}; border: 1px solid {border};
    box-shadow: none; border-radius: 4px; padding: 4px 18px; }}
window.tipe button.action:hover {{ border-color: {label}; }}
window.tipe button.action label {{ color: {text}; }}
window.tipe checkbutton check, window.tipe checkbutton radio {{ background: {bg}; color: {bg};
    border: 1px solid {muted}; box-shadow: none; }}
window.tipe checkbutton check:checked, window.tipe checkbutton radio:checked {{ background: {label}; border-color: {label}; }}
window.tipe dropdown > button {{ background: {hover}; color: {text}; border: 1px solid {border}; box-shadow: none; }}
window.tipe dropdown > button label {{ color: {text}; }}
popover.tipe contents, popover.tipe arrow {{ background: {hover}; color: {text}; }}
popover.tipe label {{ color: {text}; }}
"#
    )
}

fn heading(text: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.set_halign(Align::Start);
    l.add_css_class("heading");
    l.set_margin_top(6);
    l
}

fn note(text: &str) -> gtk::Label {
    let l = gtk::Label::new(Some(text));
    l.set_halign(Align::Start);
    l.set_wrap(true);
    l.set_xalign(0.0);
    l.add_css_class("muted");
    l
}

fn action(text: &str) -> gtk::Button {
    let b = gtk::Button::with_label(text);
    b.add_css_class("action");
    b.set_halign(Align::Start);
    b
}

/// Saves one change: loads the newest settings, applies `f`, writes them back.
fn change(f: impl FnOnce(&mut Settings)) {
    let mut s = tipe_settings::load();
    f(&mut s);
    let _ = tipe_settings::save(&s);
}

fn check(text: &str, on: bool, f: impl Fn(&mut Settings, bool) + 'static) -> gtk::CheckButton {
    let c = gtk::CheckButton::with_label(text);
    c.set_active(on);
    c.connect_toggled(move |c| {
        let v = c.is_active();
        change(|s| f(s, v));
    });
    c
}

fn page() -> gtk::Box {
    let b = gtk::Box::new(Orientation::Vertical, 8);
    b.add_css_class("page");
    b.set_margin_top(10);
    b
}

fn learned_words() -> usize {
    tipe_settings::history_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|t| t.lines().filter(|l| !l.trim().is_empty()).count())
        .unwrap_or(0)
}

fn learned_text() -> String {
    match learned_words() {
        0 => "Tipe hasn't learned any words from your typing yet.".into(),
        1 => "Tipe has learned 1 word from your typing.".into(),
        n => format!("Tipe has learned {n} words from your typing."),
    }
}

pub fn open(app: &gtk::Application) {
    if let Some(w) = app.windows().first() {
        w.present();
        return;
    }
    let s = tipe_settings::load();
    let provider = gtk::CssProvider::new();
    #[allow(deprecated)]
    provider.load_from_data(&css(&s));
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }

    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Tipe settings")
        .default_width(470)
        .default_height(470)
        .resizable(false)
        .build();
    window.add_css_class("tipe");

    let root = gtk::Box::new(Orientation::Vertical, 10);
    root.set_margin_top(14);
    root.set_margin_bottom(14);
    root.set_margin_start(18);
    root.set_margin_end(18);

    // Pause sits above the tabs, as on Windows.
    let pause = gtk::CheckButton::with_label("Pause Tipe");
    pause.set_active(s.paused);
    pause.connect_toggled(|c| {
        let v = c.is_active();
        if tipe_settings::load().paused != v {
            tipe_settings::set_paused_by_quit(false);
            change(|s| s.paused = v);
        }
    });
    root.append(&pause);

    let stack = gtk::Stack::new();
    stack.set_vexpand(true);
    let switcher = gtk::StackSwitcher::new();
    switcher.set_stack(Some(&stack));
    switcher.add_css_class("tabs");
    root.append(&switcher);
    root.append(&stack);

    // ---- Bubble ----
    let bubble = page();
    bubble.append(&heading("Show this first in the list"));
    let forms = gtk::Box::new(Orientation::Horizontal, 18);
    let mut group: Option<gtk::CheckButton> = None;
    for (label, form) in [
        ("Kana (あいう)", FirstForm::Kana),
        ("Kanji (漢字)", FirstForm::Kanji),
        ("Romaji (abc)", FirstForm::Romaji),
    ] {
        let r = gtk::CheckButton::with_label(label);
        r.set_group(group.as_ref());
        r.set_active(s.first_form == form);
        r.connect_toggled(move |r| {
            if r.is_active() {
                change(|s| s.first_form = form);
            }
        });
        forms.append(&r);
        group.get_or_insert(r);
    }
    bubble.append(&forms);
    bubble.append(&check("Show all three forms", s.all_forms, |s, v| {
        s.all_forms = v
    }));
    bubble.append(&check(
        "Translate each sentence when it ends",
        s.sentences,
        |s, v| s.sentences = v,
    ));
    stack.add_titled(&bubble, Some("bubble"), "Bubble");

    // ---- Typing ----
    let typing = page();
    typing.append(&heading("While you type"));
    typing.append(&check(
        "Use earlier words to pick the right meaning",
        s.context,
        |s, v| s.context = v,
    ));
    typing.append(&check("Suggest words", s.suggestions, |s, v| {
        s.suggestions = v
    }));
    typing.append(&check("Learn from what I type", s.learn, |s, v| {
        s.learn = v
    }));
    let learned = note(&learned_text());
    learned.set_margin_top(8);
    typing.append(&learned);
    let clear = action("Clear learned words");
    {
        let learned = learned.clone();
        let window = window.clone();
        clear.connect_clicked(move |_| {
            #[allow(deprecated)]
            let ask = gtk::MessageDialog::new(
                Some(&window),
                gtk::DialogFlags::MODAL | gtk::DialogFlags::DESTROY_WITH_PARENT,
                gtk::MessageType::Question,
                gtk::ButtonsType::YesNo,
                "Forget every word Tipe has learned from your typing?",
            );
            let learned = learned.clone();
            #[allow(deprecated)]
            ask.connect_response(move |d, r| {
                if r == gtk::ResponseType::Yes {
                    if let Some(p) = tipe_settings::history_path() {
                        let _ = std::fs::write(p, "");
                    }
                    change(|s| s.history_version = s.history_version.wrapping_add(1));
                    learned.set_text(&learned_text());
                }
                d.close();
            });
            ask.present();
        });
    }
    typing.append(&clear);
    stack.add_titled(&typing, Some("typing"), "Typing");

    // ---- Look ----
    let look = page();
    look.append(&heading("Theme"));
    let names: Vec<&str> = THEMES.iter().map(|(n, _)| *n).collect();
    let theme = gtk::DropDown::from_strings(&names);
    theme.set_halign(Align::Start);
    theme.set_selected(s.theme.min(THEMES.len() as u32 - 1));
    {
        let provider = provider.clone();
        theme.connect_selected_notify(move |d| {
            let t = d.selected();
            change(|s| s.theme = t);
            #[allow(deprecated)]
            provider.load_from_data(&css(&tipe_settings::load()));
        });
    }
    look.append(&theme);
    look.append(&note(
        "The theme colours this window. On Linux the list near the cursor uses your \
         desktop's own colours, so background pictures are Windows only for now.",
    ));
    stack.add_titled(&look, Some("look"), "Look");

    // ---- Downloads ----
    let downloads = page();
    downloads.append(&heading("Sentence translator"));
    let translator_status = note("");
    downloads.append(&translator_status);
    let get_translator = action("Download sentence translator");
    get_translator.connect_clicked(|_| jobs::download_translator());
    downloads.append(&get_translator);
    downloads.append(&heading("Updates"));
    let update_status = note("");
    downloads.append(&update_status);
    let buttons = gtk::Box::new(Orientation::Horizontal, 8);
    let check_updates = action("Check for updates");
    check_updates.connect_clicked(|_| jobs::check_for_update());
    let install = action("Install update");
    install.connect_clicked(|_| jobs::install_update());
    buttons.append(&check_updates);
    buttons.append(&install);
    downloads.append(&buttons);
    stack.add_titled(&downloads, Some("downloads"), "Downloads");

    // ---- Bottom ----
    let bottom = gtk::Box::new(Orientation::Horizontal, 12);
    let hint = note("Switch keyboards with Super + Space and pick \"Tipe Japanese helper\" (あ).");
    hint.set_hexpand(true);
    bottom.append(&hint);
    let close = action("Close");
    close.set_valign(Align::End);
    {
        let window = window.clone();
        close.connect_clicked(move |_| window.close());
    }
    bottom.append(&close);
    root.append(&bottom);

    // Keep the status lines and buttons current, and follow Pause from the top-bar menu.
    let refresh = {
        let pause = pause.clone();
        let last_paused = Rc::new(RefCell::new(s.paused));
        move || {
            let t = jobs::translator();
            translator_status.set_text(&t.status);
            get_translator.set_visible(!t.busy && !jobs::translator_installed());
            let u = jobs::update();
            update_status.set_text(&u.status);
            check_updates.set_sensitive(!u.busy);
            install.set_visible(jobs::newer().is_some() && !u.busy);
            let paused = tipe_settings::load().paused;
            if *last_paused.borrow() != paused {
                *last_paused.borrow_mut() = paused;
                pause.set_active(paused);
            }
        }
    };
    refresh();
    glib::timeout_add_local(Duration::from_millis(500), move || {
        refresh();
        glib::ControlFlow::Continue
    });

    window.set_child(Some(&root));
    window.present();
    // A quiet check when the window opens, as the Windows tray does once a day.
    jobs::check_for_update();
}
