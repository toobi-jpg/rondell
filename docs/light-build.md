# RustyRing, the light build

RustyRing is Rondell without WebView2 and without file search, made for the add-on store of the file manager [RustyFiles](rustyfiles.md), which searches files itself. It is the same crate, built without the Cargo feature `full`.

```bash
cargo build --profile fast --no-default-features   # target/fast/rondell.exe is then RustyRing
cargo test --no-default-features
```

Cargo gives both builds the same file name. `tools/installer.ps1` builds the light one last and packs it as `rustyring-<version>-x64.zip`, with the exe as `rustyring.exe`.

## Key files
- `src/brand.rs` — each build's name, data folders, link scheme, add-on id, mutex and window classes
- `src/light/` — the twins of `src/settings.rs`, `src/answer.rs`, `src/notes.rs` and `src/clip_panel.rs`, with the same types and methods, and what only they use
- `src/light/shell.rs` — a Slint component in a window of its own
- `ui/light/light.slint` — what the light build compiles in place of `ui/overlay.slint`, which it exports too
- `ui/light/controls.slint` — the controls of every light window

## How it works

| | Rondell (`full`) | RustyRing |
| :--- | :--- | :--- |
| Settings, chat panel, notes, clipboard panel | WebView2 pages | Slint windows |
| File search, Find files bar, apps and Windows settings in it | yes | no |
| Build with agent, pasting shared pills, welcome practice | yes | no |
| Updates | itself (Velopack) | RustyFiles |
| Data | `%APPDATA%\Rondell`, `%LOCALAPPDATA%\Rondell` | `%APPDATA%\RustyRing`, `%LOCALAPPDATA%\RustyRing` |

- **Data:** the two builds never read each other's files. The formats are the same, so a settings file can be moved by hand.
- **Windows:** `Shell::window` has a title bar and a place in the taskbar, `Shell::panel` lies see-through over a glass shape of `src/comp.rs`. Slint makes a window one turn of the event loop after it is shown, so `Shell` keeps what is asked before that and does it then. A component is made when its window opens and dropped after it closes.
- **Pages and their code:** a page declares an exported Slint global with its properties and callbacks, and its Rust file fills it through `ui.global::<X>()`.
- **Settings:** the rings' page is `src/light/rings.rs`; every other page is cards of rows (`ui/light/pages/prefs.slint`) that `src/light/pages/` makes from the settings. A row whose id is a JSON pointer (`/panel/pinned`) is that setting itself. Every change is saved at once through `settings::save`. A provider's first key makes the Fast and the Strong model (`pages/models.rs` `PRESETS`, the same table as `PRESET_MODELS` in `settings/models.js`).
- **First run:** Settings opens on its start page (`settings::WELCOME`): the hotkey, the AI provider and its key, Start with Windows.
- **Look:** colours come from `Ink`, the font and text size from `Type`, a window's ground from `Base`. RustyFiles' look replaces them while the window is open ([native-ui](native-ui.md)).
- **Icons:** the ring's icons are read from `settings/icons*.js`, so those files stay built in.

## Rules
- **N138** What both builds use stays out of the files that have a twin in `src/light/`. A method added to one of those types for `src/app.rs` or `src/core/` needs its twin, or the other build doesn't compile.
- **N139** Every name that Windows or another program sees comes from `src/brand.rs`. A literal would make the two builds share a folder, a link or a window class.

## Related
- [rustyfiles](rustyfiles.md) · [releasing](releasing.md) · [architecture](architecture.md) · [settings-window](settings-window.md)
