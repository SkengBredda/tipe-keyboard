# Tipe Keyboard

Tipe is a Windows and Linux input method for learning Japanese. You type English as usual, and a small bubble beside the cursor shows the Japanese as you go. Click the bubble to put the Japanese into the text box.

Status: planning. No app code yet.

## Planned features

- Live Japanese for each word as you type, and for the whole sentence when you pause
- Kana by default, with kanji (plus readings) or romaji as options, to show and to insert
- Works offline, and refreshes translations and dictionary updates when online
- Word suggestions that learn from your own typing, stored only on your device
- Themes with uploadable background pictures
- Switches itself off in password fields

## Planned architecture

- `core/`: shared Rust library for translation (JMdict plus an offline sentence model), suggestions (SQLite) and themes
- `windows/`: Text Services Framework (TSF) text service in Rust, Windows 11 first
- `linux/`: Fcitx5 add-on or IBus engine for Zorin OS, later
- `settings/`: Tauri settings app for themes and pictures

## First milestone

On Windows 11, typing an English word in any normal app shows its Japanese in a bubble beside the cursor, and clicking the bubble inserts it.

Full plan: https://claude.ai/artifact/PGFp7DhQwyfQjq5PyshUoV

## Credits

Planned dictionary data: JMdict, by the Electronic Dictionary Research and Development Group, under CC BY-SA 4.0.

## Licence

Tipe's code is released under the [MIT License](LICENSE). Dictionary data keeps its own licence.
