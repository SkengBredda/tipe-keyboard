# Working on Tipe

- Every change that affects users gets an entry in CHANGELOG.md in the same commit: under the current step's Added / Changed / Fixed, in plain words, with the short commit hash added once known. Start a new "Step N" section for each new milestone.
- Check Windows code from Linux with `cargo clippy -p tipe-windows -p tipe-tray --target x86_64-pc-windows-msvc` (and i686 for tipe-windows).
