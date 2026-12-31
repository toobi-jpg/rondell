# Notes

The Note step adds to a note, opens one or closes the note window; the sticky note by the cursor takes the selection as a quote at its end. A note can hold files, folders and images (below); a button opens a panel of every note. The window is a WebView2 page (`notes.html`) over native glass; Rust owns the notes and the file, the page edits one note and posts it back.

## Key files
- `src/notes.rs` — `Notes` (window, placement, `panel_rect`, glass, close, `step`, `list_reply`, `page_message`, `foreground`, `loaded`, `quit`, `settled`), `Step`, `stepped`, `Shows`, `PAGE: Kind`, `load_later` / `read_file`, `save_later` / `saving`, the file and page JSON (`file_bytes`, `from_file`, `blocks_of`, `list_json`)
- `src/pure.rs` — `Note`, `NoteBlock`, `Note::add`, `Notes` (`open`, `leave`, `new_note`, `select`, `save`, `save_closed`, `add`, `add_quote`, `merge`, `list`, `title`, `is_empty`), `note_id_ok`, `NoteFg` / `note_foreground` / `note_released`, `notes_served`
- `settings/notes.html`, `notes.js`, `notes.css` — the page (not in Settings); uses `settings.css` (tokens, fonts, the panel's `.note-app`, shared with `notesPanel`). Settings → Notes: [settings-window](settings-window.md)
- `src/notes_files.rs` — files in notes, all on workers: `take` (drop), `paste`, `check`, `open`, `refer`, `refind`, `meta_of`, `picture`, `copy_bytes`, `save_copy`, `sweep`, `shown_in_folder`, `junction`, `kind_of`
- `src/pure.rs` — `NoteFile`, `FileSrc`, `Notes.pending` / `attach` / `file` / `blobs`, `clip_files`, `sweep_pick`, `blob_ok`, `inside`, `recycled`, `plain_path`, `file_meta`, `last_two`, `duration_text`, `items_text`, `dims_text`, `COPY_MAX` / `COPY_EXTS`
- `src/core/files/thumbs.rs` — `Owner::{Find, Note}`, `cards`, `card`, `png`, `encode_png`; `src/attach.rs` — `clipboard_files`
- `src/paths.rs` — `notes_file`, `notes_files_dir`; `src/panel.rs` — `Kind.files`, `Kind.drops`, `take_drops`
- `src/app.rs` — `Msg::NotesPage`, `Msg::NotesDrop`, `Msg::CloseNotes`, commands `note`, `notes-loaded` and `notes-thumb`, `notes_mut`, `restyle`, `tick`, `wake`, `Msg::Foreground` → `Notes::foreground`, `quit` → `Notes::quit` and waits for `Notes::settled`; `src/main.rs` — `Notes::new`, `notes::load_later`
- `src/core/engine/mod.rs` — `note_step`, `note_add`, `note_line`, `NoteStep`, `NoteAdd`, `note_command`; `settings.rs` — op `notes`; `core/capture.rs` — `source_host`, `Copied`; `core/types.rs` — `Press.source`
- `settings/steps.js` — `STEPS.note`, `noteFields`, `gotNotes`, recipes `note`, `note_sum`, `notes_panel`; `agent.js` — `SPECS.note`; `base.js` — `IC.notes`; `pills.js` and `core/rings.rs` — `AUTO_ICONS`; `mock.js` — Try it lines, op `notes` (`MOCK_NOTES`)
- `tests/notes.test.js` (the page), `tests/note-step.test.js` (panes, cards, Try it, migration, recipes); Rust tests in `notes.rs`, `notes_files.rs`, `pure.rs`, `capture.rs`, `engine/mod.rs`, `panel.rs`, `thumbs.rs`

## How it works

### Surface
- A `panel.rs` `Kind`: scheme `notes`, `http://notes.localhost/` (Slint has no rich editor).
- `Notes::new` makes a `Layer` of its own and a `Panel` owned by it. `open` places the layer over the cursor's work area, makes the glass with `Comp::shape_on(.., Surface::Note)` (theme: `restyle`) and shows the transparent page window over it.
- The page loads on the first open and is reused: open uses `Panel::show(true)`, close hides it with `hide_keep` (invisible, Low) after the page's final save (N72). After `IDLE` 120 s the WebView2 is dropped (`drop_webview`); no WebView2: HUD "Notes need the WebView2 Runtime".
- Served (`Kind.files`): notes allows `pure::notes_served` (`notes.*`, `settings.css`, `menu.*`, `.woff2`) of the exe's `settings/`; others `|_| true`. Notes only: `Kind.drops` `Some(Msg::NotesDrop)`, `Kind.links` false (off-origin navigation, new windows denied).
- CSP (T38): `default-src 'none'`; same-origin script, style, font; `img-src 'self' data:`; `connect-src 'none'`.

### Window, placement, glass
- Sticky note: `W` 300 wide, `MIN_H` 64 to `MAX_H` 276 high, `GAP` 16 right of and below the cursor, kept `MARGIN` inside the work area, placed where its full height fits (it never moves); the page posts `height:<px>`, Rust clamps it.
- Panel: `panel_size`, logical, `PANEL_W` 520 × `PANEL_H` 352 at first, kept across restarts (min 360 × 240; `remember` → `frame::keep("notes", …)`). `notes.place` `"last"` (default): where it was left (`panel_place`; `kept_rect` clamps it to a monitor); `"cursor"` or none kept: the note's top-left where it fits (`panel_rect`). The sticky note opens by the cursor; the panel ignores `height:` till the next open.
- Placement is the chat panel's `frame.rs` `Frame` (N82). The panel moves by the page's 12 px top band (`#drag`: `move:start|<dx>:<dy>|end`; Rust follows the cursor since the press) and resizes by five edge grips (`resize:start|<edges>:<dx>:<dy>|end`).
- Pin: `notes.pinned` (default off), `#pin` under the × in the panel (on = `--sel` + `--line-hi` rim); `pin:<0|1>` → `store::set_pinned("notes", …)`; `show` carries `pinned`, a settings change sends `{op: "pin"}` (`App::panel_restyle` → `Notes::set_pinned`, `Notes::set_place`). Pinned, a click outside never closes the panel (the sticky note does).
- In: `IN_MS` 160 (opacity, scale .96 → 1). Out: `OUT_MS` 200, fades to .96 where it stands; the page gets `hide` and fades on the glass's curve (`Comp::ease`), 160 ms from −20 ms; `tick` removes the glass and hides both windows. Reduced motion (`html.calm`: `show.calm`, op `calm`) only fades, glass too.
- The page takes the keys (`SetForegroundWindow`, `Panel::focus`).

### Closing
- Closes: Esc (the page posts `close`), the panel's ×, Alt+F4 (`Msg::CloseNotes`), a second press of the pill's hotkey, a click outside. All but a click outside give the keyboard back to the press's window (`back`, `UiEvent::Focus`).
- Second press: the step's command carries `target`, the press's window; `Notes::holds(target)` (open, and `target` is its layer, page window or one they own: `owns`) makes the App close the note instead.
- Click outside: `win::watch_foreground` → `Notes::foreground` → `pure::note_foreground(open, held, fg, down, pinned)` (pinned panel: `Keep`): own → `Hold`; Rondell's → `Keep`; another program → `Close` once the note held the foreground. A button down → `Wait` (`tick`, `PRESS_POLL`); on release `pure::note_released` closes only if another program is in front, no drop came, the cursor is off the note.
- Exit: `App::quit` → `Notes::quit` retries a failed save (`retry_now`), closes an open note (`hide` flushes its last edit), waits `FLUSH` 300 ms; the loop ends once `Notes::settled` and the turns are done, or at `QUIT_WAIT`.

### Storage (one writer)
- `paths::notes_file()`: `%LOCALAPPDATA%\Rondell\notes.json` installed (`paths::is_install()`), else `…\notes.dev.json` (T40; `cargo test` uses the test local dir).
- File: `{"v":1,"current":"<id>","notes":[{"id","created","updated","blocks":[{"t":"text","text"} | {"t":"quote","text","src"} | {"t":"file","id"}],"files":[…]}]}` (`files` only when the note has some). Ids are 16 lowercase hex (`note_id_ok`); times are ms since 1970. `from_file` drops bad ids and empty notes, sorts newest `updated` first.
- Read at startup on a `notes` worker (`load_later`) → the `notes-loaded` command → `Notes::loaded` → `pure::Notes::merge` (notes made before it stay). No file = "none yet". Failures are logged without content, said once in the HUD:
  - Not JSON: renamed to `<name>.bad`, notes start afresh: "Notes couldn't be read; saved a copy as notes.json.bad".
  - Can't be opened: `Read::Retry`, nothing written, read again at the next open: "Notes couldn't be read; trying again next time".
  - `v` other than 1, or a block type this Rondell doesn't know: `from_file` refuses it whole, `Read::Kept`, never written: "Notes were saved by a newer Rondell".
- Written whole and atomically (`store::write_atomic`) on a `notes save` worker, only once the read is `Done`; `save_later` keeps only the newest bytes in `SLOT`. A failed write's bytes go back unless newer wait (`write_waiting`): retried after 1 s to 60 s, at once on a newer save or Exit.
- A note is empty with no quote or file and only whitespace text. The current note may be empty while open; leaving it (new, another note, close) removes it; `file_bytes` never writes one. None current at open: a new one.
- A save makes that note the newest; one for a note removed as empty (the last save after the close) brings it back with content. A save while closed uses `save_closed`, so `current` never names a removed note.
- A note's title: first non-empty text or quote line, at most 200 chars.

### IPC
Page → Rust (`window.ipc.postMessage(string)` → `Msg::NotesPage` → `Notes::page_message`):

| Message | Effect |
| :--- | :--- |
| `ready` | Page loaded: send the pending (or current) `show` |
| `height:<css px>` | Sticky note only: clamp to 64–276, grow the glass (0 ms if reduced) |
| `save:<json {id, blocks}>` | `pure::Notes::save`; a `list` op if titles or order changed; write the file |
| `select:<id>` | Panel: open that note (the empty one left goes), `note` op, write |
| `new` | Panel: New note, `note` op, write |
| `panel` | The sticky note's All notes button: become the panel |
| `close` | Esc (not while an IME composes) or the panel's ×: `close(give_back)` |
| `move:…` / `resize:…` / `pin:<0\|1>` | Panel: move, edge resize (Placement above), pin |
| `drop:<token>` | A drop of files, posted with the dropped `File` objects (`chrome.webview.postMessageWithAdditionalObjects`); read by `panel.rs` `take_drops`, not `page_message` (`Msg::NotesDrop` → `Notes::dropped`) |
| `paste:<token>` | A paste with no `text/plain`: a worker reads the clipboard (`notes_files::paste`) |
| `open:<file id>` / `reveal:<file id>` | A row clicked (or Enter) / its Show in folder; `reveal` ignores a saved copy |
| `voiceStart`, `voiceStop`, … | Voice input, as the chat page's ([answer-panel](answer-panel.md)) |

Rust → page (`window.notesHost(op)`):

| `op` | Fields | Page does |
| :--- | :--- | :--- |
| `show` | `mode` (`note` / `panel`), `note {id, blocks, files [view]}`, `list [{id, title}]`, optional `quote {text, src}`, `voice` | Sets the mode, renders the note and list; a `quote` goes at the end, the caret on a line under it, saved at once; `voice.listen`: listens |
| `voice`, `voiceReady`… | as the chat page's `qsVoice` | Voice input (The page) |
| `note` | `note` (with `files`), `list` | Renders that note (after `select` / `new`) |
| `list` | `list` | Repaints the list (titles or order changed, the file arrived, a file moved) |
| `hide` | – | Flushes a pending save, fades out |
| `quote` | `quote {text, src}` | The note is open: appends the quote and a line under it at the end as one Undo step (no re-render, unsaved typing kept), caret under it, saves at once |
| `pin` | `pinned` | The pin button's state (also `show.pinned`) |
| `mode` | `mode` (`panel`) | A Note step showing the panel over the open sticky note: becomes the panel (`toPanel(false)`, nothing posted) |
| `add` | `text`, `quote` or `files [view]` | `addLive`: at the end as one Undo step, saved at once, no re-render; text as new lines (a last line with text is re-inserted with them) |
| `attach` | `token` (string or number), `files [view]` | One row per file at the token's point (one Undo step), saved at once; nothing for a token of a note no longer shown |
| `files` | `files [view]` | Updates the state and quiet line of the rows of the note shown |
| `thumb` | `id`, `url` (`data:image/…`) | Puts the picture in that file's row; a broken row keeps its glyph |

A `show` always sets the mode; All notes switches it on the page (it posts `panel`).

### The page
- Document model: the editor (`#ed`, `contenteditable`) holds one `<div>` per text line and one non-editable `<blockquote>` (`.qt` text, `.src` source) per quote. `serialize` makes blocks: adjacent lines one text block joined by `\n`, a quote its own, a file row (`.att`, `data-id`) `{t:"file", id}`. `render` builds a fresh editor per note, ending with an empty line. Note text goes in by `textContent`, never `innerHTML`.
- Plain text only: `beforeinput` stops formatting, paste inserts `text/plain`; only a drop of files is taken.
- Copy or cut with rows puts `text/plain` (names) and `application/x-rondell-note+json` (blocks, views); a paste takes that only if it is the page's last copy (`lastClip`).
- Saving: 400 ms after the last edit (`edited`), at once on `hide`, select, new, panel and close (`saveNow`), only when `dirty`. A cold open takes the foreground and holds keys (`Panel::hold_keys`; Esc closes) till `ready`, which sends them as `typed` and focuses the WebView; the page adds it + `typedEarly`.
- Quote on `show`: trailing empty lines go (unless after a quote), the quote goes in by `insertHTML` as one Undo step, caret on the empty line under it; a `quote` op does the same without removing anything. It slides up 8 px and fades in (fade only under reduced motion).
- The sticky note posts `height:` when its content height changes (`measure`; not before the first `show`). A reader at the bottom stays there; an insert puts the caret line in view (`caretInView`).
- Once scrolled, the faded top 52 px takes no clicks (a click scrolls its line into view; `scroll-padding-top` 60 px; N66).
- Panel list: a new row fades in, the rows below slide down (`--spring-flat` 430 ms; none under reduced motion). Empty notes aren't listed; "New note" is lit while the current is empty.
- Voice (`tests/voice-notes.test.js`): `#mic` 30 px under the pin or All notes (a sticky note ≥ 84 px); listening, Stop and a 40-bar wave in `#vfoot` (or an error line). Words heard: a `.vpart` span at the caret (not serialized), three dots loading, one behind; a final replaces it. Typing, Escape stop; another note, `hide`, voice off cancel. Right-click: `rondellMenu.open`. A mic lost after `voiceListening` keeps its words for the final.

### Quote source
- `capture.rs` `read_clipboard` also reads the clipboard's `HTML Format`; `source_host` takes the `SourceURL:` line (before the first `<`: the page can't forge it), an `http(s)` URL's host (`qsguard::scheme_host`). It lands in `Press.source`.
- `note_command`: `src` = `Press.source`, else the app's friendly name (`launch::app_name`), else the exe's stem (`notepad`).

### The Note step
- `{"type":"note","do":"add|open|close","note":"current|new|<id>","noteTitle","what","show":"sticky|panel|none"}`, defaults left out (missing = Add · current note · the selection · sticky); `noteTitle` only names a picked note, on this PC (N71). Close ignores the rest; Don't show is Add's only. Gives nothing.
- Migration (done in both the page and Rust): an older `selection: false` becomes `do: "open"`, `selection` dropped (`migrate_steps` keeps a `do` already there; `normSteps` sets `open`); `NoteStep::of` reads an un-migrated one as Open too. `{"type":"note"}` stays Add.
- Run (`note_step`, `pill` worker): Add finds `what` (`note_add`; empty = `{selection}`): Explorer's selected files as shortcuts (never as text), else selected text as a quote.
  - `{sN.picture}` (`shot_jpegs`) or `{picture}` (`ctx.shot`) as a saved copy "Screenshot.jpg" (`notes_files::picture` → `copy_bytes`); a lone reference (`lone`) to a model's picture as a copy of its PNG (`NoteAdd::MadePicture`, `picture_as`), to its sound, video or file as a copy (`NoteAdd::MadeFile`, `notes_files::made_file`: `pure::MADE_EXTS`, ≤ 25 MB), never a shortcut.
  - Else the filled template as text. No Screenshot, or Don't show with nothing to add: the status pill says "Note: nothing to add".
- `note_command` sends `{cmd:"note", do, target}` plus `note`, `show` and one of `quote`+`src` / `text` / `files` (`notes::made_json`) with `hud` for what wasn't added; Close only `do` and `target`.
- Try it (`note_line`, N31; `mock.js` mirrors it): "Would add the selection to the current note"; `named_what` names the datum, a picked note is its `noteTitle` cut to 40, or "the note you picked" without one.
- App `Notes::step` returns the status pill's text. Close, or a Show but Don't show with `holds(target)`, closes; `back` kept unless it's the note's own.
- An id unknown while the file is read (`waits`) queues (`queued`); `loaded` runs them in order, a failed read says why (`unqueue`).
- `stepped` (no windows): Current → `open`; New → `new_note`; an id → `select`, else "Note: that note is gone". The addition goes to the live editor (`quote` / `add` ops) when that note is shown and ready, else into the note (`Note::add`). Shown on another note: a `note` op switches the page and `check_files` runs; Show panel over a sticky note resizes (`panel_rect`) and sends `mode`.
- `notes::Shows` decides the page's op: open and ready, a live op; loading, one `show` waits (`pending`): a second quote goes into the note in Rust (`add_quote`), a close before `ready` or a note switch writes it into its note.
- Settings op `notes` (`settings.rs`, UI thread, `Notes::list_reply`): `{op:"notes", notes:[{id,title}], loaded}` newest first (`loaded`: read Done; Retry reads again), an empty title `""`.
- Pane (`noteFields`): What to do (Add to a note · Open · Close), Note (`notePick`: Current, New, the titles, an empty one "Untitled"; an unlisted id shows its `noteTitle` "(it's gone: pick another)", without a title "It's gone: pick another"; until the list is read, its `noteTitle` or "The note you picked"), Add (`inRow`, `noteTakes`), Show (Sticky note · Panel · Don't show). Close shows only What to do. Cards (`noteShort`) never say "note". `editor.js` `NOT_TPL` lists `do`, `note`, `noteTitle`, `show`.
- Recipes: `note` Sticky note, `note_sum` Summarize into note (Ask AI, then Note `{s1.answer}`), `notes_panel` Open notes panel. Icon `notes` in both `AUTO_ICONS` and `IC.notes`.

### The light build
`src/light/notes.rs` (`Notes`, the same methods; `Book`) and `ui/light/notes.slint` (`NotesWindow`) stand in for `notes.rs` and the page: a Slint window over the same glass (`light/shell.rs`), made at open and dropped after the fade. Placement, closing, the note step, files and the one writer (`notes_model.rs`) are as above; no voice input.
- `Book` keeps the file as JSON and edits it in place: a block or field it doesn't know stays, an unknown block is a row without buttons, and its blobs aren't swept (`Book::blobs`). `v` other than 1 is refused (`Read::Kept`).
- A row per block (`NoteRow`), and an empty text after the last quote or file. What's typed is in the row at once; `pull` puts it into the `Book` before anything else happens to the note, `write` follows 400 ms after the last edit, at close and at Exit.
- The window's callbacks come as `Msg::NotesPage` (`page_message`: `edited`, `join:<key>`, `remove:<key>`, …), files dropped as `Msg::NotesDrop`. Drops and pastes go to the note's end.
- Remove joins the texts around a row; a saved picture is asked about first. Backspace at a text's start joins it with the text above, or picks the row above, which Backspace then removes. No Undo across rows.
- A quote's source opens when it's a site or an http(s) address (`link`). The panel's list has a search, dates and Delete (asked first).

## Files in notes
A note holds files, folders and images as non-editable rows (`<div class="att" data-id contenteditable="false">`), each a `{t:"file",id}` block. Rust keeps the files; the page knows a file only by its id and a view (`{id, name, kind, state, meta, copy}`), never a path.

### Shortcut or copy
- A file or folder on disk is a **shortcut** (`FileSrc::Ref`): the file stays where it is. Pixels with no file (a screenshot, "Copy image") become a **copy** (`FileSrc::Copy`), a PNG saved by Rondell.
- A clipboard that names files (`CF_HDROP`) is always shortcuts, even when it also carries image pixels (`pure::clip_files`). Pixels alone: the registered `PNG` format, else `CF_DIBV5` / `CF_DIB` as a PNG by WIC (`dib_png`). Read on a worker under `win::clipboard_lock()` (N68), retried for 100 ms.
- A dropped or pasted path inside `%TEMP%` or the WebView2 profile folder (`paths::webview_data`, `pure::inside`) is saved as a copy, never referenced. Only `pure::COPY_EXTS` (png, jpg, jpeg, gif, webp, bmp) WIC reads qualify; else the HUD says "Couldn't add that file".
- A copy is at most `COPY_MAX` 25 MB and `pure::PIXELS_MOST` (100 MB RGBA), else HUD "Images over 25 MB can't be added" (a compressed DIB too; one with missing rows: "Couldn't add that file"). A pasted image is "Pasted image.png"; a missing path is left out silently.
- Drops (T42): the page posts `drop:<token>` with its `File` objects synchronously; `panel.rs` `take_drops` (a second `add_WebMessageReceived`, own origin only) reads the paths and sends `Msg::NotesDrop(text, paths)`. The token numbers the drop point (`caretRangeFromPoint`; after a row or quote; a paste: the caret, else the end); Rust parses a `u32` (`token_of`) and returns it in `attach_op`.
- One drop or paste adds at most `TAKE_MOST` 64 files (HUD "Only the first 64 were added").
- Both paths end in `Notes::attached`: each file gets an id (`new_id`), its first facts go in `facts`, `pure::Notes::attach` puts it in `pending` (kept for the session: the page may hold any of them), the page gets an `attach` op, then previews and property facts.

### Stored model
- `files` of a note (`file_json` / `file_of`): `{id, name, ref: {path, vol, rel, fid, dir?}}` or `{id, name, copy: {blob, bytes, w, h}}`. `vol` is the volume GUID path, `rel` the path below it, `fid` the 128-bit file id as hex (`FileIdInfo`); all three are empty for a network path. `dir: true` marks a folder. `v` stays 1.
- `from_file` drops a file with a bad id, a ref with no path, a copy whose blob isn't `<sha256 hex>.<image ext>` (`pure::blob_ok`), a file block naming no file of its note, and files no block names. `Note::is_empty` counts a file as content; `title` falls back to the first file's name.
- `pure::Notes::save` keeps a file block only if its id is a file of that note, in `pending`, or a file of another note (a row cut or copied there: own record, shared blob); any other block is dropped. The note keeps the files its blocks name; one whose row was removed waits in `pending` for Undo. A moved file updates every record with its id (`set_file`).
- Copies: `paths::notes_files_dir()` = `%LOCALAPPDATA%\Rondell\notes-files\<sha256>.<ext>` (`notes-files.dev\` for test builds, like T40). `save_copy` writes the blob at attach time, before the page's save can name it, through a temporary name and a rename (`write_blob`); the same bytes share one blob.
- Sweep: once the notes read is `Read::Done` and the read found a notes file and read it whole (`notes::sweeps`: not with none yet, not after one was moved aside to `.bad`), a `notes sweep` worker deletes blobs that no note or pending file names and that are older than 1 h (`pure::sweep_pick`; only `blob_ok` names).

### Facts and re-find
- `kind` (`kind_of`): `image` (a copy, or by extension), `video`, `pdf`, `folder` (`dir`), else `file`. `state`: `ok`, `missing` ("Not found") or `offline` ("Drive not connected").
- `check_files` runs on show, on the page's `ready` and on select (a `notes files` worker): `notes_files::check` re-finds each file, then `Notes::checked` stores the facts, sends a `files` op, keeps a moved file's new name and place (and writes the notes file when one moved), then asks for previews.
- Re-find (`refind`): the path if still on `vol` with `fid`; else `vol` + `rel` (drive letters don't matter); else `OpenFileById(fid)`. In `$Recycle.Bin`: missing. Another file at its path: follow the original by id, else keep the new `fid`. An unopenable volume is offline (no `vol` and no root: missing).
- A network path (`pure::unc_path`: UNC or mapped drive) and a link (never followed: `FILE_FLAG_OPEN_REPARSE_POINT`) are not looked at on show, only on a click or Show in folder; a network one's quiet line is its folder label.
- Quiet line (`meta_of`; `pure::file_meta` joins the non-empty parts with " · "): the folder's last two names (`query::folder_label`, `pure::last_two`: "Documents › Taxes"), then a folder's item count (`pure::items_text`, up to "999+ items"), a video's length, an image's "w × h", else the size. A copy shows "w × h". A cloud placeholder, offline file or link (`pure::icon_type_only`, N57) isn't read. A broken row: its state.
- Property reads (third-party handlers) come later: `Notes::props` → `notes_files::props` on a `notes props` worker, each line a `files` op. Busy `STUCK` 10 s hangs that file for the session; with `PROPS_MOST` 4 stuck none starts (`Reads`).
- Names, paths and facts are never logged (N52, N71).

### Open, Show in folder (N77)
- A click or Enter on a row posts `open:<id>`; `Notes::open_file` finds the file by id (unknown id: nothing) and runs `notes_files::open` on a `notes open` worker: re-find first (a moved file updates and the row's state follows), then `launch::shell_open`. A failure is said in the HUD ("Open: …").
- An allowlist (`shown_in_folder`): documents, sheets, slides, PDFs, images, audio, video and folders (attributes at the click) open in their default app; anything else (programs, links, scripts, macro Office files, HTML, SVG, unknown) is shown in its folder (`launch::reveal`), judged by the stored and the final name (`shown_at`: no 8.3 hiding).
- Show in folder (`reveal:<id>`, on hover or focus, in a 24 px slot kept at the end of the row) is for shortcuts only. A saved copy has none, and `open_file` ignores a `reveal` for one. A copy opens from its blob in the default app.

### Previews
- `thumbs::cards(note, files, scale)` queues `Owner::Note` jobs on the same `file icons` workers as Find files; a Find files list never drops a note's. More for the same note wait after its others (a file already waiting isn't asked twice); a request for another note replaces them. A job's side is `CARD` 430 logical px × the monitor scale.
- `card`: the shell's thumbnail only (`SIIGBF_THUMBNAILONLY`), whole (`pure::fit_box`), as a PNG data URL (`thumbs::png`). A folder, a type with no thumbnail handler, and anything that gets only its type's icon (network, cloud, offline, links: N57) has none; the row keeps its glyph.
- Each comes back as the App command `notes-thumb` → `Notes::thumb`, which forwards it only for a file of the note shown or pending.

### The rows
- Row: min 48 px, radius 16, `--s1`, padding 0 6 0 8, gap 10, 4 px apart (8 from text). 32 px thumb (radius 10; the thumbnail or the kind's 16 px glyph on `--s2`), name 13/600 on one line (`elide` cuts the head to a prefix + "…", keeping its end; re-cut on resize and late fonts), quiet line 12/500 `--t3`, a 24 px end slot always laid out. Hover `--hover`. `title` is the full name.
- Broken: the not-found or drive glyph in `--t3` on `--s1`, name `--t2`, the state in words as the quiet line in `--danger` at 80 %, no Show in folder.
- Panel only: after 300 ms on an image row with a thumbnail, the thumbnail grows to a 16:9 preview above the name (`--spring-flat` 430 ms, rows below slide), scrolled into view at the editor's edge (N66); none under reduced motion (N12).
- The caret never lands inside a row. Backspace / Delete on a focused row, or at the edge of the next line, removes it (one Undo brings it back), leaving a line break between two lines.

## Look
- Glass (`Surface::Note`): the theme's panel glass, tint up so over white it's never lighter than `NOTE_LEVEL` 0.25 (Clear 75 %, Acrylic 85 %, Liquid 91 %), Liquid's sheen to `NOTE_SHEEN` 6 %; Flat opaque. The page's `--t3` is `#a3a29a`. Text holds 4.5:1, quiet text, the red, icons and the caret 3:1 over any desktop (`tests/notes.test.js`, B11).
- Text 14/500 `--t1` (line 1.55); caret and quote rule `--accent-text` (`#eeeae3`); selection the accent at 28 %. A quote: 2 px inset line on the left, 12 px padding, source 12/500 under it in `--t3`.
- Sticky note: padding 20/40/20/22 (the right 40: All notes' own gutter, N66); once scrolled, the older lines fade over the top 40 px. Empty: caret only, no placeholder.
- All notes button (`#all`): the shared `.icon-btn.sm`, round, icon-only, top right (`aria-label` "All notes"), quiet until hover or focus. Close: `#x`, panel only.
- Panel: list 184 px (36 px pill rows 13/600, the open note `--accent-soft`, first row "New note"), a hairline, editor padding 20/52/20/24, first line 16/600.
- Tokens: `settings.css`; icons: Iconoir paths in `notes.js` (`icons.js` not served).

## Rules
- **N71** Never log, export or send note text or quote sources. `notes.rs` logs only that a read or save failed; notes are not in Export, the pill builder, a prompt or a share.
  - A Note step's `noteTitle` is the picked note's first line, so it stays here too, from every lane: `dropNoteTitles` in `agent.js` (`sharePill`, `blankApiSecrets`, `shown`), `strip_export` in `settings.rs`. The note's id goes along. `keepUnseen` puts the title back after a builder's edit, by the note's id. A share or file that has a title is still read.
- **N72** The page posts its final save before the note closes: `hide`, select, new, panel, × and Esc all call `saveNow` first. A late save for an emptied, removed note is accepted; one lost to a closing window is lost.
- **N73** Only `notes.rs` writes the notes file, whole and atomically through `store::write_atomic`, never before the startup read finished and never over a file it couldn't take (not JSON: moved aside to `.bad` first; unopenable or from a newer Rondell: left alone).
- **N74** The page never receives or sends a path: views carry id, name, kind, state, meta and copy; `open:` / `reveal:` carry an id. A save naming a file id Rust didn't make has that block dropped.
- **N75** Saved copies are swept only after an existing notes file was read whole (`Read::Done`, `notes::sweeps`), only blobs no note names, older than 1 h, with names `pure::blob_ok` accepts.
- **N76** A file on disk is only a shortcut: a clipboard naming files (`CF_HDROP`) wins over image pixels; only pixels with no file and paths inside `%TEMP%` or the WebView2 profile become a copy (25 MB at most).
- **N77** A click on a note's file opens it only when it is a folder or an allowlisted document, sheet, slide, PDF, image, sound or video (`shown_in_folder`, judged by the real name too: `shown_at`); anything else is shown in its folder, and so is a folder named `name.{CLSID}` (`junction`: Explorer would open a shell object). Never a deny-list.
- **T38** The CSP is set twice (`PAGE.csp` in `notes.rs` / `clip_panel.rs`, the `<meta>` in `notes.html` / `clip.html`); keep them equal.
- **T39** The notes and clipboard pages are served by name: a new file goes in `pure::notes_served` / `clip_served` or 404s.
- **T40** Test builds and live runs use `%LOCALAPPDATA%\Rondell\notes.dev.json` and their own panels file (`paths::panels_file`), never the installed copy's.
- **T41** A copy's blob is written (`save_copy`) before the page's save can name it; nothing else keeps it until then, hence the sweep's 1 h age.
- **T42** wry's drag-drop handler must stay unset: a drop reaches Rust only as the page's synchronous `drop:<token>` with its files (`Kind.drops`, `take_drops`); a list read after an await is empty.
- **B11** `NOTE_GLASS` in `tests/notes.test.js` is a hand copy of `pure.rs` `NOTE_LEVEL` / `NOTE_SHEEN`: change them together.
- **B12** `notesPanel` in `settings/sections.js` (Theme and Notes previews) hand-copies the DOM of `notes.html` and `notes.js` `renderList` (`.nrow`, `.add`, `#pin`, `#x`); only the `.note-app` CSS is shared: change them together.

## Related
- [answer-panel](answer-panel.md) — the other WebView2 panel · [steps](steps.md) — the step catalog · [voice](voice.md) — the mic's Rust side
- [find-files](find-files.md) — the thumbnail workers (`Owner::Note`), N54, N57 · [file-index](file-index.md) — `rules` (kinds, `runs_when_opened`) · [native-ui](native-ui.md) — glass (`Comp::shape_on`, N16) · [hotkeys-and-gestures](hotkeys-and-gestures.md) — the press and its capture
