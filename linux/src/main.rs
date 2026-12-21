//! Tipe for Linux: an IBus engine. IBus starts it (`ibus-engine-tipe --ibus`) when you
//! pick "Tipe" as your input source.

mod content;
#[cfg(target_os = "linux")]
mod engine;
#[cfg(target_os = "linux")]
mod ibus;
#[cfg(target_os = "linux")]
mod translator;

/// Notes for troubleshooting, in `~/.cache/tipe/engine.log`.
pub fn log(line: &str) {
    use std::io::Write;
    let Some(home) = std::env::var_os("HOME") else {
        return;
    };
    let dir = match std::env::var_os("XDG_CACHE_HOME") {
        Some(v) if !v.is_empty() => std::path::PathBuf::from(v),
        _ => std::path::PathBuf::from(home).join(".cache"),
    }
    .join("tipe");
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("engine.log"))
    {
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let _ = writeln!(f, "{t} {line}");
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("ibus-engine-tipe runs on Linux only.");
}

/// IBus's own D-Bus address: from IBUS_ADDRESS, or from `ibus address`.
#[cfg(target_os = "linux")]
fn ibus_address() -> Option<String> {
    if let Some(a) = std::env::var("IBUS_ADDRESS").ok().filter(|a| !a.is_empty()) {
        return Some(a);
    }
    let out = std::process::Command::new("ibus")
        .arg("address")
        .output()
        .ok()?;
    let a = String::from_utf8(out.stdout).ok()?.trim().to_string();
    (a.starts_with("unix:")).then_some(a)
}

#[cfg(target_os = "linux")]
fn main() {
    if std::env::args().any(|a| a == "--help" || a == "-h") {
        println!(
            "ibus-engine-tipe: Tipe's IBus engine. IBus starts it for you when you pick Tipe\n\
             as your input source (Super + Space); there is no need to run it yourself.\n\n\
             Options:\n  --ibus      started by IBus (set in /usr/share/ibus/component/tipe.xml)\n\
             \x20 --version   print the version\n  --help      print this help\n\n\
             Settings: ~/.config/tipe/settings.conf. Log: ~/.cache/tipe/engine.log."
        );
        return;
    }
    if std::env::args().any(|a| a == "--version") {
        println!("Tipe {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    let Some(address) = ibus_address() else {
        log("couldn't find IBus (is ibus-daemon running?)");
        eprintln!("Couldn't find IBus. Is ibus-daemon running?");
        std::process::exit(1);
    };
    log(&format!("starting, IBus at {address}"));
    let conn = zbus::blocking::connection::Builder::address(address.as_str())
        .and_then(|b| b.serve_at("/org/freedesktop/IBus/Factory", engine::Factory::new()))
        .and_then(|b| b.name("org.freedesktop.IBus.Tipe"))
        .and_then(|b| b.build());
    let conn = match conn {
        Ok(c) => c,
        Err(e) => {
            log(&format!("couldn't connect to IBus: {e}"));
            eprintln!("Couldn't connect to IBus: {e}");
            std::process::exit(1);
        }
    };
    // "Quit Tipe" paused it until IBus started it again: turn it back on.
    if tipe_settings::paused_by_quit() {
        let mut s = tipe_settings::load();
        s.paused = false;
        let _ = tipe_settings::save(&s);
        tipe_settings::set_paused_by_quit(false);
        log("turned back on after Quit Tipe");
    }
    // Load the dictionary now, so the first key press is quick.
    let _ = content::dictionary();
    log("ready");
    // Run until IBus goes away (it restarts us when it comes back).
    for msg in zbus::blocking::MessageIterator::from(&conn) {
        if msg.is_err() {
            break;
        }
    }
    log("IBus closed the connection; exiting");
}
