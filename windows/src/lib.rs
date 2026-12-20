//! Tipe's Windows input method: a Text Services Framework (TSF) text service.
//!
//! Keys pass straight through to the app, so typing English works as usual. After each
//! edit Tipe reads the word before the cursor, looks it up, and shows the Japanese in a
//! small bubble just below it. Clicking a line in the bubble replaces the English word
//! with that Japanese.

#[cfg(windows)]
mod bubble;
#[cfg(windows)]
mod com;
#[cfg(windows)]
mod picture;
#[cfg(windows)]
mod register;
#[cfg(windows)]
mod service;

/// Class id of the Tipe text service.
pub const CLSID_TIPE_TEXT: &str = "f645e325-c0ce-472f-9813-7d97d594e1ab";
/// Id of Tipe's language profile.
pub const GUID_TIPE_PROFILE: &str = "62aae917-43a9-4521-861e-d332b1c2ac3f";
/// English (United States) and English (United Kingdom): Tipe appears under either.
pub const LANG_IDS: [u16; 2] = [0x0409, 0x0809];
/// Name shown in the Windows keyboard list.
pub const DISPLAY_NAME: &str = "Tipe Japanese helper";
