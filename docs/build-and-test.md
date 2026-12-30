# Build and test

How to build Rondell, run its tests and try a change, and where a build keeps its files. Rondell is a Windows program, so all of this needs Windows.

## Key files
- `tools/check.sh` — the build and all tests in one call; `tools/check.cmd` — the same from cmd or PowerShell
- `tools/live.ps1` — start a test build, open its Settings, take a screenshot, read the log, stop it
- `Cargo.toml` — build profiles, the pinned language detector; `build.rs` — the window markup, the exe's resource, the pages' files
- `tests/run.js` — runs `tests/*.test.js` in parallel; `tests/package.json` — pins Playwright
- `services.example.json` — the online services a build may name
- `deny.toml` — allowed licences and accepted advisories; `assets/Rondell.notices.txt` — the licence texts of everything that ships
- `tools/check-docs.js` — checks these docs; `tools/llama-advisories.js` — the pinned llama.cpp release's advisories

## How it works

### What you need
- Windows 10 or 11, 64-bit, with the WebView2 Runtime (Windows 11 has it).
- Rust for `x86_64-pc-windows-msvc`, through [rustup](https://rustup.rs): it installs the version in `rust-toolchain.toml` by itself. And Visual Studio's C++ build tools with a Windows SDK.
- Git for Windows: `tools/check.sh` runs in its Bash.
- Node.js for the page tests. The first run of `tools/check.sh` installs Playwright and its Chromium into `tests/node_modules`.
- `cargo-deny` for `--all` only: `cargo install cargo-deny --locked`.

### `tools/check.sh`
`bash tools/check.sh [--exe] [--all] [--no-rust] [--no-js] [test name …]`. From cmd or PowerShell: `tools\check.cmd` with the same arguments, because a plain `bash` there may be WSL's.

| Call | What runs |
| :--- | :--- |
| (default) | `cargo fmt --check`, `cargo test`, then every Node test |
| names | the same, but only the Node tests whose file name holds one of them (`check.sh settings`) |
| `--exe` | first `cargo build --profile fast`: `target/fast/rondell.exe`, to try the change |
| `--all` | what a pull request needs: the format, Clippy, the release build, both test suites, `tools/check-docs.js`, `cargo deny check`, and llama.cpp's advisories (warnings only). GitHub runs the same (`.github/workflows/check.yml`) |
| `--no-rust`, `--no-js` | leaves out the cargo stages, or the Node tests |

It prints one line per stage, `TEST OK 41s 1239 passed` or `… FAILED` with the first errors, and exits 1 when a stage fails. The full logs are `target/check-*.log`. It runs at below-normal priority, so the PC stays usable.

### Cargo profiles
- `dev` is the default, with line numbers in panics.
- `fast` is release code without fat LTO: about 30 seconds after an edit. Use it to try a change.
- `release` has fat LTO and one codegen unit, and takes minutes. Only this profile sets the cfg `rondell_ship` (`build.rs`): such a build ignores `RONDELL_DEV`.

### `build.rs`
- Compiles `ui/overlay.slint`.
- Embeds `assets/rondell.rc`: the icons in `assets/`, the manifest `assets/rondell.exe.manifest` (per-monitor DPI, Common Controls 6, long paths) and the version from `Cargo.toml`.
- Passes `/DEPENDENTLOADFLAG:0x800` to the linker, so the DLLs the exe imports load from System32 only.
- Builds the pages into the exe as a table (`src/assets.rs`): the files of `settings/`, and `QuickSearch/template.html` with `QuickSearch/lib/`. Licences, READMEs and `settings/mock.js` stay out. After an edit to a page, build again to see it in the app; the Node tests read the files from disk.
- Builds in `Rondell.defaults.json`, `assets/Rondell.models.json`, `assets/Rondell.notices.txt` and, if there is one, `services.json`.

### Online services: `services.json`
A build has no server of its own unless you name one. Copy `services.example.json` to `services.json` (git-ignored) in the root and fill in what you run yourself. Everyone can read these values in the exe, so put no secret there. An empty or missing key turns that service off. After you add the file, touch `build.rs` once.

| Key | Service |
| :--- | :--- |
| `updateFeedUrl` | updates: the https address of the folder that holds `releases.win.json` and the packages, for a copy that an installer installed ([releasing](releasing.md)) |
| `downloadsUrl` | a mirror for the files in `assets/Rondell.models.json`; without it they come from the addresses in that file ([models-and-providers](models-and-providers.md)) |

### `tools/live.ps1`
`powershell -ExecutionPolicy Bypass -File tools/live.ps1 <verb>` (by default Windows blocks script files). The tests can't tell you that a window looks right: try every change you can see.

- `start [-Exe <path>] [-TakeOver] [-Welcome]` starts `target\fast\rondell.exe`, else `target\debug\rondell.exe`, with `RONDELL_DEV=1`. Only one Rondell runs at a time: when another one runs, `start` stops with a message, or closes that one with `-TakeOver`. `-Welcome` opens the welcome window, which a test build never does by itself.
- `settings` opens Settings in the running Rondell.
- `shot <png>` saves a picture of all screens.
- `log [-Lines <n>]` prints the end of `%LOCALAPPDATA%\Rondell\rondell.log`.
- `stop` closes the test build and starts again what `-TakeOver` closed.

### Test builds and installs
- A **test build** is an exe in this repository's `target` folder, or a build of another profile than `release` that runs with `RONDELL_DEV` set (`paths::is_install`). It keeps its settings, icons and answers in the repository (git-ignored), and never touches the Startup folder or the `rondell://` link.
- Any other exe is an **install**. It keeps `Rondell.settings.json`, `Icons\` and `Answers\` in `%APPDATA%\Rondell` (`paths::user_files`). To use your own build every day, copy `target\release\rondell.exe` to a folder of its own and start it there.
- The **root** is the folder that holds `Rondell.defaults.json`: the exe's own folder, or the repository of an exe in `target\{release,fast,debug}` (`pure::root_candidates`). No other folder above the exe counts.
- Both kinds use `%LOCALAPPDATA%\Rondell` (`paths::local_dir`) for the log, `WebView2\`, the models with their runtime, file search's index, the values that Set a value keeps (`paths::kept_file`) and how often apps were opened (`paths::launcher_file`). Test builds have notes, window places and an Antigravity CLI folder of their own there. `cargo test` uses a folder in `%TEMP%` instead.

### The Rust tests
- Keep the repository outside `%TEMP%`: five tests need files in no temporary folder, which notes and file search treat in their own way.
- `cargo test` runs them all. `src/qsguard.rs`, `src/core/launcher/rank.rs`, `src/core/files/rank.rs` and `src/core/files/query.rs` also build alone, on any system: `rustc --edition 2021 --test src/qsguard.rs`.
- The tests marked `#[ignore]` show windows, use real devices or need a file. The comment above each one says what it needs.
- The `*_shots` tests in `src/app.rs` draw the ring, the prompt bar and the other windows into PNGs: `RONDELL_SHOTS=<folder> cargo test volume_shots -- --ignored`. `shadow_shots` in `src/comp.rs` reads `GLASS_SHOTS_DIR` instead.

### The Node tests
- They load the real pages, Settings and the chat panel, in Chromium. The pages talk to a mock host (`settings/mock.js`) in place of the app.
- `node tests/run.js [name …] [-j N]` runs them 8 at a time, slowest first. Logs: `tests/out/logs/`. One file alone: `node tests/<name>.test.js [folder for its pictures]`; the pictures go to `tests/out/` by default.
- A file that fails among the others runs once more alone. When it passes then, it counts as flaky, not as failed: the run names it, and `tests/out/flaky.log` keeps a line. After more than three failures nothing runs again.
- `tests/lib/` has the shared helpers: `wait.js` (wait for a condition or for the page's clock), `browser.js`, `animation.js`, `settings-page.js`, `ring-drag.js` and others. Wait for a condition (`until`, `poll`, `settled`), not for a time. Guard against runaway time with `growth.js` (the cost of a large input over a small one's), not with a limit in ms.
- `PLAYWRIGHT` names another copy of Playwright, `CHROMIUM` another browser. Don't use the `msedge` channel: each headless Edge page leaks drawing handles in Explorer.
- `tests/tokens.test.js`, `tests/tokens-answer.test.js` and `tests/tokens-native.test.js` fail on a colour that is no token ([design-core](design-core.md)). `tests/settings-scripts.test.js` fails on a top-level name that two Settings scripts declare.
- `tests/agent-eval.js` and `tests/openui-eval.js` ask real models and need your own key. `tests/run.js` leaves them out.

### Measuring
- `RONDELL_PERF=1` when Rondell starts: `src/perf.rs` counts wake-ups and times the busy parts, and writes a line per counter to `rondell.log` once a second. Without it each call is one relaxed load.
- `RONDELL_GLASS_OFF` (a list with commas; test builds only) leaves out layers of the glass, to see what each one costs: `backdrop`, `tint`, `sat`, `sheen`, `rim`, `border`, `shadow`, `bend`.
- `RONDELL_NOBLUR=1` or `windows10` (test builds only) shows the surfaces as on a PC without blur ([native-ui](native-ui.md)).

### Generated files
- `settings/icons.js` ← `tools/icons.js`, from the `iconoir` npm package: `npm pack iconoir@7.12.1`, unpack it, `node tools/icons.js package`. `tools/icon-renames.json` gives old pill icons their new name.
- `settings/icons-lucide.js`, `settings/icons-tabler.js`, `settings/icons-brands.js` ← `tools/icon-libs.js`, whose first lines name the pinned packages. A brand icon with a licence of its own is left out.
- `src/core/launcher/winsettings.json` ← `node tools/winsettings.js`, from PowerToys' list of Windows settings pages (MIT).
- `assets/sounds/Open.wav`, `assets/sounds/Choose.wav`, `assets/sounds/Done.wav`, `assets/sounds/Error.wav` ← `node tools/sounds.js`. A second run writes the same bytes.
- The hover sounds `assets/sounds/Click.wav`, `assets/sounds/Clink.wav`, `assets/sounds/Deep.wav`, `assets/sounds/Klonk.wav`, `assets/sounds/Tick.wav` and `assets/sounds/Tock.wav` have no script: they were made for Rondell and are under its licence.
- `vendor/lingua/` ← `cargo run --release --manifest-path tools/lingua-models/Cargo.toml`: the language detector's models, cut to the 1- to 3-grams its low-accuracy mode reads (about 11 MB for 21 languages instead of 115 MB). `[patch.crates-io]` in `Cargo.toml` puts them in place of the full ones.
- `settings/sky.jpg` ← `tools/sky.js`, from `settings/bg.jpg`; the logo files and icons in `assets/` ← `tools/brand.js`; `src/core/answers/openui-prompt.txt` ← `tools/openui-prompt.js`.
- A new language for the detector goes in four places: `tools/lingua-models` (its `Cargo.toml` and `LANGUAGES`), the lingua lines of `Cargo.toml`, `LANGUAGES` in `src/core/route/mod.rs`, and `LANGUAGES` in `settings/base.js`. A Rust test compares the last two.

### Dependencies and licences
- `cargo deny check` allows permissive licences only, for the crates of the Windows build. The exceptions in `deny.toml` each say why. An advisory that doesn't touch Rondell is listed there with its reason.
- `assets/Rondell.notices.txt` holds the licence texts: Rondell's own, the llama.cpp runtime, the models Rondell downloads, and what is built into `rondell.exe`. It is kept by hand: add an entry with every new dependency. `cargo tree -e normal --target x86_64-pc-windows-msvc` lists what ships.

## Rules
- **N5** Never edit `settings/icons*.js`, `winsettings.json` or `vendor/lingua` by hand. Run their generator again.
- **N6** A test build never touches the Startup folder, the `rondell://` link, or an installed Rondell's settings, icons, answers, notes, window places and pinned clipboard copies. `paths::is_install` guards them. It shares the rest of `%LOCALAPPDATA%\Rondell`.
- **N67** Never commit git's conflict markers. `tools/check-docs.js` fails on them.
- **N102** Uninstall never deletes `%APPDATA%\Rondell` (settings, answers, icons), the notes, or a models folder the user chose. It asks before it deletes the downloads, and then only what `update::uninstall_deletes` lists. Without asking it deletes `paths::antigravity_dir`, which holds nothing the user made, only the program's copies of chats that a crash may have left.
- **T3** The root is only the exe's own folder, or the folder above `target\{release,fast,debug}`. An exe in any other layout keeps its files beside itself.
- **T4** Some Node tests, run alone without Playwright, print "playwright not found" and exit 0. Only `tests/run.js` counts that as a failure.
- **T56** A Rust test shares the PC with whoever runs it. It loads no keyboard layout (that changes the whole session; use `tests/fixtures/keyboard-layouts.json`), reads no real keyboard or clipboard, registers no hotkey and takes no focus. It limits its own work by CPU time (`win::thread_cpu`), not by the clock, and a slow search by one of known size (`pattern::slow_search`). A fake server that closes after its reply says `Connection: close`. A test that must break this is `#[ignore]`d.
- **B1** lingua and its models are pinned (`=1.8.0`, `=1.3.0`), so `cargo update` can't step past the patch in `vendor/lingua`.

## Related
- [architecture](architecture.md) — start, updates, the data folders
- [releasing](releasing.md) — the installer, and how a version gets published
- [settings-and-store](settings-and-store.md) — `Rondell.defaults.json` and the page's own copy of it
- [models-and-providers](models-and-providers.md) — `assets/Rondell.models.json` and the runtime
