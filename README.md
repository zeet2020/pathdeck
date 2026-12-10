<img src="assets/pathdeck.png" width="96" align="right" alt="pathdeck icon">

# pathdeck

Switch PATH folders on and off from a small window or the tray. Made for having two builds of
the same tool side by side, e.g. ffmpeg with SVT-AV1-HDR and ffmpeg with regular SVT-AV1.

## How it works

- Each folder you add is an environment variable, e.g. `FFMPEG_HDR = C:\ffmpeg-hdr\bin`.
  You pick the name (letters, digits, `_`); names that already exist are refused.
- Switch any number on. A switched-on variable goes at the **front** of PATH, so it wins over
  what was already there. Drag cards (or use the arrows) to set priority: the higher card wins.
  Each card shows which programs it provides and which ones something higher up takes instead.
- **Windows:** the variables are User variables and the User PATH gets `%FFMPEG_HDR%`.
  New terminals and apps get it right away. Windows always searches the System PATH first,
  so a program there still wins; the card tells you when that happens.
- **Linux:** `pathdeck.sh` exports the variables and puts the switched-on folders at the front of
  PATH in every open zsh/bash, at the next prompt.
- System variables and paths are never changed. "Show system variables" lists them read-only
  (values that look like secrets are hidden).
- Your terminal prompt shows your switched-on variables, e.g. `[FFMPEG_HDR] ~ $`.

## Install

Download from [Releases](https://github.com/zeet2020/pathdeck/releases).

**Windows 10/11:** unzip, run `pathdeck.exe` (tray icon; click it for the window).
Optional for PowerShell, add to `$PROFILE`: `. "C:\path\to\pathdeck.ps1"`

**Linux (Ubuntu 24.04 or newer):**

```sh
tar xzf pathdeck-linux-x86_64.tar.gz && cd pathdeck
install -Dm755 pathdeck ~/.local/bin/pathdeck
install -Dm644 pathdeck.sh ~/.local/share/pathdeck/pathdeck.sh
install -Dm644 pathdeck.png ~/.local/share/icons/hicolor/256x256/apps/pathdeck.png
install -Dm644 pathdeck.desktop ~/.local/share/applications/pathdeck.desktop
echo 'source ~/.local/share/pathdeck/pathdeck.sh' >> ~/.zshrc   # or ~/.bashrc
```

Run `pathdeck` for the tray, `pathdeck --gui` for the window. In a shell: `pathdeck add FFMPEG_HDR ~/ffmpeg-hdr/bin`, `pathdeck on FFMPEG_HDR`, `pathdeck ls`.

## Build

```sh
cargo build --release          # Linux needs libgtk-3-dev
cargo test && zsh test.sh && bash test.sh
```

Release: bump `version` in `Cargo.toml`, then `git tag vX.Y.Z && git push --tags`.
GitHub Actions builds Linux and Windows and publishes the release.

## License

MIT
