# Floppa Shot

A fast screenshot tool for **Windows and Linux**, written in Rust: a Snipping Tool replacement without the bloat.
Print Screen, pick an area, and it's copied and saved. Mark it up, blur private parts, or copy the text out of it.

**Download:** https://floppashot.pages.dev/download/ (one file, no installer needed)

![Floppa Shot picking an area](site/assets/shot-overlay.png)

## Features

**Taking a screenshot**
- **Print Screen** and **Win+Shift+S** open Floppa Shot, **Win+Shift+R** records (Windows; each can be switched off). A low-level
  keyboard hook sees only those keys and lets every other key through; when Win+Shift+S is taken, an unused key (0xE8) is sent before Win comes up so
  the Start menu doesn't open.
- The app waits in the tray with one 1x1 invisible, click-through window, so the screen freezes the instant the key is pressed.
  The picture is taken on the hook's thread before any window opens.
- Modes: **Rectangle** (size shown while dragging), **Window** (point and click; frames from DWM, cloaked and tool windows skipped),
  **Full screen** (the monitor the mouse is on), **Freehand** (outside the shape becomes transparent), **All screens** (every
  monitor in one picture, shown with two or more). Delay 3 / 5 / 10 s.
- Copied to the clipboard and saved to `Pictures\Screenshots` (the Snipping Tool's folder) as `Screenshot YYYY-MM-DD HHMMSS.png`;
  a small popup opens it in the editor. All of that is configurable.

**Editor**
- Pen, highlighter, box, arrow, **blur** (strong pixelation in 14 px blocks, which can't be sharpened back), eraser (removes a whole
  mark), crop, undo/redo (Ctrl+Z / Ctrl+Y), 7 colours, any width.
- Marks stay separate from the picture until it's copied or saved (`editor::Doc::flatten`, drawn with tiny-skia), so every step
  can be undone. Each edit is copied right away, like the Snipping Tool; edits to an auto-saved screenshot go back into its file.
- **Copy text**: Windows' built-in OCR (`Windows.Media.Ocr`, the user's installed languages, nothing uploaded; small shots are
  scaled up 2x first). Linux: `tesseract` if installed.
- **Zoom**: Ctrl + mouse wheel (kept under the pointer), `-` / `+` buttons, Ctrl+0 fit, Ctrl+1 real size, up to 16x. The wheel
  or the middle mouse button moves around.
- History of the recent screenshots in the save folder.

**Screen recording**
- **Win+Shift+R** (or the Record screen button / tray menu): pick a rectangle, window or full screen, Start, 3 s countdown,
  Stop (or Win+Shift+R again). Saved as `Videos\Screen Recordings\Screen Recording YYYY-MM-DD HHMMSS.mp4`.
- Windows: frames from **DXGI Desktop Duplication** (straight from the GPU; GDI copy as a fallback), the mouse pointer drawn in,
  system sound from **WASAPI loopback**, encoded by **Media Foundation** to H.264 + AAC in MP4 with hardware transforms enabled
  (the GPU's own video encoder where present). 30 or 60 fps, bitrate from the area size.
- The control bar and the frame around the area use `WDA_EXCLUDEFROMCAPTURE`, so they never appear in the video.
- Linux: `ffmpeg` with x11grab (+ PulseAudio sound when available).

**Everything else**
- One running copy: a second start hands its job (`--capture`, a file, or "show the window") to the running one.
- Install (Start menu, Installed apps), start with Windows (HKCU `Run`, `--background`), Windows' own Print Screen shortcut
  (`HKCU\Control Panel\Keyboard\PrintScreenKeyForSnippingEnabled`), remove / reinstall the Snipping Tool app (`Microsoft.ScreenSketch`,
  Store ID 9MZ95KL8MR0L). All per user, no admin, each undoable.
- Self-update with SHA-256 check, using the system's own `curl`.



## Command line

| | |
|---|---|
| `FloppaShot.exe` | Opens the window (and keeps the keys working in the background) |
| `--capture` (or `/clip`) | Takes a screenshot right away (bind it to a key on Linux) |
| `--check-updates` | Opens the settings and looks for a new version |
| `--tray` | Linux: only the tray icon (its own small process without a window; Floppa Shot starts it) |
| `--background` | Starts quietly in the tray (used by "start with Windows") |
| `<picture>` | Opens a picture in the editor |
| `--uninstall` | Removes the install, start-with-Windows and shortcuts |
| `--selftest <file.png>` | Automated test: takes a screenshot through the normal path, cuts 200 x 120 px, saves it, quits |

## Linux

- X11: the screen is read directly over the X11 protocol (`x11rb`, pure Rust), monitors from RandR, windows from `_NET_CLIENT_LIST_STACKING`.
- Wayland doesn't let apps read the screen: Floppa Shot asks `grim`, `gnome-screenshot`, `spectacle` or `xfce4-screenshooter` for
  the full picture, then works the same way.
- Keys: bind `floppa-shot --capture` in your desktop's keyboard settings (Settings shows the exact command).

## Where things are saved

| | Windows | Linux |
|---|---|---|
| Screenshots | `%USERPROFILE%\Pictures\Screenshots` | `$(xdg-user-dir PICTURES)/Screenshots` |
| Settings | `%APPDATA%\FloppaShot\settings.json` | `~/.config/floppa-shot/settings.json` |
| Install | `%LOCALAPPDATA%\Programs\Floppa Shot` | `~/.local/bin/floppa-shot` + `.desktop` entry |

## Privacy

No telemetry, no accounts. The key hook doesn't record or store keys. The only network use is the daily update check
(`version.json` from floppashot.pages.dev), which can be switched off. OCR runs on your computer.

## Building

```
cargo build --release          # Windows (MSVC) or Linux
./release.sh "what changed"    # from Linux: Windows (mingw) + Linux (zig, glibc 2.31) builds, version.json, website
```
Needs Rust stable. `release.sh` needs `rustup target add x86_64-pc-windows-gnu`, mingw-w64, `cargo-zigbuild` and zig.

CI (`.github/workflows/ci.yml`) tests and builds on Windows and Linux for every push. On Windows it also runs the OCR test on a
real Windows and `--selftest` on the runner's desktop (with Mesa's software OpenGL, because build servers have no GPU).
A `v*` tag publishes a GitHub release with both files.

### Code map

| File | What's in it |
|---|---|
| `src/main.rs` | Command line, single instance hand-off, the invisible root window |
| `src/tray_linux.rs`, `src/linuxtray.rs`, `src/traymenu_linux.rs` | Linux tray: its own small process (`--tray`) that starts Floppa Shot for whatever is clicked, because on Linux the app closes after each screenshot. On KDE the menu is drawn by the app like on Windows, elsewhere by the desktop. The last two files are the same in floppa-streamchat, finals-data-app and floppachat/desktop: change them together |
| `src/app.rs` | Capture overlay, "copied" popup, main window (history, editor, settings), tray, window placement |
| `src/capture.rs` | Taking the picture: GDI (Windows), X11 / desktop tools (Linux), window list |
| `src/hotkey.rs` | Windows keyboard hook for Print Screen and Win+Shift+S |
| `src/editor.rs` | Marks, undo/redo, blur, crop, flattening with tiny-skia |
| `src/ocr.rs` | Copy text: Windows OCR, tesseract on Linux |
| `src/system.rs` | Install, start with Windows, Print Screen setting, Snipping Tool removal |
| `src/settings.rs`, `src/update.rs`, `src/ipc.rs`, `src/fonts.rs` | Settings, self-update, single instance, UI font |
| `tools/build_site.py` | Builds the website in `site/` (Cloudflare Pages project `floppashot`, output folder `site`) |

## Website

https://floppashot.pages.dev is built by `tools/build_site.py` and served by Cloudflare Pages from the `site/` folder of this repo
(project `floppashot`, no build command). The app's updater reads `/version.json` and downloads `/FloppaShot.exe` or
`/floppa-shot-linux-x86_64` from there, so those paths never move.

## Support

Floppa Shot is free. If it helps you: https://www.patreon.com/c/kianfloppa

## License

MIT, see [LICENSE](LICENSE).
