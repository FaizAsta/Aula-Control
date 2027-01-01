# Aula Control Rust: plan

A second app, fully in Rust, Windows 10/11 64-bit only, with the same features and look as Aula Control.

## Rules
- Rust only: no Electron, Tauri, web view, HTML, CSS or JavaScript in the app.
- All new code goes in `rust/`. Outside it, only `build.yml` changes. The current app keeps working exactly as now.
- Never send a keyboard a command or byte the current app doesn't send.
- The code is the source of truth over README and docs.
- No README edits (suggest and wait). No hand version changes. No commit or push without asking.
- Never say something works unless it was built and tested. Say what wasn't.
- After each phase: what was added, what was tested and how, what is untested, what to try. Update this file and wait.

## To confirm before Phase 2
| # | Found | What I'll do unless you say otherwise |
|---|---|---|
| 1 | Glass Transparency default is **35%** in the code, **40%** in your spec | Use 40% |
| 2 | `lightBoost` (+20% on Max and HE) is **not in this zip** | Add it as you described |
| 3 | Music rhythm also lets you pick a microphone or other input | System sound only |
| 4 | "Also listen to other programs" records other apps' traffic | Leave it out |
| 5 | The current portable exe only opens the download page, so no checksum check | Rust exe downloads, checks SHA-256, replaces itself |
| 6 | Both apps running at once would both write to the keyboard | Rust app warns and stops writing while Aula Control runs |
| 7 | `build.yml` was not attached | Needed for Phase 2 |

## UI toolkit: egui (recommended)
| | egui 0.37 | Slint 1.19 |
|---|---|---|
| Custom glass shaders | Full control: we own the wgpu render loop | No way to inject a shader into its renderer. It has a built-in backdrop blur (Skia and FemtoVG), but no refraction |
| Arabic text | Joins letters, but **no bidi** yet (still draft pull requests) | Bidi and shaping built in; some right-to-left bugs |
| Right-to-left layout | Mirrored by our code | Also by hand: no `direction: rtl` |

**Why egui:** the glass has to bend whatever is behind it, including text under a held slider. That needs our own render passes. Slint can't do it without keeping the glass in a separate layer.

**The cost:** Arabic is our job. All text goes through one text widget using Parley (shaping, bidi, cursor), drawn as textures in egui. If egui ships bidi later, we can drop it.

**Proof first:** Phase 2's window shows one Arabic/English mixed line and one refracting glass panel. If either looks wrong, we change course before building on it.

## Layout and tools
- `rust/crates/aula-protocol`: bytes only. No UI, no device access.
- `rust/crates/aula-device`: HID, mock keyboards, sessions, timing.
- `rust/crates/aula-app`: window and UI.
- `winit` + `egui-wgpu` (own loop, not `eframe`), `parley`, `hidapi`, `wgpu`, WASAPI loopback, `windows` (media, tray extras, video, screen), `tray-icon`, `image`, `gif`, `ureq`, `sha2`.

## Technical notes
- **Byte match:** a script runs the current JS modules and saves their packets; Rust tests compare against them in CI. The JS tests are ported too.
- **Version:** Cargo only accepts X.Y.Z style, your input accepts anything. So the version is passed in as `AULA_VERSION` at build time and `Cargo.toml` stays `0.0.0`.
- **Pictures:** built in straight from `src/img/`, no copies.
- **Translations:** exported from `i18n-ru.js` / `i18n-ar.js` during the build; plural rules ported by hand and tested.
- **Screen sync:** DXGI desktop duplication (no yellow capture border on Windows 10).
- **Video backgrounds:** Media Foundation. Some WebM files may not play without Windows codecs; the current app plays them itself.
- **Files:** own app ID, settings folder, startup entry and single-instance lock. Exe name `Aula-Control-Rust-Portable.exe`.
- **Updater:** picks only `Aula-Control-Rust-*.exe`. No Rust file name contains "setup".
- **build.yml:** Rust has its own job; the release publishes even if it fails. Beta is shown in the app and as the asset's label, release text unchanged. Proposed: a "check only" option that builds without publishing.
- **Licences:** keep GPL-3.0 and the third-party switch notice (`lg-switch-LICENSE.txt`).

## Feature checklist

### Phase 2: window and build
- [ ] Empty window builds on GitHub Actions; `cargo fmt`, `clippy`, `test` run there
- [ ] Arabic line and glass panel proof (after the first green build; own render loop replaces `eframe` here)

### Phase 3: protocol, tests, mock
- [ ] F75 dongle frames (20 bytes, fragments, retries, checksum trust) and cable reports (520 bytes)
- [ ] F75 Max: cable, dongle and screen interface
- [ ] F75 HE framing, safe-command list only
- [ ] Key tables, per-key blocks, live frames
- [ ] Protocol tests and golden byte vectors; mock keyboards

### Phase 4: F75 connect and lighting
- [ ] Pick HID interface by usage page; all USB ids; custom devices file
- [ ] Reconnect after unplug or sleep; cable/dongle switching; "waking the keyboard"
- [ ] 15 effects plus Off; brightness, speed, colour, multicolour; light-off timer
- [ ] Apply, Revert, progress, read-back check
- [ ] Notice changes made on the keyboard; stay quiet while the PC is idle

### Phase 5: preview, pages, languages
- [ ] Keyboard pictures and animations for all 5 models; effect tile previews
- [ ] Live / Picture switch, hover glow, key press reaction
- [ ] Pages: Lighting, Per-key, Keys, TFT Editor, Battery, Settings (Keyboard, App, Theme, Debugging)
- [ ] Custom title bar, minimum size 980×660
- [ ] English, Russian, Arabic (keyboard, sliders and tab bars stay left-to-right)
- [ ] Start screen, first-run language and UI choice with live preview
- [ ] Connected devices screen, Demo keyboards (5), glide animation, smooth page switching, reduced motion

### Phase 6: look
- [ ] Dark, light, system; Classic and Liquid glass
- [ ] Glass engines Original and iOS 27; presets Clear, Default, Frosted
- [ ] Blur 2.5 px, Transparency 40%, Edge 14 px, Circle/Squircle, Rim 0%, Refraction 60 (max 150), Fringe 0%, Reset
- [ ] G2 corners, held slider and switch lens, no dark shadows on glass, legible text on busy pictures
- [ ] Classic: Blur, Keyboard background (off by default); Frosted window
- [ ] Picture, GIF, video backgrounds, presets, recent tiles, opacity; pause unfocused; video GPU warning
- [ ] Edit layout: move and resize cards and keyboard; reset
- [ ] Customisation screen

### Phase 7: other keyboards
- [ ] Max: 20 effects (incl. Off), direction, RGB default, per-effect memory, keycaps unchanged, +20% light
- [ ] Max settings: response, sleep, Win / Alt+F4 / Alt+Tab locks, Fn switch
- [ ] Max screen cover (album art, Square / Vinyl, disc speed, GIF)
- [ ] Max TFT Editor: draw, erase, fill, text, picture/GIF import, frames, delays, onion skin, grid, undo, play, GIF export, send
- [ ] Max screen interface check
- [ ] HE: 19 effects (incl. Off) plus app-drawn Snake, 9 brightness levels, info, identity check, +20% light
- [ ] F75 Pro and F87 (untested on hardware)

### Phase 8: per-key, keys, custom effects
- [ ] Select and Brush, select all/none, turn off, Solid, Gradient (presets, direction, swap), Image
- [ ] Per-key brightness (Keyboard or App), restore colours if the keyboard blanks them
- [ ] Key assignment: Default and FN1, keys, media, combinations, disable, restore key/layer, all safety checks
- [ ] Stock / Custom switch; only one custom effect at a time; first-time notice on Max and HE
- [ ] Music rhythm (system sound, smooth on HE); Screen sync (zones, whole screen)
- [ ] GIF lighting (list of 24, up to 100 MB, fit, speed, brightness, colour, smoothness)

### Phase 9: the rest
- [ ] Battery: level, charging, history chart, estimate, since last charge, clear; same links as today (incl. Bluetooth)
- [ ] Low and full alerts; red breathing light with safe put-back
- [ ] Keep/restore settings, Restore now; brightness levels
- [ ] Backup export/import/original (same file format); keyboard reset with hotkey note
- [ ] Tray (with CPU/RAM tooltip), close to tray, Start with Windows, start hidden, one copy
- [ ] Updates: at start and every few hours, stable unless beta, badge, notification, dialog, checksum
- [ ] "What's new" window; Support links
- [ ] Debugging: Save all logs, traffic recorder (own traffic), detected interfaces, connection help
- [ ] Release: build.yml publishes everything, Rust marked beta

Not included: the "Official AULA driver" window.

## Status
F75 Max and Battery page (merged onto 1.6.3-beta.3). **Written without a Rust compiler: not compiled, not run, not tried on hardware.**
- Max: cable and dongle used together (writes over the cable, battery over the dongle); settings (response, sleep, Win / Alt+F4 / Alt+Tab locks, Fn switch); effect direction; per-effect memory; reset; lighting, settings and painted keys remembered in `%APPDATA%\Aula Control Rust\f75max.txt` (not shared with the current app). A device on the Max's ids that does not name itself must be confirmed first; another model's name is refused.
- Battery (Max and F75): real level, history, estimates, since last charge, clear, low and full alerts inside the app, quiet while the PC is idle.
- Per-key: gradient across the painted keys, Image mode (no frame dragging or adjustments).
- App settings now kept: low and full alerts, per-key tool, colour and gradient.
- New tests: `aula-protocol/tests/max_golden.rs` (strings taken from `js/max.js`) and unit tests in `battery.rs`, `max_memory.rs`, `image_paint.rs`, `win.rs`.
- To try on a Max: connect by dongle then plug the cable; battery page after 15 s; change one effect and restart the app; per-key Apply; each lock; Reset (two clicks).
- Not built: TFT Editor and screen cover, key assignment on the Max, Music rhythm, Screen sync, GIF lighting on the Max, backup export/import, Windows notifications, red low-battery light, Restore after reset, Bluetooth battery, F75 per-key brightness.

Liquid glass: Edge shape (Circle / Squircle) added under Settings > Theme > Liquid glass, default Circle. The bent ring now follows `(1 - t)^2` or `(1 - t)^4`, as `js/glass.js` does. It shows only over a background picture. Not yet compiled.

Drop-downs (Support and every select) use one liquid drop-out menu. Not yet compiled.

Motion: page turns, spring highlights, switch and effect-tile press, tile previews on the shared preview engine. Not yet compiled.

Motion, second part (`motion.rs`), from `css/motion.css`, `classic-motion.js`, `glass-motion.js`, `glide.js` and the home screens: press, hover and ripple (Classic) or swell and light (Liquid glass) on controls; cards and effect tiles coming in one after another; the header dropping in; start, language and style screen entrances; device carousel swipe, dots, radar rings and shake; the keyboard gliding between the devices screen and the preview; scan line, rings, streaks and status chip while writing; Classic/Liquid glass cross-fade. Everything stops when Windows' animation effects are off. Merged onto 1.6.3-beta.3 (F75 Max, Battery page): the key legends ride along in the glide and carousel; on the Battery page the level bar fills in and the day chips react; the update window comes in as the current app's cards do (it closes without a fade); the Keys page buttons react. Not ported: the battery chart reveal (the current app's charts do not use it). Not yet compiled against egui or run; only type-checked against stand-in libraries.

Seen, not changed: `pills()` draws the chosen label in `p.hi`, which is a faint overlay here but solid in the current app (`--hi`), so that label is hard to read.

Custom tab: GIF lighting added for the F75 family (F75 key layout). Not yet compiled or tried on hardware. Music rhythm and Screen sync are not built.

Owner-tested on a real F75 (beta.10): connecting, effect and brightness work. Written, not yet built: beta.11 (resize by edges, light-off timer, battery refresh, auto reconnect), beta.12 (settings kept, picture backgrounds, first-run screens once), beta.13 (Liquid glass from a blurred background copy), beta.14 (Russian: the current app's own `i18n-ru.js` texts, 1,051 strings and 11 plural forms, generated into the app; language switch in Settings > App and on first run). Arabic still shows English (needs right-to-left text). Next, interface: Arabic, GIF and video backgrounds, Live/Picture, Edit layout, update and What's new windows, TFT Editor, Max/HE pages. Keyboard: per-key colours, Max, HE, battery history, backup/reset, key assignment, custom effects.

Classic blur: cards, tabs, tiles, header pills and the keyboard card over a background picture; drop-downs, the Support menu and the Unsaved changes bar blur what they cover. Not yet compiled.
