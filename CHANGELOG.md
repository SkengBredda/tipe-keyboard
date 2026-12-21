# Changelog

All notable changes to Tipe, newest first. Each step lists what changed for you as a user, with the commit it shipped in. From step 6 on, every build published for updates is listed here too.

## Step 8: Linux (2026-12-21)

### Added
- A **Tipe settings** window on Linux, like the Windows one: **Pause Tipe** at the top, then the Bubble, Typing, Look and Downloads tabs, in your Tipe theme. Downloads shows the sentence translator's progress, and has **Check for updates** and **Install update**. Open it from **Settings...** in the あ menu in the top bar, or as "Tipe settings" in your apps. (59e1490)
- Tipe for Linux, as an IBus input method (tested on Zorin OS with GNOME). It shows the same Japanese, suggestions and sentences as on Windows, in a list near the cursor. Click a line to put it in.
- The offline sentence translator works on Linux too, inside Tipe itself. Nothing you type leaves the laptop.
- Select English text in an app and Tipe translates it straight away: word by word at once, and as a proper sentence when the translator is installed. Click a line to put the Japanese in place of the selection. On Windows and Linux. (33b3fd7)
- `ibus-engine-tipe --help` explains what the program is for. (33b3fd7)
- `Tipe-linux.tar.gz` in every release, with `install.sh` and `uninstall.sh`. (93f2a6e)

### Changed
- The あ menu in the top bar has just **Settings...**, **Pause Tipe** and **Quit Tipe**, as on Windows. Quit Tipe turns Tipe off until you next sign in. (59e1490)
- Clicking a sentence line or its translation now replaces the English sentence you typed, so you don't have to delete it by hand. Before, the Japanese was added after it. On Windows and Linux. (33b3fd7)

### Fixed
- Selecting text made of small words only (such as "Is that so.") showed nothing, because none of its words has a word-by-word entry. Tipe now shows "Translating the selected text..." and then the translation. On Windows and Linux. (5d71b8d)
- On Linux, selecting text with the mouse showed the translation only for a moment, because the app resets the input method when you let go of the mouse. The list now stays. (63502b9)

## Step 7: Cleaner, themed settings (2026-12-20)

### Added
- The settings window uses your bubble theme: background, text, tabs and title bar. Dark themes get dark buttons and dropdowns too. Changing the theme recolours the window straight away.
- Settings are split into tabs: **Bubble**, **Typing**, **Look** and **Downloads** (sentence translator and updates). **Pause Tipe** sits at the top, above the tabs.
- A preview bubble on the **Look** tab shows the theme's colours. (e79a133)

### Changed
- Buttons that can't do anything are hidden: **Download sentence translator** once it's installed, **Install update** until there is one, and **Remove picture** when there's no picture.
- The last tab is called **Downloads**; its old name was cut off.
- When a sentence's translation arrives, the bubble shows just three lines (translation, reading, romaji) without repeats, headed "Translation". The word-by-word key stays at the bottom when the sentence has more than one word.

### Fixed
- Two builds published in the same second could hide the newer one from **Check for updates**. Tipe now picks the highest build number, and builds publish one at a time.
- The tray icon's tooltip says when an update is available, in case Windows holds the pop-up back (for example with Do not disturb on). Tipe also notes in %TEMP%\tipe-tray.log whether Windows accepted the pop-up.
- After an update, the installer window closes by itself (it stays open only if something went wrong).
- **Quit Tipe** (was "Quit tray icon") now stops the bubbles too, not just the tray icon. They come back when Tipe starts again, for example when you sign in. (68841b7)
- After an update, Tipe names the open apps that still use the old version (for example Discord or Steam) and asks you to close and reopen them. When parts of Windows such as File Explorer or Windows Search have it, it asks you to sign out and back in instead. Those apps ignore new settings, such as **Pause Tipe**, until you do. (68841b7, 1cc24e0)

## Step 6: Updates when online (2026-12-20)

### Added
- Each new version is published on GitHub as a release (`build-N`), so the latest one can always be downloaded from the [releases page](https://github.com/SkengBredda/tipe-keyboard/releases/latest). (194e3cd)
- The tray app checks for a newer version a minute after it starts and then once a day. It shows a Windows notification when one is available. (194e3cd)
- In settings: the version you have, **Check for updates** and **Install update**. Installing downloads the new version and runs its installer, which asks for admin rights. (194e3cd)
- This changelog, also included in the download. (9934b04)

### Changed
- The README now points to the latest release instead of the Actions page. (194e3cd)

## Step 5: Grammatical sentence translation (2026-12-20)

### Added
- An optional small offline translator (FuguMT, about 125 MB). Download it once with **Download sentence translator** in the tray settings. It runs inside the tray app, never in the apps you type in, and nothing leaves your PC. (14cc5c0)
- When you end a sentence, a big **sentence** line shows the translation with proper grammar, usually within half a second. Click it to insert it after your text. (14cc5c0)
- **Reading** (kana, with loanwords kept in katakana) and **romaji** lines for the translated sentence. Particles are written as spoken (は = wa, へ = e). (93afb84)
- Automatic tests for the readings. (c3e46f7)
- THIRD-PARTY-NOTICES.md with the licence for the built-in IPADIC dictionary. (be8b631)

### Fixed
- Questions without a question word ("You like coffee?") came out as statements. (dd4410c)
- One-word sentences like "Hello." weren't translated. (dd4410c)
- The settings and README said the translator was 300 MB; it's about 125 MB. (dd4410c)
- こんにちは and こんばんは read "konnichiwa" and "konbanwa" on every line. (be8b631, 49b8ed8)
- 二人 and 一人 read ふたり and ひとり, and 十二人 reads じゅうににん. (be8b631, c3e46f7)
- です and だ show as their own word ("gakusei desu"), while past tenses stay whole ("nonda"). (c3e46f7)
- "friends" gave みうち (relatives); it now gives 友達. (be8b631)
- An empty gap could appear under a wrapped line. (be8b631)

### Notes
- The tray app is now about 47 MB because the Japanese reading dictionary is built in. With the translator loaded it uses about 260 to 295 MB of memory.

## Step 4: Whole sentences, word by word (2026-12-20)

### Added
- When a sentence ends with . ! or ?, the bubble shows the Japanese for each meaningful word in order, in each writing form, with an "English = Japanese" key. Click a line to add it after your sentence. (738359c)
- A setting to turn this on or off: **Show each sentence word by word when it ends**. (738359c)
- A word finished by a full stop is learned for suggestions too. (cd58941)

### Fixed
- Common words picked odd meanings: cake is ケーキ, station 駅, library 図書館, more もっと, plus about 40 other everyday words. (cd58941)
- Irregular verbs and plurals ("took", "sat", "children") are understood. (cd58941)
- Joining words (and, or, but, on, in, ...) are left out instead of shown wrongly; "my" gives the everyday わたしの. (cd58941, 8f80fb8)
- Long sentences lost their first words; Tipe now reads up to 400 characters back. Long lines wrap instead of being cut off. (cd58941)

## Step 3: Themes and background pictures (2026-12-20)

### Added
- Five bubble themes: Night, Light, Sakura, Matcha and Ocean. (1df0cdc)
- Your own background picture behind the bubble, with a **Picture fade** setting. (1df0cdc)

### Fixed
- Text over a picture could be hard to read; it now has a soft outline, and small text uses the main text colour. (00c542a, 10eac01)

## Step 2: Context, suggestions and the tray icon (2026-12-20)

### Added
- Earlier words in the sentence pick the right meaning: "I like to play" gives 遊ぶ, "we watched a play" gives 芝居, "river bank" gives 岸. (b60e2bf)
- Word suggestions while you type, and next-word suggestions after a space, learned from your own typing and kept only on your PC. (b60e2bf)
- A Tipe icon in the system tray with a settings window: which form shows first, all forms, context, suggestions, learning, pause, and clear learned words. It starts when you sign in. (b60e2bf)

### Fixed
- A minimised settings window didn't come back when you clicked the tray icon, and the icon was orange instead of blue. (a85490d)
- The learned-words count didn't update while settings were open. (a85490d)
- Suggestions crowded out different words with forms of the same word ("helped" after "help"). (a85490d)
- "dogged" and "banker" picked the wrong meanings. (a85490d)

## Step 1: The Japanese bubble (2026-12-20)

### Added
- Tipe, a Windows input method: type English and a bubble beside the cursor shows the Japanese in kana, kanji and romaji. Click one to swap the English word for it. Works in Notepad, Edge, Discord and other apps. (e4cad0b)
- Two-word phrases such as "thank you", and plurals and verb endings mapped to the base word. (e4cad0b)
- Tipe stays off in password and PIN boxes, and runs offline. (e4cad0b)
- Install.cmd and Uninstall.cmd. (e4cad0b)

### Fixed
- The installer didn't wait for Windows to register Tipe, so the first install failed. (a9b9c1f)
- Tipe added English (US) to your keyboard list; it now uses only your own languages, in your order, and uninstall removes it from all of them. (e4f21cc, bae065d)
- The bubble heading repeated the word ("dog · dog"), and the Also line now shows each alternative's meaning. (e4f21cc, 52e2318)
