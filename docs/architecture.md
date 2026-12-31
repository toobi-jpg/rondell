# Architecture

Rondell is one native exe, `rondell.exe` (crate `rondell`, at the repository root). The hook thread and workers reach the UI thread only through one message queue.

## Key files
- `src/main.rs` — startup, single instance, host window `Rondell.Host`, panic hook, `log`
  - helper modes: `--extract`, `--voice` ([voice](voice.md)), `--catch-keys` (`core/keycatch.rs`), `--shellmenu` (`core/engine/shellmenu.rs`), `--uninstall-ask` and `--update-check` (`update.rs`), `--uninstall` (`rustyfiles.rs`)
- `src/core/mod.rs` — `Core`, `UiEvent`, `CoreMsg`, `emit`, `send`, `spawn_job`, `reply_later`, `page_error`, `start_run`, `spawn_run`

## How it works

### Module map
Paths relative to `src/`. UI = the main thread.

| Module | What | Thread |
| :--- | :--- | :--- |
| `main.rs` | startup (Key files) | UI |
| `app.rs` | `App`: ring, prompt bar, status pill (HUD), volume overlay, the message queue | UI |
| `notes.rs`, `notes_model.rs`, `notes_files.rs` | the note window, the notes file and files in notes ([notes](notes.md)) | UI; files: workers |
| `answer.rs`, `panel.rs`, `qsguard.rs` | chat panel, WebView2 windows, what they may serve and open; `answer::panel_open`: an atomic, for workers and showIf | UI |
| `clip_panel.rs`, `frame.rs` | the clipboard panel; where a panel's glass sits, moves and was last left | UI |
| `picker.rs` | the screen picker: drag a region or pick a point ([native-ui](native-ui.md)) | UI; the pill's worker waits |
| `fonts.rs` | the chat panel's font: installed families (DirectWrite), `valid` ([answer-panel](answer-panel.md) N94) | listed once on a worker; `valid` any |
| `saveas.rs` | a file the answer page hands over (`save:`), written where the Save dialog says | dialog on a worker |
| `settings.rs` | the Settings window and its page ops | UI |
| `secrets.rs` | DPAPI (`protect`, `seal`), env-var lookup, `strip_export` | any |
| `streams.rs` | what running turns pushed, kept for a page that opens later | UI |
| `brand.rs` | every name of the build: folders, link, mutex, window classes, temp files (`build.rs` reads it too) | any |
| `light/` | the light build (`--no-default-features`, no WebView2): `settings`, `answer`, `notes` and `clip_panel` with the same types and methods; its windows are in `ui/light/`. No file search and no launcher: `core/files/light.rs`, `core/launcher/light.rs` and `light/find.rs` stand in for them | UI |
| `store.rs` | the settings file's one owner ([settings-and-store](settings-and-store.md)) | reads: any; writes: UI |
| `sound.rs` | ring hover, event (`open`, `choose`, `done`, `error`) and volume-tick sounds from `assets/sounds/`, `PlaySound` from memory, the latest only ([native-ui](native-ui.md)) | one `sound` worker (a thread's first `PlaySound` blocks) |
| `paths.rs`, `assets.rs` | every file and folder; the page files, the root's files and `services.json` built into the exe (`build.rs`) | any |
| `diag.rs` | Copy diagnostics (`report`): app, Windows and WebView2 versions, the last 200 lines of `rondell.log` (≤ 32 KB), with paths, emails, key shapes and the user's name scrubbed (N3) | a worker (reads the log, N1) |
| `rustyfiles.rs`, `look.rs` | Rondell as RustyFiles' add-on: taking over after an update, `--uninstall`; RustyFiles' look ([rustyfiles](rustyfiles.md)) | at startup; a watcher waits for a new look |
| `update.rs`, `services.rs`, `crash.rs` | updates, install hooks; `services::get`; `crash.rs`: the running marker | `update` worker; apply at startup |
| `http.rs` | blocking WinHTTP client (cancel token, deadline; `send_to` gives the sink the status first) | workers |
| `comp.rs`, `win.rs`, `icons.rs`, `attach.rs` | composition layers, the theme's glass (`Comp::shape`, `set_kind`, `restyle`) and animation; Win32 helpers; provider logos and the pill icon library; prompt-bar attachments | UI (`attach` sweeps pastes on a worker) |
| `mark.rs` | the Render element step's frame (`Comp::frame`), one at a time, gone after its time, at Esc or when the next pill runs | UI |
| `pure.rs` | Windows-free logic with unit tests (ring layout, SSE parser, URL and retry rules, lenient JSON, hold and stuck-key decisions) | any |
| `perf.rs` | wake-up counters for idle CPU, on with `RONDELL_PERF=1` | any |
| `core/mod.rs`, `core/types.rs` | `Core` state, messages, `spawn_job`, starting a run; shared types | UI; types: any |
| `core/hook.rs` | LL keyboard and mouse hooks, hotkey table (`build`), press session (`Core::on_hook`, `Core::on_captured`) | hook thread + UI |
| `core/gesture.rs` | mouse gestures (`apply`, `feed`, `pure::gesture_match` → `HookEvent::Gesture`) | one `gesture` worker, idle while the mouse is still |
| `core/capture.rs` | copy the selection, paste, SendInput, foreground | workers + UI |
| `core/keys.rs`, `core/rings.rs`, `core/pattern.rs` | AutoHotkey-style key names, hotkey and Send parsers; rules → rings, ring items, showIf; user regexes (PCRE, with the `i)` prefix) | any |
| `core/engine/` | pill steps, Try it, agent build, model requests; Set a value's kept values (`kept.rs`), Window and Read a file (`launch.rs`); Find files row actions (`rowacts.rs`; Windows' menu in the `--shellmenu` helper, `shellmenu.rs`) | workers |
| `core/provider.rs`, `core/builtin/` | provider rules, built-in models and their `llama-server` children ([models-and-providers](models-and-providers.md)) | any; workers + a watcher per server |
| `core/antigravity.rs` | the user's Antigravity CLI as a provider: at most two child programs, their data folders ([models-and-providers](models-and-providers.md)) | workers; per program a reader, writer, error reader and watcher |
| `core/route/` | what the selection is (rules' `when: "kind"`); `yesno.rs` the small built-in model's yes/no for conversation routing | the copy's worker, pill workers |
| `core/files/`, `core/launcher/` | file search's index and the Find files bar's results, apps and Windows settings pages ([file-index](file-index.md), [find-files](find-files.md)) | indexer worker, a watcher per root, `search` / `results` workers, STA `file icons` and `launcher apps` workers |
| `core/jev.rs`, `core/screen.rs` | Jev calls and Find on screen's Box request; the Screenshot step (`StepCtx::shot`) | workers; the pill's worker |
| `core/actions.rs` | Record and replay: recorder, replay, Try it lines | recorder's worker (COM); replay on the pill's worker |
| `core/answers/` | Quick Search turns, history, titles, conversation routing, chat imports | one worker per turn; `answer titles`, `route prompt` |
| `core/media.rs`, `core/brightness.rs`, `core/dial.rs` | music player control, volume, media sessions; screen brightness; dials | workers (one `media` worker sums wheel notches) |
| `core/bookmarks/`, `core/clipboard/`, `core/voice/` | [bookmarks](bookmarks.md), [clipboard](clipboard.md) history, [voice](voice.md) input | workers; voice's helper process |
| `core/tray.rs` | tray icon (the ring in the taskbar's ink, `SystemUsesLightTheme`; paused 40 %) and menu, Start with Windows | UI |
| `ui/overlay.slint` | the native UI: ring, prompt bar, status pill, volume overlay | UI |

Page code: `settings/` (`index.html`, `base.js` … `shell.js` ([settings-window](settings-window.md)), `settings.css`, `agent.js`, generated `icons.js`) and `QuickSearch/` (`template.html`, `lib/` with `qs-page.js`), all built into the exe (`assets.rs`).

### Threads
- **UI thread**: Slint, composition layers, all WebViews, every window we create, `App`, `Core`, all store writes. STA (winit's OLE drops).
- **Hook thread**: `SetWindowsHookExW` + its own `GetMessageW` loop. Callbacks read only `hook::apply`'s table and atomics, decide swallow or pass, and `core::send(CoreMsg::Hook(..))`.
- **Workers**: started only with `core::spawn_job(name, f) -> bool` (false: not started, logged). A panic is caught, logged and sent as `CoreMsg::JobFailed` (a HUD note). A worker reaches the UI only by `core::send` (N14).
- **COM**: a worker initializes its own apartment (`with_com` in `tray.rs`, dialogs in `settings.rs`).

### Messages
All that reaches `App` goes through one queue, `app::post(Msg)` (UI thread). `app::with(f)` runs `f` now or, while `App` is busy (a nested message loop), queues it as `Msg::Call`; nothing drops. A panic in one message is logged, not fatal. From any thread: `core::send` (`slint::invoke_from_event_loop`; after the loop ended it logs and drops).

`Msg` (`app.rs`): the Slint callbacks (`PillClicked`, `Submit`, `Cancel`, `ContGo`, …), page messages (`Page`, `SettingsPage`, `NotesPage`, `ClipPage`), `Thumb`, `Picked`, `Attach`, `Foreground`, `AskAnswer`, and `Event(UiEvent)` (App → core by `core::emit`, after App's current message), `Core(CoreMsg)` (queued by `core::send`), `Call(closure)`.

`UiEvent` (`core/mod.rs` comments each; `bar` is a `BarId`: `App` numbers each prompt bar opening):
- Ring and bar: `Choose`, `Dials`, `EditPill`, `ClipPin`, `SubRing` and `RingBack` (a held ring's folder pill, or the way back), `BarOpened`, `Cancel`, `StopRuns`, `Prompt{pill, bar, text, files, cont}`, `Draft{pill, bar, seq, text}` (`seq` 0 = open: only gets models ready), `JevGo`, `FilesAnswer{ask, send}`, `AskGone`, `AskTyped`, `BookmarkSearch`, `Focus(hwnd)`, `Exit`.
- Welcome: `Practice`, `Welcome`, `WelcomeRing` (N93).
- Answer pages: `FollowUp{dir, raw}` (the page's `followup:` message, up to 50 MB of base64; `answers::follow_up_later` parses it on a worker), `QsStop`, `QsDelete{dir, pages}` (None = all), `PanelTitle`.
- Settings requests that wait, each with an `id`: `AgentBuild`, `PillTry`, `PromptBar`, `LocalModels`, `ModelMakes`, `Builtin`, `VoiceDevices`, `Files`, `MediaApps`, `AudioOutputs`, `Programs`, `ProgramIcon`, `Fonts`, `Diagnostics`, `Bookmarks`, `ClipboardClear`, `ChatsImport`, `ActionsRecord`. Also `Voice` (a page's or bar's mic).
- Find files bar: `FindFiles{bar, seq, query, typed}` (`query` None = it just opened: the selection's first line), `OpenFile{path, reveal}`, `CopyPath`, `Launch{id, reveal}` (only the launcher's catalog ids), `FilesSettings`;
  - a row's actions (`engine/rowacts.rs`, [find-files](find-files.md); each answered by the command `row-act`): `OpenWith`, `CopyFile`, `RenameFile{path, name}`, `DeleteFile` (to the drive's Recycle Bin, N98), `RestoreFile` (the last delete asked; a failed one clears it), `FileMenu{path, at}` (screen px, N97).

`CoreMsg` (Send):
- Store and shell: `SettingsChanged{by_page}`, `ShowSettings{pill}`, `Launch(pure::Launch)`, `ShowAnswers{last}`.
- Input: `Hook(HookEvent)`, `Captured(capture::Captured)` (`First`, `Late`, `Failed`; the rule ring is picked on the copy's worker), `Abbrev`, `ReleaseStuck`.
- Rings: `FolderRing{ring, press}` (a ring step or Jev flow's ring end, after its status pill), `BookmarkRing`, `Bookmarks`, `BookmarkHits`, `ClipRing`, `Clips`, `ClipPanel`, `ClipChanged`, `ClipAdded`, `Ask(ring)` (an Input step's choices with their own ring number, so a held press never chooses in them; a pick: `Core::ui_choice` → `engine::ask_pick` → `ask_answer`, 60 s or the run's cancel).
- UI drive: `Command(json)` (→ `App::command`), `Stream(op json)` (→ `AnswerPanel::stream`), `Hud{text, ms}`, `Volume(media::Volume)` (`level` 0–100, `muted`, `target`: exe path or None = Windows', `icon` RGBA), `Brightness`, `DialLevel`, `FindIcon`, `FindPreview` (a Find files row's icon and preview).
- Replies: `Reply(json)`; its `op` picks the Settings handler (`pillTried`, `agentBuilt`, `localModels`, `builtinStatus`, `filesStatus`, `diagnostics`, …). Downloads and the indexer also push `builtinProgress`, a final `builtinStatus`, and `filesStatus` (at most once a second).
- Runs and voice: `RunDone{run, error}`, `JobFailed{name, error}`, `Voice`, `VoiceState`, `VoiceTick`.

`HookEvent` (`core/hook.rs`): `TriggerDown{trigger, ring, at}` (`ring`: a ring's own hotkey, whose copy comes back with that ring instead of the rules'; None = a global one), `TriggerUp{trigger, lost, at}` (`lost`: the hold was given up), `PillHotkey`, `Wheel`, `Click{x, y}`, `ActionsEsc`, `RingEsc`, `RunEsc`, `ClipEsc`, `PlayPauseKey`, `Abbrev`, `Gesture{target, from}` (`gesture::Target::Pill` / `Ring` / `Any`). Hotkey table and gestures: [hotkeys-and-gestures](hotkeys-and-gestures.md).

`App::command(json)` takes the core's UI commands by `cmd`, for example `ring`, `release`, `dismiss`, `hud`, `jev-bar`, `jev-pass`, `jev-close`, `answer`, `files` (a Find files step's results), `find`, `row-act`, `continue` (the bar's conversation, or null), `mark`, `pick`, `recording`, `cancel-search`, `panel-close`, `ask-close`, `quit`. From a worker they arrive as `CoreMsg::Command`. Direct calls include `App::hud`, `ask(text, id, wait)` / `asking()`, `volume`, `open_settings`, `release_hovered(keep)`, `panel_restyle`, `set_theme`, `host()`, `answer_mut()`, `settings_mut()`.

### Core state
`Core` (`core/mod.rs`) is a thread-local next to `APP`. Main fields: `settings` (snapshot), `runs` (`RunId` → `CancelToken` and the `BarId` that started it), `ring_press` (the press the ring on screen belongs to), `bar_press` (`(BarId, Press)`: set on `BarOpened`, cleared on that bar's `Cancel`), `bar_cont` (a `Prompt`'s `cont`; `spawn_run` hands it on as `StepCtx::cont`), `asking`, `paused` (tray's Pause: `Core::set_paused` → `hook::pause`), `presses` (`hook.rs`: the press session). `core::with` and `app::with` queue or skip when busy, never re-enter: never borrow `App` or `Core` in a nested message loop. Submodules add `impl Core` blocks; new fields go in `core/mod.rs`.

### Shared types (`core/types.rs`)
Everything is Send; windows travel as `isize`.
- `Press`: `id`, `target` (hwnd), `app` (exe, lowercase), `selection` (trimmed), `lead` / `trail` (whitespace put back around a pasted result), `clipboard`, `files`, `folders`, `link` (`engine::text::selection_link`), and where the press happened. A ring and the prompt bar it opens keep their own `Press`, never a shared "last press".
- `CancelToken`: `cancel()` (idempotent; hooks run on the caller), `is_cancelled()`, `sleep(d) -> bool` (false = cancelled), `on_cancel(f) -> Option<id>` (None = already cancelled; `f` not run), `remove(id)`.
- `StepCtx` (a pill run on its worker): `pill`, `settings` (Arc snapshot at the run's start), `press`, `vars` (`StepCtx::new` seeds selection, prompt, clipboard, result, link; each step's output as `s2.x`: [data-flow](data-flow.md)), `files`, `shot`, `bar`, `cont`, `dry` (Try it), `dial`, `mimic`, `cancel`, `deadline`, `trace`, `error`. `TraceEntry`: one Try it line (`step`, `text`, `ok`, `ms`, `path`, `out`).
- HTTP: `http::send(&Request{…, deadline, cancel, max_body}, sink)`. A redirect is the response, never followed (T1); `builtin/fetch.rs` follows a download's itself (https, ≤ 5, no key), `update.rs` a release's. A 2xx body streams to `sink` (`pure::SseParser`), else is kept up to `max_body` (`MAX_BODY` 32 MB, then `Error::TooLarge`); other bodies their first 1 MB (`ERROR_MAX`). Retries are the caller's (`pure::retry_wait`: 2 s, 8 s, `retry-after` ≤ 30 s). Timeouts: connect 15 s, send 120 s, receive 180 s.

### Settings at runtime
`store::snapshot() -> Arc<Value>` from any thread, always normalized and migrated. Writes run on the UI thread, each posting `CoreMsg::SettingsChanged{by_page}`; the core takes the new snapshot and runs `hook::apply`, `files::sync`, `tray::sync`, `App::panel_restyle` and `App::set_theme`; an open Settings page gets a fresh `loaded` unless it saved itself.

### Running and stopping a pill
- Every run starts in `Core::start_run(spec, press, bar, prompt, files)`: a ring choice (`UiEvent::Choose` → `Core::ui_choice`), a tap pill, a pill's hotkey, a gesture or the bar's `Prompt` (through `Core::run_pill`, which finds the pill and its press: the bar's `bar_press` when the `BarId` matches, else `ring_press`). A prompt pill runs on `Prompt`, not on the ring choice.
- Without a bar, a pill that would send copied files to a cloud model (`engine::files_question`: an ai step's `files`, not the pill's `dontAskFiles`, a provider not `provider::is_local`) parks in `Core::asking`; `App::ask` shows the question on the status pill (`WS_EX_NOACTIVATE`: focus stays). `FilesAnswer{send: true}` within `ASK_WAIT` (10 s) runs it; anything else drops it.
- `Core::spawn_run` hides a Find on screen mark, builds a `StepCtx` with a new `CancelToken` and runs `engine::run_pill(ctx)` in `spawn_job("pill", …)`. A `Drop` guard sends `CoreMsg::RunDone{run, error}`, panic or not. An error shows on the HUD (80 chars), cancels a waiting chat panel (`cancel-search`) and closes a bar waiting on Jev (`jev-close`). `release_stuck` runs after the last run.
- A run's end sound (`Exec::finish` → `end_sound`, settings `sounds`, 50 %): `end_name` gives none for a run cancelled, parked at a Stop, or ended without its work (`Exec::quiet`: Ask me dismissed, Type it closed, a chat panel turn, a hand-off); else `error` once a step failed or broke off (`Exec::failed`: Try it's rule, `stops_on_purpose`, `Exec::fail`), else `done` (a Stop too). Try it and dials never reach `finish`.
- `UiEvent::Cancel{bar}` (Escape, clicking away) cancels every run that opening of the bar started and drops its `bar_press` and a parked Jev answer.
- A bare Esc while the busy status pill shows its × (`HookEvent::RunEsc`, `hook::stop_shown`) or a click on the × (`UiEvent::StopRuns`) cancels every run. A run still going after `BUSY_LATE` (700 ms) gets the × too (`late_label`: no bar, chat panel, media or practice run; `App::busy_late`), back once what covered it goes; hidden once no run is left.
- Steps check `ctx.cancel` between steps and pass it to `http::send`, which closes the request handle at once (a deadline too).

### Exit
One path for the tray's Exit and Restart, the host's `WM_CLOSE`, logoff and shutdown. `App::quit` removes the tray icon, emits `UiEvent::Exit` (`Core::stop_all`: runs, a parked Jev answer, indexer, recording) and `answers::stop_all`, closes the note and clipboard panels, then ends the event loop once the turns wrote their pages or after `QUIT_WAIT` (2 s). Then `main` drops the core, mark layer, App and Slint windows (`*::uninstall`, `mark::close`) while all threads run, `crash::clean_exit` last. `WM_ENDSESSION` (`app::end_session`): the same, 500 ms. Restart starts `rondell.exe --restart`: it waits ≤ 10 s for the old mutex. `taskkill`'s WM_CLOSE to winit's event window (`win::keep_event_window`) or the backdrop: Exit.

### Page bridges
- Page → Rust: `window.ipc.postMessage(text)`. `panel.rs` forwards a message only from the window's own origin (`qsguard::is_origin`), as `Msg::Page` (chat panel), `Msg::SettingsPage`, `Msg::NotesPage` or `Msg::ClipPage`. Settings ops are in `settings.rs` `page_message`.
- Rust → Settings page: `window.settingsHost({op, …})`. Rust → answer page: `window.qsStream(…)`.
- Origins:
  - chat panel `http://qs.localhost/`: pages from `paths::answers_dir()`, the template and `lib/` from the exe
  - Settings: custom scheme `settings` (`http://settings.localhost/`), served from `settings/`
  - note window `http://notes.localhost/` ([notes](notes.md)) and clipboard panel `http://clip.localhost/`, a few of those files
  - `panel.rs` `serve` adds a `Content-Security-Policy` header from `Kind.csp`
- CSP: Settings' in [settings-window](settings-window.md) (T8), the answer page's in [answer-panel](answer-panel.md) (no remote scripts or fonts).
- Navigation: the page's own origin stays; web and mail links open outside (`win::open_external`); anything else (`file:`, other schemes, look-alike hosts) goes nowhere (`qsguard::navigation`). New windows are denied.
- Without `window.ipc` (plain browser, tests) `mock.js` is the host; every new op needs a mock reply (N13).
- The answer page's libraries and fonts are vendored in `QuickSearch/lib`. Site favicons come from Google's favicon service; a web image inside an answer loads only after a click (N44).
- WebView2 `ARGS`: `--disable-gpu` (~180 to ~110 MB); extensions, background networking, the component updater, Windows account lookup (`msOneAuthWAM`) and the wrong-password Windows logon of WebView2 152-155 (WebView2Feedback #5722) off; no autofill or password saving; chat and clipboard panels InPrivate (N108, [answer-history](answer-history.md)). Data: `%LOCALAPPDATA%\Rondell\WebView2`.
- One shared environment: `panel.rs` creates it once for every panel (`ENV`, `environment()`, wry's options) and releases it when no panel holds a WebView (`ensure_webview` / `drop_webview` count). One browser process group per data folder: each panel adds a renderer.
- Visibility: `Panel::show(false)` sets the WebView invisible, then loads `about:blank`; `show(true)` and `load()` set it Normal and visible first (P4). `hide_keep()` hides it invisible at `MemoryUsageLevel::Low` and keeps the page (scripts and IPC keep running; never `TrySuspend`). `park()` (chat Keep ready) makes one first, unfocused. `set_drawn` serves minimize (`Kind.minimized` posts `Msg::SettingsMinimized`).
- A dead page: `on_failed` (`ProcessFailed`) acts only on an exited browser (its `ENV` let go if still that one) or an exited or hung page process (`failed_word`), posting the owner's `Kind.failed` once per WebView → `Panel::recover(open, query)`: an open window loads its last allowed `url` in a new WebView, then the dead one goes (a page's crash never restarts the browser);
  - a second failure within 30 s (`may_recover`) or no WebView closes it (`Kind.close`, `Recovery::Closed`). The chat panel reloads a shown page with `?shown`.
- Log: `webview <scheme>: environment N ms, webview N ms`, `… first message N ms after load` (N3).

### Hook thread
`hook::TAG`, re-hooking, swallowed and missed key-ups, stuck keys (`hook::release_stuck`), `pure::hold_state`, Esc and click-away, the Record and replay modes: [hotkeys-and-gestures](hotkeys-and-gestures.md).

### Panics and failures
- `Cargo.toml` keeps `panic = "unwind"` for release (N2).
- The panic hook (`main.rs`) logs thread, file:line and `panic_kind`, never the text; it also un-hides the cursor.
- `reply_later(name, op, id, f)` runs `f` on a worker and always answers: a panic or no thread gives `page_error(op, id, text)`, shaped per op (`agentBuilt`, the `ok:false` family, else `{trace, result, error}`).
- `log` writes `%LOCALAPPDATA%\Rondell\rondell.log` (one writer lock; past 1 MB it moves to `rondell.log.old`).

### Startup
1. `main` sets the DLL directory to System32 and runs a helper mode if asked.
2. `update::startup` (Velopack's hooks), the panic hook, then the `Rondell.SingleInstance` mutex.
3. `update::apply_pending`, `crash::start`, `store::init`.
4. It builds the windows, installs `App` and `Core`, then `Core::started`: hooks, tray, clipboard history, `answers::abandon_pending`, `files::sync`, `launcher::start`, panel and theme styling, a HUD note if the settings file was unreadable, then the welcome window if due.

An hourly timer sweeps pasted bitmaps, screenshots and generated files that are old enough, and starts the update check (the first one a minute after start).

Other tools: `--ring|--pill <name>`, `--link <url>` (`pure::launch_args`; a link is `Launch::Link`, N109), only as argv[1] (`pure::is_launch_flag`; `--restart`, `--welcome` then ignored); one it refuses does nothing (a first launch starts plain). A second launch sends it to `Rondell.Host` (`Rondel.Host` is 1.0.2 or older: a message says to close that copy) as `WM_COPYDATA` (`LAUNCH_TAG`, ≤ 4 KB JSON `{ring|pill|link}`); a first launch runs it once started, unless the welcome is still due (`Core::launch`: [hotkeys-and-gestures](hotkeys-and-gestures.md)).

### Data folders
The installed build keeps the user's files (settings, icons, answers) in `%APPDATA%\Rondell`, and the log, models, index and caches in `%LOCALAPPDATA%\Rondell`. A test build (`paths::is_install` false) keeps the user's files in the repository root.

### Online services
`services.json` (git-ignored; `services.example.json` lists the keys) is built into the exe. Without it, or without a key, that service is off: `updateFeedUrl` (updates), `downloadsUrl` (a model mirror). The official installer has the first ([releasing](releasing.md)).

### Updates
Only in a Velopack install (`is_install()`, `UpdateManager::new` works) with an https `updateFeedUrl`: the app looks a minute after start and then hourly; once a day has passed since the last check (`…\Rondell\update.json`; a failed download counts, an unread feed doesn't), an `update` worker reads releases.win.json, downloads the newest `Full` package past `get_current_version` into `update\` by size and SHA-256, `walk`s every entry (N104) and gives it to velopack. The feed is a GitHub release's address, which redirects twice: `update::get` follows (≤ 5, https, only where `leads` allows). `zip::package_entries` lists as velopack's `zip` crate does: one end record (last 22 bytes, no comment), ZIP64 only if needed.
A refused package's SHA-256 is kept (`refused`, `refusedAt`): not fetched again for 7 days (`REFUSED_FOR`), since a full disk or a virus scanner can fail a good one. So is that of the one velopack took (`ready`): at start `apply_pending` takes only a file with that sum, walks it again, then `apply_updates_and_restart`; any other is deleted.
- While a package waits, the daily look goes on: it stays only as long as it is the feed's newest, else it is deleted and the feed's newest, if any, taken. An unread feed keeps it.
- Update.exe can't replace the app folder while a program has it as its working folder. It then starts the old version again (`VELOPACK_RESTART`, `startup`'s result): that start applies nothing, the next ordinary one tries again. So that nothing Rondell starts holds the folder, `main` moves an install's working folder to the user's home folder first. If Update.exe doesn't start, the package is deleted: taking it again also writes Update.exe anew. If it starts but never comes back (a virus scanner may stop it), Rondell would close at every start: `applying` in `…\Rondell\update.json` says since when Update.exe has the package, a start within two minutes of that just opens, and a later one refuses the package for a week.
- `crash::start` writes the running marker (`%LOCALAPPDATA%\Rondell\running`; a test build's `running.dev`), `clean_exit` removes it. When the last run left one, it starts `rondell.exe --update-check` (`check_apart`): it looks at once, whatever `checked` says, so a release that crashes at start can be replaced.
- `update.lock` (`alone`) is held by whoever checks or applies, so the app and that helper never do it at once.

### Install and uninstall
Velopack's uninstall hook (`update::startup`) asks about downloads (N102) and deletes `paths::antigravity_dir`, and the Startup shortcut and `rondell://` key if they start this copy (`update::forget`; `update::register_link` writes the key at start when it differs). RustyFiles' add-on: [rustyfiles](rustyfiles.md). The installer: [releasing](releasing.md).

## Rules
- **N1** Never block the UI thread: no HTTP, clipboard waits, `sleep` or big file reads. Workers do those and report with `core::send`.
- **N2** Start workers with `core::spawn_job` only. It catches and reports a panic; a bare `std::thread::spawn` loses it.
- **N3** Never log the text of a panic, a key, a prompt, a selection or an answer page's name. `panic_kind` and `disk::log_id` exist for this.
- **N4** A worker answering the Settings page must always reply: use `reply_later` and add the op to `page_error`. A new `Reply` op also needs its arm in `Core::on_msg` (its `op` match ends in `_ => {}`; `core::tests::every_reply_op_reaches_the_page` checks).
- N18 (hook callbacks), N7 (one settings writer): [hotkeys-and-gestures](hotkeys-and-gestures.md), [settings-and-store](settings-and-store.md).
- **N68** Hold `win::clipboard_lock()` from every `OpenClipboard` to its `CloseClipboard`. Windows lets a second thread open a held clipboard, and one's close frees data the other still reads: heap corruption (`launch::tests::clipboard_reads_at_once`).
- **N104** The update check is a GET with no query or header of ours (not velopack's `HttpSource`); a package reaches velopack or is applied only if it is newer, its size and SHA-256 are the feed's and every entry passes `walk`: `rondell.exe` of that version, vpk's two programs, the nuspec this release's with `mainExe` `rondell.exe`, no other program or file. Nothing is signed, so the feed's address is all that vouches for an update: https only, and a redirect from github.com itself may lead to any host (GitHub may move its file store), one from any other host only to github.com or a host under githubusercontent.com.
- **N109** A `rondell://` link only opens a ring, never runs a pill, and stays out where a hotkey would (`link_stays_out`); a web page can fire one (`pure::ring_link_name`). Only an installed build registers it (`HKCU\Software\Classes\rondell`, from a fresh key when its command differs).
- **N103** Rondell sends its makers nothing: no crash report, no statistics, no ID. Never add one.
- **T1** `http::send` never follows a redirect, so no key reaches another host. A caller that follows redirects must drop the key.
- **T2** `UiEvent::Cancel{bar}` cancels only the runs that bar opening started, never an earlier bar's of the same pill.
- **P4** A hidden panel's WebView is set invisible (Low when kept) and back to Normal and visible before it is shown. An invisible WebView runs no ResizeObserver or `requestAnimationFrame`: a page loaded or shown invisible never posts its first height.

## Related
- [settings-and-store](settings-and-store.md), [build-and-test](build-and-test.md)
- [hotkeys-and-gestures](hotkeys-and-gestures.md), [answer-panel](answer-panel.md), [models-and-providers](models-and-providers.md), [steps](steps.md), [rings-and-pills](rings-and-pills.md), [media](media.md), [actions-step](actions-step.md), [jev-and-find-on-screen](jev-and-find-on-screen.md)
