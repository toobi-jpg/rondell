# Find files: the bar, the query, the ranking and the launcher

The **Find files** pill and the prompt bar grown into a result list: a `files` step searches the index ([file-index](file-index.md)) and shows files, with installed apps and Windows settings pages (`core/launcher/`) above them. UI: `ui/overlay.slint`, `app.rs`; search, rerank, icons and previews run on `core/files/` workers (`CoreMsg` back). The step is `{type: "files", query}`: `query` a template (empty = what you type, else the selection); it ends the pill. Try it searches too.

## Key files
- `core/files/query.rs` — `understand(query, Clock)`: kind, time, folder words → `Filters`; `terms`, `marks`, `excerpt`, `when`, `size`, `folder_label`; rule-based, builds alone
- `core/files/mod.rs` — `find_as` (the pill's search), `find_later` (the bar's debounce), `step_results`, `results`, `rerank_later`, `after_shown`, `launch_rows`, `warm`, `RERANK_WINDOW`
- `core/files/rank.rs` — rerank text/N/order, `with_use` (the rest is shared with the index, see [file-index](file-index.md))
- `core/files/preview.rs` — the preview panel's look (The preview)
- `core/files/thumbs.rs` — row icons and thumbnails on `file icons` workers (`request`, `forget`; `cards` for the note window's file rows, `Owner::Find` / `Owner::Note`)
- `core/engine/mod.rs` — the `files` step in `run_step`, `pill_finds_as_typed`, Try it's line; `core/engine/launch.rs` `shell_open`
- `app.rs` — find mode: `find_view`, `find_show`, `find_reply`, `find_rank`, `find_more`, `find_open`, `find_pick`, `find_icon`, `find_files_order`, `find_reach`, `fit_bar`; constants `FIND_ROW`, `FIND_MORE`, `FIND_PAD`, `FIND_NOTE`, `FIND_SHOWN`, `FIND_WAIT`, `FIND_SLOW`, `FIND_HINT`
- `ui/overlay.slint` — `FileRow`, `Marked`, the list (`find-*` properties and callbacks); `pure.rs` — `list_move`, `scroll_into`, `physical_px`, `fit_box`, `round_corners`, `icon_per_file`, `points_elsewhere`, `icon_type_only`, `icon_key`, `workers_to_start`, `shell_pixels`
- `core/launcher/{mod,apps,winsettings,rank}.rs` (`icon.rs`: a Run pill's program icon, [rings-and-pills](rings-and-pills.md)), `core/launcher/winsettings.json` (generated), `tools/winsettings.js` (generator)
- `steps.js` — the `find_files` recipe; `sections.js` — `addFindFiles`

## How it works

### Getting the pill
- The Add pill tab's *Find files* (group "Ask and search", `RECIPES` `find_files`): in the nothing-selected ring it opens the bar ("Find a file…"), elsewhere it searches the selection.
- Settings → File search → **Add pill** (file search on, no pill has a `files` step) adds it to the end of the ring the "nothing selected" rule opens. A full ring (`RING_MAX`) adds nothing and toasts with **Open ring**.

### What the query says (`query.rs`)
Alone: `rustc --edition 2021 --test src/core/files/query.rs`. Word lists: English; words in other languages stay search words.
- **Kind words** become `Filters.kinds`/`ext`: pdf, Word, Excel, spreadsheet, slides, photo, screenshot, video, audio, script, zip, 3D model, font, text file, document. A second kind word counts only in a list (`LIST_WORDS`: "excel or pdf").
- **Time words**: today, yesterday, this/last week, this/last month, this/last year, recently (`RECENT_DAYS` 30), a month after a preposition or before a year ("in March", "March 2023"). Periods are local days (Monday starts a week), each boundary at its own UTC offset (`TzSpecificLocalTimeToSystemTime`).
- **Folder**: a known folder after a preposition ("in Downloads": `PLACES`) is `Filters.folder`. Filler (find, I made) goes.
- **Syntax** (`query::ops`, first; never reaches the embedder, translation or reranker: `Understood.typed`): `ext:pdf` / `ext:jpg,png`, `*` / `?` in a name (whole name or stem; a `?` ending a word is a question), `-word`, `"a phrase"` (FTS phrase), `>10mb`, `<500kb`, `size:>1gb`. Hard (`files::hard`: `Filters.ids` / `not` / `ext`): never dropped; alone they list the newest files they keep.
- **A year** among the words (`Understood.year`, not in a month's) is a date filter (that year, local) unless a file the words find has it in its name (`files::found`).
- **Conservative**: *word* alone, *may*, *march*, *I may* stay words (a month needs a preposition or a year). A kind/time/folder word filters only standing alone: at the end, before a connector (`CONNECTORS`: from, of, with, and, …) or another filter. Followed by another word it is part of a name (*video call notes*).

### The search (`files::find_as`)
- No words left ("the slides I made last week") lists the newest files the filters keep (`Found::listing`; never reranked).
- Meaning finds something for any query, so a filtered file counts only if its words matched. Order (`files::merged`): those (then "More matches"), then the filters' meaning-only files and the query as typed without filters, in turn. None matched: filters dropped (no "More matches"): the query as typed, then the filters' meaning-only files; a wrong filter never moves the right file. ≤ `SHOWN` 30; filters plus words search twice.
- **Folders** (`files::folders_named`): those whose name has every word as a file's would (`rank::name_match`) are one more fused list (named exactly the query: counted twice); kind `folder`, no size, glyph always; Enter opens it (`OpenFile` never reveals a folder). None with a kind, extension or file syntax. Made by the word list's worker (`folders_of`): the first searches have none.

### Ranking the files (`rank::with_use`, `files::by_use`)
- Recency and usage reorder what `files::search` found, never add to it: two lists of the found files, each adding α / (60 + place) to its fused score: by modified time (newest first) and by use (most often, then latest). α = `USE_ALPHA` 0.25 (Measured choices).
  - Support files go last; a name that is the query (extension aside; `rank::name_rank` 0) first, over use, recency and the reranker. A file with no word hit never rises by use or recency over a name with all the query's words the match had above it (just under it); else such a name ("contract": Contractions.mp3) keeps the match's order.
- The reranker's order keeps them (`rank::rerank_with_use`, `files::rerank_hits`): its order for the first N is one list, 1 / (60 + place), plus the two over those N with α = `RERANK_USE_ALPHA` 0.1 (one list, not three), then `rerank_order`; only those N move.
- Used: opened (or shown) from the bar (`opened.db`, [file-index](file-index.md); `files::opened` once the open succeeded), or in the shell's Recent folder (each `.lnk`'s target and write time, one use; `launcher::apps::recent_files`, a worker every `RECENT_EVERY` 10 min on a search; never waited for). Both: n + 1, the later time.

### Showing it (the bar)
- A ring pill whose first step is a `files` step for what you type (the ring item's `find`, `engine::pill_finds_as_typed`; a `files` step after other steps runs from the normal bar) opens the bar. Its first search is the press's selection (first line, ≤ 200 characters; the bar takes it selected, so typing replaces it).
- Typing: searched 120 ms after the last key (`UiEvent::FindFiles{bar, seq, query}` → `files::find_later`: one worker, the latest query). A reply (App `find`) shows only if this bar's and newer; past 250 ms the bar's runner line runs.
- **Meaning not ready** (`by_words_first`: unloaded; typed: or no query embedded since, vectors unread; `find.cold`): words alone first (`later`), the runner running; `files::meaning_later` (one worker, the latest) waits for the model (`QUERY_WAIT` 10 s) and sends App `find-meaning`: it replaces an empty list or one on `find-rank`'s terms, else adds the files the list lacks under it (same `find-gen`, ≤ 30), not at the pointer.
- A `files` step without a bar (its own query, `{selection}`, a pill hotkey) searches on the pill's worker (`files::step_results`) and sends the `files` command: the bar opens on that query from the status pill ("Finding files..."), unless a bar or ring opened meanwhile (dropped).
- **Rows** (`files::results` → `find_view`): best first, ≤ 30, 5½ in view (scrolls): icon, name, a line: folder ("Documents › Taxes" under home), date (`query::when`), size (`query::size`), ≤ `EXCERPT` 100 characters from ≤ 2 words before the first match, not past a sentence end (`query::excerpt`). Query words marked (`query::marks`). The bar grows down in the work area (`fit_bar`).
- **Keys**: ↑/↓, Page Up/Down, Home, End move (`pure::list_move`, `scroll_into`; plain keys only). **Enter**/click shows the file in Explorer (`SHOpenFolderAndSelectItems`); **Ctrl+Enter** or Open opens it (`find_pick`; an app row: its file).
  - **Ctrl+C** (no text selected) or the copy button copies the path; **Tab** makes it the text (`Pick::Complete`; a folder's with `\`); **F1** the preview; **Escape** closes. Opening closes the bar. Enter/Ctrl+Enter/Ctrl+C before the list answers search the text now and act on its first row.
- **Paths** (`query::path_query`, `files::browse`): `C:\`, `D:/`, `~\`, `%VAR%\`, `\\server\share\` list that folder (file search off too; no apps, no rerank): names starting with what's after the last `\`, then having it, folders first, no hidden/system, ≤ 30.
  - Reads ≤ `BROWSE_MAX`/`BROWSE_TIME`, opens no file; kept `BROWSE_KEEP` while the folder mtime holds (row acts, other searches drop it). Only typed text lists a `\\`/`//` one, `~`/`%VAR%` expanded (`results` `typed`; else a share's host gets the NTLM hash).
- **Opening**: what runs shows in its folder (N54).
- **Stale clicks** (N55): paths stay in `App`; opening and copying run on workers (`UiEvent::OpenFile`, `CopyPath`).
- **Nothing to show**: one line: "File search is off" + **Open Settings** (`UiEvent::FilesSettings`, `:files`), "File search is still listing your files · Try again in a moment" (no index), "Couldn't search · the reason", "No files match" (+ "Search by meaning isn't installed", or "… is downloading" (`fetching`), and **Open Settings** when the embedding model is missing, not switched off: `meaning` false).
- **Nothing typed** (`files::recent_hits`, a listing): the files and folders last opened from the bar (`opened.db`) and the newest modified files, by that time, newest first; no support files, ≤ 30.

### The preview (`preview.rs`)
- **F1** or the picked row's eye shows or hides a panel for that bar (`files.preview` false: starts hidden) on its own glass right of the bar (else left, `peek_rect`), 440 px wide, following the pick; app, settings and note rows hide it (`find_peek`, `peek_update`, `find_preview`).
- One `file preview` worker (MTA, the latest ask waits) sends `CoreMsg::FindPreview{bar, seq, look}`, for the bar's latest pick only.
- Looks: a picture's thumbnail ("size · date taken") or a PDF's first page (by the `--extract` helper, "1 / pages"), shaping the panel (`peek_fit`, ≤ 600 px); a text's ≤ 40 lines from before the first query word, marked (`peek_text_h`: ≥ 160 px); a folder's first 14 entries; else the row's icon. `thumbs::may_fetch` files (cloud, offline, network, links) are never read.

### Row actions (`find_acts`, `row_menu`; `core/engine/rowacts.rs`, `shellmenu.rs`)
- **Ctrl+K** or a right-click on a row: Open, Open with…, Show in folder, Copy path, Copy file, Rename, Delete, More options; a program, script or shortcut (`rowacts::row_acts`, N54) has no Open, Open with… or More options; a folder (`RowKind::Folder`) no Open with…, Show in folder or Delete (N98); an app Open and Show in folder, a settings page Open.
- Events (`Find::path`, N55; workers): `OpenWith`, `CopyFile` (`CF_HDROP`), `RenameFile` (**F2** too; in the row; no replace), `DeleteFile` (Recycle Bin, no confirm; N98), `RestoreFile` (**Ctrl+Z** once, until typing: a silent move out of the bin, `RESTORE_FLAGS`: the bin's verb takes the foreground; done once its `$R` is gone: that `$I` deleted; re-searched), `FileMenu` (Windows' menu; N97). Reply `row-act {act, ok, why}`; failures show on the HUD line.
- **More options**: the bar keeps the foreground till the helper's menu takes it (closing the bar; a pick acts alone); ≤ `OPEN_WAIT` 5 s to show, ≤ `MENU_WAIT` 2 min up, else killed; a bar closed before `go` (sent once `{shown}` marks it kept, ≤ 2 s) ends it (`cancel`); no foreground, no menu. Unpicked, its owner window goes at once; answered when the helper ends (≤ `GONE_WAIT` 1 s).
- **Foreground back** (`give_back_front`, `pure::front_back`): that unpicked answer (Open with…'s too), or the overlay handed the foreground with nothing of it up, gives it to the window before the bar (`bar_from` till another program's visible window comes up, also as a click away closes the bar; else the last other's), only from the overlay or nobody (or an invisible window): our hook isn't called while the overlay has it (T35).

### The rows' icons (`thumbs.rs`)
Each file as Explorer shows it, by the shell (`IShellItemImageFactory::GetImage`, `SIIGBF_BIGGERSIZEOK`) on `THREADS` 3 `file icons` workers (STA, `SEM_FAILCRITICALERRORS`), never the UI thread. A shown list asks in row order (a newer list drops what waits); a reply (`CoreMsg::FindIcon{gen, path, pixels, thumb}`) serves only its list (`find-gen`, `App::find_icon`). Until then, or with none, the kind's glyph. Sizes: the cursor monitor's physical px, rounded up (`pure::physical_px`): tile 32 px (48 at 150 %), icon 24 px.
- A type with a thumbnail handler (`IThumbnailProvider`/`IExtractImage` by `AssocQueryString(ASSOCSTR_SHELLEXTENSION)`, per extension; photos and videos always) asks thumbnail-only (`SIIGBF_THUMBNAILONLY | CROPTOSQUARE`): fills the tile, corners cut in code (`pure::fit_box`, `round_corners`: the software renderer can't clip an image).
- Icons inside each file (`pure::icon_per_file`: `.exe .scr .cpl .ico .cur .ani`): its own (`SIIGBF_ICONONLY`), 24 px.
- Anything else gets its type's icon from the extension alone (`SHGetFileInfo` + `SHGFI_USEFILEATTRIBUTES`), kept per extension and size. A type whose icon names another file or place (`pure::points_elsewhere`: `.lnk .url .scf .library-ms .appref-ms .msc .theme .themepack .deskthemepack`) never gets its own: a share's icon would send Windows' credentials to its host.
- A note's file rows (`cards`, `Owner::Note`) share these workers: a newer Find list or note replaces only its own jobs, `forget` only the Find ones. Theirs is the whole thumbnail, `CARD` 430 logical px wide, a PNG data URL in the command `notes-thumb` ([notes](notes.md)).
- Network files (UNC, `DRIVE_REMOTE`; attributes unread), cloud placeholders/offline files (`RECALL_ON_DATA_ACCESS`, `RECALL_ON_OPEN`, `OFFLINE`), reparse points but a present cloud file (`rules::cloud_tag`), and unreadable attributes get only their type's icon (`pure::icon_type_only`; `thumbs::may_fetch`). Attributes come from the folder entry (`FindFirstFileEx`): nothing opened, no link followed.
- Shell extensions run in Rondell's process. A worker on one file `STUCK` 10 s is hung: the file is skipped this session, the next list starts another, `MOST` 6 alive (`pure::workers_to_start`). Bitmaps premultiplied (`pure::shell_pixels`). Kept: a file's image (or none) by path, write time, size, px, `KEPT` 256 (`pure::icon_key`); type icons and handlers per extension (icons per px too). A panic keeps the glyph.

### The reranker (`files::rerank_later`, `builtin::rerank`)
- Once a search's list is sent (typed, or a `files` step's: `step_results` takes the bar it opens, `core::new_bar`, list 0), its first N files go to a worker of their own (only the latest list waits), each as `rank::rerank_text` (name, folder, type, date, ≤ `RERANK_SNIPPET` 150 characters of text) with the query as typed. `rank::rerank_order`: what the filters kept stays before "More matches", each part reordered within itself, support files last; files past N keep their place.
- The reply (App `find-rank`: `bar`, `seq`, `order`) applies to its list once, on N56's terms (`Find::shown_at`, the pointer by `GetCursorPos`, `find-hover`, `Find::settled`); else dropped. Applied, it is a new list (`find-gen`), first row picked. Enter/Ctrl+Enter/Ctrl+C don't wait for it.
- **In your other languages** (`files::after_shown`): before the rerank the same worker asks for the query's translation ([file-index](file-index.md), Search). If it finds a file the list lacks, the whole new list is reranked and sent as `find-more` (`bar`, `seq`, `data`) instead of `find-rank`: it replaces the list on `find-rank`'s terms, once, the pointer off the list and where a longer one would reach (`find_reach`); a failed rerank sends search order. Its words are marked too.
- **N**: 30 on a graphics card; on the CPU as many as scored in ~0.5 s (`rank::rerank_n`, `BUDGET_MS` 500, from the self-test's time per file), 10 to 30; never more than the list.
- **Server** (`server.rs` `RERANK`, a fourth `llama-server`): `--rerank --pooling rank`, 16 slots of 1,024 tokens, batch 4096 (ubatch 4096 card, 1024 CPU), no prompt cache, half the logical processors (≤ 8), normal priority; stops after 3 idle min (`IDLE_RERANK`). A bar search or `files` step starts it (`files::warm` → `builtin::rerank_warm`; not for a minute after a failure).
- **Self-test** (`builtin::rerank_check`, first start, ~10 s): 30 texts for 3 queries on the CPU (timed for N) and the card, used when faster with every score within 1.0 (retried without fp16); a failed load, crash or NaN fails it. Cached in `index\rerank-check.json` (kept by Delete index) until card, driver, runtime, model or CPU change; never waited for. A failing card server moves to the CPU until restart. A rerank gets what is left of the window; a list that waited too long isn't started.
- A failure leaves the list; `rondell.log` gets ≤ one generic line a minute, never the query, a file or the server's message. It runs only for a typed search.

### Apps and Windows settings pages in the bar
- Above the files: `launcher::find`'s `above` (≤ `MAX_ABOVE` 4 entries scoring ≥ `ABOVE_FILES` 0.70) in the reply's `apps` (`files::launch_rows`: id, name, "App" or "Settings · <area>"), also with file search off or no index (they stand in for its note). Names are marked.
- Enter or a click starts one (`UiEvent::Launch{id, reveal}` → `launcher::get`, `launch::shell_open` on a worker, counted by `launcher::launched`); the bar closes. Ctrl+Enter on an app shows its file, uncounted (`launcher::act`, `Entry::location`: the shortcut's target, else its `shell:AppsFolder\…` item → `launch::reveal`); on a settings page it opens it. Ctrl+C: nothing. "More matches" moves down with them; the reranker leaves them in place (`find_files_order`).
- Icons: an app's is its shell item's (`shell:AppsFolder\…`, a Control Panel page's `shell:::{…}`); a settings link keeps its glyph (`settings`; an app's `app-window`).

## The launcher (`core/launcher/`)
`find(query) -> Found{above, below}`, `get(id)`, `launched(id)`: any thread, `Arc<Entry>` (`id`, `name`, `kind` App|Setting, `area`, `file`, `params`, `target`: an app's shortcut target and arguments as written). The bar doesn't show `below`.
- **Settings' app pickers** (`programs()`, page op `programs` via `reply_later`; Window's App, Run's program, `appsButton` lists; rows from `steps.js` `appRows`, [steps](steps.md)): `{open: [{name, title, exe, run, window, icon}], installed: [{name, run, window}], pending}`.
  - An open app is listed even when no step can start it (its `exe` serves the apps lists); `run`/`window` null where that step can't start it; a path is saved as its exe's name when that finds the same file (`launch::start_name`): pills carry no user folders.
  - Installed: the snapshot (`installed()` never waits; none or stale starts an enumeration; `pending` while one under `WATCHDOG` runs, the page asks each second); `pure::installed_app_values` (an .exe without arguments: its path for both; else `shell:AppsFolder\<id>`, Run only). A row wears its program's icon (`programIcon` op and cache by run/window value), asked as it scrolls into view (steps.js `lazyProgramIcon`), ≤ 3 at once, the rest in view order.
  - Open: `pure::app_list` over `win::top_windows` without ApplicationFrameHost; `pure::open_app_values` (its own path; a packaged app's exe under WindowsApps: the installed item of its package family, `pure::package_family`, Run only); name: the installed app's (by path or item), else the exe's description, else its stem; icon from `media::exe_icon_url`.
- **Apps** (`apps.rs`): the shell's Apps folder (`FOLDERID_AppsFolder`, STA): Start menu shortcuts and Store apps as Windows names them, id = `System.AppUserModel.ID`; opened by `launch::shell_open("shell:AppsFolder\<id>", "")`.
  - Never walks Program Files or AppData. Aliases (not entries): the shortcuts' file names, the target's exe name (`cmd`), App Paths names (HKCU, HKLM), English names of Windows' Store apps (`INBOX`). One entry per target + arguments or id (the other name an alias); one exe with other arguments (IDLE, a PWA) stays apart.
- **Windows settings** (`winsettings.rs`): `winsettings.json`, compiled in, built by `node tools/winsettings.js [git ref]` from PowerToys' Windows Settings plugin: each page's English name, link, keywords, area, app (`settings`, `control`, `mmc`) and builds (`since`, `until`; cut to `win::windows_build`).
  - Links: `ms-settings:…`, `control …`, `shell:::{…}`, `.msc`; the rest dropped, pages with one link merged. `Entry::file`/`params` go to ShellExecute (`control /name X` → `control.exe`, `/name X`; `open_args`).
- **Other languages**: Windows' settings index (`AllSystemSettings_*.xml`) has only resource references (`index_refs`), resolved in English (`set_thread_language` en-US), matched to PowerToys' names, then resolved in the display language (the shown name) and each user language (`route::user_languages`). With English only it isn't read (`localize`).
- **When** (`launcher::start`, from `Core::started`): settings and apps on one `launcher` worker `FIRST_BUILD` 10 s after start.
  - Apps again when `find` or `installed()` sees a snapshot over `STALE` 60 s old (answering from it) or none after a failure, past `RETRY` 5 s doubling to 5 min (`begin`). An enumeration past `WATCHDOG` 10 s is abandoned (old catalog kept); after `MAX_HUNG` 2 none until restart. The log has counts and times, never names. Launch counts: `%LOCALAPPDATA%\Rondell\launcher.json` (saved on a worker).

### Ranking (`launcher/rank.rs`)
Windows-free; alone: `rustc --edition 2021 --test src/core/launcher/rank.rs`.

| Tier | Score | Example |
| :--- | :--- | :--- |
| The whole name | 1.0 | "powertoys", "power toys" |
| A prefix of it | 0.90–0.95 (more covered, higher) | "calc" → Calculator |
| A prefix of its words, any order | 0.80 | "code visual" → Visual Studio Code |
| An alias: whole, prefix, word prefix | 0.78, 0.75, 0.72 | "cmd" |
| The words' initials (2+ letters) | 0.71 | "vsc" |
| Close: a clear typo, the query along the words | 0.70+ (`ABOVE_FILES`) | "notpead"; "vscd"; "янмуз" |
| A settings keyword, one-word query | 0.65 | "size" → Display |
| One typo (queries of 4+ letters) | 0.62 | "ntoe" → Notepad, "print" → Paint |

- Other-language names (`Entry.names`: a page's English, `INBOX`) rank as the name; a page's keywords as an alias only in 2+ word queries (`rank::keyword`).
- Case and diacritics fold in any script. Words split at non-letters/digits and lower → upper. A Han, kana or Hangul query found anywhere in the name is a word prefix, never a close match.
- A typo: one letter added, dropped, changed or two swapped against the name, a word or its typed start; clear against the whole name or a word, both 5+ letters (changed: 6), + ≤ 0.009 by its share of the name as written (Notepad over Notepad++).
- Along the words (`fuzzy`): 4+ letters in order from the first letter, each word entered at its start, none passed over, one letter skipped at most; 3+ words, or 2 giving 2+ letters each to a 5+ query.
- Launches add ≤ 0.04 (`0.01 × log2(1 + n)`, `boost`), ignored by thresholds. `pick`: real matches (≥ `INITIALS`) before close ones; ≥ 0.70 above the files, ≤ 4; from `WEAK` 0.60 `below` (≤ 4); apps before settings, shorter first on ties.

## Look
The bar is the prompt bar grown down (`overlay.slint`; tokens: [design-core](design-core.md)).
- No send button (Enter acts on the picked file). Text row 40 px, list under it; bar corners 20 px.
- Rows 50 px, 8 px in from the glass, radius 12. A 32 px tile (white 8 %, radius 8) holds the thumbnail filling it or the icon at 24 px; until made, or none: the kind's Iconoir glyph in `--t2` (16 px).
- Name 14 px / 600 `--t2`, then a 12.5 px line: folder · date · size in `--t3`, " · " and the file's text in `--t2`. Query words are marked by colour only (`--t1`, name and text) so the line elides as one (`Marked`: the CPU renderer has no spans; each part is the same line seen through a clip).
- Picked row (no ring): white 10 %; hovered: white 6 %. Both: two 30 px quiet round buttons at the right (Open: open-new-window; Copy path: copy, then `check` in t1 on white 10 %), the picked row an `eye` first (lit while the preview is on); app rows none. The preview: 14 px inset, a 12.5 px `--t2` line under a picture or page.
- "More matches": a 12.5 px `--t2` line, 30 px. No rows: one 44 px line, 13 px `--t2`, an optional "· more" in `--t3`, and when file search is off a 112 × 28 **Open Settings** (accent fill, on-accent text) at the right.
- Row geometry is hand-synced: `FIND_ROW`/`FIND_MORE` in `app.rs` and the `overlay.slint` literals change together.
- Row actions: `PopMenu` + `MenuRow`, `ACTS_W` 180, under the row (above without room).

## Measured choices
Numbers from a set of 74 queries over a scratch home folder of about 51,000 files. The set and its scripts are not in this repository.

- With a graphics card, top 1 / 3 / 10 of 74: no reranker 23 / 38 / 51; N = 30 35 / 52 / 55 (p50 140 ms); CPU N = 10 31 / 49 / 51 (p50 324 ms). With stems and translation: 37 / 57 / 61, within 50: 65 (second pass p50 282 ms). ~17 lie past the first 50.
- **Recency and usage**: α 0.25 / 0.1 (`USE_ALPHA` / `RERANK_USE_ALPHA`) gave 36 / 54 / 61 / 64 against 38 at 0 / 0, recency set 4 / 8 / 10 → 7 / 7 / 10; larger alphas lost more first places.
- OCR ([file-index](file-index.md)): picture queries went from 0 / 0 / 1 to 13 / 14 / 14 (Latin screenshots; Russian, Korean and Chinese text needs a Windows recognizer for the language).
- Reranker: bge-reranker-v2-m3 Q4_K_M (36 first of 74 at N = 30, fused 24); gliclass and a Qwen3.5 picker did worse. Rejected: filters without a word match; folder meaning (+13 ms, nothing new).

## Tests
- `cargo test`: `query.rs`; `files` `find_as` (`indexes_and_finds_a_tree` checks a date listing is not reranked); the engine (Try it); `rank.rs` `reranking`, `recency_and_usage`, `names_that_are_the_query`; `a_file_named_*`, `a_name_with_*`.
- The bar (`app.rs`): `find_list_h`, `find_keys`, `find_row_clicks`, `find_reranks_untouched_lists`, `find_row_acts_*`, `preview_*`; `rowacts.rs` (real Recycle Bin: `delete_and_restore`, `too_big_for_the_bin_is_not_deleted`, `--ignored`); `preview.rs`. `pure.rs`: `find_list_reranked`, `find_icons`, `foreground_back_after_a_row_act`. `thumbs.rs` `shell_images`, `hung_files_are_left_out`.
- `RONDELL_SHOTS=<dir> cargo test find_bar_shots -- --ignored` writes screenshots of the bar (Look).
- Launcher: `cargo test launcher -- --nocapture --test-threads=1` prints timings; `cargo test programs_on_this_pc -- --ignored --nocapture` the pickers' counts. `pure.rs` `picked_apps_save_what_the_steps_start`.

## Rules
- **N54** A program, shortcut, installer or script is never started from the Find files list. `rules::name_runs` (`runs_when_opened`, last-dot `gate_ext`: `.exe` too) makes Open show it in its folder; the core decides, not the UI.
- **N55** A list item is addressed by place plus `find-gen`, never by path from the UI. A click or key for a replaced list must open nothing.
- **N97** Windows' file menu runs only in the `rondell.exe --shellmenu` helper: shell extensions are other programs' code.
- **N98** Row Delete refuses what the Recycle Bin of the file's real volume (links resolved) won't take: never a delete for good.
- **N56** The reranker's reply applies only to an untouched, new list: within `RERANK_WINDOW` 0.6 s, pointer off the list, no key, hover or copy. Otherwise drop it, or a click hits another file.
- **N57** Cloud, offline, network, link and unreadable-attribute files get only their type's icon. A thumbnail could download a file or contact another PC with the user's credentials.
- **N58** `UiEvent::Launch` opens only an id in the launcher's own catalog (`launcher::get`), never a path or link from the page.
- `core/launcher/winsettings.json` is generated by `tools/winsettings.js` from PowerToys (MIT, credited in `assets/Rondell.notices.txt`). Never edit by hand.

Plain constraints:
- A kind/time/folder word added to `query.rs` needs a test that it stays a word when another word follows.
- A search change must keep the first list under 30 ms p50 / 60 ms p90.
- The second pass (translation + rerank) must finish inside `RERANK_WINDOW` 0.6 s: translation ≤ 0.3 s, 0.25 s kept for search and rerank. A CPU-only PC gets no translation.

## Related
- [file-index](file-index.md) — the index, search, translations, pace, the File search card
- [native-ui](native-ui.md) — the prompt bar and overlay this grows from
- [steps](steps.md) — the `files` step · [pill-editor](pill-editor.md) — its editor pane
- [design-core](design-core.md) — tokens
