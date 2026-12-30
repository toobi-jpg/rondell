# Voice input

Speech to text on this PC: `rondell.exe --voice`, a helper process, records the microphone and runs NVIDIA's Nemotron 3.5 ASR Streaming (sherpa-onnx's int8 export, 560 ms chunks) through sherpa-onnx's C API, and speaks JSON lines on stdout; the core runs it and routes what it hears to the bar, chat page or note that listens. The model and runtime download as a built-in model ([models-and-providers](models-and-providers.md), `builtin::voice_files`).

## Key files
- `src/core/voice/mod.rs` — `devices` (Settings' `voiceDevices`), `voice_helper` re-export
- `src/core/voice/client.rs` — the core's side: `Client` (spawn, `ask`, `heard`, `preload`, `state`, `refresh`, `tick`), `run` (the helper's worker), `stop_now`, `ring_listens`, `languages`
- `src/core/voice/helper.rs` — `voice_helper` (the `--voice` entry, from `main.rs`), `Helper`: the message loop, takes (record-first queues), partials, finals, stop, a lost mic, cancel
- `src/core/voice/ffi.rs` — `Engine`: the C API (13 functions) through `LoadLibraryExW`, recognizer config, stream, `threads`
- `src/core/voice/capture.rs` — `open` → `Mic`: WASAPI shared-mode capture on its own thread, `Heard`
- `src/core/voice/pure.rs` — Windows-free, unit tested: `format_of`/`Format::mono`, `Resampler`, `Feed` (blocks, behind, finish), `Level`, `Event::line`, `command`; the core's `HEARD`/`language`, `said`, `ask_of`, `listen_line`, `Router`; the bar's `BarMic`, `insert_at`, `ghost`, `mic_rows`
- `tests/fixtures/voice/en.wav` — a FLEURS clip (CC BY 4.0) for the ignored `hears_a_clip`

## How it works

### Process
- `rondell.exe --voice <runtime dir> <model dir> <language>`, dispatched in `main.rs` next to `--extract`, before the panic hook and the single-instance mutex. Sets its own priority to normal (below normal, a busy PC leaves it behind the speech).
- Threads (plain `std::thread`: the helper has no core): one loads the model at once; one reads stdin; the mic's capture thread while listening; the main thread runs `Helper` on one channel (`Msg::Cmd`, `Loaded`, `Heard`). Every waiting message is handled before the next block decodes, so `stop` and `cancel` act within one block.
- Spawned by the core (Core side below).

### Protocol
- Out, one JSON object per line, flushed: `{"t":"ready"}` (model loaded), `{"t":"listening"}` (mic open), `{"t":"level","v":0..1}` (RMS, 3 places, ≤ 15 a second, only while the mic is open), `{"t":"behind","v":bool}`, `{"t":"partial","text":…}`, `{"t":"final","text":…}`, `{"t":"done"}`, `{"t":"error","code":…}`.
- Error codes: `no-mic` (no capture device, or it failed or went away), `mic-blocked` (`E_ACCESSDENIED`: Windows' microphone privacy switch for desktop apps), `model-missing` (one of the 3 runtime DLLs or 4 model files is absent; then exit 1), `load-failed` (the DLL, an export or the recognizer didn't load, or a stream couldn't be made; then exit 1).
  - A mic error leaves the helper running and loaded. A mic lost mid-take ends that take as a stop does, in this order: `error` (`no-mic` or `mic-blocked`), any `partial`/`final` its queue still gives, the last `final`, `done`.
- In: `listen <device>` (`default` = the `eConsole` role, `communications` = `eCommunications`, else a device id, the rest of the line; an id that's gone or inactive falls back to the default; no device = `default`), `stop`, `cancel`, `quit`. Other lines are ignored. `quit` or stdin closing: exit 0; stdout closing: exit 0.

### Listening
- A take is one listen's audio, from `listen` to its `done`, with a queue of its own (`Take`: capture number `gen`, `Feed`, `stopped`). Takes wait oldest first: the recognizer works on the front one, the mic records into the back one.
- `listen` opens the mic at once and starts a new take (`listening`), also while an earlier take's stop is still being decoded or waits for the model: that speech is queued in the new take, never lost or mixed into the old utterance.
  - A `listen` while the mic is open only says `listening` again. Each packet: the mix format → mono f32 (`Format::mono`: float, PCM 16/24/32, the channels' mean) → `Feed`: resampled to 16 kHz (`Resampler`: windowed sinc per phase, cut just under the lower Nyquist; any rate 8–192 kHz) and queued.
- Record first: the queue fills from the first packet, also while the model loads; nothing is dropped. It is fed only in exact `BLOCK`s of 8960 samples (560 ms).
- Each block: decoded; text changed → `partial` (not while behind); an endpoint → `final` (when not empty), then the stream resets (it keeps its language). Endpoint rules: rule 1 at 1000 s (out of reach: it reset a slow first word away), rule 2 1.2 s of silence, rule 3 300 s.
- Behind: the front take's backlog over 3 s sends `behind true` and pauses partials until it's down to 1 s (`behind false`); finals still go out.
- `stop`: the mic closes at once (its thread is joined, so all it captured still reaches its take) and the take is stopped; once it's the front take its queue is decoded, then the rest plus at least 0.3 s of silence in whole blocks, `InputFinished`, the last `final`, `done`, and a fresh stream for the next take (a reset doesn't undo end of input). Stop before the model is ready waits for it; with no take at all, `done` at once.
- `cancel`: mic closed, the newest take dropped with its late audio (no take has its `gen`), no final and no `done`; if the recognizer was on it, a fresh stream. An older take still being decoded goes on to its `done`.

### Recognizer
- `Engine::load`: the files checked, then `LoadLibraryExW(<runtime>\sherpa-onnx-c-api.dll, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32)` on the absolute path, so its `onnxruntime.dll` comes from the same folder (Windows' own copy in System32 is another version).
  - The config structs follow c-api.h v1.13.8 field for field, zeroed, with a 512-byte zeroed tail. Transducer encoder/decoder/joiner + tokens.txt, `cpu`, `greedy_search`, 80-dim features at 16 kHz, `num_threads` = physical cores / 2 clamped to 1–2 (`builtin::physical_cores`), debug off.
- Language: `SetOption("language", <code>)` on each new stream; an empty code sets none. Codes come from the core (`de`, `auto`, …; an unknown one is `auto`); sherpa-onnx takes UTF-8 paths (a non-ASCII model folder loads).
- Load: 1.4–2.2 s warm on a fast desktop CPU; the fixture's transcript is word-exact.

### Core side
- `Client`, a field of `Core`, on the UI thread.
  - One helper at a time: `run` on a `voice` worker checks the files (`builtin::voice_files`), spawns `rondell.exe --voice` suspended in llama-server's kill-on-close job (`builtin::job`, `clean_env`, `resume`; `CREATE_NO_WINDOW`, stderr null) and reads its stdout lines (`pure::said`) into `CoreMsg::Voice {gen, said}` (`None`: it ended).
  - Stdin: a `voice in` writer drains a channel (lines sent before it's up wait there); dropping the channel closes stdin and the helper quits. `LIVE`/`PROC`: one no longer wanted is ended as it comes up; `stop_now` (builtin `remove` of the voice model) kills it before the files go.
- May it run (`refresh` → `avail` on a worker → `CoreMsg::VoiceState` → `state`): `on` = `builtin::voice_here` (on, downloaded, runtime installed) and a heard language.
  - `route::user_languages` against `HEARD` (17 of Rondell's 21; not nn, lv, lt, is): none → off (no mic), one → its code (Windows' language too, when none is chosen), several → `auto`; builtinStatus's voice row has `languages {covered, missing}`.
  - Looked at on start, on `SettingsChanged`, after each builtinStatus reply (these retry: a failed helper may start again) and as the chat panel or a note opens; each look is numbered (`ASKED`) and only the last one asked counts. Not `on` → the helper quits at once; another language → it quits once no take is on.
  - A helper that failed (`model-missing`, `load-failed`, `start-failed`, or ended unannounced twice in a row without a `ready`: `pure::Exits`; after one such end the next use starts a new one) starts again only after a retry's look lands: meanwhile no preload, and a mic click gets that error at once. `stop_now` holds every start (`HELD`) until a look asked for after it lands.
- Pages get `{op: "voice", on, hold, listen, device, devices}` (`listen`: `voice.chat` / `voice.notes`): `AnswerPanel::voice_state` (now if a page is ready, else at its `stream-ready:`), `Notes::voice_state` (now, and as `show.voice`); the bar's `App::voice_state` (its `listen` is the Input step's).
  - Page ops (`ask_of` → `UiEvent::Voice(Ask)`): `voiceStart|Stop|Cancel` for the page's owner; `voiceDevice:<id>`, `voiceHold:<0|1>` saved by `store::update` (`voice.device`, `voice.hold`); `voicePrivacy` opens `ms-settings:privacy-microphone` on a worker.
- Owners (`Router`): a bar (`Bar(n)`), the chat page that said `stream-ready:` (`Chat(name)`) or `Note`.
  - `start`: no helper and under 1 GB free (`ullAvailPhys`) → `voiceError no-memory`, nothing starts; else the helper (spawned if need be), a take still listening cancelled (stopped and orphaned if its listen isn't answered, as `cancel` does; its owner, if another, gets `voiceDone`; a stopped one goes on to its finals and done), `listen <voice.device>` (`listen_line`: one line, else `default`), and `voiceReady` at once when loaded.
- The router mirrors the helper's takes in order, each with its owner and listen number: partials, finals, behind and done go to the front take's owner, level to the back's, and a take hears nothing before its listen's answer (`listening`, or a mic error that leaves no take).
  - `stop` acts for the recording take's owner; `cancel` drops that owner's newest take and orphans its older ones still decoding (their words reach no one); one whose listen isn't answered gets `stop` and ends orphaned (a failed mic leaves no take: `cancel` would drop an older one); a `listening` for no one is cancelled.
  - A page (never a bar: `BarMic` counts takes by level and error) gets `voiceListening` when its listen's `listening` comes and its take still records, and `voiceDone` right after the `voiceError` of a mic that never opened (no take, so the helper sends no done).
- `model-missing`, `load-failed` or the helper ending → `voiceError` to every owner, and to the last bar that opened with its mic though it owns no take (`Router::watch`, from `BarOpened`), so an idle open bar shows it at once (`exited`, `off`, `start-failed` show as "couldn't start"; a click starts a new helper).
- Delivery (`voiceReady`, `voiceListening`, `voiceLevel`, `voiceBehind`, `voicePartial`, `voiceFinal`, `voiceDone`, `voiceError {code}`): chat → `window.qsVoice(op)` only while that page is shown and ready; note → `notesHost(op)` while it's up; bar → `App::command {cmd: "voice", bar, op…}` (`mic_heard`, only for the bar of that number). The chat panel closing, a new search or a `title:` cancels its page's session; `Notes::close` the note's; a bar's `UiEvent::Cancel` its own.
- Preload (the model loads, the mic stays shut), when `on` and 1 GB is free: a ring holding a pill whose Input Type it step has `listen: true` (`ring_listens`, lanes included; `hook.rs` `run_ring`, `open_folder_ring`, `sub_ring` → `ring_voice`), a bar with a mic (`BarOpened.mic`: not Find files' or a bookmark Search's, which `App::mic_on` gives none; neither for a welcome practice press, N93), the chat panel with `voice.chat` on, a note with `voice.notes` on (`Ask::Opened`).
- Unload: `quit` 5 minutes (`UNLOAD`) after the last sign of use (a preload, a start or stop, anything heard while listening; `Router::due`, looked at every 15 s by `VoiceTick` while a helper runs); switched off, removed or no language heard: at once.
- The Input step's `listen` rides on `ask-bar` (`engine` `type_step`) into `Prompt.listen` (`app.rs`) for the bar's mic.

### Bar mic
- `BarMic` (`pure.rs`, one per bar in `Prompt.mic`): `act(MicIn, hold)` → `MicAct` (`Start`, `Stop`, `Cancel`, `Privacy`, sent as `UiEvent::Voice` for `Owner::Bar`), `heard(op)` → a final's words, `look(on, empty)` → `MicLook` (main button, quiet mic, wave, mark, partial, hint), `wave(still)`. How it draws: the last three bullets; sizes: [native-ui](native-ui.md) Look.
- Click toggles; with `voice.hold` the button down starts and its release stops, caught anywhere (`held`: `overlay_tick` reads the primary button, as Stop replaces the mic pressed); a click on Stop always stops; `Listen` (the bar opened with `Prompt.listen`) starts either way.
  - Typing stops (finals still come); Escape closes the bar, which cancels the take (`UiEvent::Cancel`); Enter cancels (what isn't final is dropped, and no partial or final counts until the next start). Blocked: a click opens Windows' privacy page and clears the error, the next one tries again; any other error clears on the next start.
- It counts its takes: listening again while the last take still decodes, that take's `voiceDone` doesn't end the new one. A mic error after the mic opened (a level came) keeps that take and its partial (its last words and done still come); before, it was the listen's answer and there's no take; any other error ends every take.
- Partials freeze while `voiceBehind`; marks: three dots while recording before `voiceReady`, one dot while behind. Wave: one bar per `voiceLevel` (≤ 15/s), height from dB (−40 → flat, −6 → full), under RMS 0.01 a flat dot; with reduce-motion one still shape while speech is heard.
- Finals go in at the caret, a space from the text either side (`insert_at`); the ghost is the text + a space + the partial (`ghost`), drawn after the text's end, not the caret's.
- The menu (`mic_rows`): Default, Communications, each microphone from `devices`; a chosen one that's gone shows Default checked. The rows' ids are kept with the open menu (`Prompt.menu`), which closes when the bar grows. A pick sends `Ask::Device`, the switch `Ask::Hold` (the pages' `voiceDevice:`/`voiceHold:` path), and the bar's copy of the state changes at once.
- No Voice key: Hold to record holds only the mouse button.
- How the bar draws the mic: `Prompt.mic` (`voice::BarMic`) turns `Msg::Mic` and the core's `voice` command into `paint_mic`'s `mic-*`: with voice on (`App::voice_state`), never in Find files' bar, an empty bar's primary button is the mic, Stop while it listens (wave left of the paperclip); once it has text or a file, Send with a quiet mic between paperclip and Send; errors swap the mic glyph (warn / danger ink) and hint.
- Partials are `mic-ghost` (text + words in `faded`) in a read-only TextInput under the input at `field.text-y`; `mic-end` puts its caret at the end (`cursor-position-changed`: the dots).
  - A final (`insert_at`) runs `prompt_edited`; Enter (what isn't final), `close_bar`, `bar_to_panel`, `send_prompt` cancel a take (`mic_drop`). Right-click: `mic_menu`, an opaque Slint popup under the bar's right end (over it without room), in `update_region` via `Prompt.menu`; a bar click closes it. The ignored test `voice_bar_shots` writes pictures of these states to `RONDELL_SHOTS`.

### Tests
- `cargo test`: `pure.rs` (resampler length, pitch, loudness and aliasing over 9 rates; odd device chunks → exact blocks, same samples; stop's tail; behind; mix formats; level rate; protocol lines; stdin parsing; languages, lines read back, page ops, owner routing, a page's listening and done, no-memory, unload; the bar mic's states, errors, keys, takes, wave, caret insert, menu rows) and `helper.rs` `takes_wait_for_the_model`, `a_lost_mic_ends_the_take` (no model); `client.rs` `rings_that_load_the_model`.
- `hears_a_clip` (ignored): `RONDELL_VOICE_RUNTIME` (the DLLs' folder; keep its path short: a dependency's full path over 260 characters fails to load) and `RONDELL_VOICE_MODEL`, then `cargo test hears_a_clip -- --ignored --nocapture`; runs the helper's loop in-process on `en.wav` in 441-sample packets, two takes (the second recorded while the first's stop is still decoding), checks both takes' finals and onnxruntime.dll's folder.

## Rules
- **N88** sherpa-onnx, onnxruntime and the microphone capture run only in the `rondell.exe --voice` helper, never in the main process.
- **N89** Voice input never logs, writes or sends audio or recognized text: the helper writes nothing but its protocol to stdout, nothing to disk or the log, and makes no network call; the core passes partials and finals only to their owner's page or bar.
- **N90** The recognizer is fed only exact 8960-sample (560 ms) blocks at 16 kHz (`pure::BLOCK`); the stop's tail is padded to whole blocks. Odd-sized blocks lowered accuracy (sherpa-onnx #3782).
- **N91** `sherpa-onnx-c-api.dll` loads only by its absolute path with `LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32`, and nothing in the helper loads `onnxruntime.dll` by name first: Windows' own copy in System32 would be used instead.

## Related
- [models-and-providers](models-and-providers.md) — the download, `voice_files`, `settings.voice`, Settings' Voice input row
- [architecture](architecture.md) — helper processes, `main.rs` dispatch
- [answer-panel](answer-panel.md), [notes](notes.md) — the pages' side of the mic
