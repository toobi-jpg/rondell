# Answer history

The history is every answer page Rondell keeps: one row per page in `answers.db` (SQLite) in the answers folder (`paths::answers_dir`: `%APPDATA%\Rondell\Answers`; a test build's is `<root>\QuickSearch\Answers`, git-ignored). It also has the history page `index.html`, titles, retention, routing into a recent conversation, and chat import. All of it is in `core/answers/` and runs on workers, never the UI thread. The panel and page that show it: [answer-panel](answer-panel.md).

## Key files
- `core/answers/db.rs` - `answers.db`: `with` (the one connection behind one lock), `open`, `put`, `entries`, `latest`, `delete`, `set_title`, `set_vec`, `recent`, `untitled`; set-aside of a damaged file
- `core/answers/history.rs` - history lines (`entry`), `safe_name`, `remove`, `expire`, `index_data`
- `core/answers/worker.rs` - `update_history`, `write_index`, `retention`, `remove`, `sweep`, `delete_answers`
- `core/answers/title.rs` - titles and summaries: `kick`, `backfill`, the background worker
- `core/answers/session.rs` - routing: `provider`, `warm`, `route_later`, `route`, `continue_in`, `FLOOR`, `SURE`; `pure::session_repeat`, `session_route`
- `core/answers/import.rs` - `page_op`: chat import; `settings.rs` (`chatsPick`, `chatsImport`); `core/mod.rs` (`UiEvent::ChatsImport`)
- `core/answers/mod.rs` - `show_history`, `show_last`, `conversation`, `last_answer`; `core/tray.rs` - tray History and Last answer (`UiEvent::ShowAnswers {last}`)
- `QuickSearch/lib/qs-page.js` `historyPage()`; `app.rs` `Cont` and `overlay.slint` - the Continue row
- Tests: `core/answers/tests.rs` (`cargo test answers`; `tests/fixtures/import-*`), unit tests in `db.rs`/`session.rs`/`history.rs`/`title.rs`, `tests/import-chats.test.js`, `panel.test.js`, `stream.test.js`

## How it works

### The database and the history page
- `answers.db` (WAL, 5 s busy timeout) has one row per page: `answers(id, file UNIQUE NOCASE, question, label, created, updated, files (JSON), sources, usd, error, followups, title, summary, titled_at, vec, vec_key, provider)`, an index on `updated`, and `meta` (`version`, `import`, `logScrubbed`). `provider` = the conversation's `cfg.provider`, written with each turn's line (a line without one keeps the old value; an older file's rows get ""; such a row is never routed to).
- Order: `entries` = `created DESC, id DESC`; `latest` (Last answer, `conversation`) = a turn's row before an imported one (`provider != ''`), then `id DESC` (`created` is local time). A follow-up updates its row in place.
- One connection behind one lock (`db::with`): a turn's history update, retention, Remove and a title's write hold it for their whole read-change-write. Workers only; it opens on first use.
- `index.html` is rewritten from the db after each change (`write_index`: atomic, no vectors, current template); the panel loads `/index.html?shown`; `history::index_data` gives `{kind:"index", entries}`.
  - `historyPage` lists title (else question), summary and a meta line; first 100 matches, "Show more (N)" adds 100; search matches title, summary, question, label, file names, date; trash per entry and "Clear all" (asks first) only in the panel. Deleting posts `delete:{files|all}` ([answer-panel](answer-panel.md)).
- A history.json in the answers folder (the older history format) is imported on first open, oldest line first (an existing row is kept unless the line is newer), then renamed `history.json.migrated` (and again if a new one appears). Unreadable now: stays for the next start; unparsable: `history.json.bad`; never written over.
- A db SQLite will not open (`SQLITE_NOTADB`, `SQLITE_CORRUPT`) is renamed `answers.db.bad` with its `-wal`/`-shm` (`bad2` … when taken) and a new one starts from `history.json.migrated` when there is one (later answers are not listed; their pages stay).
- Tray (read files, so on a worker): **History** = `show_history` (opens `index.html`; "No answers yet" if absent), **Last answer** = `show_last` (`last_answer`: a search still running, else the history's first page, else the newest page file).

### Remove, Clear all, retention
- Remove / Clear all: `delete:` -> `UiEvent::QsDelete` -> `answers::delete` (answers folder and plain `*.html` names only, never `index.html`; `worker::remove` on a worker) under the history lock: pages are marked (`Deleting`) first, so a page is either claimed by a turn first (and kept) or never claimed (a follow-up on a marked page is refused).
  - Each page goes with its conversation file and attachment folder; only pages in the history, never one a turn writes. A line goes only once its page did; `index.html` is rewritten. Clear all (`sweep`) also removes pages, conversations, attachments and leftovers the history does not list, never `answers.db`, its WAL files, `history.json.migrated`, logs.
- WebView2 keeps no question (N108): the chat panel is InPrivate (`Kind.private`: history, cache in memory only) and every WebView has general autofill and password saving off (`with_general_autofill_enabled`, `no_password_saving`; the page's composer and search `autocomplete="off"`).
  - Clear all also runs `Panel::forget` (`answer.rs` `delete:`): the panel's InPrivate data, then `clear_kept` with every kind on the kept profile (`%LOCALAPPDATA%\Rondell\WebView2`, Settings' and notes'). `clear_kept` also clears that profile's history, autofill, passwords, disk cache and cache storage once a run (`SWEPT`, the first WebView), so nothing an earlier version kept there stays.
  - It works through a WebView of its own in a never-shown top-level window (a panel's child would get the panel's focus: `WM_SETFOCUS` goes to the first child), closed when done.
- Retention: `panel.keepDays` (default 90; 0 = forever). A new search (`update_history(…, expire)`) deletes answers whose last activity (`updated`; older lines: the page file's date; a follow-up counts) is older, marking pages as Remove does (a page a turn writes is spared). A page that cannot be deleted keeps its line until the next search.

### Titles and summaries (`title.rs`)
- The small built-in model of this PC (`builtin::small_model`: 2B where the 4B is recommended, else 0.8B or the only one downloaded; never fetched for this) writes them; never the answer's own model or its system prompt.
  - Request: `panel.titlePrompt` (instructions only; default in `Rondell.defaults.json`), then the conversation in `<conversation>` (selected text, questions, answers, cut to `CONVERSATION_CHARS` 6000), then "Reply with JSON only", with a JSON schema `{title ≤ 80, summary ≤ 400}` (`response_format`), thinking off, 700 tokens.
- The title is cleaned to one line without quotes or full stop; an empty one keeps the fallback (`pure::short_title`) and still marks the row titled. A new title drops the row's vector.
- When: a turn that wrote its history calls `title::kick(file)` at once (a follow-up resets `titled_at` and asks again); a write is dropped when the row's `updated` changed during the request. Rows without a title (`backfill`) are done in the background, newest first, `BETWEEN` 2 s apart, only while the PC is idle (file search's gate `files::Gate` at `HIGH`: idle a minute, no full-screen app, on AC, CPU calm, memory free), re-checked every `LATER` 60 s.
- Never on battery (`files::on_battery`, `core/files/gate.rs`; routing runs on battery too).
  - The model is leased only when loaded (`builtin::lease_loaded`) or, with the chat slot empty, started as standby (`builtin::standby_warm`, `LOAD_WAIT` 90 s; request `ASK_WAIT` 60 s); never put in another model's place. A request for another model (`server::acquire`) cancels the title request through the lease's token; it is asked again later.
  - A title that came back touches the server (`builtin::touch`) so a standby model is not stopped idle. A failed request is not retried this session until the page's next turn (`tried`).

### Routing a prompt into a recent conversation (`session.rs`)
- Setting: an Ask AI step's **Follow up recent answers** (shown with **Show in the chat panel**) (`continue`, off unless set). A model that makes something is never routed (`session::provider`, `answer_step`). Only a prompt-bar question typed with nothing selected is routed (`rings.rs` `route`): the check compares only the typed text, so the same question over new selected text would land in the old text's conversation; such a bar never shows the Continue row.
- Wiring: the bar sends `UiEvent::Draft {pill, bar, seq, text}` (seq 0 = bar just opened -> `session::warm`; else `route_later`) `CONT_PAUSE` 300 ms (`app.rs`) after typing stops, only for a pill whose `session::provider(settings, pill)` is Some: its `continue` Ask AI steps' (with `panel`) model provider (`builtin` and `local` each their own).
  - Steps that disagree route nothing. A worker runs only the latest text (`Latest`); the reply is the App command `continue {bar, seq, text, file, title, model}` (null = none), shown by `Cont`/`cont_reply`. Enter before the check finishes waits `CONT_HOLD` 700 ms then sends as new; typing meanwhile drops that Enter. A panicking check is no match.
  - The Continue row's keys and look: [native-ui](native-ui.md).
- Candidates: `db::recent(provider, window, MAX 10)`: `window` = `panel.continueMin` (`store::continue_min`: 15, 60, 240 or 1440 minutes, another number the nearest, default 60; Settings → Chat panel → *Continue chats*, a dropdown under *Keep answers*), read at each check; that provider only, active within it, no failed line, none without a conversation file, none a turn is writing, newest activity first.
- Vectors: each row's is e5's (`builtin::embed_model`) of its title, question and summary (the answer's first `ANSWER_CHARS` 300 if no summary), as a `query: ` like the prompt's; made when a check or the warm-up first needs it, kept with `vec_key` = embedder key + a hash of title, question, summary and `updated`. A row without a vector is never compared.
- Decision (`pure::session_route`): a prompt that repeats a candidate's question (`pure::session_repeat`: lowercase, letters and digits of any script, one space between words) goes to the newest such conversation with no model, whatever a model would say.
- Else the most similar conversation from cosine `FLOOR` 0.75 up goes to the small model as Rondell's yes/no (`route::yesno::prompt`, `QUESTION` in `session.rs`, over "Earlier conversation (N minutes ago)", title, question, summary, "New message").
  - Yes from `Small::yes_at` (2B 0.41, 0.8B 0.6, from `pure::small_role`), and its answer stands. When it can't answer (no small model, off, not loaded, cancelled by a request for another model, failed), e5 alone routes from `SURE` 0.94 (set high, so that a prompt which repeats none stays below it).
  - The small model is used only while loaded (the check and the warm-up start it into an empty chat slot only). Waits: embedding `EMBED_WAIT` 10 s, yes/no `ASK_WAIT` 5 s. Prompt and text are never logged; a failed check, or no embedding model without a repeat, goes to `rondell.log` once.
- Sending: `continue_in(settings, file, question, files, provider)` runs on the pill's worker: claims the page, checks the conversation's `cfg.provider` against the step's (`start_follow`'s `only`), writes the bar's files as `NewFile::Path` and the pending turn, sends the `answer` command, starts the turn on the conversation's own model, system prompt and web search.
  - The question is the step's. A page a turn has, being deleted or gone, a conversation that refuses the files, or another provider: returns false and the step starts a new search. A quick Ask AI step (Jev) before the panel Ask AI step does not ask Jev about a question sent into a conversation (the If after it takes its no lane); a new question goes to Jev first.
- The thresholds were tuned only by leave-one-out, on a small set of cases.

### Importing chats (`import.rs`)
- Settings -> Backup -> **Import chats…**: `chatsPick` -> `settings.rs` Open dialog on its own thread ("Chat exports (*.zip, *.json, *.html)"; null = cancelled) -> `chatsImport {path}` -> `UiEvent::ChatsImport` -> `reply_later` -> `import::page_op` on a worker, sending `chatsProgress {n}` (at most every 250 ms) and answering `chatsImported {ok, added, updated, same, skipped, cut}` or `{ok:false, error}` (panic: `page_error`). One import at a time (`BUSY`).
- ChatGPT export (ZIP or conversations.json: the `mapping` tree from `current_node` up its parents, or the newest leaf; `user`/`assistant` `text`/`multimodal_text`/`audio_transcription` text, an image as "[Image]"; hidden (`is_visually_hidden_from_conversation`), tool, code, browsing and reasoning messages dropped; attachments "[Attached: name]"; citation marks removed; title "New chat" = none; `create_time`/`update_time` in seconds).
- Claude (same containers: `chat_messages` text blocks only, images/attachments as placeholders; with `parent_message_uuid` the newest message up its parents; `name`, `summary`; ISO times with any offset).
- Gemini (Takeout ZIP, entry with "gemini" in its path; MyActivity.json or .html: entries titled "Prompted …" or with an answer; JSON `safeHtmlItem` and `attachedFiles`, HTML one `outer-cell` per entry; the answer's HTML converted back to Markdown (`html_md`); no conversation id, so prompts less than `SESSION_GAP` 30 min apart are one chat; HTML times use English month names, read in this PC's zone).
- Reading: a ZIP is read through `builtin::zip` (ZIP64 too), each wanted entry streaming as it inflates.
  - A JSON array is cut into elements as it comes (`each_element`, one conversation at a time, `MAX_ELEMENT` 256 MB; a bare scalar past `MAX_SCALAR` 4 KB fails the import as not an export); Gemini HTML is read whole.
  - Bytes count as they inflate (`Capped`): past `MAX_ENTRY` 4 GB per JSON file or entry, `MAX_HTML` 256 MB or `MAX_TOTAL` 8 GB per import (tests: 256/512 MB) it stops with "That file is too large to import." (never `cut`). A run of one side's messages is one; the assistant's words before the first question are dropped; a question without answer is kept with "No answer in the export.".
  - Non-conversations and bad ZIP entries count as `skipped`; a file that ends inside its array keeps what came before (`cut`); history and titles catch up even if an import stops part-way. Errors: "That file isn't a ChatGPT, Claude or Gemini export.", "There are no chats in that file."
- Output per chat, in the shapes a turn leaves: the page (`Turn::page` shape: first exchange = the answer, the rest `followups`, each with `question`, local-time `created`, a nonce from the chat's id and turn number, `parts: [{t}]`, no sources, `usage.usd` null; `label` "ChatGPT · <model>" likewise; `imported: {from, id, updated, turns}`).
  - The conversation file (`cfg` on the user's first model of the chat's provider (OpenAI, Anthropic, Google), else their first; `STANDARD_SYSTEM` with the import's date; web search where the provider has it; `messages` in its format; no models = no conversation, `followup:false`).
  - The history line with `updated` = the import's time (Keep answers counts from it), `provider` empty (never routed to until a follow-up there writes the conversation's), and the source's title and summary (`set_title`; else the small model titles it). `index.html` is written once at the end.
- Idempotent: a chat lands on the same page every time (name: UTC start + source + fnv1a of source and id; no question in it, as `log_id` wants); an existing page is replaced only when it is an import nobody followed up (`followups` still number `imported.turns`) and the export's `updated` is newer; a page a turn has or Remove is taking (`claim`) is left alone. A follow-up on an imported chat sends the whole chat. Images and files stay placeholders. `worker.log` gets counts only.

## Rules
- **N47** The history lock `answers::db::with` is workers-only and makes a read-change-write one step for turns, Remove, retention and titles.
- **N48** Titles use only the small built-in model and `panel.titlePrompt`, never the answer's model or system prompt. They never run on battery.
- **N108** Question text stays out of WebView2's profile: every WebView has general autofill and password saving off and the chat panel is InPrivate (`Kind.private`). Page names and titles start with the question, and a sent follow-up would go whole into the profile's autofill table, both out of reach of Remove, Clear all and uninstall.
- **N49** A prompt is routed only into a conversation on the provider of the pill's Ask AI step that shows the chat panel (with continue). `session::provider`, `db::recent` and `start_follow`'s `only` each check it.
- Never log a prompt, selection, title, chat title or file name from routing or import. `worker.log` gets counts and `log_id` only.
- **T29** `answers.db` is the history: `index.html` is rewritten from it and editing it changes nothing. A vector is valid only with a matching `vec_key`; whatever feeds it must change the key.
- **T30** Import's page name must stay stable (source id, no question) or a re-import duplicates chats. Imported rows have `provider` "" and are never routed to.

## Related
- [answer-panel](answer-panel.md) - the panel and page
- [native-ui](native-ui.md) - prompt bar, Continue row
- [models-and-providers](models-and-providers.md) - small model, e5, leases
- [settings-window](settings-window.md) - Backup and Chat panel pages
- [steps](steps.md) - the Ask AI step's Follow up recent answers, the Chat panel step (Open by words uses `answers::conversation`)
