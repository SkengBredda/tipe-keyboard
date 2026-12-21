# Tipe Keyboard

Tipe is an input method for Windows and Linux for learning Japanese. You type English as usual, and a small bubble beside the cursor shows the Japanese for the word you just typed. Click a line in the bubble to swap the English word for that Japanese.

Status: test builds for Windows 11 and Linux (IBus, tested on Zorin OS). See [CHANGELOG.md](CHANGELOG.md) for what changed in each step.

## Try it on Windows 11

1. Download `Tipe-windows.zip` from the [latest release](https://github.com/SkengBredda/tipe-keyboard/releases/latest) and extract it (right-click, Extract All).
2. Double-click `Install.cmd` and allow the administrator prompt.
3. Press **Win + Space** and pick **Tipe Japanese helper**.
4. Close and reopen any apps that were open during the install. Then type an English word in Notepad, a browser or a chat app. The bubble shows the kana, the kanji and the romaji. Click one to put it in place of the English word.

To remove it, run `Uninstall.cmd` from the same folder (or from `C:\Program Files\Tipe`).

Tipe stays off in password and PIN boxes, and everything runs offline on your PC.

## Try it on Linux (Zorin OS, Ubuntu and other IBus desktops)

1. Download `Tipe-linux.tar.gz` from the [latest release](https://github.com/SkengBredda/tipe-keyboard/releases/latest) and unpack it: `tar -xzf Tipe-linux.tar.gz`.
2. Run `Tipe-linux/install.sh` in a terminal. It asks for your password once, to copy Tipe into `/usr/lib/tipe` and tell IBus about it, and adds Tipe to your input sources.
3. Switch to Tipe with **Super + Space** (the top bar shows あ) and type English. The Japanese appears in a small list near the cursor; click a line to put it in.

Click **Settings...** in the あ menu in the top bar (or open "Tipe settings" from your apps) for the same settings window as on Windows, with the sentence translator download and updates. To remove Tipe, run `/usr/lib/tipe/uninstall.sh`.

On Linux the list uses your desktop's own colours, so Tipe's themes and pictures are Windows only for now.

## What works now

- Japanese for each English word as you type, with common words ranked first
- Kana first by default, plus kanji and romaji; two-word phrases such as "thank you"
- Click to insert any of the three forms
- Plural and verb endings ("cats", "running", "studied") map to the base word
- Context: the words earlier in the sentence pick the right meaning ("I like to play" gives 遊ぶ, "we watched a play" gives 芝居, "river bank" gives 岸)
- Suggestions: while you type, the bubble offers whole words that start with your letters, and after a space it offers words you often type next. They learn from your own typing, which is kept only on your PC in `%APPDATA%\Tipe\history.txt`
- Tray icon: a blue あ icon in the system tray (it may be under the ^ arrow). Click it for settings: which form shows first, show all forms, context, suggestions, learning, pause, and clear learned words. Right-click to pause Tipe quickly

- Themes: Night, Light, Sakura, Matcha and Ocean colours for the bubble, and your own background picture behind it (PNG, JPEG and other formats Windows can open) with an adjustable fade so the text stays readable. Choose them in the tray settings
- Sentences: when you end a sentence with . ! or ?, the bubble shows the Japanese for each word of it, in order (a word-by-word learning aid, not a full grammatical translation). Click a line to add it after your sentence
- Sentence translation: download the small offline translator (about 125 MB, once) from the tray settings, and the bubble also shows a grammatical Japanese translation of each finished sentence. It runs on your PC inside the tray app, so nothing you type is sent anywhere. It is good but not perfect

- Updates: when you're online, the tray app checks once a day for a newer build and offers it in settings (Install update). Everything else works offline


## Layout

- `core/`: shared Rust library: word lookup, kana to romaji, finding the word before the cursor
- `windows/`: the Windows input method, a Text Services Framework (TSF) text service
- `linux/`: the Linux input method, an IBus engine (`ibus-engine-tipe`); settings in `~/.config/tipe/settings.conf`
- `linux-settings/`: the Linux settings window (`tipe-settings`, GTK 4)
- `settings/`: settings shared by the input method and the tray app (stored in `HKEY_CURRENT_USER\Software\Tipe`)
- `tray/`: the tray icon and settings window; also serves sentence translations to the input method
- `translate/`: the offline sentence translator (a Marian model run with candle)
- `installer/`: install and uninstall scripts
- `data/en-ja.tsv`: the bundled word list, built by `tools/build_dict.py` from JMdict
- `data/en-freq.tsv`: English word frequencies for suggestions, built by `tools/build_freq.py` from wordfreq
- `tools/overrides.tsv`: hand-picked first answers for very common words

## Building

```
cargo test -p tipe-core
cargo build --release -p tipe-windows --target x86_64-pc-windows-msvc
cargo build --release -p tipe-tray --target x86_64-pc-windows-msvc
cargo build --release -p tipe-ibus          # Linux
linux/tests/run_smoke.sh target/release/ibus-engine-tipe
```

Every push to `main` builds Windows and Linux on GitHub Actions and publishes a `build-N` release.

Full plan: https://claude.ai/artifact/PGFp7DhQwyfQjq5PyshUoV

## Licence and credits

Tipe's code is released under the [MIT License](LICENSE).

The word list is derived from [JMdict](https://www.edrdg.org/wiki/index.php/JMdict-EDICT_Dictionary_Project), by the Electronic Dictionary Research and Development Group, used under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). `data/en-ja.tsv` is shared under the same licence.

The word frequencies in `data/en-freq.tsv` come from [wordfreq](https://github.com/rspeer/wordfreq) by Robyn Speer, used under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/), and are shared under the same licence.

The sentence translator downloads [FuguMT](https://huggingface.co/staka/fugumt-en-ja) by Satoshi Takahashi, used under [CC BY-SA 4.0](https://creativecommons.org/licenses/by-sa/4.0/). It is not included in this repository.

Readings of translated sentences come from [Lindera](https://github.com/lindera/lindera) (MIT) with the IPADIC dictionary, which is built into the tray app; see [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md) for its licence.
