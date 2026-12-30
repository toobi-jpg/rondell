# File search's index

The user's files index and its search: `src/core/files/` (all but `query.rs`, `thumbs.rs` and the bar side of `mod.rs`, in [find-files](find-files.md)). One indexer thread walks, reads, embeds; watchers keep it current; `files::search_also` answers on a worker. Settings uses `files::page_op`; the pill and bar use `files::find_as` / `find_later`. Off by default (`files.on`). For users: [manual](manual.md).

## Key files
- `core/files/`: `mod.rs` - public API (`sync`, `stop`, `find_later`, `page_op`, `status_json`, `why_json`, `tray`, `set_paused`), `Filters`, `Hit`, vector cache, `deepen`, translations, rerank glue
- `indexer.rs` - the pipeline thread (`work`), paces, readers, embedding batches, `RUNNING`; `walk.rs` - depth-first walk with the skip list, `explain`; `watch.rs` - a `ReadDirectoryChangesW` watcher per root
- `text.rs` - readers per type, the extraction helper (`Extractors`, `extract_helper`, `pdf_page`), `read_plain`, `picture_text`/`picture_words`; `ocr.rs` - Windows' OCR of a picture or scanned PDF (helper only), word boxes (`pure::OcrWord`)
- `rules.rs` - skip list, `link`, `prose`, `text_like`, `support`, `runs_when_opened` (`gate_ext`, `name_runs`), `cloud_tag`, `program_folder`, `always_skipped`; pure
- `rank.rs` - words, stems, typo corrections (`Words`), FTS text and grams, chunks, int8 vectors, fusion, rerank text/N/order; pure
- `db.rs` - SQLite schema, reads and writes; `gate.rs` - `decide`: the pace from the PC's state
- `core/builtin/mod.rs` - `embed_for_index`, `gpu_check`, `rerank_check`, `fetch_missing`, `files_of`, `translate`, `translate_warm`; `core/builtin/server.rs` - `INDEX`/`RERANK` slots, `index_pace`, `lease_ready`, `start_standby`
- `core/tray.rs` - "File search: 12,340 of 50,000" (`Item::FileSearch`), the checked **Pause file search** (`Item::FilesPause`)
- `sections.js` (File search page, `paintIdx`), `mock.js` (`mockFiles`, `FILES_DEMO`), `settings.rs` (`filesFolder` picker; forwards `files*` ops as `UiEvent::Files`)

## How it works

### Behaviour and downloads
- Names, paths and each file's first text need no download. Meaning search needs the embedding model (Multilingual E5 small, 132 MB); the Find files order needs the reranker (bge-reranker-v2-m3, 438 MB). One download (~0.6 GB): with file search on, the embedding model's install fetches the reranker too (`builtin::files_of`, `install`). Settings shows one (**Search by meaning**; Models counts both).
- File search on, `builtin::fetch_missing` downloads what's missing of them and of llama.cpp's runtime by itself, in its back-off ([models-and-providers](models-and-providers.md)); names and text are searched meanwhile. The card shows progress with **Cancel** (then only Download, or file search turned on anew, starts it), a failure's reason with **Download**. File search off stops Rondell's own download. No battery or metered-network rule.
- Without the embedding model, files whose names and text are in count as done. Without the reranker the list keeps the search's own order.
- `files.roots`: local full paths (`store::local_root`, again in `indexer::walk_roots`: no share, device path or network drive; only those: `on` false; the picker's `filesFolder` reply says `local`). None (default) = the home folder ("Your home folder" chip).
  - The first folder added in Settings brings it (`filesStatus.home`), not in the welcome. A folder inside another root is walked with it. `files.exclude`: a full path (that folder or file and below) or a name/pattern (`Archive`, `*.iso`), on top of the skip list.
- **Delete index** turns file search off and deletes the index. A stopped indexer drops its PDF; the delete waits up to 30 s, else `deleteError` + **Try again** toast.
- **Pause**: the card's Pause/Resume and the tray item are one switch (`set_paused`), until resumed or restart; both show only with work to pause or while paused; the card's and nav row's button are one rule (`idxView`).

### The pipeline
1. **Walk**: every root depth-first with the skip list, compared with the index by path, size, mtime. New/changed files in, gone ones out. Names are searchable as each 2,000 (`COMMIT_EVERY`) commit. A root that can't be listed (drive gone) or a folder listed in part keeps its files; a gone folder loses them.
2. **Read**, newest first: the snippet (first `SNIPPET` 500 characters, cut at a space) and the rest (`text::read`), up to `PROSE_TEXT` 1 MB of characters for prose (`rules::prose`: PDF, Word, OpenDocument text, RTF, text/Markdown, web, mail, EPUB) and `OTHER_TEXT` 256 KB for the rest. Readers: `READERS_SSD` 8, `READERS_HDD` 2 (`IOCTL_STORAGE_QUERY_PROPERTY` seek penalty), 1 at the low pace.
   - Text/code (`rules::text_like`): UTF-8, UTF-16 with BOM, else Windows-1252; a NUL byte means binary. HTML without markup/scripts/styles; RTF without control words; `.eml` as subject, sender, receivers and plain-text parts (else HTML), no attachments.
   - Zips of XML (`docx docm xlsx xlsm pptx odt ods odp`, EPUB): each part name once, up to `XML_HEAD` 8 MB, `XML_TOTAL` 32 MB a file (`zip::read_head`), markup dropped.
   - PDF: Windows' filter (`Windows.Data.Pdf.dll`'s IFilter by class id, never Adobe's) in the helper `rondell.exe --extract`: idle priority, own job object (dies with Rondell; `HELPER_MEMORY` 512 MB), a request per stdin line (`{op: pdf|ocr|pdf-ocr|ocr-picture|ocr-words|pdf-page, path or data, langs}`), a JSON line back, `HELPERS` 2 at most (readers and OCR share).
     - One that can't start rests `RESTART` 1 min; a failed job object isn't kept. After `PDF_BUDGET` 10 s it answers with what it has. Silent 20 s (`WAIT`): killed, name-only (`db::set_late`) until read next start or, idle, `LATE_AGAIN` 10 min on; the third time (`LATE_TRIES`) textless. Stopped mid-read: unread, uncounted.
   - Name-only: files over 50 MB, programs, logs, cloud placeholders/offline files (`cloud`: read once a walk or rescan finds it here; attributes alone re-read no other file), every other type.
3. **Embed** (`builtin::embed_for_index`): `passage: ` + name in words + `folder: Documents / Taxes` + `type: PDF document` + `modified 2024-03-05` + snippet, cut to `DOC_TEXT` 480 characters (`rank::doc_text`; chunks aren't cut). `BATCH` 32 texts a request (a file is 1 + its chunks; files up to 32 texts, one always whole); `IN_FLIGHT` 2 on a card; low pace on the CPU 8 files.
   - **Chunks** (`rank::chunks`) for a prose file with more text than that: ~`CHUNK_TOKENS` 300 of e5's 512 tokens (a character is 0.3 token; 1 in CJK/Thai), cut after a sentence end in the last third else at a space, ~30 tokens overlap, `CHUNKS` 64 at most, embedded with the file in one request as `passage: ` + name + chunk. Code has none.
   - Vectors are int8, one scale (largest component 127). Without the model steps 1-2 run, embedding waits (rechecked every 30 s). A text the server refuses is retried alone, else found by its words. If the server fails (antivirus), embedding waits 1 min (`RETRY`) doubling to 1 h (`RETRY_MAX`); `filesStatus.error` says why. Another embedder key (`builtin::embedder`: model, runtime, server settings) re-embeds everything.
   - Reading, embedding, writing overlap (`work`): readers and requests run on their own threads; the indexer thread (the only writer) feeds them (`FETCH` 256 read ahead at most), commits about once a second. A pace change, pause, stop, due rescan or failed embedding starts nothing new.
4. **Pictures** (`indexer.rs` `pictures`, `ocr.rs`): once nothing is left to read or embed, the text in pictures and scanned PDFs (Windows.Media.Ocr in the helper, `{op: ocr | pdf-ocr}`), one at a time, `OCR_LIST` 256 taken from the index at a time; then the pipeline embeds what had text (`OCR_BATCH` 32 at a time).
   - Which (`rules::ocr_candidate`, `engine_project`, `ocr::small`): png, jpg/jpeg, bmp, gif, tif/tiff, webp, heic of `OCR_SIZE` 30 KB or more; never svg, exr, hdr, psd, tga, ico or raw.
     - Left: support files (`rules::support`), folders named textures, sprites, icons, materials or ui, Unity (Assets + ProjectSettings), Unreal (`*.uproject`) and Godot (`project.godot`) projects and below, pictures under 200 px short side or 500 px long.
     - A PDF with under `SCANNED_UNDER` 100 characters of text gets its first 3 pages rendered (Windows.Data.Pdf, 200 dpi) and read, its own text before the OCR's.
   - Order (`db::pictures`, in SQL): a folder named Screenshots anywhere, then Pictures, Desktop, Downloads, Documents (known folders), then the rest; newest first in each.
   - Decoded by WIC (`BitmapDecoder`, EXIF orientation), scaled down to `OcrEngine::MaxImageDimension` (10,000 px). Recognizer: the first of the user's languages (`route::user_languages`) with one installed, else Windows' profile languages'. None: the helper answers `false`, nothing is marked, the OCR is off for `NO_RECOGNIZER` 10 min.
   - Its text goes into the snippet and `body` (a PDF's into chunks too): keyword search and the file's own vector find it.
   - Pace: never at Off, on `light` battery or short of memory (`pace.models`); else the table's. A pause, pace change, due rescan or new files to read stop it between pictures. No helper starts: no OCR for `RETRY` 1 min.
     - Before each picture its attributes are read unopened (`thumbs::may_fetch`): one freed to the cloud since the walk, offline, a link or on a network is skipped (`PICTURE_SKIPPED`). A helper silent past `WAIT` marks it `PICTURE_LATE`, left if late again at the next start (`indexer::outcome`).
   - Each picture is read once (`images` row); a changed one again. Whether any is left is asked only after files were read (`pictures_due`): its `EXISTS` reads every row once none is. Status `phase: "ocr"` with `done`/`total` while only pictures are left.
   - Measured (en-US): OCR p50 76 ms, p90 241; ~75 % of words.
5. **Keep up** (`watch.rs`): a watcher per root marks changed folders (names, sizes, write times, attributes); each is listed again after `QUIET` 3 s without change (new folders walked; removed/newly skipped ones go).
   - A rescan updates only the counts, never the state: `work` says `indexing` if it left work; an idle index stays `done`. A change under an `always_skipped` name (AppData, `node_modules`, dot-folders) is dropped unlisted; under a marker-gated one the folder is listed and the rule decides. An overflow walks the roots. A failed watch restarts after 5 s, doubling to 10 min, then walks its root.
   - Each start walks again.
   - Idle (nothing to read, embed or OCR): no gate unless pages to give back or grams to rebuild (Storage); waits for `indexer::wake` (a newly marked folder, a root to walk, Pause/Resume, stop) or what falls due (`QUIET`, a retry, `MODEL_CHECK` 30 s, the VACUUM's input wait), at most `IDLE_WAIT` 30 s. Work the pace holds: the gate each second.

### Never in the way
- Walk and watchers always run. Reading and embedding go at one of three paces from `gate.rs` `decide` (asked every 20 ms while working, idle only to compact or regram; full screen/power/memory read every `HEAVY_EVERY` 500 ms, CPU 1 s):

  | Pace | When | What runs |
  | :--- | :--- | :--- |
  | Off | a game, full-screen app or presentation (`SHQueryUserNotificationState`); Battery Saver (`GetSystemPowerStatus`); on `pause` battery | nothing |
  | Low | input in the last minute (`GetLastInputInfo`, `IDLE_AFTER`); other programs over 50 % CPU (`BUSY`; `GetSystemTimes` minus Rondell's, its server's and helpers') until under 30 % (`CALM`); on `light` battery (default; reading only; `full` = mains) | 1 reader; 1 request at a time (card: ≥ `LOW_GAP` 200 ms apart, ~120 files/s); OCR: `OCR_GAP` 500 ms apart |
  | High | none of these | 8 readers (SSD) else 2; 2 requests in flight on a card, 1 on the CPU (all physical cores but one); OCR back to back |

- Under 1.5 GB free memory (`LOW_MEMORY`; resumes at 2 GB) no model runs. A pace change holds the pipeline, then restarts at the new pace; on the CPU the other pace's server stops, the next batch starts one with this pace's threads (`server::index_pace`). `filesStatus.level`/`why` report it; Off shows as paused with its reason.
- Indexer, reader and request threads: Windows background mode, at Low EcoQoS too (`indexer.rs` `eco`; at High reading got 6–11× slower). Embedding runs on a third `llama-server` of the embedding model (`server.rs` `INDEX`), beside the request one: idle priority, `--poll 0`, 32 slots, 4096-token batch, `--cache-ram 0`.
  - **Graphics card** (integrated too) past the self-test: `--device VulkanN -ngl all`, 4096 ubatch, idle scheduling priority (`D3DKMTSetProcessSchedulingPriorityClass`, `gpu_idle`; once the server used the card, else STATUS_INVALID_PARAMETER, normal stays), no EcoQoS. The card with the most own memory, matched by name in `llama-server --list-devices` (Vulkan's order isn't DXGI's), else the first.
  - **Self-test** (`builtin::gpu_check`): 128 fixed texts on card and CPU (own servers); the card is used only if faster with every cosine to the CPU's ≥ 0.99 (retried once with `GGML_VK_DISABLE_F16`); won't load, crash or NaN fails.
    - Cached in `%LOCALAPPDATA%\Rondell\index\gpu-check.json` (Delete index leaves it) until card, driver, runtime, model sha256 or CPU changes; a CPU-side failure or stopped test is retried; a failing card server sends indexing to the CPU till restart. Outside the load deadline (`acquire`); stops with the indexer.
  - **CPU** (`--device none`): threads as the table says, EcoQoS, 512-token ubatches (larger were slower). The server stops 2 min after its last batch (`server.rs` `IDLE_INDEX`, the card too; `indexer.rs` `EMBED_WAIT` is a batch's deadline).
  - Rings' "the selection is …" and a search's query use the request server, never waiting behind a batch.
- **One indexer at a time** (`indexer::RUNNING`): a change to folders/excludes stops it and starts a new one, which waits for the old to release the index. One that ends by itself (index can't be opened, panic) releases file search until the next settings change; Delete index treats a poisoned lock as free.

### The skip list (`rules.rs`)
First matching rule wins, then the user's excludes.
- Folder listing (not a root): 16+ subfolders named `00`-`ff`; an `.exe` with 3+ `.dll` beside it (a program: the folder).
- Subfolder: junction/symlink (never followed; OneDrive-like cloud folders are real, walked); at a drive's root `Windows`, `Program Files`, `ProgramData`, `PerfLogs`, `Recovery`, `MSOCache`.
  - `AppData`, `$RECYCLE.BIN`, `System Volume Information`, `node_modules`, `.git`, `.venv`, `site-packages`, caches, …; dot-folders, `anaconda*`, `miniconda*`; hidden/system folders.
  - Marker-gated (`BESIDE`/`HOLDING`; full list in `rules.rs`): `target` by a Cargo manifest, `build`/`dist`/`out` by a project file, `bin`/`obj` by a `.csproj`/`.sln`, `vendor` by a Go/Composer manifest, Unity's `Library`/`Temp`/`Logs` by `Assets`+`ProjectSettings`, `venv`/`env` holding `pyvenv.cfg`.
- File: a link (symlink or other non-cloud reparse point, `rules::link`); hidden/system; `Thumbs.db`, `desktop.ini`, `.DS_Store`, `~$` lock files, dot-files, minified scripts, extensionless hex names; `.dll .pdb .obj .o .lib .a .so .pyc .pyd .class .meta .tmp .lock .map .ilk .crdownload .part`.
- Name-only: `.exe`, `.msi`, `.log`, offline/recall attributes.
- **Why isn't it found** (`walk::explain`, op `filesWhy {id, path}` → `files::why_json`, also while off): reply `{op:"filesWhy", id, path, on, why: outside|missing|program|skipped|nameOnly|indexed, rule (`rules::Skip::key`, e.g. `besideProject`), at (what the rule matched), state (waiting|found|read|done)}`. `rules::program_folder` marks Program Files, ProgramData, AppData and installed programs. No Settings UI; `mockWhy` answers it.

### Storage (`db.rs`)
One SQLite file `%LOCALAPPDATA%\Rondell\index\files.db` (WAL; rusqlite, SQLite compiled in; N50). A cache: another `SCHEMA` ("3") is started again; one SQLite can't read (not a database, malformed: `take_unreadable`) loses its files (`db::remove`) at `open` or mid-run (`start_again`).
- `files`: `key` (path lowercased in Rust, unique) and `path`, `folder_key`, `folder`, `name`, `ext`, `kind` (document … font, other), `size`, `mtime` (ms), `state` (0 found, 1 read, 2 embedded/given up), `snippet`, `vec` (int8, 384 bytes for E5 small), `scale`, `cloud` (1: name-only placeholder/offline; set once on name-only files but programs and logs), `late` (a PDF's late reads; 0 when it changes); an older index gets both in place.
- `fts`: FTS5, contentless (`contentless_delete=1`), `unicode61 remove_diacritics 2`, columns `name`, `folder` (relative to its root), `snippet`.
  - Written as words with each word's parts after it (`rank::fts_text`: `MyReport2023_final.docx` → `myreport2023 my report 2023 final docx`; FTS5 splits neither camelCase nor digits); a Chinese, Japanese (Han + kana) or Thai run (one unicode61 word) whole, then its grams: two neighbouring letters each, no marks (unicode61 ends a word at one). Hangul as any script.
- `body`: FTS5, column `text` (the rest of a file's text, with grams: `rank::fts_body`), its own table so name/folder/snippet prefix lookups skip its vocabulary; `body_words` (`fts5vocab`) counts the files holding each word.
  - `chunks`: `file`, `ord`, `text` (≤ 64,000 characters of a prose file), `vec`, `scale`; they go with their file. `images`: `file`, `state` (`PICTURE_READ` 1, `PICTURE_LEFT` 0 for good; `PICTURE_SKIPPED` 2, `PICTURE_LATE` 3 until the next start, when `retry_pictures` drops the first and makes the second `PICTURE_RETRY` 4): a picture or scanned PDF the OCR read, left or put off.
  - Dropped with a change. `meta`: schema, embedder key, `grams`.
- `opened.db` beside it (`db::opened_file`, rollback journal), table `opened`: `key`, `n`, `last` (ms): files opened or shown from the Find files bar, how often, when last (`db::count_open`; made on first use). Its own file: a second writer of `files.db` fails the indexer's read-then-write transactions (`SQLITE_BUSY_SNAPSHOT`, no busy wait). Searches read it without waiting (missing or busy: none); a schema rebuild leaves it. Feeds the bar's ranking ([find-files](find-files.md)).
- **Compaction** (`Indexer::compact`): deleted rows leave free pages.
  - A new file is `auto_vacuum = INCREMENTAL`: idle, at a pace that reads (Low: `COMPACT_GAP` 500 ms apart), it gives back `STEP` 4 MB a write from `RECLAIM_FROM` 16 MB free to the end, then `wal_checkpoint(TRUNCATE)` (busy: retried 60 s on; WAL cut to 4 MB).
  - An older file switches by one `VACUUM` (≥ ¼ and ≥ 64 MB free, twice its data free on disk; `vacuum_now`: High, or Low after `VACUUM_IDLE` 3 min idle, never mid-search) while searches read the old snapshot; put off for input, the idle wait wakes for it (`vacuum_at`); each put-off reason logged once a start. A stop, pause or Off rolls it back (`vacuum_stop`): tried again then.
  - A failure in 1 h (`COMPACT_RETRY`).
- **Grams rebuild** (`Indexer::regram`, `Db::regram`): once for an index without meta `grams`, idle like compaction, 256 files a write (`GRAMS_BATCH`; progress `grams_from`): files with those scripts get `fts` from `files`, `body` from a prose file's chunks (`rank::rejoin`) when they hold all of it (< `CHUNKS`). Other bodies (code, longer prose, pictures) stay till the file changes (a re-read would open, fetch or OCR files).
- Stays on this PC: a read file's first 500 characters, the rest's words, a prose file's chunks, the bar's opens. Delete index removes both (`remove_index`: a held `opened.db` is retried for a second, then left; never a `deleteError`).

### Search (`files::search(query, &Filters) -> Result<Vec<Hit>, String>`)
Runs on a worker; waits up to `QUERY_WAIT` 10 s for the embedding model to load (the bar searches by words meanwhile); never starts a download.
- **Keyword** (`rank::query_words`, `fts_any`): the query's words minus stop words (`STOP`: a short English list, with file/files), each a prefix from 3 characters, any of them; bm25 with name 10, folder 4, snippet 1; best 200 passing the filters.
  - A 6+ character word (`STEM_FROM`, no digits) is also looked up without its last two. Then the rest of the text (`db::in_body`): the same words whole, only those in ≤ 500 files (`RARE`; ~10 ms a word), after the name/folder/snippet hits. A CJK/Thai run is one word, no stem: a prefix from one letter (old rows match it) OR its grams' phrase; body: whole OR phrase, rare by its rarest gram.
- **Typos** (`rank::Words`, `files::index_words`): a query word of 4+ characters (`FIX_FROM`) that is neither a word nor a word start in the index's names, folders or text (`fts5vocab`; text words never offered) gets name and folder words at edit distance 1 (4-7 characters) or 2 (8+) as corrections (any script, a swap is one edit, commonest first, ≤ 3; never stop words, words with digits or CJK/Thai runs), OR terms in the same bm25 ranking.
  - Only for a word no file has. Its word list: made on a worker when first needed, again after changes (checked after 30 s); never waited for.
- **Meaning**: the query as `query: …` on the request server, int8 cosine against every vector (own and chunks'), brute force; a file counts with its best and remembers the chunk; best 200 passing the filters. Vectors stay in memory while searches come, reloaded when there are new ones and the copy is `CACHE_STALE` 30 s old; dropped after `CACHE_IDLE` 10 min.
- **Fused** by reciprocal rank (`rank::fuse`, k = 60). Support files (`rules::support`: licences, readmes, changelogs, thumbnails, backups, logs, shortcuts, `.meta`, `~$`, textures, temp folders) go last unless the query asks for one ("install log") or names one (`support_named`: "acme-big" → acme-big.log).
- **Recency and usage** (`files::by_use`) then reorder what was found: [find-files](find-files.md), Ranking the files.
- `Filters`: `ext` (lowercase, no dot), `kinds`, `after`/`before` (ms), `folder` (and below), `limit` (default 100). `Hit`: `path`, `name`, `kind`, `size`, `mtime`, `snippet`, `score`, `keyword` (keyword-list place), `cosine`, `chunk`, `support`, `used` (times, last; `by_use`).
- **Where the query is** (`files::deepen`, `find_as`, `SHOWN` 30): a file whose start has fewer of the query's words than a part of it, a word match the name/folder don't explain, or a chunk's meaning match gets that part as snippet (chunk with most words, else best meaning chunk; for text/code up to 256 KB the part around the first word, via `text::read_plain`, never a link or placeholder: `here`). The bar and reranker read it.
- **In your other languages** (`files::translations`, bar only): with two or more of the user's languages (`languages` setting, else Windows'; `pure::translation_languages`: 21 named, at most 3) the loaded built-in chat model (Qwen3.5 2B or 4B, never 0.8B) translates the query into each (`builtin::translate`, a request per language, thinking off, 40 tokens).
  - Only a ready server (`server::lease_ready`), only where the reranker runs on a graphics card (`files::translating`). With no chat model running, a bar search starts the 2B (else 4B) if downloaded (`builtin::translate_warm` → `server::start_standby`; only a translation `touch`es it: [models-and-providers](models-and-providers.md)).
  - Translation words join the query's in one keyword list; their meaning is a third fusion list.
  - Budget: `TRANSLATE_WAIT` 0.3 s, never into the 0.25 s (`AFTER_TRANSLATE`) search + rerank still need before the 0.6 s window ends; under `TRANSLATE_MIN` 0.1 s left none is asked (`translate_budget`). `TRANSLATE_MISSES` 2 in a row end translations for the session; a failure leaves the search as it was.
- The reranker and the bar's use of all this: [find-files](find-files.md).

### Status and settings ops
- Status lives in one `Mutex` in `files/mod.rs` (`status_json` for the page, `tray` for the UI thread); `set_status` holds it only to write.
- Ops: `filesStatus {id}`, `filesPause {paused}`, `filesDelete {id}`, `filesWhy {id, path}` (→ `UiEvent::Files` → `files::page_op`) and `filesFolder` (`settings.rs` `picked`). `files::sync` runs at startup and each settings change; `files::stop` at exit.
- Reply, also pushed at most once a second and at once on a state change (`set_status`): `{op:"filesStatus", id, on, state: off|walking|indexing|paused|done|error, files, read, embedded, found, why: paused|working|fullscreen|saver|battery|busy|memory, paused, error, bytes, home, model:{id,name,bytes,ready,complete,download,error}, level: off|low|high|"", phase: walking|reading|embedding|ocr|done, done, total, rate, waitModel}` plus `deleteError`.
  - `level` = the pace while indexing (`""` paused by the user or idle); `phase` has its own `done` of `total` (`state` done = `phase` done, also while a failed embedding waits); `rate` = files/s over 10 s; `waitModel` = the model files wait for. `bytes` = still to fetch (model + reranker); `ready` = embedding model here; `complete` = reranker too; `download` = `{phase, got, total}`.
- The nav's indexing row (`paintIdx`) is fed by the same pushes ([settings-window](settings-window.md)). The mock host holds one state via `#files=<state>` or `rondellMock.filesDemo` (`FILES_DEMO`).
- Config: `files: {on, roots, exclude}`, default `{on: false, roots: [], exclude: []}` (a new setting: Rules below).

## Look
The File search page ([design-core](design-core.md) components):
- Centred (`.col.center`), no preview or inspector: one `.lg.fs-list` of rows, the **File search** switch first (`switchRow`, N64), then **Index images** (`files.images`, unread: hidden till `IMAGES_READ`; asks for this PC's chat model, `imagePart`), then **Preview** (`files.preview`, on unless false); sections (`.fs-sec`) **Folders** and **Skip** under it.
- Off: only the **Index** row while an index exists (size `--t3`, a small `.danger` **Delete index**, confirmed); else the switch.
- On: `.fs-status`: a 13.5 / 600 tabular line (an error `--danger` after `.sdot.bad`; done: an `ok` dot, no bar), Pause/Resume, `.progress` under.
  - Rows: **Search by meaning** (embedding model or reranker missing: `--t2` percentage and a round × while downloading, else **Download**; size in the tooltip; failure in `--danger`; model ready, embedding failing: "Waiting to try again: …"), **Find files action** + small **Add action** (no pill has a `files` step), **Index**, **On battery** (`files.battery`; `files::sync` → `gate::set_battery`).
  - **Folders**: `.lg.fs-roots` rows (folder icon, path ellipsed, full as tooltip, in-row ×, none on "Your home folder"), ghost **+ Add folder…** (a pick that fails `localRoot` or replies `local: false` is refused with a toast). **Skip**: chips.

## Rules
- **N50** Only the indexer's thread writes `files.db`. Everything else reads (the Find files bar's opens go to `opened.db`); changing `SCHEMA` in `db.rs` rebuilds every index.
- **N51** The indexer never runs at normal priority. Background-mode threads, idle `INDEX` server, idle extraction helpers; reading and embedding obey `gate.rs` `decide`.
- **N52** Never log or send a file's name, path, text or the query. `rondell.log` gets generic lines only (counts, timings).
- **N53** The PDF filter, OCR and PDF page rendering (the preview's too: `pdf-page`) run only in the `rondell.exe --extract` helper. In-process, `LoadIFilter` or Adobe's filter would load another program's code into Rondell; a bad file kills only the helper; a rendered page loads the graphics driver, and some crash at exit, so the helper is always killed; tests draw pictures with GDI.
- **T31** Keys in `files` are lowercased in Rust, not by SQL `NOCASE`, which would make "über" and "Über" two files.
- **N99** File search opens no share or link it wasn't typed: roots stay local (`store::local_root`, `indexer::walk_roots`; no mapped network drive), only typed bar text lists a `\\`/`//` folder (`results` `typed`), file links are skipped (`rules::link`) and re-checked before a read (`thumbs::may_fetch`, `here`). A share gets this PC's sign-in hash.
- **T36** A test running `indexer::run` sets `Config.pace: Some(HIGH)` and the `Running` guard (`files/mod.rs` tests): the desktop's pace would pause it; one a failed assert left running holds `RUNNING`.

- Never read the content of a cloud placeholder, offline, network or link file (`thumbs::may_fetch` re-checks the attributes unopened); it stays name-only.
- A new `files` setting needs a default in `Rondell.defaults.json`, `store.rs` `normalize` and `state.js` (`FALLBACK_DEFAULTS`; `normalize` rebuilds `files`).
- A new skip marker needs a `rules.rs` test.
- Measured: the server's settings 1,108 files/s (llama.cpp's defaults 421); SSD readers 134/280/526/932 files/s at 1/2/4/8. A search ~20 ms, so the vectors (~22 MB) stay in memory.
- `query.rs`, `STOP` and the filler lists cover English only. Other languages get keyword, typo, meaning and (with two languages set) translation search, not filters. The bar's marks and `deepen` (`query.rs` word starts) miss a word inside a CJK/Thai run.

## Tests
- `cargo test` (`files/`): rules, rank, walk, watcher, readers, gate, database (opens counted), `indexes_and_finds_a_tree`, the idle wake, rescans keep the state (`a_rescan_that_finds_nothing_never_says_indexing`), cloud files (`a_downloaded_cloud_file_is_read` and next two, `an_index_from_before_cloud`), compaction (`*vacuum*`, `*compacted`, `*free_pages_back`), grams (`chinese_japanese_and_thai_*`, `queries_with_runs`, `an_index_from_before_the_grams_*`), translations (`*translation*`, `stems_are_marked`), links and shares (`*reparse_point*`, `*symlink*`, `shares_and_device_paths*`, `*backslash_path*`), `server.rs` `a_ready_lease_starts_nothing`.
- OCR (`ocr.rs`, `*picture*`, `words_over_the_pipe`, `what_reading_would_fetch`); late PDFs (`what_a_reply_does_to_a_pdf`, `a_late_pdf_is_read_again_three_tries_at_most`). `ocr.rs` `a_scanned_pdf`, `text.rs` `a_pdf_page_over_the_pipe` are `--ignored` (N53: crash at exit).
- `node tests/file-search.test.js` (writes its pictures to `tests/out/`), `tests/index-status.test.js` (nav row).
- Shorter embedding snippets (250/150) were 1-6 % faster but found less.

## Related
- [find-files](find-files.md)
- [settings-window](settings-window.md)
- [models-and-providers](models-and-providers.md)
- [design-core](design-core.md)
