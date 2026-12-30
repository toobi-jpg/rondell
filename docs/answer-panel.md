# Chat panel

The chat panel shows a Quick Search answer (and each follow-up) while the model writes it: a native header over a WebView2 page. `answer.rs` owns it (UI thread). Turns run on workers in `core/answers/`.

## Key files
- `frame.rs` - `Frame`: a glass panel's monitor, layer, rect, `is_on` (layer already over a work area), spread while moved, edge resize, drop; shared by the chat panel and the notes panel (N82). `Kept`/`kept`/`keep`/`load_kept`: where each panel was left
- `answer.rs` - `AnswerPanel`: placement, header, resize, push store (`stream`), `page_message`, click-outside, `tick`; `BODY: Kind` (scheme `qs`, CSP header); `panel_open()` atomic read by workers and showIf
- `panel.rs` - `Panel` (popup + wry WebView2 child), `Kind` (scheme, CSP, page message, close, `files`: plain file names served from a folder without a template; three kinds: this panel, Settings, [notes](notes.md)); `serve`, `with_template`; navigation handlers; `saveas.rs` `save`
- `fonts.rs` - `BUNDLED`, `list` (installed families, per-user too; once, on a worker), `valid` (N94); `fonts` op: `{bundled, system}`
- `qsguard.rs` - Windows-free, unit-tested gate: `served` (`Served`), `navigation` (`Nav`), `joins`, the name and origin checks
- `core/answers/mod.rs` - the turn entry points (`follow_up`, `stop`, `delete`, `claim`, `Deleting`)
- `core/answers/worker.rs` - `run(Job)`: request loop, pushes, retries, `finish`; `turn.rs` - `Turn`: SSE assembly per provider, page data, conversation, ops; `request.rs` - bodies, `precheck`, `price`; `made.rs` - Claude code-execution files; `ask_antigravity` (in `worker.rs`) - a turn through the Antigravity CLI ([models-and-providers](models-and-providers.md)); `disk.rs` - atomic writes, `worker.log`
- `QuickSearch/template.html` - page shell: tokens, CSS, CSP meta tag, `#app`, `#sr-live`, marks `__QS_VIEW__`/`_THEME__`/`_SIZE__`/`_FONT__`/`_FAVICONS__`/`_OPENUI__`, `id="qs-data"`
- `QuickSearch/lib/qs-page.js` - page script (answer, follow-ups, streaming, history page); `qs-theme.js` - light/dark before first paint; `QuickSearch/lib/` - vendored libraries
- `ui/overlay.slint` `PanelHeader` - native header; `sections.js` - Chat panel page (`.ap-prev`, `qsPanel()`); `core/mod.rs` - routes `UiEvent::FollowUp`/`QsStop`/`QsDelete`, `CoreMsg::Stream`
- Tests: `tests/panel.test.js`, `stream.test.js`, `stream-long.test.js`, `followup.test.js`, `content.test.js` (all five after a page, template or lib edit); `core/answers/tests.rs` (`cargo test answers`, `tests/fixtures/*.sse`); `qsguard.rs`, `pure.rs` unit tests

## How it works

### Windows and serving
- Header = Slint window (`PanelHeader`, `WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`); body = `Panel`, a topmost WebView2 popup. Both belong to the monitor's `Layer`; `AnswerPanel::owns` is "the panel".
- WebView2 starts 220 ms after the panel opens (`WEBVIEW_AFTER`, `ensure_webview`; else `load`): cold it blocks the UI 0.2-3 s, so a ring with a pill shown here starts the browser (`Panel::warm`, 60 s). `drop_webview` 61 s after close; closed: invisible, blank.
  - `panel.keepReady`: `set_keep_ready` parks it instead (`Panel::park`: unfocused, hidden, Low; `warm` 2 s later, 5 s after start or the switch; ~90 MB); off drops it at once. Died: `webview_failed` reloads it (`?shown` once shown; T28), else `tick` ([more](architecture.md)). `drop_chord_keys` keeps a held trigger key out (T35). InPrivate (N108).
- Pages come by custom protocol `http://qs.localhost/` (wry drops `file://` IPC). `qsguard::served`: `Page` = plain `*.html` in `paths::answers_dir()`; `Lib` = `QuickSearch/lib/<file>` or one subfolder deep, `.js`/`.woff2`/`.css`.
  - `Shared` = lib/ `menu.js`/`menu.css` only, Settings' own; else 404. Lib, Shared, template: built in (`assets.rs`); the install copies Lib, Shared to `%APPDATA%\Rondell\lib\` for browsers (`disk::sync_lib`). `serve` re-renders pages in the template (`with_template`), never one without `qs-data`. Headers: `no-store`, `nosniff`, CSP on HTML.
- `lib/look.css`, linked last, is served as RustyFiles' look (`look::css`), empty in every other copy; that look also sets light or dark (`panel_theme`; [native-ui](native-ui.md)). A page saved for the browser has the empty file.
- `plain_name` refuses separators, drives, streams, `..`, devices (`con`), trailing dot/space, over 240 or control chars. Conversations, attachments, `answers.db`, `worker.log` are never served.
- IPC (`with_ipc_handler`) is taken only from `http://qs.localhost` (`is_origin`: wry serves only http; `qs.localhost.evil.com`, `qs.localhost@evil.com` fail), posted as `Msg::Page` -> `page_message`.
- Navigation (`qsguard::navigation`): `about:blank` and own origin stay; `http(s)` with a host and `mailto:` open in the browser (`win::open_external`, stamps `link_at`); all else and every new window: denied.
- CSP (`BODY.csp` header and the template's meta tag): `default-src 'self'`, `script-src 'self'`, `style-src 'self' 'unsafe-inline'`, `img-src 'self' data: https:`, `media-src blob: https:` (`blob:`: a generated sound or video from the page's own data, nothing from the web), `frame-src https://player.vimeo.com`, `connect-src 'self'`, `font-src 'self'`, `object-src`/`base-uri`/`form-action` none.
- No CDN: scripts and fonts are local. The page's own one request: source favicons from Google's s2 (`fav`, no referrer); a failed one shows the site's initial. Off (`panel.favicons`): no `<img>`.
- Libraries: `QuickSearch/lib/README.md`. Mermaid loads only for a diagram, 11.10+ (older: XSS in labels).

### Opening, placement, closing
- Prompt bar Enter -> the Ask AI step with `panel` (`engine::panel_ai_step` -> `answers::answer_step` on the pill's worker; `worker::Job.done`, `answers::asking`) writes the pending `<page>.html` and sends `answer` (`answer_command`: `file`, `panel`, `monitor`, `view`, `theme` resolved (`system` reads `AppsUseLightTheme`), `size`, `font`, `favicons`, `question`, `title`, `files`, `clickOutside` = not pinned, `template`).
  - `App::bar_to_panel` opens it ("Quick Search"): the header glass fades in (200 ms) as the bar fades out; `answer_file` names the page (`set_file`). No waiting bar (tray, routed follow-up, Chat panel step): at cursor.
- The step waits for the answer (`answer_text`, 200 ms receive loop, checks cancel), gives `answer`/`{result}`, then later steps run; an empty, failed or stopped answer ends the pill quietly. The busy pill clears as it opens.
- Enter alone asks "Explain the selected text" (files alone: "Explain the attached files"); the selection goes in as `<selected_text>` unless the message has `{selection}`.
- `panel.mode` `"last"` (Where I left it, the default): where it was left (`frame::kept("chat")`), clamped into the nearest monitor's work area (`Frame::inside`), at the kept width and dragged height (`user_h`; else the height follows the answer).
  - Nothing kept: as `"right"`. `"right"`: right edge of `panel.monitor` (empty/unknown = the bar's monitor), top at `MARGIN` 12; `"cursor"`: at the bar's x, clamped into the work area. Width `BAR_W` 640, min `MIN_W` 360, header `HEADER_H` 56, `PANEL_RADIUS` 28, min body 120.
- `tick` polls every 250 ms and loads the page once its first 128 KB hold `id="qs-data"`; no WebView2 = the page opens in the browser. Still waiting after 120 s: closes.
- Height: the page posts `height:<css px>` and `minheight:<%>` (history: half the screen); `target_rect` fits it (grows upward when no room below). The glass grows 560 ms first, then 420 ms, 0 on a resize, move or reduced motion (`pure::panel_grow_ms`); the page uncovers its bottom on that curve (`body` `clip-path`). A streaming turn never asks for less.
- Header drag stays in the work area. While dragged the acrylic layer spans every monitor's work area (`spread`; shapes through `glass()`); on drop it returns to the monitor under the panel, sized from its logical width, `user_h` and the page's last height. Edges resize via `resize:start|<edges>:<dx>:<dy>|end`; width is kept for the next answer, a dragged height (`user_h`) until a new search.
- Kept place: `remember`, after a move or resize, calls `frame::keep("chat", Kept {x, y, w, h: user_h})` (top-left screen px; w, h logical; `h` null = follows the content); a change is written to `paths::panels_file()` on a worker (N1). `load_kept` reads it at startup on a worker; a bad file or entry keeps nothing.
- Close: ×, Escape (`close`), Alt+F4, the Chat panel step's Close (`panel-close`), click outside. A new search replaces the panel without a fade (`clear`). A streaming turn goes on, ending in the page file.
- Browser: no push; a pending page polls its file each 2 s; top row for the header.
- Pin: `panel.pinned` default on. Header pin -> `Msg::PanelPin` -> `App::pin_panel` -> `store::set_pinned` -> `CoreMsg::SettingsChanged`. `App::panel_restyle` applies `pinned`, `view`, `textSize`, `font`, `favicons`, `reduceMotion` (`qsLook`) to an open panel; the theme and `openui` wait for the next answer.
- Click outside (unpinned only; `Own` disengages): the panel opens without focus and is *engaged* by the page's `engaged`, a header release (`header_released`), or taking the foreground with a button down. `win::watch_foreground` -> `AnswerPanel::foreground` (`pure::Fg`: `Panel`, `Own` = bar/Settings, `Other`); `pure::on_foreground` closes an engaged panel on `Other`, except while the header is held or an edge dragged, or within `LINK_GRACE` (3 s) of a link opened in the browser.

### Messages
Turn -> panel: `core::send(CoreMsg::Stream(op))`, on the UI thread `AnswerPanel::stream`, delivered as `window.qsStream(op | [ops])`.

Envelope: `{"cmd": "qs-stream", "file": "<page name>", "nonce": "<16 hex>", "turn": 0, "op": "…"}`.

| op | Fields | Page does |
| :--- | :--- | :--- |
| `status` | `phase` (`waiting`, `thinking`, `searching`, `writing`, `retrying`), `query`, `note`, `deadline` (epoch ms) | Status line; the deadline sets when it gives up |
| `sources` | `sources` [{url, title, host}], `queries` [{query, results, error}] | Replaces "N sources" and the list |
| `delta` | `t` (text to append) and/or `c` (sources the part cites; starts a new part) | Appends Markdown; renders the last blocks at most once a frame (`requestAnimationFrame`) |
| `media` | `m`: `{mime, name, size, data?, made?}` (Gemini inline images; a model's picture, sound or video): `data` base64 within the turn's 20 MB, `made` a file beside the page | A part of its own; text goes on in the next |
| `alive` | - | Nothing (every minute; the turn still runs). Never kept for a later page |
| `done` | `data`: the page data as written | Renders the turn from it (code, diagrams), ends the wait |
| `error` | `error`, `retry` (offer Retry), `busy` (refused: a follow-up runs) | Error under what streamed; a refused question returns to the composer |

- `turn`: 0 the first answer, n the n-th follow-up; turns match by `nonce` only.
- Kept per page (`streams`, key = lowercase name): joined deltas without `c` (`qsguard::joins`), one `sources` entry (the newest), no `alive`; a new nonce replaces the old entry; `busy` never replaces a running turn's ops. Dropped 2 min after `done`/`error`, 15 after the last push. `stream-ready:<name>` replays them as one array; later pushes go to that page only.
- Page data per turn: `fallback` (true only when Claude's server-side fallback answered), `usage.usd` (`null` when `request::price` knows no price: no cost shown), `notes`, `quiet`, `files` + `fileNums` (Retry reuses them). Cache writes cost 1.25x input price, reads the family's factor.
- Page -> panel (`window.ipc.postMessage(string)`, `page_message`, by prefix): `height:`, `minheight:`, `title:` (sent before `stream-ready:`), `resize:…`, `followup:{file,text,nonce,retry,files:[{name,data}]}` (forwarded raw as `UiEvent::FollowUp {dir, raw}`), `stop:{file,nonce}`, `stream-ready:<name>` (also asks for the page's model title: `UiEvent::PanelTitle`), `engaged`, `openui:<ms>`, `save:{name,data}`, `copypic:{data}`, `made:{file,name,act}`, `delete:{files|all}` (names via `page_name_ok`, never `index.html`), `close`.
  - A new one needs a `page_message` branch and a page-test mock.
- Core -> panel: commands `answer`, `cancel-search`, `panel-close`, `followup-failed {nonce, error}` (HUD "Follow-up: …"), `panel-title {file, title}` (the model's title, from `panel_title` or `title.rs`; shown only when `file` is the page that said `stream-ready`, which any `title:` resets); direct `App::panel_restyle`. `answers::stop_all` (Exit, logoff) cancels every turn; pages keep what arrived.

### Turns and streaming
- One turn per page: `claim(name, nonce, search)` fails while a turn holds the page or Remove deletes it. The claim drops before `done`, so a quick follow-up passes. A second follow-up gets `busy`; a page being deleted, "this answer is being deleted".
- Order: (1) pending page, then `answer`; (2) `status`/`sources`/`delta` pushes (`PUSH_EVERY` 40 ms; `worker.rs` `Held` + the `answer trail` timer push waiting text after 40 ms without new bytes), `alive` each 60 s; (3) final `<page>.html` (`disk::write_atomic`), then the conversation file; (4) `answers.db` + `index.html`, title kicked, claim dropped; (5) `done`.
- Follow-up: `followup:` -> `follow_up_later` (reads on a worker) -> `follow_up` -> `follow_turn`/`start_follow` (also `session::continue_in`) -> `worker::run` on the page's conversation with the first question's model, effort, system prompt and web search. Retry carries `retry` = the failed turn's nonce and replaces it.
- Files: `NewFile::Data` (page) or `NewFile::Path` (prompt bar), at most `MAX_FILES` 20. First-answer attachments are copied to `Answers\<page>.files\<n> <name>` before the request (a failed copy fails the search). A follow-up's are checked against the conversation's model (`model::attach_problem`; a problem fails the turn before it starts). Every request sends all files again (`worker::fill_files`). Local, built-in and compatible providers take text and images only; others get a note.
- `http::send` yields the 2xx body in pieces; `pure::SseParser` splits events (also across a cut UTF-8 character); `Turn::feed` rebuilds the response the provider would have sent whole;
  - Claude: events `message_start`, `content_block_start/_delta/_stop`, `message_delta`, `message_stop`, deltas `text`, `thinking`, `signature`, `input_json`, `citations`. Thinking blocks go back unchanged; `pause_turn` resends (`MAX_CONTINUATIONS` 3).
    - Adaptive thinking, `web_search_20260209` and fallback only where `request::claude_caps` allows; web search capped at `request::MAX_USES` 10. Code-execution files are fetched after the stream (`made.rs`, Files API); each becomes a part `{t:"", c:[], m:{mime,data,name}}`; over 10 MB a file / 20 MB a turn, or a failure, is a note, not a wait; Stop skips them.
  - Gemini (`:streamGenerateContent?alt=sse`): thought signature stays on its part. `inlineData` parts (not thought images) go out as `media`, placed by `turn::place_media`, kept in page, history and conversation. `request::gemini_history` leaves older inline images out past 8 MB (the newest answer's always go), each replaced by text keeping the thought signature.
  - OpenAI (`stream_options.include_usage`; reads `delta.content`/`refusal`, a last usage chunk, `[DONE]`; a refusal ends the turn; `reasoning_effort` only o-series/gpt-5).
    - No web search never fails: `Turn::start` saves `cfg.web` off where `!provider::web_search` and only the first answer gets `quiet` `NO_WEB`. Local (address from `provider::endpoint` each turn; refused: Retry). Built-in (`builtin::ready` first; not downloaded: Retry). Compatible (`provider::COMPAT`): `stream_options` only if the provider has `usage`.
    - `reasoning` shows "Thinking…".
- Conversation `Answers\<page>.conv.json` (no key): Claude `messages` with full content blocks; OpenAI `messages` after the system message; Gemini `contents` roles `user`/`model`, parts as returned. Written in full before the page, moved into place after it. `lastNonce` = the turn whose messages end it. A failed first answer still writes it, so Retry reuses its message and files.
- Stop: `stop:` -> `answers::stop` cancels the turn's `CancelToken`; it ends "Stopped." with Retry. Give-up: `DEADLINE_MS` 10 min; the page gives up 1 min later or after 4 min without a push, and posts `stop:`.
- A model that makes something ([models-and-providers](models-and-providers.md)): `worker::run` asks `generate::makes`.
  - A generating one runs `make_turn`, not `requests`: status `waiting` with the note "Making a picture…", `generate::run`, then `Turn::set_generated`: the parts, one `media` push per output (`turn::media_of`), the reply from `made_said`, `stop = end_turn`, so Retry and follow-ups work. `worker::begin` waits `route.deadline()` if over `DEADLINE_MS`.
  - `answer_step` gives it `web` off, the step's own instruction as `system` (no standard prompt, no OpenUI) and a message never "Explain …" (`making_message`).
- A follow-up on a generating model sends its new words, attachments and the newest earlier picture (`prev_picture`).
- Made files: a picture within `made::MAX_ALL` (20 MB a turn) lives as base64 in the page only; a sound, a video or a picture past it is also written to `Answers\<page>.files\made <n>.<ext>` inside the claim (N45), `m.made` its name, `m.data` too within the cap. `.files` is never served.
- `placeMedia`: a picture (`madePicture`); a sound or video of `PLAYS` types with `data` as `<audio|video controls>` from a `blob:` URL (`blobUrl`); else a name card. `.media-acts`: a picture's Copy posts `copypic:{data}` (worker: `to_png`, `put_picture`), Save `save:`; a file's Copy, Save, Open post `made:{file, name, act}`: `page_name_ok(file)` and `qsguard::made_name_ok(name)`, then `rowacts::copy_file`, `saveas::save_file` (copy + mark), `launch::open_or_show`.
- Screenshots in a turn: `panel_ai_step` → `panel_shots` → `answer_step(shots)` → `Job.shots`, memory only (N118); a turn that sent them has no Retry. `Answered {text, made}` ends the step: later steps get `answer` and the made files (in `.files`, which outlive the run). A Chat panel step's Show of a lone picture or file: `answers::show_made`.

### Page rendering
- `panelMode` in `qs-page.js` = host `qs.localhost` and `window.ipc`. Each turn renders into its own element (`.first`, `section.turn`, `data-nonce`). A push re-renders only its turn, while streaming only `.answer`, block by block (`streamBlocks`, `renderMarkdown`; a block with two after it is final).
- Streaming: `paintLive` drains what arrived within `min(150 ms, 0.3 ms × backlog − 1 frame)`, a share each frame, whole words (a replay, reduced motion and `done` at once). An open code fence gets only its new text; lists and tables re-render whole.
  - `remend` closes a half-written `` ` ``, link, `**`, `*` or `~~` in the tail's last paragraph. `done` keeps the streamed article when final text and sources match, adding highlight, diagrams, media cards and actions; else (or with a link definition or top-level HTML block) it re-renders.
- A push costs only its new text: the live turn's `md` grows with the pushes (`head` the fixed parts before the last), `streamBlocks` trusts its fixed blocks while the text is no shorter, only new blocks get `enhanceBlocks`. `tests/stream-long.test.js`: small pieces end as the DOM of one push.
- `data.kind === "index"` renders the history page ([answer-history](answer-history.md)). `data.label` = "<label> · <model name>": the model name goes above each answer. The header's title is the conversation's: `data.title`, else `shortTitle` of the question (a copy of `pure::short_title`), "History" on the history page; the model's title replaces it once known (`panel-title`).
- A question over 8 lines shows 8 (`foldPrompts`) with Show more/less. Bubbles, answer blocks and history entries have `dir="auto"`. While streaming and following, a ResizeObserver on the content snaps the view to the end in the same frame; scrolling up stops following and shows the to-end button.
- Sanitizing: marked + DOMPurify (no forms, inputs, `style`, media tags, `formaction`, `srcset`, `background`, `poster`). Citations travel as private-use tokens, chips after sanitizing. marked extensions: math (`$$…$$`, `\[…\]`, `\(…\)`, `$…$` with no space inside and no digit after: "$5 and $10" stays money) and footnotes.
- `defuse` (on the sanitized fragment): an `https:` image becomes a box (address only in `data-src`; a click loads it, `referrerpolicy=no-referrer`), other images chips; inline SVG keeps no outgoing `href`/`url()` and no value with a backslash or `image-set(`; a `data:` link is a Save chip. Before Mermaid draws: `NO_URL` on style/classDef/css lines, `dompurifyConfig` (text tags only in labels), `window.Image` loads only `data:`.
- Complete turns: a YouTube, Vimeo or `https:` audio/video link alone in a paragraph or list item becomes a card (YouTube opens in the browser; Vimeo a `dnt=1` player, sandboxed; files `<video>`/`<audio controls>`). ` ```svg ` is sanitized, shown through `<img>`; ` ```html ` gets Preview in a `sandbox=""` frame whose `srcdoc` has its own CSP. `data:image/…` and model-made images open larger with Save.
- Copy: Markdown, cited sources after. Save: `save:` -> `saveas::save`, a Save dialog proposing `qsguard::save_name` (bad chars `_`, 120 chars, else "download"), asks to replace; failed write: HUD; `write_marked` adds Mark-of-the-Web (`ZoneId=3`). A browser downloads.
- Composer (`.composer`): Enter sends, Shift+Enter adds a line. Files are picked, pasted (text with its picture stays text) or dropped (elsewhere: stopped, WebView2 would open it); 50 MB base64 per message. A problem (`failNote`) is a `--warn` `.fail` triangle by the paperclip (`title`, describedby, `#sr-live`), no line. While a turn runs, field and paperclip are off and the button is Stop. Escape closes the panel unless the composer has text/files or an IME composes.
- Voice (`tests/voice-composer.test.js`): Rust → `window.qsVoice(op)` (never replayed): `voice {on, hold, listen, device, devices:[{id,name}]}` at `stream-ready:` and on settings changes, then the delivery ops ([voice](voice.md)); `voiceError {code}` (`no-memory`, `mic-blocked`, `no-mic`, else "couldn't start"; shown by `.fail`). Page → `voiceStart`, `voiceStop`, `voiceCancel`, `voiceDevice:<id>`, `voiceHold:<0|1>`, `voicePrivacy`.
- Empty, Send's place is the mic; with text a quiet mic by the paperclip; listening, Stop. A partial sits in the field (`voice.range`), dimmed by `.vmirror`; a final replaces it (`heard`). Typing or Escape stops listening, Enter sends the partial and cancels; `listen` starts once; Hold to record: press to release; right-click: `rondellMenu.open`.

### Settings and look switches
- `panel` settings: values, defaults and `normalize` in [settings-and-store](settings-and-store.md); `textSize` is `--fs` on `html` (answer text 16 px at m), `font` N94, `favicons` `disk::favicons`.
- Rondell fills the template's marks (`__QS_CALM__`: class `calm`, panel only) when serving and in pages saved for the browser (`disk::Look`). `data-view`: `simple` hides the stats, `minimal` also the model row and sources.
  - Settings -> Chat panel (`answerPage`): canvas `.ap-prev` (`qsPanel()` as `.gl` in the theme's glass); cards Where answers appear, Light or dark, What the panel shows (`minimal`, `simple`, `advanced`) and one `.lg` (Screen, Text size, Font, Keep answers, Continue chats, Pinned, Intelligent UI, Source icons, Keep ready).

### Log and failures
- `Answers\worker.log` (→ `worker.log.1` at 1 MB) never holds prompts or attachments: a page is `disk::log_id`, an attachment "attachment 2". Provider errors keep line 1 (160 chars), any 12+ char run, whole sent text or 2+ char word (any case) the request holds made "…" (`pure::log_safe`); the page has it all.
- `abandon_pending` fails pages left pending at start ("The search stopped unexpectedly.").

| What | Handling |
| :--- | :--- |
| 429 / 5xx / 529, network error, overload before text | 2 retries after `retry-after` (≤ 30 s) or 2 s then 8 s |
| Error after text, or early close | Turn ends with the text so far and the error; Retry replaces the turn |
| Failure after the page is written (panic too) | Error into the page and pushed; a later (history) failure only to the log |
| Failure before the pending page | Search: step fails (panel closes, HUD says why). Follow-up: open page gets the error |
| Follow-up files unwritable, model cannot take them, core could not start it | No turn; question and files return to the composer (`followup-failed`; HUD) |

## Look
Tokens: `template.html` `:root` (dark) and `html[data-theme="light"]`, the Settings values where they share a role ([design-core](design-core.md)); `tests/tokens-answer.test.js` fails on a colour literal outside them (and `html.panel`) or in `qs-page.js` outside `LOGOS`.

- Panel mode (`html.panel`) is transparent over the glass: dark `--surface` white 5 %, `--surface-2` 8 %, `--hover` 14 %, `--border` 15 %; light black 4 / 6 / 10 / 12 %. `--ring` = the glass as the page sees it (`tokens.slint` `Ink.panel-ring` / `light-panel-ring`). `--composer` backs the table header and lightbox. Font size `clamp(13px, 2.5vw, 22px)` x `--fs`.
- Type: title (`h1`) Newsreader italic `--serif` `clamp(2rem, 7vw, 2.75rem)` / 400. Answer body Geist `--answer-font` 1rem / 400, line height 1.6, headings and strong 600. Code Cascadia Code / Mono `--mono` 0.8125rem, ligatures off; plain code `--text-2`, keywords `--text` 600, functions and strings `--code-fn` / `--code-str`. UI chrome (composer, buttons, meta, model row, sources, history, tables, code heads, media cards) Geist `--sans` (`lib/fonts`, size-adjust 96 %), 500, buttons 600.
- Header (`PanelHeader`, 56 px, no hairline): title (13.5 / 600, 16 px in), then on the right 30 px quiet pin (Iconoir `pin` in `--accent-text`, `pin-slash` muted), History (`clock`), ×. Title: the conversation's (Page rendering), never the pill label or model, never animated. While `loading`, seconds and dots replace the two buttons. History = `Msg::PanelHistory` -> `AnswerPanel::history` loading `/index.html?shown`.
- Question bubble: right-aligned, `--accent-soft`, 0.9375rem/1.5, max 78 %, radius 20 20 6 20. Model row: 14 px provider logo (an Antigravity CLI model: `terminalIcon`) on a 24 px `--surface-2` circle, name 13 / 600. Under the answer: Copy, up to 3 overlapping 16 px favicons, "N sources" (opens a `--surface` box), 12 px `--text-3` stats. Turns 34 px apart.
- Streaming: soft `--accent-text` caret, status line (one `.phase` text shimmering `--text-3`/`--text`, 1.6 s; then sources and quiet Stop) naming the activity: the note ("Making a picture… 1:20"), "Reading N sources…", "Searching “q”…", "Searching the web…", "Thinking…", "Writing…", else "Waiting for the model…"; a new block fades in over 240 ms. To-end button 2rem round `--accent`. Errors are a `.note` with quiet Retry; `.note.quiet` one 0.75rem `--text-3` line.
- Bullets, list numbers and quote / note bars `--text-3`; citations the site's name in `--text` 600, underlined at 30 %.
- Callouts: blockquote on `--surface`, `--accent-text` label (warning/caution `--warn`). Web-image box: dashed, `--surface`.
- Media card: 30rem max, `--surface` + border, 10 px radius; 2.25rem `--surface-2` circle with a play (or music) glyph in `--accent-text`, title 0.875rem / 600, host 0.75rem `--text-3`. A made picture, sound or video sits in `.media-pic` / `.media-made` with its `.media-acts` under it. Footnote marks `--accent-text` superscripts. Table header rows stick (`--bg`; `--composer` in the panel).
- Composer as the floating prompt bar (`overlay.slint`): 40 px, corners 20, text 14 px, quiet 32 px paperclip and a 24 px `--accent` send button centred on the round end; fill `--surface-2` white 8 % (`--bar-hover`, `--bar-focus`) under `--bar-lift` over `--ring`; Settings' `.qs-comp` mirrors it (B8); no border; a dragged file lays `--accent-soft` on it. File chips: own row, `--surface-2` pill, 20 px round ×. Buttons, to-end and Show more: 2 px `--text-3` `:focus-visible` outline.
- Voice: listening, `.vwave` (10 bars; newest 3 `--text`, rest `--text-3`); the partial `--text` at 60 %; the no-memory / blocked mic `--warn` / `--danger`. Its menu (`menu.css`) reads tokens mapped onto this page's.
- Accessibility: `html.calm` (`reduceMotion`) stops the caret, block fade, panel slide and button transitions, and scrolls jump. `#sr-live` (`aria-live="polite"`) announces the status line and how a turn ended, not streaming text. Native: the close only fades (`store::reduced_motion`).

## Rules
- **N43** Only the `qs.localhost` origin may talk to Rust, and only plain `*.html` pages and `lib/` files are served (`qsguard::served`, `is_origin`).
- **N44** Nothing in an answer loads from the web before a click, and `BODY.csp` in `answer.rs` equals the template's meta tag. `defuse` keeps addresses out of the DOM; `connect-src` stays `'self'`; favicons (unless off) are the one exception.
- **N45** Take a page with `claim` before a turn writes it; never write a page or its conversation outside a claim. Remove, Clear all and retention mark pages (`Deleting`) first.
- **N46** Never log a question, attachment name, path or page name; `worker.log` uses `disk::log_id` and "attachment N". Keys never leave memory except to their provider.
- **N94** The answer font travels only as a family name: Rust passes a bundled or installed name (`fonts::valid`), attribute-escaped (`pure::attr_escape`); the page applies it only with `style.setProperty` and the name CSS-quoted; a missing font falls back to Geist.
- **N118** A generating model's Screenshots reach no file: `Job.shots` is memory only, never in `Turn`, the conversation, a page or `.files`; a turn that sent them has no Retry.
- **T28** A new `qs-stream` op must work for a page that opens mid-stream: `AnswerPanel::stream` keeps ops per page and replays them on `stream-ready:`; `alive` is not kept.
- **B8** `LOGOS` in `qs-page.js` is copied by hand from `icons.rs`, and the Settings preview `qsPanel()` mirrors the page's look by hand.

## Related
- [answer-history](answer-history.md) - db, history page, titles, routing, import
- [rich-answers](rich-answers.md) - OpenUI answers (`panel.openui`)
- [native-ui](native-ui.md) - the prompt bar, Continue row; [voice](voice.md) - the composer mic's Rust side
- [settings-window](settings-window.md) - hosts the Chat panel page
- [design-core](design-core.md) - shared rules
- [models-and-providers](models-and-providers.md) - providers, endpoints, built-in models
- [steps](steps.md) - the Ask AI step with the chat panel, Chat panel step
