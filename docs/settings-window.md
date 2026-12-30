# Settings window

A native shell (`settings.rs`) around a WebView2 page (`settings/`). The shell lives on the UI thread; the page talks to Rust only through `window.ipc.postMessage` (in) and `window.settingsHost({op, …})` (out).

## Key files
- `src/settings.rs` — `Settings` (window, placement, close, page ops), `PAGE: Kind` (scheme `settings`, CSP), `loaded()` payload, file dialogs, DPAPI key helpers
- `src/panel.rs` — `Panel`: the WebView2 host shared with the chat panel (custom protocol, IPC origin check, navigation guard, `--disable-gpu`, `drop_chord_keys`: a held hotkey's trigger key skips the page)
- `settings/index.html` — the shell markup (`#app`, `.side`, `#nav`, `#view`, `#closeBtn`, `#layer`, `#toasts`) and its own CSP
- `settings/*.js` — the page's scripts in load order, one global scope (`index.html` loads `icons.js`, `agent.js`, then these as `<script defer src>`; `loadIconLib` adds other icon libraries on use):
  - `base.js` — `h`, `$`, `ico`, `IC`, `PROVIDERS`, `KINDS`, `LANGUAGES`, `VARS`, `host`
  - `mock.js` — the mock host (not in the exe; `base.js` loads it without the app)
  - `state.js` — `FALLBACK_DEFAULTS`, `S`, `normalize`, `normPill`, `onHost`, saving
  - `menu.js` — `rondellMenu`: the popup and the one list, standalone (the note window and chat panel load it too; design-core)
  - `controls.js` — `dropdown`, `optList` / `openList` / `openPopup` (over `rondellMenu`), `segmented`, `toggle`, modals, `toast`, key chips, the Escape and Ctrl+Z listeners
  - `steps.js` — `ST`, `RECIPES`, `STEPS`, `STEP_ORDER`, `STEP_GROUPS`, the step fields
  - `rings.js` — ring looks, `THEMES`, `ringLayout`, the Rings page
  - `pills.js` — `AUTO_ICONS`, ring painting and drag, the Add pill shelf, sharing
  - `editor.js` — the pill editor, Try it, the icon picker, Undo
  - `builder.js` — Build with agent bar
  - `models.js` — `radios`, the Models page, `openNotices`
  - `look.js` — Rings → Look (`paintLook`)
  - `shortcuts.js` — gestures, Media, the Shortcuts page
  - `sections.js` — Chat panel, Notes (`notesPage`), Theme, File search, System, Backup; shared `LAST_ART`, `artCard`, `previewDesk`, `notesPanel`
  - `about.js` — the About section ([below](#about-section-aboutjs))
  - `welcome.js` — the welcome window (`openWelcome`, `WL`, its steps; [Welcome window](#welcome-window-welcomejs))
  - `shell.js` — `PAGES` / `SECTIONS`, nav, `renderPage`, boot; sets `window.settingsHost` last (no half-loaded page is reachable)
- `settings/notes.html`, `notes.js`, `notes.css` — the note window's page ([notes](notes.md)), not Settings; reuses `settings.css`, fonts
- `settings/settings.css` — tokens, layout, components (imports `menu.css`); `sky.jpg` (from `bg.jpg`, `node tools/sky.js`), built in by `build.rs` like every `.jpg` there
- Tests (`tests/`, mock host + Playwright): `welcome`, `about-page`, `preset-switch` (Node), `settings-pages`, `-chrome`, `-host`, `-ui`, `settings-ring*`, `settings-editor`, `settings-subrings`, `system`, `motion`, `index-status`

## How it works

### The window (`settings.rs`)
- Opened from the tray ("Settings…", icon double-click, a second `rondell.exe`), a right click on a ring pill (`open(.., pill)`) or the Find files bar. Logical size `W × H` = 1360 × 900, capped to the cursor monitor's work area, centred. A normal window (taskbar button, Alt+Tab, `HWND_NOTOPMOST`, minimizable), restored if minimized. Each open and foreground raises it (`front`, `foreground`, T47).
- One window: the WebView2 page, see-through (`win::transparent_accent`), opaque but for its corners; no glass under it, so the same where Windows can't blur. Mode: `pure::settings_mode(appearance, core::light_theme())` at show, in `Settings::set_mode` on each save (`App::set_theme`) and `Msg::ColorsChanged`; only the Theme preview and Rings ring wear a theme. RustyFiles' look sets the mode, the colours, the font and the zoom, with the window grown alike (`look::zoomed`; [native-ui](native-ui.md)). `drag` moves it; logical size survives monitor scale.
- Corners (`RADIUS` 14 × scale): `body`'s `clip-path` anti-aliases over the desktop through the see-through window (DWM's rounding: fixed radius, Win 11 only), on one layer (T53); `.app`'s 1 px clip keeps text grey there. `place_page`'s region (`win::set_round_region`) stops clicks. Square while `cover`ed; no maximized state.
- Opening: transparent till first paint; `body` fades in 220 ms (`windowIn`; kept page: `resetForShown`).
- The page is `settings/index.html`, built into the exe (`assets.rs`), served by `Panel` at `http://settings.localhost/` (custom protocol). Without WebView2 `open` returns false.
- WebView2 runs with `--disable-gpu --disable-extensions --disable-background-networking …`, so `backdrop-filter` does nothing, popups are opaque. Profile: `%LOCALAPPDATA%\Rondell\WebView2`.
- CSP (T8): `'none'` by default; scripts, styles, fonts `'self'`; images also `data:` `blob:`; `connect-src` the four providers' hosts; `base-uri`, `form-action`, `object-src` none. Only the page's own origin may post IPC (`qsguard::is_origin`); web and mail links open outside, all else nowhere (`qsguard::navigation`).
- Close: a loaded page (`ready`) is kept (`kept`): `hide_keep()`, host op `hidden`; a never-loaded one is blanked (`show(false)`). A reopen shows the kept page, sends `shown`; else the WebView2 is dropped after 61 s (`drop_webview`). A deep link needs a fresh load. `request_close` (Alt+F4) clicks `#closeBtn` (saves), closes after 1.5 s.
- While a Record and replay step records, the window hides (`hide(true)` = `hide_keep`); minimized, the page stops drawing (`minimized` → `set_drawn`); `actionsRecorded` brings it back. `cloak(on)` hides it for Try it's Screenshot, keeping focus, state.

### Page ops
Page → host (`host.post(msg)` → `ipc.postMessage(JSON)`), in `Settings::page_message`:

| op | Does |
| :--- | :--- |
| `load` | `ready = true`, `store::reload()`, answers `loaded` |
| `save {settings}` | `store::save_page` (synchronous), answers `saved {ok, keys | error}`; failure is logged, sets `save_failed` |
| `close {saving, ring}` | closes unless `saving` and the last save failed; `ring` (a first run's Finish): then `UiEvent::WelcomeRing` ([hotkeys-and-gestures](hotkeys-and-gestures.md)) |
| `drag {dx, dy}` | moves the window |
| `welcome {on}` | `openWelcome` / `endWelcome` → `UiEvent::Welcome`, no rings (N93); `load`, closing end it |
| `welcomeEnded` | the welcome went on as Settings: a window opened `small` for it gets `W`/`H`, centred |
| `keyValue {provider | env}` | answers `keyValue` with a provider's decrypted key or a listed env variable (`KEY` / `TOKEN` / `SECRET` names, `env_names`) |
| `pillTry` (`{id, pill, upTo, prompt?}`), `agentBuild`, `localModels`, `modelMakes`, `clipboardClear`, `builtin*`, `voiceDevices`, `antigravity`, `files*`, `mediaApps`, `audioOutputs`, `programs`, `fonts`, `programIcon {id}`, `diagnostics {id}`, `chatsImport`, `actionsRecord` | `core::emit(UiEvent::…)`; slow ones run on a worker, answer with `CoreMsg::Reply` (`pillTried`, `agentBuilt`, `localModels`, builtin / files / chats / media replies, `programs` (`launcher::programs`, [find-files](find-files.md)), `fonts {bundled, system}` (`fonts::list`, [answer-panel](answer-panel.md)), `programIcon {id, url}` ([rings-and-pills](rings-and-pills.md)), `diagnostics {id, text}` (`diag::report`), `filesWhy`, `actionsRecorded`) |
| `promptBar {id, hint, label}` | Run on a `{prompt}` pill: `UiEvent::PromptBar` opens the real prompt bar (`app.rs` `try_open`); one answer, `promptBarSent {id, text}` or `promptBarCancelled {id}` (`Settings::prompt_bar`) |
| `ringPlace {id, ring, pills}`, `ringPlaceEnd {id, save}` | Pick on screen: `App::place_open` / `place_end` ([native-ui](native-ui.md)); one answer, `ringPlaced {id, spot}` or `ringPlaceCancelled {id}` |
| `notes` | A pill's Note dropdown: `App.notes` on the UI thread (`Notes::list_reply`) answers `notes {notes: [{id, title}]}`, newest first (notes) |
| `filesFolder`, `mediaBrowse`, `programBrowse`, `appBrowse`, `chatsPick`, `export`, `import` | Windows dialogs on a thread of their own (`pick`, `dialog`); same-name replies (`filesFolder`'s with `local`: `store::local_root`); `export` / `import` answer `exported` / `imported` |
| `bookmarks`, `bookmarkCopy` | Bookmarks' browsers, folders and a folder copy, on a worker; same-name replies ([bookmarks](bookmarks.md)) |
| `keyProbe {keys}` | answers `keyProbe {held: {combo: bool}}`: which hotkeys another program holds (`hook::key_held`, UI thread) |
| `keyCatch {on}` | on: starts the key-catch helper (one at a time, `core/keycatch.rs`), answers `keyCatch {started}`, then forwards its lines as `keyCatch {mods}`, `{mods, key}`, `{mods, bad}`, `{end}` ([hotkeys-and-gestures](hotkeys-and-gestures.md)); off, closing, hiding or reload stops it |
| `practice {on, canned}` | Try it: `UiEvent::Practice` (ignored while the window is closed); a press over our windows takes it (`Press.practice`), running on copies of the stock `text`, `ai`, `nothing`, `programs` rings and rules (no `empty_files`; never the file), and the stock gesture if the user has none (`gesture::practice`), mimicked (N93): AI steps answer `canned[id]` or `['*']`, open shows `canned[id]` ([steps](steps.md)). Replies `practiceRing {ring, gesture}` (once a press: held past `holdMs`, or left open by a tap; or the gesture), and, unused by the page, `practiced {id, label, prompt}`, `practiceTap {id}`, `practiceNav {ring, back}`; its bar routes nowhere, no panel (`pill_item`); on again (the next beat) or off closes a practice ring left open or bar, and so does a click on the page (ring); `load` turns it off |
| `cover {on}`, `monitors` | the window covers its monitor for the gesture recorder or a drawn region (answers `cover {monitor}`); every monitor with its size |
| `soundPlay`, `iconSave`, `iconDelete`, `clipboard`, `copyLaunch`, `actionsStop` | play a sound (`sound::pick`), store / delete an added icon (`iconSaved`, `iconDeleted`), set the clipboard (`copyLaunch`: a launch line), stop a recording |

- Host → page: `Settings::reply` runs `window.settingsHost && window.settingsHost({…})`; `onHost(m)` switches on `m.op`.
- `loaded` carries `settings` (or `error`, an unreadable file: not a first run), `defaults`, `env`, `languages` (Windows'), `keyLabels` (symbol keys on the layout: `keyLabel`), `monitors`, `icons` (provider paths, colours), `userIcons`, `version`, optional `focus` (a pill id, `:files`).
- `loaded`, `shown` carry `mode` and `noBlur`; `{op:"mode", mode}` and `{op:"noBlur", noBlur}` follow a change (colours follow `color-scheme`, `data-appearance`; `noBlur` is for previews of native glass).
- `loaded` carries `rustyfiles` (the copy of its store: Theme shows **Follow RustyFiles**); `loaded`, `shown` and `{op:"look", look}` carry RustyFiles' look for the previews (`takeLook`, `S.look`; null: Rondell's own). While it is worn, Global's cards, sliders and pill colours, System's Appearance and the Chat panel's light or dark are dimmed and disabled (`fixed`); a named look stays editable.
- `hidden` (closed, page kept): runs `if (!keepPlaces()) flushSave()`. `shown` (reopened): `resetForShown()` closes popups, modals, toasts, clears Undo, resets nav (`freshNav()`), sets `S.ready = false`; `boot()` posts `load`. `reload()` re-sends `loaded` on outside changes (pins, tray).
- API keys are handed over only on `keyValue` and stripped from Export (`strip_keys`). The page sends a pasted key as `plainKey` (`removeKey` drops it); the host encrypts it (DPAPI, `protect`); `saved.keys` returns the ciphertext.

### The mock host (`mock.js`)
- `IS_MOCK = !(window.ipc && window.ipc.postMessage)`: from disk or a browser, `base.js` loads `mock.js`, `host.post` goes to `mock.handle(msg)` and each op answered after 40 ms; `close` replies `hidden` and toasts "In Rondell this closes the window.". `body.mock` fakes a desktop (`--desk-bg`) round a 1360 × 900 window.
- `FALLBACK_DEFAULTS` (`state.js`) copies `Rondell.defaults.json` (used when a host sends none; N13).
- Knobs: `window.rondellMock = {settings, defaults, env, languages, loadError, focus, filesDemo, recordError, …}` set first; hash flags `#mock=loaderror`, `#mock=nokey`, `#files=<demo>`, `#page=…&section=…&ring=…&edit=<pill>&open=1&add=1&dialog=model|reset`, `#still=1`.
### Saving, Undo, closing
- Saves as you go, except what a ring or pill holds (Places, below): `touch()` (every edit) releases a place the edit removed (`syncPlaces(false)`), marks Undo, schedules `doSave` in 400 ms, repaints the nav.
  - `doSave` posts `save` with `savePayload()` (`normSteps`, rules re-serialised; rings and rules as `PLACES[0].base` while a place is open) and counts `unsaved` (`inflights`: each save's keys); a payload equal to the last sent or loaded (`posted`, `syncPosted`) isn't sent (a held edit shows no Saved); `onSaved` shows "Saved" (`--ok`, 2.2 s) or "Couldn't save" (`--danger`; tooltip: the error) in `#saved` (nav head).
- `flushSave()` saves a pending edit at once. `pagehide`'s only listener (`shell.js`) keeps what places hold (`keepPlaces`), else flushes; tests call it too. A person's click on `#closeBtn` (`isTrusted`) asks first (`askLeave`); Alt+F4 (`request_close`) keeps held edits. Then it posts `close {saving: unsaved > 0}`: the host waits for the last `saved`; on failure the window stays and says so.
- Outside changes: a `loaded` while ready runs `takeOutside`: a top-level section the host changed replaces the page's copy unless the page changed it too; `providers` is left to `onLoaded`.
- **Places** (`PLACES` in `editor.js`): the Rings page's ring and its open pill's editor each hold their edits until left.
  - `syncPlaces` (from `renderPage`, `paintRings`) pushes a place on entering, with `entry` = `base` = `undoState()` and the outer place's Undo history; a place left without asking (deleted pill, new ring, `openPill` to another pill) keeps its edits.
  - Leaving with changes since `base` (Back, Esc, ring chip `closePillToRing`, the nav: `go`, `openSection`, `openRing` (not between a ring and its own sub ring, `ringKin`), New ring; a person's ×; the `focus` op) opens `askLeave`'s modal *Save changes to “name”?* (**Cancel**, **Don't save**, **Save**).
  - Save: `keepPlaces` (every `base` = now, `doSave`); Don't save: `dropPlaces` restores rings and rules to that place's `base` (its entry unless a pill in it was saved). Saving a pill saves the ring's too.
- `'lib'` place (Shortcuts: a library pill's editor, alone): `undoState` has `lib` (the pill; null: not in it) only then; `savePayload`, `dropPlaces`, `undo` put it back (`libSwap`); `doSave` syncs `library`. A new one (`fresh`) left as made goes unasked, unwritten; Delete pill, Don't save, Discard remove it; the save bar's Save keeps it.
- **Discard / Save** (`saveBar`, `paintSaveBar`): `.save-bar` bottom right in the canvas (`.rb-main`, `.ed-main`), shown while `undoState() !== PLACES[0].base` and no draft is open (repainted by `touch`, `paintUndo`). **Save** = `keepPlaces`, **Discard** = `discardPlaces` (`dropPlaces(0)`: back to the file, old state pushed as one Undo, every `base`/`entry` set to it: Back asks nothing).
- With the builder's draft open, `askLeave` first asks *Discard this pill?* (**Keep editing** stays; **Discard** drops it, then asks as above); places never hold the draft ([pill-builder-agent](pill-builder-agent.md)).
- Undo (`UNDO`): snapshots only `rings` and `rules`; edits within 700 ms are one step, adding / moving / removing a pill breaks the burst (`undoBreak`); 60 steps; one history per place (a pill starts empty; back in the ring its changes are one step). `undo()` works only in a place. Ctrl+Z outside a text field (not during a modal or recording) or the editor's Undo (`undoButton`: `.undo-b` at the canvas's foot left, only with something to undo) calls it; toasts "Undone". `undoReset` on load.
- Load: `boot()` posts `load`; 8 s unanswered shows the error state; a load error is never saved over (T9).

### Layout
- `.app` is a grid on the sky: the left pane (`--side` 196 px) + the page, padding and gap `--box-gap` (10); `.app.welcome` has neither. What sits on the sky is a container (design-core → Containers).
  - A page is a grid: the **title row** (`.page-top` / `.page-head`, `--bar` = 44 px, across canvas and inspector, no hairline, padding 0 44 0 8 to clear the ×), **canvas** (`.canvas`, scrolls) and **inspector** (`.insp`, 348 px, 320 under 1020 px, padding 14, scrolls). Under 760 px the page stacks and scrolls (the pill editor at 1035 px). The × (`#closeBtn`, `.icon-btn.fill`, 28 px) is the title row's only control (N64).
- `workbench(root, {title, canvas, insp, cls, root})` builds each page but Rings and the pill editor (`.wb`): its canvas is bare on the sky, the lists in it being the containers; no inspector: `.wb.solo` (column max 860, centred; `.col.center` 704); the Chat panel and Theme canvases (`.canvas.desk`, `.pv-desk`) are rounded containers.
- Title row: the title (18 / 600; Rings: the ring's name); the pill editor puts Back (`.icon-btn.fill.ed-back`, chevron 16 in t1) before the pill's name (`h2.ed-name`). Pane headers (`.pane-head`, `.ins-head`): bare back button (chevron 15), title 18 / 600. The title row and the brand row drag the window on every page (loading and error too; `.drag-zone`; buttons, fields, scrollbars and `user-select: text` areas keep clicks). Text is selectable only in inputs, run results, load error.
- Left pane (`.side`, a container):
  - head `.brand` (36 px, 12 below, drag zone: the inlined lockup in t1, `#saved` right in t3); `#nav` holds `.nav-ind`, `.nav-list` and `.nav-pin`.
  - `.nav-list`, the only scroller, holds on Rings the tree `.nav-ring` (34 px, radius 10, t2, the current t1; sub rings 14 px in per level, 13 px; a parent's `.nav-fold` chevron or Left / Right folds them (`navFolded`, per window); `.nav-end` hairline, **New ring**; no pills), on Settings its `SECTIONS`, and nothing on Models and Shortcuts.
  - `.nav-pin` at the foot holds the `PAGES` (Rings, Models, Shortcuts, Settings) as `.nav-b` rows, a Rings row first except on Rings. Rows are 34 px (radius 10, 13.5 / 600 t2, t1 on hover and the open page) with a flat 14 px icon, no tile. Up / Down move along the nav ([ring-editor](ring-editor.md) → reorder).
  - `.side-foot` under it: the indexing row.
- Indexing row (`.ix`, `paintIdx` / `idxView` from `filesStatus`; only while file search is on): a 14 px ring mark (`--accent-text` arc on an `--s2` track: `done / total`), 12 px `--t2` label ("Indexing files"), its count under it, a 3 px `--accent` bar under it (none while listing or a dot), a 24 px pause / resume `icon-btn` right on hover / focus (`filesPause`).
  - States: *Finding files* (arc spins; still if reduced) · *Indexing files* / *Reading image text* (low pace: arc 50 %) · *Indexing on hold* (no button) · *Indexing paused* (arc `--t3`, Resume) · *Search needs download* (warning dot) · *Search is downloading* (its percentage; shows at once) · *Indexing stopped* (`--danger` dot) · *Index up to date* (`--ok` dot + file count). The full line (`filesLine`) is tooltip and accessible name.
  - Click opens File search (`showFilesCard`).
  - Steady: from *Index up to date* the row stays so for `IDX_HOLD` = 3 s, or `IDX_SMALL_HOLD` = 60 s while ≤ `IDX_SMALL` = 20 files are left; Paused, Stopped, Needs download show at once.
- Notes (`notesPage`): "Where the notes panel appears" cards (Where I left it, By the cursor: `notes.place`) and Pinned (`notes.pinned`); the canvas: the Chat panel's desktop (`previewDesk`) with `notesPanel` (the note window's `.note-app`) in theme glass.
- Older page ids map through `OLD_PAGES`. No box in a box: a container is flat inside; other pages' lists are one `.lg`; Chat panel and Theme fake a desktop on the canvas.
- Window background: `.app` is opaque, `--tint-bg` (`--sky-veil`) over `--sky-bg`; `html` and `body` stay transparent: the note and clipboard windows share `settings.css`, and the corners' soft edge. `applyAppearance()` (`state.js`) sets `<html data-appearance>`.

### Welcome window (`welcome.js`)
- **Opens**: `Core::started` opens Settings (zero `slint::Timer`) at the focus `:welcome` (`settings::WELCOME`) when `pure::welcome_opens`: an installed build, a readable settings file, `onboarded` false (fresh install); a test build only with `--welcome`, whatever `onboarded` says. That focus sizes a closed window 1080 × 680 (`WELCOME_W`/`H`); System → *Welcome*, the `focus` op and mock `#welcome=1` open it as is. `.app.welcome` hides the nav, page and `#closeBtn`; `.wl` fills the window.
- **A step** (`WL_STEPS`, six): lockup and "N of 6", a 28 / 600 title, its controls, **Skip** (leaves the choice: a key, file search), **Continue** (keeps it; **Finish** on the last; languages, the hotkey, Start with Windows save as they change); a quiet `.wl-note` (not in Try it); right: a faked desktop (`.canvas.desk`, `.gl` find bar, a mail, `.rpill`s via `pillFace` or `WL_ICONS` at `ringLayout`'s places, a taskbar) showing what it unlocks.
  - Steps slide 24 px on `--spring-flat` (`anim`; fade when calm); focus is on the dialog (Try it: its text). Under 540 px high the gaps shrink and the previews drop the mail. It never shows a model.
  1. *Try it* on the stock rings (`practice {on, canned}`, `wlCanned`), no AI needed: a mail with the English `WL_PRACTICE` in a `contenteditable` `.wl-try` built once (`wlTryDesk`; paste edits it, a repaint keeps it).
     - Three beats (`WL_BEATS`), each done only by its event: Clean up (the text is exactly as it leaves it, in Rust's `the_stock_clean_up` test too; another paste or an emptied text brings the practice text back, selected, after `WL_PAUSE`), a tap on nothing (`practiceRing`; a hold counts too), the mouse circle (`gesture`).
     - The next beat starts `WL_PAUSE` after a check, twice that after a ring opened, and turns the practice on again: that closes the ring, which would keep the circle from the gestures. Foot: Skip (beat by beat; the last goes to step 2), then only **Continue**, focused. Leaving the step turns the practice off.
  2. *Hold to open the ring*: `shortcutControl(S.settings, {split})`'s key chips.
  3. *Search your files*: Recommended (home folder), Choose folders (`filesFolder`; only the picked ones, never the home folder too), Not now; no Index images (another model). Continue with file search on starts its model download at once (`builtin::fetch_missing`; the step says how much).
  4. *Your languages*: `langsList`. 5. *Start with Windows*: a switch, turned on when a first run shows it.
  6. *Add AI*: a provider (`PRESET_MODELS`' keys) and a pasted key (`keyPending`); the preview is the ring whose pills it changes (`aiRing`: the text ring, else the one its AI pill opens); Finish calls `switchPresets` (models.js); `state.js` `givePresets` does it for a first key saved in Settings (`onSaved`) or set in a variable (`envPresets`).
- **Finish**, the last Skip, **×** and Alt+F4 (`#closeBtn` while `WL.on`) save `onboarded: true`; the window closes if opened for this (`WL.first`) or on Alt+F4, else Settings shows its page again (`welcomeEnded`; also when the save can't go out). On a first run Finish and the last Skip then open the user's own ring for nothing selected at the mouse (`close {ring}`); × and Alt+F4 don't. Reshowing the window (`resetForShown`) ends it.

### Pages owned elsewhere
Rings [ring-editor](ring-editor.md) · pill editor [pill-editor](pill-editor.md) · Models [models-and-providers](models-and-providers.md) · Shortcuts [hotkeys-and-gestures](hotkeys-and-gestures.md) · Media [media](media.md) · File search [file-index](file-index.md) · Chat panel [answer-panel](answer-panel.md) · Notes [notes](notes.md) · Theme [native-ui](native-ui.md).

### About section (`about.js`)
`SECTIONS` ends with `about`: one `.lg.sys-card` list.
- *Version* (`loaded.version`).
- *Third-party licenses*: **Licenses** opens `openNotices`.
- *Diagnostics*: **Copy diagnostics** posts `diagnostics {id}`, copies the reply's `text` and toasts.

### System and Backup pages (`systemPage`, `backupPage`)
- **System**: one `.lg.sys-card` list: *Start with Windows* (`startup`; the tray's too), *Your languages* (its names, "· Windows" while Windows'), *Excluded apps* (the apps picker, a `.dd.inline`), *Step aside in full screen* (`fullScreenAside`), *Keep result on clipboard* (`keepPasted`), *Appearance* (`appearance`, `segmented`: System / Light / Dark), *Messages stay* (`noticeMs`, `segmented`), *Reduce motion* (`reduceMotion`), *Done sound* and *Error sound* (`sounds.done` / `error`, `soundRow`; previews at 50 % via `soundPlay`), *Welcome* (`.wl-again`);
  - then **Built-in models** (*Models folder*, *Runtime*, *Free memory*: models-and-providers).
  - The inspector is the picked row's (`S.sysSel`): the folder's path, or *Your languages*: a check list `.langs-list` (`langsList`, shared with Voice input's Languages popup; arrows move along it) of 34 px `.opt` rows (a 20 px check column; `--sel` on hover and the focused row; languages in use first, checked; then the other 21 in a stable order), scrolling, and a quiet **Same as Windows** foot (`settings.languages = []`).
- **Backup**: no inspector; one list group of 44 px rows, centred (`.col.center`, 704 px), default `.btn.sm`s: *Settings file* (**Export…** / **Import…**; tooltip "API keys are left out"), *Chats* (**Import chats…**, disabled while one runs; `#chatsLine` before it, a `.test-res`: progress (busy), the count imported (ok), "Already imported", "No chats found" or the reason (danger)), *Reset* (**Reset to defaults**, small danger; `confirmDialog`: Cancel, then **Reset everything** `.danger.solid`; keeps API keys).
- **Load error** (`.state-box`, `role="alert"`): "Couldn't load your settings", the host's message (mono), "Nothing was changed.", **Try again** (`boot`). Loading: skeleton.

## Look (motion)
Tokens, curves: design-core. `#still=1` (`html.still`) stops animation, exits instant (previews, tests); reduced motion (System → Reduce motion, live) keeps fades, drops movement, scale, loops: `calm()` reads `S.settings.reduceMotion`, `paintCalm` mirrors it as `html.calm`, which the CSS follows (no `prefers-reduced-motion` blocks); `anim()` skips when still, strips movement when calm; `tests/motion.test.js`.
- **Buttons** press to `scale(.97)` in 100 ms; primary brightens to `--accent-h` on hover. **Icon buttons**: the hover circle grows from 60 %, the glyph presses to 86 %.
- **Switch**: the knob springs across, 14 to 18 px wide pressed. **Segmented**: one `.seg-ind` slides on `--spring-fast`. **Choice cards** press to .98.
- **Popups** grow from their anchor (rising 4 px, from .97) in `--d-pop` 160 ms, leave in 110 ms (`.out`, `leave()`); the dropdown caret turns. **Dialogs** rise 8 px from .96 in 220 ms over a 200 ms backdrop, leave in 140 ms.
- **Busy**: `busyBtn`. **Errors**: `shake` 4 px, 400 ms. **Copy**: *Copied* 1.5 s.
- **Nav**: one teal highlight (`.nav-ind`, `placeNavInd`) glides 200 ms `--ease-out` to the open pill, else the shown ring, else the page; kept across nav rebuilds. It lives in `#nav` over the list and the pinned rows: for a list row it follows the list's scroll without a glide, cut at the list's edges. The rings and sections grow in over 430 ms.
  - **Pages** come in 10 px from below or above (toward the side moved to), 220 ms (`renderPage(scroll, from)`); another ring repaints in place; a pill opening fades in (`morph`, a view transition).
- **Right pane**: what comes into it (a tab, Back, Replace, the step picker) slides in 8 px in 200 ms (`--ease-out`; tabs stay). Add pill's first 8 cards rise 6 px, 24 ms apart; filtering glides cards (`flip()`).
- **Toasts** (`#toasts`, in the title row's band, centred over the page) stack (`layoutToasts`): newest in front, older 8 px behind at 95 % / 90 %, 3 shown; hover or focus fans them downward and holds them. One drops 16 px on `--spring-flat`, leaves in 200 ms. `#still=1` fans them out.
- **Tooltips** (`initTips`): the first waits 600 ms, then rises 3 px in 125 ms (below when no room above); one within 400 ms of another is instant; click, key or wheel closes it.
- **Sliders**: thumb 1.1 / 1.2. Ring-pill drag, hover (`ELASTIC`) and step-card motion: ring-editor and pill-editor.

## Rules
- **N93** The welcome practice covers only presses over our own windows: they run its rings, mimicked (`StepCtx.mimic`): no model call, launch, media key, wheel volume, file write or panel; only copy and paste are real, and its rings never reach the file. While the welcome is open (`welcome` op) any other press, tap, pill hotkey or gesture starts nothing (`pure::welcome_blocks`). Closing the window ends both; `tests/welcome.test.js`.
- **N85** A ring's or pill's edits reach the file only through Save, a way out that doesn't ask (deleted pill, new or duplicated ring), Alt+F4 or the page going away (`keepPlaces`), never autosave. A new way to leave a ring or pill (nav target, host op) goes through `askLeave`.
- **N13** Every new page op needs a mock reply in `mock.handle`, and `FALLBACK_DEFAULTS` must match `Rondell.defaults.json` (`tests/settings-host.test.js`).
- Page ops never block the UI thread (N1; N4: a worker always answers) or log keys (N38).
- **T8** The CSP is set twice (`PAGE.csp` in `settings.rs`, the `<meta>` in `index.html`) and allows only same-origin script, style and font files. Change both together.
- **T9** An unreadable settings file arrives as `loaded {error}` with `settings: null`. Never save the defaults over it.
- **N62** A top-level name is declared once across the page's scripts and never on `window`. `tests/settings-scripts.test.js` checks; a clash replaces or kills a script.
- **N63** Load-time code in a Settings script uses only its own and earlier files. A new file goes into `index.html` as `<script defer src="name.js">` (flat in `settings/`: the page server 404s subfolders), starts with a header comment and `'use strict'`; tests that read the page's source use `tests/lib/settings-source.js`.
- **T53** Without `body`'s `will-change: opacity`, `clip-path` softens each paint under a corner alone and it goes dark. A region near that radius cuts soft pixels; half doesn't (`win::tests`).
- **T47** A refused `SetForegroundWindow` leaves the page active but unraised, and later activations (taskbar, Alt+Tab) skip the raise. `front` and `foreground` raise it with `win::to_top` (not foreground-locked); `win::tests` checks.
- **T34** A key pressed while the Settings scripts load can log a harmless ReferenceError: `controls.js`'s key listeners use later files' names.

## Related
- [design-core](design-core.md) — tokens, components, rules · [settings-and-store](settings-and-store.md) — `store.rs`, the settings file, normalisation
- [architecture](architecture.md) — threads and the message queue
