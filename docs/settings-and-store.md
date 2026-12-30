# Settings and store

One JSON file holds everything the user configures. `Rondell.defaults.json` (in git) is the stock behaviour; `%APPDATA%\Rondell\Rondell.settings.json` is the user's copy (a test build keeps its own in the repository root, git-ignored). `src/store.rs` alone reads, migrates, normalizes and writes it. The Settings page keeps its own normalization in `state.js`, which must agree with `store.rs`.

## Key files
- `Rondell.defaults.json` — the stock settings, read-only; must reproduce the stock behaviour
- `src/store.rs` — `init`, `snapshot`, `defaults`, `error`, `reload`, `save_page`, `update`, `set_pinned` (`panel.pinned`, `notes.pinned`), `write_atomic`, `normalize`, `truthy`, migrations
- `src/settings.rs` — page ops `load`, `save`, `keyValue`, `export`, `import`; `loaded()` payload; DPAPI (`protect` / `unprotect`); `env_names`, `listed_env_value`, `env_value`; `strip_keys`, `strip_import`
- `src/paths.rs` — `root`, `settings_file` (`user_files`), `is_install`, `startup_dir`, `kept_file`
- `src/core/tray.rs` — Start with Windows (`Rondell.lnk`), tray toggle
- `settings/state.js` — `FALLBACK_DEFAULTS`, `normalize`, `normPill` / `normRing` / `normRule` / `normSteps`, `savePayload`, `doSave`, `onSaved`, `exportSettings`, `onImported`, `IMPORT_PARTS`
- `settings/shell.js` — `takeOutside`, `resetDefaults`; `settings/sections.js` — `systemPage`, `backupPage`, `migrateJev`
- `src/stock_1_0_1.json` — 1.0.1's stock rings, frozen: `shipped`, and `saved` as its Settings page wrote them (`sound.open` and `choose` added, the rings in rule order). `tests/stock-rings.test.js` checks `saved` against `tests/fixtures/settings-1.0.1.json`; `tests/lib/stock-rings.js` `withOldRings(s)` and `oldStock()` give them to tests that edit a pill of theirs; the current rings are run by `core/engine` `the_stock_*` and drawn by that test
- `tests/settings-host.test.js` — checks `FALLBACK_DEFAULTS` equals `Rondell.defaults.json`; most page tests load the defaults file

## How it works

### Files
- Reads work from any thread; writes run on the UI thread. Every change is announced in-process.
- `Rondell.defaults.json` is built into the exe (`assets::DEFAULTS_JSON`, `build.rs`): `store::init` parses it, never a file beside the exe, so an edit needs a rebuild. Every section a settings file lacks comes from it.
- The settings file is read leniently (`pure::lenient_json` tries after strict JSON fails: comments, trailing commas, raw tabs and stray backslashes in strings; `truthy` reads `1` / `0` / `"0"` / `""` as booleans), as UTF-8 with or without a BOM.
- Where: `paths::user_files` puts the installed build's file in `%APPDATA%\Rondell` (made at first use) and a test build's (`is_install` false, and `cargo test`) in the root, so a test build never reads or writes the user's.
- First run: with no settings file, the defaults run. The file is written at the first change.
- Stock rings (a fresh install; `FALLBACK_DEFAULTS` in `state.js` is equal):
  - `text` "Text selected": Search, Translate, Change case, Clean up, Note, AI (opens the sub ring `ai`)
  - `ai` "AI", a sub ring: Spelling, Improve, Ask, Reply. The AI pills wait in a folder, so a ring without a key works
  - `nothing` "Nothing selected" (icons only): Prev, Next, Play / Pause, Ask (an answer in the chat panel, web on), Chat panel (toggle), Find files, Programs (opens the sub ring), Notes
  - `files` "File selected": Copy path, Copy name (both `{selection}`: it has folders, `{files}` doesn't), Rename, To JPG, Note, Summarize, Ask
  - `programs` "Programs", a sub ring (a row of icons, gap 24): File Explorer, Browser (google.com in the default browser), Notepad, Calculator
  - rules `rule_files`, `rule_text`, `rule_nothing`
- Each stock ring has its own look (Spring, 740 ms), pick and sound. The ids are fixed: the welcome window's practice copies them. `models` is empty: the stock AI steps name the presets `fast` and `strong`, which exist once a provider is added ([models-and-providers](models-and-providers.md)).
- Welcome window (`onboarded`): `false` in the defaults (a fresh install hasn't seen it); a settings file without the key reads `true`, so only a PC with no settings file starts at `false`. An unreadable file runs the defaults too, so the window opens only while `store::error()` is `None`. Reset to defaults and Import keep this PC's value (`resetDefaults`, `onImported`). `Core::started` reads it (`pure::welcome_opens`, [settings-window](settings-window.md) → Welcome window); its Done, × or Alt+F4 saves `true`.
- An unreadable file (not UTF-8, bad JSON, not an object) is never replaced: `store::error()` holds why, the defaults run, the HUD says "Settings not loaded: … • Using defaults", the Settings page shows the error with Try again, and `save_page` / `update` refuse ("Settings weren't saved: the file couldn't be read"). `store::reload()` (Settings loading, Try again) reads it again; a fixed file takes over.
- Writes (`write_atomic`): `<file>.tmp` written in full and `sync_all`'d, then renamed over the file; a failed write removes the `.tmp`.
- Who writes: the Settings page's save (`store::save_page`), the chat panel's and notes panel's pins (`set_pinned` → `panel.pinned`, `notes.pinned`), and the tray's Start with Windows (`store::update` setting `startup`). Anything else is a bug.

### Store flow
`init` → `prepare` (migrate, then `normalize`) → `State {current, defaults, error}`. `snapshot() -> Arc<Value>` is always normalized. `commit` writes the file, swaps `current` and posts `CoreMsg::SettingsChanged{by_page}`. The core then runs `hook::apply`, `files::sync`, `tray::sync`, `App::panel_restyle` and `App::set_theme`, and reloads an open Settings page unless `by_page` (the page saved it itself). `reload()` posts `SettingsChanged{by_page: true}` when the file differed.

### What `store::normalize` makes valid
Every top-level section missing or of another type comes from the defaults; objects get the defaults' missing keys all the way down (lists stay as they are). Then:
- `version` = 5; `tap` removed; no `rings` array → `rings` and `rules` from the defaults. An existing file is never given the stock rings otherwise (`store.rs` test `missing_sections_come_from_the_defaults`).
- `startup` and `hideCursor` are booleans (missing = off); `onboarded` a boolean read before the defaults fill it in (missing = `true`, else `truthy`; `state.js` `normalize` the same); `keepPasted` and `reduceMotion` true only when `true`; `fullScreenAside` false only when `false`; `appearance` one of `system`/`light`/`dark`, else `system` (`state.js` the same); `sounds` `{done, error}`, each true only when `true`.
- `holdMs` (`hold_ms`): the nearest of 250–1000 in steps of 50 (a tie: the longer), a non-number 300; `state.js` `nearestMs` reads it the same.
- `appearance` is also in `FALLBACK_DEFAULTS`, `Rondell.defaults.json` and `state.js` `IMPORT_PARTS` (an import part, "system settings").
- `copyWaitMs` (`copy_wait_ms`): the nearest of 0–1000 in steps of 100, a non-number 0.
- `noticeMs`: the nearest of `NOTICE_MS` (800, 1100, 3000: Short, Normal, Long; 1100 is the stock short notice; a tie: the longer), a non-number 1100. `notice_ms(settings, own)` is a notice's time: a short one (own ≤ 1100) lasts `noticeMs`, a longer one (errors, warnings) `max(own, noticeMs)`; `App::hud` and the `hud` command apply it, never `ask`'s wait, a recording, motion or the volume overlay.
- A ring's `off` stays only when `true` (`store.rs` `normalize`, `normRing`).
- `ringLook` and each ring's `look`: `middle` ∈ roomy / medium / snug, else roomy (`ring_middle`; a ring's own bad value too, not the global's); `magnet`, `iconBg`, `hoverName` off only when `false`, `magnetIcons` on only if `true`, `hoverEdge` a number as `pure::hover_edge` reads it, else 1 (`ring_hover`).
  - A row's or column's `distance` (unused there) becomes the gap keeping the line's length (`distance_to_gap` = `state.js` `distanceToGap`, `tests/fixtures/even-gap.json`): gap + 2 × distance / (n − 1) for its n slotted pills, rounded, 4–40, then distance 0; under 2 pills, and `ringLook` (after the rings took its fields), distance 0 only; idempotent: in `normalize`
  - Edit ring's Row or Column sets distance 0 (`look.js`), so a hidden one never becomes gap. `ringLook`: an old `speed` becomes `ms` (`pure::speed_ms`); the old `opacity` / `blur` (changed from 60 / 30) move into `theme.acrylic.pillTint` / `blur`, and `theme.name` becomes acrylic, when there is no `theme`.
- A look's place (`ring_spot` = `rings.js` `normRingLook`, `tests/fixtures/ring-spot.json`; read by `pure::fixed_spot`): `position` only exactly `fixed` (else gone: at the cursor), `spot` `{x, y}` each 0–1 to 4 decimals, gone unless both are numbers; both kept whatever the formation. No default: missing = at the cursor.
- `panel`: `pinned` true unless turned off; `favicons` true unless `false`; `keepReady` only `true` is on; `view` ∈ minimal / simple / advanced; `theme` ∈ system / light / dark; `textSize` ∈ s / m / l / xl; `font` trimmed text, ≤ 100 chars, no control chars (`pure::font_name_ok`), else Geist (installed or not is `fonts::valid`'s); `mode` ∈ right / cursor; `keepDays` a non-negative integer (default 90; 0 keeps forever);
  - `continueMin` (`continue_min`) the nearest of 15 / 60 / 240 / 1440, a non-number 60; `titlePrompt` non-empty text else the defaults'.
- `theme.name` ∈ clear / acrylic / liquid / flat, else clear (the default); each look's `pillsInherit` is true only when `true` (default false); the theme root's `pillColor` / `hoverColor` (global and each look's) only a `#rrggbb`, lower-cased, else gone (Auto; not in the defaults), in `norm_theme` and `normTheme`. A model's `provider` that `provider::known` rejects becomes `anthropic`.
  - `providers.local.baseUrl` is only `http(s)://127.0.0.1…` (`pure::local_base`), else Ollama's address. `builtin.modelsDir` a string (`""` = default folder); `builtin.off` the switched-off models' ids, non-empty strings, each once; `builtin.unload` ∈ soon / normal / late (else normal).
- `files`: `on` and `images` true only when `true`; `roots` and `exclude` trimmed non-empty strings, `roots` only local ones (`local_root`: no share, `\\?\` / `\\.\` device path or mapped network drive; a missing or removable drive stays), so an imported file can't point File search at a share; `battery` ∈ pause / light / full (else light) (`state.js` `normalize` rebuilds `files` from these keys, so a new one goes there too).
- `buildWith` ∈ `google` / `antigravity` / `""` (else `""`: the Google key if there is one, else the Antigravity CLI): what builds a described pill.
- `voice`: `device` a trimmed non-empty string (else `default`); `hold`, `chat`, `notes` true only when `true`.
- `media`: `player` via `pure::media_player`; `volumeLook` ∈ card / round / bar (default card; the old stock round becomes card once, `levelLine`); `volumeSound` a ring sound; `overlayMs` (`overlay_ms`) the nearest of 500–5000 in steps of 100, a non-number 900.
- `ringSound`, `ringPick` and each ring's own `look`, `sound`, `hideCursor`, `pick`: invalid values become the global's (the template), field by field (`ring_sound`, `ring_events` for `open` / `choose`, `ring_pick`, `pure::RingLook`, `pure::RingPick` limits); `sub_picks_from_parents` moves a folder's hover settings onto the sub ring it opens.
- `languages`: ISO 639-1 codes (`pure::language_codes`); none = Windows' own.
- `apiKeys` (`named_keys`, one rule with `state.js` `normalize`: `tests/fixtures/key-shapes.json` "storeRule", T45): `{name, host, key}` each; the name lowercase, each run outside `a-z 0-9 _` one `_`, trimmed of `_`, cut to 32; an entry whose name is empty, starts with a digit, is a provider's id (`provider::known` or `typesafe`) or came before is dropped; the host lowercase without scheme, path, query and port; `key` as it is; other fields dropped.
- Every step of every pill gets an `id` (`step_ids`): `s` + a number, unique in the pill.
- Pills, steps and rules otherwise stay as written; the engine reads them tolerantly and the page normalizes them.

### Migrations (`prepare`, in memory; the file is rewritten at the next change)
`migrate_jev` (Jev checks kept in a list of their own move into the pills that ran them; hotkey checks that opened a ring become rules; instant yes/no answers become a Jev step in mode `answer` before the answer step), `migrate_answer` (after `migrate_ask_ai`: an answer step becomes an Ask AI with `panel: true`; twinned with `migrateAnswer`, N35), `migrate_outcomes` (last, library pills too; only a file with `version` missing or below 3: lane outcomes become Stop and Show a message steps; twinned with `migrateOutcomes`, N35, [steps](steps.md)), `migrate_keys` (first; only a file below version 4: hotkeys and Press keys steps, the library's too, recorded by US symbol take the key's scan code name, `!;` → `!sc027`, `pure::sc_hotkey` / `sc_send`; twinned with `migrateKeys`, which an import runs on a file below 4; `tests/fixtures/symbol-keys.json`, [hotkeys-and-gestures](hotkeys-and-gestures.md)), 
`migrate_steps` (last and history steps become panel steps; spelling steps become ai + paste (`panel: false`); download steps become a run step starting yt-dlp), `step_ids`, `migrate_boxes` (a Render element on `{box}` takes its Find on screen's fields), `migrate_percents` (an If threshold ≤ 1 on an Ask Jev check's `confidence` becomes a percent, ×100). The page runs the same migrations (`migrateJev` in `settings/sections.js`, `normSteps` and `migratePercents` in `state.js`), except that its `oldStep` makes a download step an unfilled run step. A malformed ring or pill is skipped, not the rest.

#### The stock rings of 1.0.1 (`upgrade_rings`)
1.0.1 and 1.0.2 were closed versions from before this repository, whose own numbers start at 1.0.0.

- Runs before every other migration, on the rings as the file has them, and only for a file with `version` exactly 4: the only version these rings shipped in. Rust only; the page has no twin.
- `src/stock_1_0_1.json` freezes them in two shapes, `shipped` and `saved` (what the 1.0.1 page writes). Of `text`, `nothing`, `files` and `programs`, a ring equal to one of the two, value for value, becomes today's. Never match looser (by pill id, ignoring a field): a wrong match overwrites the user's work, a missed one only leaves an old ring.
- With an AI model set up, `text` and `files` keep their pills (they work for this user) and take only today's `look`. Set up = `models` in the file is a non-empty list, the condition under which the engine's `step_model` never says "Add an AI provider in Settings". A key without a model, or an environment variable the page hasn't made models from yet, doesn't count.
- The ring `ai` is added right after an upgraded `text`; when a ring has that id already, `text` stays as it is. Rules, library, keys, ring order and deleted rings are never touched.
- An imported file or export of 1.0.1 keeps the rings it holds: the user chose that file. The page's merge saves it as version 5, so no later start replaces them either (`tests/settings-import.test.js`).
- No copy of the file is kept before a migration. Going back to 1.0.1 works: it reads today's rings and writes version 4; they equal no frozen shape.
- Tests: `store.rs` `a_changed_stock_ring_stays_as_it_is` (every single edit of every ring) and its neighbours, on `tests/fixtures/settings-1.0.1.json`, a settings file 1.0.1 wrote.

### Adding a setting
1. Default in `Rondell.defaults.json`, or define "missing = off" in `normalize` (as `startup`, `hideCursor`).
2. Normalize it in `state.js` (`normalize`; a pill field in `normPill`, a ring field in `normRing`, a rule field in `normRule`).
3. If Rust reads the value directly, make it valid in `store::normalize` too (and add a migration for an old shape).
4. Keep it in the save payload. `savePayload()` clones `S.settings`, re-normalizes each pill's steps and rebuilds every rule from an explicit field list (`id`, `when`, `values`, `pattern`, `kind`, `types`, `question`/`sure`/`criteria`/`model`, `ring`, `apps`): a new rule field must be added there or it is lost on save.
5. Update the page's copy of the defaults (`FALLBACK_DEFAULTS` in `state.js`); `tests/settings-host.test.js` (not `system.test.js`) compares it with `Rondell.defaults.json`. The mock host (answers when there is no `window.ipc`) needs a reply for any new op.
6. Old files must keep working: migrate, never break. Add a migration in both `store.rs` and `state.js` when a shape changes, with a test.
7. Document it in the [manual](manual.md) → Settings and in the subsystem's doc.

### Top-level keys and who documents them
| Key | What | Doc |
| :--- | :--- | :--- |
| `version` | always 5 (below 3 or missing: lane outcomes still to migrate; below 4: symbol keys; exactly 4: unchanged stock rings of 1.0.1, `upgrade_rings`) | — |
| `providers`, `models` | service keys and addresses; the user's model list | [models-and-providers](models-and-providers.md) |
| `apiKeys` | named keys for API calls' `{key.<name>}` | [models-and-providers](models-and-providers.md), [data-flow](data-flow.md) |
| `rings`, `rules` | rings with their pills (a pill's `hotkey`, `gesture`, `abbrev`: [hotkeys-and-gestures](hotkeys-and-gestures.md)); rules that pick a ring | [rings-and-pills](rings-and-pills.md), [ring-editor](ring-editor.md), [pill-editor](pill-editor.md), [steps](steps.md) |
| `ringLook`, `ringSound`, `ringPick`, `hideCursor` | global templates a new ring copies; each ring has its own copy | [rings-and-pills](rings-and-pills.md), [native-ui](native-ui.md) |
| `hotkeys`, `gesture`, `excludedApps` | the Global keys and gesture (`rings[].shared: false` leaves a ring out); apps where hotkeys pass through | [hotkeys-and-gestures](hotkeys-and-gestures.md) |
| `holdMs` | a press shorter than this is a tap (default 300; Shortcuts → Global → Hold time) | [hotkeys-and-gestures](hotkeys-and-gestures.md) |
| `copyWaitMs` | slow apps' extra copy time, added to the late-text window and a pill hotkey's wait (default 0; Shortcuts → Global → Copy wait) | [hotkeys-and-gestures](hotkeys-and-gestures.md) |
| `theme`, `pillColors` | glass theme numbers (Global); pill colour per model family | [design-core](design-core.md), [native-ui](native-ui.md) |
| `looks`, a ring's / pill's `lookId` | named looks (none by default); Named looks below | [native-ui](native-ui.md) |
| `panel` | chat panel: mode (`last` default, `right`, `cursor`; else `last`), monitor, view, theme, text size, `font`, `keepDays`, `continueMin` (Continue chats, default 60), `pinned`, `favicons` (Source icons, default true), `keepReady` (Keep ready, default false), `titlePrompt` | [answer-panel](answer-panel.md), [answer-history](answer-history.md) |
| `notes` | notes panel: `pinned` (true only), `place` (`last` default, `cursor`; else `last`; `normalize` in store.rs and state.js) | [notes](notes.md) |
| `media` | default player, volume step, look, sound, `overlayMs` (how long the volume overlay stays, default 900; Settings → Media → Overlay time) | [media](media.md) |
| `builtin`, `languages` | built-in models folder, the models switched off, `unload` (Free memory: how soon idle chat and embedding servers stop, default normal); the user's languages (routing and file search) | [models-and-providers](models-and-providers.md) |
| `voice` | voice input: microphone (`default`, `communications` or a device id), hold to record, listen when chat / a note opens | [models-and-providers](models-and-providers.md) |
| `files` | file search: `on`, `images` (Index images; nothing reads it yet, its switch hidden), `roots`, `exclude`, `battery` (On battery: Pause, Light = reading only, the default, Full speed), `preview` (Find files opens with its preview panel; on unless false) | [file-index](file-index.md), [find-files](find-files.md) |
| `startup` | Start with Windows | this file |
| `onboarded` | the welcome window was finished or closed (the first-run rule is under Files) | this file |
| `fullScreenAside` | keys, gestures and rings leave a full-screen app in front alone (default on; Settings → System) | [hotkeys-and-gestures](hotkeys-and-gestures.md) |
| `keepPasted` | a pasted result stays on the clipboard (default off; Settings → System) | [hotkeys-and-gestures](hotkeys-and-gestures.md) |
| `appearance` | the Settings window's light or dark: `system` (default, Windows' app mode) / `light` / `dark`; `pure::settings_mode`; [settings-window](settings-window.md) | [native-ui](native-ui.md) |
| `rustyfilesLook` | the copy of RustyFiles' store follows its look (on unless `false`; Settings → Theme → Follow RustyFiles); no effect in any other copy | [native-ui](native-ui.md) |
| `reduceMotion` | reduced motion app-wide; only this switch decides, Windows' Animation effects does not (Settings → System → Reduce motion; off by default). Native shapes read `store::reduced_motion()`  as each shows; the chat and notes pages get it as `html.calm` (`App::panel_restyle`) | [native-ui](native-ui.md), [answer-panel](answer-panel.md), [notes](notes.md) |
| `noticeMs` | how long the status pill's notices stay (default 1100; Settings → System → Messages stay) | [native-ui](native-ui.md) |
| `sounds` | `{done, error}`: a sound as an action finishes without an error, or stops with one (both off; Settings → System → Done sound, Error sound) | [architecture](architecture.md) |
| `library` | `{pills, rings}` kept out of every ring (a ring with its `rules`); a pill may have a `hotkey`, which runs it (`hook::build`); `store::normalize` fills it from the defaults and readies `pills` as rings' (step ids, Ifs, Clipboard's `show`, a dial's key off), the rest as written; the page's `normalize` moves a full ring's pill with no slot, not the tap, no shortcut and not a folder pill into `library.pills` (out of reach; Rust has no twin, the next save writes it) | [ring-editor](ring-editor.md) |

Runtime state that is not in the settings file: Set a value's kept values live in `%LOCALAPPDATA%\Rondell\kept.json` (`paths::kept_file`; engine `kept.rs`) so an export or a shared pill never carries them; the Find files bar's launch counts in `%LOCALAPPDATA%\Rondell\launcher.json`.

### Named looks (`looks`, `lookId`)
- `looks`: `[{id, name, theme}]`; `theme` is shaped as the global `theme` (Global). Normalized alike by `store.rs` `normalize` (`norm_theme`, missing values from the defaults' theme) and `state.js` `normalize` (`normLooks` in `rings.js`): an id (not `global`), each once; a name trimmed to 28 characters, else `Look`. A ring's `lookId` naming no look goes (Global); a pill's too, but `global` stays. `normRing` / `normPill` copy `lookId` (T5).
- Which look a pill wears: `pure::look_id` = `rings.js` `lookOf` (`tests/fixtures/look-resolve.json`): the pill's (`global`: Global), else its ring's, else Global; an unknown id (deleted, or a shared pill from another PC) is unset.
- Native: `rings::ring_command` adds `glass` (the look's theme; none for Global) to the command (the ring's: its back arrow, a sphere's caption) and to each item; `show_ring` puts it on with `Comp::wear` (the `Shape` keeps it: `tint_of` for the hover's rest, a prompt bar the pill becomes, restyles).
  - Its status pill (`Status.pill`) keeps it only for that pill's notices (the engine's `hud` names its `pill`): any other, or `find_open` making it the Find files bar, puts it back on Global (`status_for`, `Comp::unwear`). `set_theme` re-resolves a worn bar or status pill by pill id (`rings::pill_glass`), so a look's edits reach it. Chat panel, notes and bars opened otherwise wear Global.
- Settings: Theme's inspector starts with **Look** (`themeLook`: Global or a named look; everything below edits it, the preview wears it); its footer **New look…** copies the look shown as "Look N" (the next free number) and focuses its **Name** row; **Used by** counts rings and actions; **Delete look** (confirm) puts users back on Global or their ring's.
  - Edit ring and the pill editor have a **Look** row (`lookPicker`: a pill's **Ring’s**, Global, the looks; footer **Edit looks…** opens Theme on it via `editLooks`). The Rings page's ring wears its look, a pill with its own wears that (`ringGlass` on `.ring-stage` / the pill). `tests/settings-looks.test.js`.

### Start with Windows (`startup`)
`tray::sync(settings, paused)` runs on every `SettingsChanged` and at startup. In an installed build only (`paths::is_install()`), a `startup` worker (one at a time, only the newest request acts) calls `sync_link`: it keeps `Rondell.lnk` in the user's Startup folder (`paths::startup_dir`) pointing at the exe with the root as working directory, written only when missing or pointing elsewhere, and deletes it when `startup` is off. The tray item is a toggle through `store::update`. Tray menu: Settings… (also the double-click), History, Last answer, Start with Windows, Pause hotkeys (`Core::set_paused`: suspends every ring and pill hotkey, the icon greys), file search's progress and Pause (while it is on), Keep awake's line and Stop (while a System step keeps the PC awake), Restart, Exit. Settings → System shows the same switch (`systemPage`).

### Export, import, reset (Settings → Backup)
- **Export…** (`exportSettings`): sends `savePayload()` with every `providers.*.key` emptied and `plainKey` removed; `settings.rs` strips again (`strip_export`: a Note's `noteTitle` (N71), and by `strip_keys` also every `apiKeys[].key`, name and host kept, API-call secrets (T44) and key-shaped values (T45) in every step of rings' pills, library pills and library rings' pills; the page blanks the same lists), opens the Save dialog on a thread of its own (default name "Rondell settings.json"; one dialog at a time) and writes pretty JSON. Reply `exported`.
- **Import…** (`op: import`): the Open dialog, then the file is read (strict JSON), keys and `builtin` stripped (`strip_import`: a file's models folder, a share, would get this PC's sign-in and load what it holds), and `imported` carries it; the page's merge keeps `builtin` from here too. The page then:
  - requires `rings`, `models`, `hotkeys` or `providers`, and lists what it replaces (`IMPORT_PARTS` names every section a file may set; any other key is ignored, and `builtin`, `onboarded`, `version` stay this PC's)
  - reviews every pill it brings (rings, `library.pills`, `library.rings`: `importPills`) for steps that act on the computer and where keys would come from (`riskNotes`, `needKeyNotes`)
  - lists a new pill's hotkey, gesture, `abbrev` or `dontAskFiles` (`autoRunNotes`), File search turned on, added folders and left-out network folders (`filesNotes`; only drive paths are kept, `localRoot`)
  - asks first, then merges
- A file with a field that has its own `toString` (`ownsToString`), nesting past `SHARE_DEPTH`, settings `importedSettings` can't make, a step whose `type` isn't text (`oddSteps`) or a review that throws (`reviewImport`) is refused with the no-settings toast, as a paste is. A new pill over `SHARE_STEPS_MAX` gets its own toast.
  - A step already here says only a line it doesn't have here (`knownRisks`). A paste too: a kept Set a pill staying here reads says so (`keptNotes`), as kept values are every pill's.
- Import's merge: what the file leaves out stays (a file with only `hotkeys` keeps rings, models and services); providers keep the keys saved here, and a `paste` source never travels (its source stays as it is). The merge goes through `normalize` and the normal save.
- **Reset to defaults** (`resetDefaults`): confirm, then `normalize` of the defaults with `providers` kept, saved like any edit.
- **Import chats…** and the Chats row: [answer-history](answer-history.md). The Backup page is one list: Settings file, Chats, Reset.
- **System page**: Start with Windows, Your languages (the checked list; "Same as Windows" clears it), Excluded apps (`excludedApps`), Step aside in full screen (`fullScreenAside`), Keep result on clipboard (`keepPasted`), Appearance (`appearance`), Messages stay (`noticeMs`), Reduce motion (`reduceMotion`), Done sound and Error sound (`sounds`), Welcome (`.wl-again`).

### Saving from the page
`touch()` waits 400 ms, then `doSave` posts `{op: 'save', settings}`; `store::save_page` normalizes and commits and replies `saved` with the newly encrypted keys. A ring or pill being edited holds its rings and rules edits until Save ([settings-window](settings-window.md) → Places). Closing the window saves a pending edit first (`flushSave`; Alt+F4 and the page going away keep a place's edits, a click on × asks); if that save failed the window stays and shows "Couldn't save" ([share-review](share-review.md)). Edits made elsewhere while Settings is open arrive as a fresh `loaded`; `takeOutside` takes each changed section unless this page changed it too.

### API keys
- Per provider in `providers.<id>`: `keySource` (`env`, `paste` or `none`), `env` (a variable name) and `key`. Defaults: `anthropic` reads `ANTHROPIC_API_KEY`, `typesafe` reads `TYPESAFE_API_KEY`; the others are set in Settings.
- `paste`: the page sends `plainKey` once; `store::save_page` encrypts it with DPAPI (`CryptProtectData`, current user, base64) into `key` and never writes `plainKey`. An empty pasted key keeps the saved one unless `removeKey` is set. A provider whose source is not `paste` keeps no key in the file. The reply `saved.keys` returns the new ciphertext.
- Named keys (`apiKeys`): the same by entry; a `plainKey` is encrypted into `key`, an entry without one keeps its blob (an empty one the saved entry's of its name and host, `protect_named`), a removed entry is just absent; `saved.apiKeys` = `{name: blob}` for the entries encrypted. The page never asks for a named key's value.
- `env`: `listed_env_value` reads a variable only if `env_names()` lists it (a process, `HKCU\Environment` or system-environment name containing KEY, TOKEN or SECRET). Lookup order in `env_value`: process, then `HKCU\Environment`, then the system environment. The page asks for a key value only with the `keyValue` op.
- Keys are never logged, exported or sent anywhere except their provider or, for a named key, its own host (N84). A request learns its key in one of three places: `provider::endpoint` for a model, `jev::key` for Jev, `provider::named_key` for an API call.

## Rules
- **N7** Only `store.rs` writes the settings file, atomically through `write_atomic`. Callers use `save_page`, `update` or `set_pinned`; an unreadable file is never written over (`store::error()` blocks every write until it is fixed).
- **N8** `Rondell.defaults.json` must reproduce the stock behaviour, and `FALLBACK_DEFAULTS` in `state.js` must equal it. `tests/settings-host.test.js` compares them.
- Never export, log or send an API key anywhere except to its provider. `strip_keys` and `exportSettings` empty `key`; `plainKey` never reaches the disk.
- **T5** `normPill`, `normRing` and `normRule` copy only listed fields, and `savePayload` rebuilds each rule from a field list. A new pill, ring or rule field missing there is dropped on load or lost on save.
- **T6** `store::normalize` and `state.js` `normalize` are two implementations of one contract. Change both, or Rust and the page disagree on the same file; migrate old shapes in both, never break an old file.
- **B2** Migrations run in memory in `prepare` and reach disk only with the next change. Migrated settings are not written at startup.

## Related
- [architecture](architecture.md) — `SettingsChanged`, threads, `reply_later`
- [build-and-test](build-and-test.md) — the app folder (root), where the files sit, tests
- [settings-window](settings-window.md) — the Settings window's look and pages
- [models-and-providers](models-and-providers.md) — provider rules and key use
