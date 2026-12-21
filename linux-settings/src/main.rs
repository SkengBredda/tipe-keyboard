//! Tipe's settings window for Linux, like the Windows one: Pause at the top, then the
//! Bubble, Typing, Look and Downloads tabs. IBus's top-bar menu opens it.

#[cfg(target_os = "linux")]
mod jobs;
#[cfg(target_os = "linux")]
mod window;

#[cfg(target_os = "linux")]
fn main() -> gtk::glib::ExitCode {
    use gtk::prelude::*;
    let app = gtk::Application::builder()
        .application_id("io.github.skengbredda.TipeSettings")
        .build();
    app.connect_activate(window::open);
    app.run_with_args::<&str>(&[])
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("tipe-settings is Tipe's settings window for Linux.");
}
