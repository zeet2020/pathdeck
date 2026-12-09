<img src="assets/pathdeck.png" width="96" align="right" alt="pathdeck icon">

# pathdeck

Switch PATH folders on and off from a small window or the tray. Made for having two builds of
the same tool side by side, e.g. ffmpeg with SVT-AV1-HDR and ffmpeg with regular SVT-AV1.

## How it works

- Add folders (e.g. each ffmpeg's `bin`) and switch them on or off.
- Switching one on switches off any other folder that has a program with the same name,
  so two ffmpeg builds act like a switch. Unrelated folders stay as they are.
- **Windows:** pathdeck rewrites your user PATH (or system PATH, asks for admin) in the registry.
  New terminals and apps get it right away. "Launch with this PATH" starts apps with the new PATH.
- **Linux:** pathdeck saves the choice in `~/.config/pathdeck`. `pathdeck.sh` applies it in every
  open zsh/bash at the next prompt.
- Your terminal prompt shows what is active, e.g. `[ffmpeg-svtav1hdr] ~ $`.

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

Run `pathdeck` for the tray, `pathdeck --gui` for the window. In a shell: `pathdeck ls`, `pathdeck use NAME`.

## Build

```sh
cargo build --release          # Linux needs libgtk-3-dev
cargo test && zsh test.sh && bash test.sh
```

Release: bump `version` in `Cargo.toml`, then `git tag vX.Y.Z && git push --tags`.
GitHub Actions builds Linux and Windows and publishes the release.

## License

MIT
