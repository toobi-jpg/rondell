# Steps

A pill's `steps`: step objects (`{"type": …}`) run in order on the run's worker (`run_pill`); the
editor builds them from `STEPS`, the builder from `SPECS`. What a step gives
(`{sN.field}`): [data-flow](data-flow.md).

## Key files
- `core/engine/mod.rs` — `run_step` (one `match` on `type`), a `<type>_step` fn per bigger step (`ask_ai_step`), `dry_step`, `pill_try`, `pill_steps`
- `core/engine/text.rs` — `read_path`, `open_url`, `run_args`; `kept.rs` — kept values; `launch.rs` — OS (`plan_run`, `window_act`, `read_text`); `core/system.rs` — keeper, theme
- `store.rs` — `migrate_steps`; `pure.rs` — `title_case`
- `steps.js` — `STEPS`, `STEP_ORDER`, `STEP_GROUPS`, `GIVES`, `RECIPES`; `pills.js` — `AUTO_ICONS`; `agent.js` — `SPECS`, `riskOf`; `core/rings.rs` — `pill_shown` (`showIf`)
- `tests/new-steps.test.js`, `data-flow.test.js`, `branching.test.js`; engine tests in `core/engine/mod.rs`

## How it works

### Running a step
- `run_pill` (worker): fills `builtins` (`date`, `time`, `uuid`, `files`, `app`), `link`, `Exec::start_values` (each name a `set` step uses starts empty; kept values fill theirs) → `finish` → `run_steps` → `run_step`.
- Text fields are templates: `Exec::text(step, field, default)` expands `{name}` / `{sN.field}` (`expand_vars`); empty = default; an unknown `{name}` stays as written.
- `Err` or `Ok(false)` ends the pill, its message in the status pill. Cancel is checked between steps; model calls get 300 s, Try it a deadline.
- Never log a selection, prompt, template value, file content or kept value.
- `{result}`: the newest text an earlier step gave (`RESULT_FIELD`), for a Paste or Copy left at it; `STEP_NEXT` names `{sN.text}` after Text or Read a file.
- No `id` gives nothing; `step_ids` / `giveIds` give every step one on load.
- The welcome practice (`StepCtx.mimic`, N93: presses over our windows; canned answers by pill id, `'*'` any other): `mimic_step` first; real: `mimic_runs` (`paste`, `ring`, `if`, `stop`, `set` (unkept), `transform`, `wait`, `notify`, `ask`). A writing `ai` gives its canned answer, no call (a chat panel one: in the status pill); a deciding one takes its no lane; `open`/`run` only show `canned[id]`; the rest do nothing.

### Try it (`dry`)
- A step card's Run: the pill runs up to and including it; `{selection}` is the clipboard text.
- `pill_try` runs `run_step` with `ctx.dry = true`; `dry_step` first pushes a trace line `{step, text, ok, ms, path, out}` (a lane's lines follow its owner).
- `ok:false`: a failure, but for steps stopping on purpose (`if`, `stop`, `files`, `ring`, `ask`, `bookmarks`, `clipboard`).
- Real in Try it: `ai`, `if`, `stop` ("Stopped the pill"), `transform`, `set`, `readfile`, `readtext`, `screenshot` (not a region), `box` (red frame), `files` (searches), `panel` words lookup. Only described (`Would …`): the rest, the screen picker.
- A dry line is the step's `note`; `out` is what it gave.
### Step catalog
Unknown `type`: HUD `Unknown action: <type>`, the pill ends. Try it: acting step `Would <verb> …`, AI step `<model> answered: …`; deciding steps per the pane standard ([pill-editor](pill-editor.md)). Number fields take a number or a datum.
| `type` | Title | Fields (default) | Gives |
| :--- | :--- | :--- | :--- |
| `ai` | Ask AI | `model`, `instruction` (""), `message` (`{selection}`; `{prompt}` with `panel`), `files`, `dontAskFiles`, `panel`, `web`, `continue` | `answer` (+ `{result}`); a model that makes something also `picture` or `file`; with `panel` the pill waits for its answer; Try it runs a writing `ai` like one (no web, no panel; `No model chosen`, `Model not found: …`, `No text selected`), a generating one not at all (`Would generate a picture with <model>`) |
| `jev`, `find` | (old) | loaded as an `ai` step (`migrate_ask_ai` / `migrateAsk`; Answer it as `ai` + one `if`), never run | – |
| `screenshot` | Screenshot | `capture` (missing = screen under cursor; `window`; `all`; `region`: the screen picker) | `picture`, `area` + parts, `screen` (old `x`, `y`, `width`, `height` unlisted) |
| `box` | Render element | `where` (a spot), look | – |
| `click` | Click | `where` (a spot), `part` (`centre`), `button` (`left`; `right`, `double`), `dx`, `dy` (`"0"`) | – |
| `stop` | Stop | none (Logic, icon `square`); ends the whole pill, even in a lane (`stop_step`) | – |
| `paste`, `copy`, `notify` | Paste text, Copy to clipboard, Show a message | `text` (`{result}`; notify none); a lone picture or file reference goes as itself | – |
| `media` | Control the music | `action` (`playpause`, `next`, `previous`, `volup`, `voldown`, `mute`, `volume` by `amount`, `mic`, `output` (`device`, `deviceName`)), `player` | `level` (volume ones), `muted` (mic, mute) |
| `open` | Open a website | `url` | – |
| `run` | Run a program | `command` (plain text), `args`, `newCopy` (off) | – |
| `keys`, `wait` | Press keys, Wait | `keys` (`Send` syntax); `ms` (0-60000; data in seconds) | – |
| `files` | Find files | `query` (empty = prompt, else selection) | ends the pill |
| `ring` | Open a ring | `ring` (a ring id) | ends the pill |
| `bookmarks` | Show bookmarks | `browser` (`""`; `front`; a source id), `folder` (`bar`) | ends the pill ([bookmarks](bookmarks.md)) |
| `clipboard` | Clipboard history | `show` (`panel`; `ring`) | ends the pill ([clipboard](clipboard.md)) |
| `note` | Note | `do` (add), `note` (current), `noteTitle`, `what` (selection; a lone model picture or file is added as a copy), `show` (sticky) | – ([notes](notes.md), `note_step`): `Would add the selection to the current note` |
| `append` | Append to file | `file`, `text` (`{selection}`), `stamp` | – |
| `actions` | Record and replay | `moves`, `speed`, `actions` | – ([actions-step](actions-step.md)) |
| `readtext` | Read text | `picture` (missing = latest Screenshot; `attached`; `copied`) | `text` |
| `pickcolor` | Pick a color | none | `hex`; `rgb`, `hsl` (parts) |
| `savefile` | Save as a file | `from` (text; `clipboard`), `text` (`{selection}`), `name` (Note.txt), `folder` (Explorer's; `documents`), `open` (off) | `path` |
| `rename` | Rename files | `action` (rename; `undo`), `files` (`{files}`), `how` (pattern; `replace`; `ai`), `pattern` (`{name}`), `start` (1), `find`, `replace`, `regex`, `names` (`{result}`) | `names` |
| `api` | API call | `method` (`GET`; `POST`, `PUT`, `PATCH`, `DELETE`), `url`, `headers`, `body`, `fields` (JSON paths) | `status`, `text`, a key per path |
| `convert` | Convert images | `files` (`{files}`; a lone picture), `format` (`png`; `jpg`), `resize` (keep; `long`; `pct`; `same`), `px` (1920), `pct` (50), `quality` (90), `like` (latest Screenshot) | `paths`; of a picture, `picture` |
| `panel`, `transform`, `set`, `if`, `window`, `system`, `ask`, `readfile` | Chat panel, Text, Set a value, If…, Window, System, Input, Read a file | below | `transform`, `readfile`: `text`; `set`: `value`; `window`: `window`; `system`: `awake` (Yes/No), `theme` or `brightness`; `ask`: `choice`, Type it `text` (+ `number`) |

- `ai` with `panel`: an empty `instruction` = the standard prompt (`STANDARD_SYSTEM`, `core/answers/mod.rs`), an empty `message` = `{prompt}`. `migrate_answer` / `migrateAnswer` (N35) convert an old `answer` step. `panel_ai_step` (`engine::shows_answer`, `pill_shows_answer`) runs the turn and waits for it ([answer-panel](answer-panel.md)). `continue` routes through `session::continue_in`; a missing `web` is off.
- `ai` on a generating model (`generate::makes`; [models-and-providers](models-and-providers.md)): `Refused`: no request, the status pill says why.
  - Else `generate_step` sends `instruction` and `message` (`No text selected` with neither, or no `message`, file or Screenshot; not in Try it), then the files and every Screenshot so far in order (`step_shots`; a model taking none gets none); no web, effort or follow-up. The busy pill counts time (`Ticker`). `take_made` registers the output ([data-flow](data-flow.md)).
  - With `panel`: a generating turn ([answer-panel](answer-panel.md)).
- `open`: values are URL-encoded; a URL starting with a variable (`{link}`) opens only as an `http(s)` address with a host; else it names its scheme (`mailto:`, `spotify:`); never `file:`, a drive letter, a UNC or rooted path. Via `launch::shell_open`.
- `run`: the program is never a template; `%VARS%` only from its own text. A picked app saves its exe name (same file), path, or `shell:AppsFolder\<id>` (Store app; `pure::installed_app_values`). Lookup (`launch.rs`): a path as is, else System32, Windows, `PATH` (+`PATHEXT`), App Paths; never the current folder; none: `Run: x.exe wasn't found`. Try it gates one on a share or network drive (`remote_program`) by name (`plan_remote`).
  - Front first: no arguments (`args` or in `command`), no `newCopy`: an open window comes to the front as Window's `focus`, nothing starts (`pure::run_target`, `launch::target_window`).
    - A full path: only that file's windows (`pure::same_file`). A bare name or `{GUID}\…\x.exe`: by exe name (System32's notepad.exe runs a Store app). A `shell:AppsFolder` id or bare stub (`STUB_APPS`: `calc.exe`, `wt.exe`): by AppUserModelID (`actions::aumid_window`). No window, a document, batch file or `.lnk`: it starts. Try it: `Would bring X to the front, or start it`.
    - Builder: only `newCopy`, if asked for a new window or copy each time.
  - Args split like `CommandLineToArgvW`; each `{var}` filled in its argument, requoted. A value starting `-`, `/` or `@`: `text::DASHED`, unless the template starts its argument or `--` came before (not `@`); `-File` form: `–`, `—`, `―` too, `--` frees only `/`. An argument or option value naming a share, device or `file://host`: `Run: not on a share`, unless the template writes the host.
  - Variables (`text::run_has_vars`) reach only a `.exe`/`.com` not in `runs_its_arguments` (shells, interpreters, WSL distro launchers, `runas`, …); batch files, documents and other names get none. Exception: PowerShell `-File <script> <args>` (`powershell_file_form`; before `-File` only harmless switches). Batch files run via `cmd.exe /e:ON /v:OFF /d /c`.
- `paste`: replaces the selection or types into the focus, restores the clipboard; a terminal gets paste keys sans trailing line breaks, several lines only copied (`capture::Term`).
  - `copy` of "": "Nothing to copy".
  - A lone picture or file (`Exec::lone`, [data-flow](data-flow.md)): `capture::paste_made`, only into the press's window while it, nothing, or a Rondell window holds the focus (the overlay keeps it from the prompt bar while the status pill shows); another app in front stops it; no terminal; held 2 s (`MADE_HOLD`); out of clipboard history unless `keepPasted` (N113); a file is `CF_HDROP`, left on the clipboard.
  - Not pasted: `Copied to Clipboard`. `copy` puts the picture (`put_picture`) or file (`rowacts::copy_file`) there.
- `savefile` of a lone picture or file: a PNG (a `.jpg` name: `screen::to_jpeg`) or the file as is (`launch::copy_new`, never over one); `text::save_name(name, Saving)` swaps the default `.txt` for the type's extension, else adds one; a model's gets Mark-of-the-Web (`saveas::mark`); runnable names are refused (N54). `open`: `launch::open_or_show` opens an allowlisted document, else shows it in its folder (N77).
- `append`: `file` relative = in Documents, `/` or `\`, `%VARS%` and `{date}` work; a value but a saved `path` adds no folder, `..` or drive; never runnable (N54) or run later (`text::runs_later`: tools' start-up files and folders, as the fixture lists), never Startup, no share or device path (`Append: not on a share`; `text::append_path`). `stamp` puts `date time  ` first.
- Panel `newest` = a running search, else the newest `answers.db` line with a page, else the answers folder's newest page; none: `No answers yet`.

### Screenshot, Render element and Click
Capture, mapping and drawing: [jev-and-find-on-screen](jev-and-find-on-screen.md).
- `screenshot`: hides the status pill and red box, captures into `StepCtx::shot` (for `ai`, sent from memory, never a file; also an old `box`'s fractions); `Exec.shots` keeps areas by step id, `shot_order` their ids in run order (a generating `ai` sends every one).
- `box`: draws at its `where`, a template expanding to a spot (`pure::parse_spot`, screen px): `{sJ.spot}` or a fixed `120, 340, 140, 40`. Empty or unreadable: `Render element: no place to draw`. A `where` (even empty) wins over the old fields. Other errors start `Render element: `.
- `box` without `where` (`migrate_boxes` converts it on load): v2 (`x` present, not null) `x`,`y`,`width`,`height` templates giving plain numbers, `units` `px` or `shot` (`of` = a Screenshot's id, else the latest); older (no `x`): `value` (default `{box}`: Jev's JSON, an array, or four numbers: `pure::box_value`), `units` `px` or missing (fractions of the run's Screenshot).
- `click`: a point of its `where` spot: `part` (`centre`; `left`, `right`, `top`, `bottom` an edge's middle, `topleft`…`bottomright`; inside the spot), moved `dx` right, `dy` down (pixels), `button` `left`, `right` or `double`. Try it: `Would left click at 892, 364` (N31). No readable spot: `Click: no place to click`, the pill ends.
- Look fields (`color`, `thickness`, `radius`, `animation`, `stays`: `pure::BoxStyle::read`, `normBox`); `{box}` migration: [data-flow](data-flow.md).

### Field contracts of single steps
Missing fields read as default; only `normNewStep` normalizes them. An error ends the pill (Try it: a failed line).

**`panel`** — fields `action`, `what`, `words`, `text`
- `action`: `open` (default; unknown = open), `close`, `toggle`, `show`. `what` (open): `newest` (default), `history` (History page), `words` (default `{selection}`). `text` (show, Markdown) default `{result}`.
- `words`: the newest `answers.db` chat whose title or question has every word (any case). None: HUD `No conversation has those words`, the pill goes on; empty `words` ends it.
- `close` sends `{"cmd":"panel-close"}`. `toggle`: open → close, closed → newest. Open = `answer::panel_open()`.
- `show`: `answers::show_text` makes an answer page in History (no AI; question = the pill's label, else `Rondell`). Empty: `Chat panel: nothing to show`.

**`transform`** (Text) — fields `op`, `text`, `find`, `with`, `regex`, `what`, `pattern`
- `op`: one of `TEXT_OPS`: `upper`, `lower`, `title`, `sentence`, `trim`, `replace`, `extract`, `sort`, `dedupe`, `base64`, `unbase64`, `urlencode`, `urldecode`, `sha256`, `json-format`, `json-minify`, `calc`, `random`. None: `Text: choose what to do`; unknown: `Text: unknown change …`. `text` default `{selection}`.
- `title`: each word's first letter up, the rest down ("3rd" counts). `sentence`: all down, then up the first letter and each after `.` `!` `?` + space.
- `replace`: `find` (plain template, or with `regex` a pattern as the If step's, `i)` = any case), `with` (template; with `regex` `$1`, `${1}`, `$0` are groups, `$$` = `$`, a `$` inside a filled-in value stays), `regex` (off = plain, case-sensitive, every occurrence). Empty find: `Text: nothing to find`.
- `extract`: `what` `link` (default; http(s), trailing `.,;:!?` cut), `email`, `number` (`-12`, `1,234.56`; never inside a word), `pattern` (+ `pattern`; the match, or its first group). Gives every match, one per line; none = empty. Empty pattern: `Text: no pattern`.
- `sort`: lines, any case then as written; keeps line breaks. `dedupe` (first stays), `base64` (UTF-8, padded) / `unbase64` (standard or URL-safe; `Text: not base64`), `urlencode` (all but `A-Z a-z 0-9 - _ . ~`) / `urldecode` (`+` stays; bad UTF-8 = U+FFFD), `sha256` (lowercase hex), `json-format` (2-space) / `json-minify` (`Text: not JSON`), `random` (one non-empty line; `Text: no lines to pick from`).
- `calc`: `+ - * / % ^`, parentheses, unary minus, `.` decimals, `×` `÷` `−`, trailing `=` ignored, `^` right-associative above minus (`-2^2` = -4), 10 decimals. Errors: `Text: not a calculation`, `…can't divide by zero`, `…too big a number`.
- Pattern errors (also `replace`): `Text: the pattern doesn't work`, `…took too long`. Try it: `Changed to: …`.

**`set`** — fields `name`, `value`, `keep`
- `name`: plain words as typed (`Email subject`); the value lives under its id (`text::set_name` = `setId`, T37): an ASCII identifier of 1-40 that is no step id and not reserved (`text::RESERVED`) as is; else lowercase, other runs one `_`, cut to 40, `_` added after a reserved word or step id (`Mode 2` → `mode_2`). Errors: `Set a value: no name` / `not a name`.
- `{id}`: the value for later steps (and an If with `source: "id"`); empty from the run's start (lanes too). Try it names it as typed (`Set Email subject to: …`; `set_named`).
- `keep` (off): also in `%LOCALAPPDATA%\Rondell\kept.json` (`paths::kept_file`), never the settings file. By id, shared by every pill; each run starts with them as `{id}`. Max 100,000 chars (`kept::MAX`). Unreadable file (never overwritten): HUD `Set a value: couldn't keep it (…)`, the pill goes on. Try it never writes.

**`window`** — fields `action`, `target`, `app`, `onTop`, `screen`, `place`, `left`/`top`/`width`/`height`
- `action`: `focus` (default), `close`, `minimize`, `maximize`, `restore`, `top`, `move`, `next`; else `Window: unknown command`. `target`: `front` (in front at the press) or `app` (default with `app`: an exe name, `.exe` optional, or path, via `launch::start_name`, no Store apps; none: `Window: no app chosen`). A launcher (`swriter.exe` → `soffice.bin`) never matches its window.
- App window: that exe's frontmost visible, titled, uncloaked, non-tool top-level window (`launch::app_window`).
- `focus` restores a minimized window, raises it (`win::to_top` if refused, T47); not running → starts only an `.exe`/`.com` by name or path (N32): no share or scheme, refused unread. Other actions, no window: `Window: <name> isn't open`. `close` asks it to close; never Rondell's windows, the desktop or the taskbar (`launch::window_ok`: `Window: not that window`).
- `top`: `onTop` `on`, `off`, else switched (`launch::set_on_top`); refused (elevated app): `Window: couldn't change <name>`.
- `move`: `screen` `this` (missing), `main`, `2`-`9` (`pure::screen_order`; none: `Window: there's no 3rd screen`); `place` (`pure::place_rect`) `left-half` (missing), `right-half`, `left-`/`centre-`/`right-third`, `top-left`…`bottom-right`, `full`, `custom` (`left`, `top`, `width`, `height`, % of the work area, 10/10/80/80). `launch::move_to` restores it, places its visible frame (`pure::with_borders`).
- `next`: the app's windows front to back (`launch::app_windows`): focuses the one after the target, sends the target last; gives that one.
- Gives `window` (parts `app`, `title`). Try it: `Would bring Notepad to the front`, `Would start notepad.exe`.

**`system`** — fields `action` (`awake` default, `theme`, `brightness`, `wireless`; unknown: `System: unknown command`)
- `awake`: `awake` `on` (missing), `for` (`minutes` 1-1440, default 30), `off`; `display` the screen too. One keeper thread (`system::keep_awake`); a later run replaces it; ends with Rondell. Tray (`system::tray`): its line, **Stop keeping awake**. Gives `awake` Yes/No.
- `theme`: `theme` `switch` (missing), `light`, `dark`; writes `AppsUseLightTheme` (+ `SystemUsesLightTheme` unless `appsOnly`), broadcasts `WM_SETTINGCHANGE` "ImmersiveColorSet" on a worker of its own (`system::announce`: the windows answer one after the other, which can take seconds; the step doesn't wait). Gives `theme` Light/Dark.
- `brightness`: `change` `to` (missing; `amount` 70), `up`/`down` (10), 0-100; `screen` `all` (missing), `mouse`, `main`, `2`-`9`. `brightness::change` (DDC/CI, else WMI; [media](media.md)); one with neither is skipped. Gives `brightness` (first changed, %; Try it: `to` only).
- `wireless` (*Wi-Fi or Bluetooth*, `core/radio.rs`): `radio` `wifi` (missing), `bluetooth`; `turn` `toggle` (missing), `on`, `off`.

**`ask`** (Input, in Logic) — `mode` `choose` (default; `options`: templates, empty dropped, the first 10 (`pure::SLOTS`); none: `Input: no choices`), `yesno` (Yes / No; no outcome fields, lanes as `if`) or `type` (`question`, a template).
- Type it: `ask-bar` opens the bar mid-run (`App::try_open`; busy: `Input: the bar is busy`), text back via `UiEvent::AskTyped` → `engine::ask_typed`; gives `text`, and `number` if any. Closed, stopped or 5 min (`TYPE_WAIT`): ends. `listen: true` (*Listen right away*) rides on `ask-bar`; its ring loads Voice input. Try it: `Would ask “…” (Try it doesn't ask)`.
- `CoreMsg::Ask(ask_ring(…))`: a ring at the cursor in the pill's look, pill ids `:ask:<n>:<i>` (`ASK`); `ask_pick` / `ask_answer` deliver the pick, then the status pill. Escape, a click elsewhere, another ring, a stop or 60 s (`ASK_WAIT`) end it quietly (`ask-close`).
- Gives `choice` (the option as shown, or Yes/No). Try it takes the first (or Yes), no ring, then the lane as `if`: `Took English, the first choice (Try it doesn't ask)`.

**`readfile`** — field `file`
- Try it reads for real. `file`: path template as `append`'s. Documents only: an absolute path outside it or a share is refused (`Read a file: only inside Documents`); no stream (`…: not a file name`); empty: `…: no file chosen`.
- Max 200 KB (`…: it's over 200 KB`). UTF-8 (BOM dropped), UTF-16 with a BOM, else ANSI; NUL bytes without UTF-16: `…: not a text file`.

**`savefile`, `rename`, `convert`** — writes as `text::save_path` / `rename_plan` allow (a pattern ending in the file's own type doesn't get it twice; `text::file_name`, `pure::free_name`, no runnable type but its own (N54), nothing `runs_later`, never Startup); files by `text::file_list` (local, absolute). Explorer's folder: `launch::explorer_folder`. Renames: `MoveFileExW`, no replace; undo `LAST_RENAME` (one level). Convert: `screen::convert`, `pure::resized`; `same`: `like_size`, `pure::cover_crop`, `screen::convert_cover`; a lone picture: `convert_held`, in memory ([data-flow](data-flow.md)). Rename's Try it gives its `names`.

**`api`** — `http::send` (T1), 30 s; a 2xx over `API_MAX` fails `API call: the reply is over 2 MB`. `url` as `open`'s, http(s) only (`…: not a web address`); `headers`: `Name: value` lines, each filled alone (`text::api_headers`); `body`: `text::api_body` (escaped in JSON strings), not for GET. `{key.<name>}`: filled at send time for its host, never a model's in the body (N84, [data-flow](data-flow.md)). Non-2xx: gives `status`, `text` (≤1 MB), fails `API call · 404`; no reply: `…: couldn't reach <host>`. Logs no URL, header, body, reply (N38); exports and shares blank secrets (T44). Try it: `Would send GET to <host>`.

### If tests (`if`, and a pill's `showIf`)
```json
{"type":"if","source":"s2.confidence","test":"above","n":80,"yes":"continue","no":"stop","yesSteps":[],"noSteps":[]}
```
- Several: `match` (`all` default, `any`) + `conds` (2-10, no flat fields; `text::conditions`); one loads flat, none as `selection contains` (`norm_ifs` / `normConds`). Card: first condition, then +N (*If · Drinkable is Yes +2*), All/Any unsaid.
- `source` (default `selection`; braces optional): any variable (`result`, a built-in, a `set` name, a step field `s2.x`), or `panel`, `app`, `site`, `title`, `file`, `time`; `text::condition`.
- Text tests (`text::text_test`): `contains`/`not-contains` any of `values` (Unicode case-folded), `is` one of `values` whole (trimmed, trailing `.!?` and quotes dropped, any case), `regex` `pattern` (`i)` = any case), `link`, `email`, `number`, `empty`, `longer`/`shorter` `n` characters, `above`/`below`/`equals`/`at-least` `n` (`pure::loose_number`; not a number = "no"; no `n`: `If text: no number to compare with`).
- A percent source (a step's `confidence`, the old `{confidence}`: `pure::percent_source`) has a percent `n`, `%` in field, card and Try it (`ifPct`). A saved `n` ≤ 1 becomes ×100 on load (`migrate_percents` / `migratePercents`, `pure::percent_threshold`; which sources: [data-flow](data-flow.md)).
- `title`: the window in front at the press (Try it: the one active before Settings), text tests. `panel`: `open`/`closed` (open includes waiting for an answer). `app`: `is`/`is-not` one of `apps` (exe names, `.exe` optional, any case; no names: never "is"); with a text test, the `{app}` text.
- `site`: `is`/`is-not` one of `sites` (the press's `Press.site` equal or under one: `pure::site_in`; none known: `is-not`). Try it never names the host (N126). Reserved as a Set name.
- A yes/no answer (`ifYesNo`) is tested `is`, `values` `["Yes"]`/`["No"]`: Test lists only *is Yes* / *is No*; a new If after an Ask AI tests its first.
- `file`: `exists`/`missing`, `path` a template (`%VARS%`, relative = Documents, a folder counts). Errors: `If: not on a share`, `If: not a file name`, `If: no file chosen`.
- `time` (local): `weekday` (`days`: `mon`…`sun`), `between` (`from` ≤ now < `to`, `HH:MM`, `to` before `from` spans midnight, equal = never; bad time: `If: not a time (HH:MM)`). With a text test, the `{time}` text.
- A test that can't run stops the pill: `If: unknown test …`, `If text: …`.
- Try it ends `<head>, so the yes actions ran` or `<head>, so the pill went on`; not sure goes the no way.
- `showIf` (pill field; `rings.rs` `pill_shown`, as the ring opens): same object, `source` `selection` (default; nothing selected = hidden), `clipboard`, `panel`, `app`, `site`, `title`, `time`; a `file` source (a mapped drive can hang), a step field or a test that can't run hides the pill.

### Branches (lanes)
- `if`, an `ai` step with one yes/no question, `ask` (mode `yesno`) hold `yesSteps`/`noSteps`: step lists, at most 3 levels (the pill's is 1; deeper: dropped by `normSteps`, ignored by the engine). Input's `choose` and `type` have none.
- Order: the side's lane (same vars, `{result}` flows in and out, `run_lane`), then the owner's next steps. A lane step ending the pill (a Stop, an error) ends all.
- `pill_steps` (engine) and `pillSteps`/`flatSteps` (`state.js`) list a step, its yes lane, its no lane. A prompt pill's panel `ai` in a lane not taken closes the waiting panel (`cancel-search`).
- `store.rs` `has_lanes` (`text::holds_lanes`) accepts every `if`, `ask`, lane-holding `ai`; `state.js` `hasLanes` skips every Input but `yesno` (hand-written lanes on a `choose` or `type` Input count only in Rust).

### Older step types and migrations
- Legacy, converted on load (`store.rs` `migrate_steps`, `state.js` `oldStep`): `last` → `panel` (`action: open`), `history` → `panel` (`what: history`), lanes too; `spelling` → the stock Spelling pill's `ai` + `paste`; `download` → store.rs a `yt-dlp` `run`, `oldStep` an unfilled `run`; `note` `selection: false` → `do: "open"`; `wireless` → `system` wireless (`action` → `turn`).
- Lane outcomes (`store.rs` `migrate_outcomes`, `state.js` `migrateOutcomes` + `outcomeLanes`; last in `prepare`, library pills too), `version` missing or < 3. Old defaults: `if`/Input yes continue, no stop; a lane-holding Ask AI show/show. `stop` → a Stop last in the lane; `show` → a Show a message first (if/Input: `yesText`/`noText`, default Yes/No; Ask AI: `{sN.qN}` / `{sN.decision}`); `show-stop` both; the fields go from every if/ask/ai. Check: `tests/fixtures/outcomes.json` (`outcomes.test.js`; N35).

### Sending files
- `ai` with `files: true` sends the files copied in Explorer (not folders); `pill_attach` tells the ring. No prompt bar showing them (ring, tap pill, hotkey): `engine::files_question` asks first, `Send 3 files to Anthropic?` (each cloud provider, lanes too); never with a bar, in Try it, for local models or with `dontAskFiles: true`.

### Checklist: adding a step type
- [ ] `steps.js`: `STEPS[type]` (`title`, `icon`, `desc`, `make`, `short`, `fields`; optional `takes`, `gives`, `old`, `lead`, `more`, `empty`, `about`, `placed`, `zoom`, `agent`), `STEP_ORDER`, one `STEP_GROUPS` group, `STEP_NEXT`, a `RECIPES` recipe if useful.
- [ ] Fields: defaults; `normSteps` / `normNewStep` (`NEW_STEP_FIELDS`); one `store.rs` reads is normalized there too.
- [ ] `core/engine/mod.rs`: a `run_step` case with a Try it line (`self.ctx.dry` → `note`). Errors as HUD text.
- [ ] A step giving values: `gives(st)` / `GIVES` (editor) and `give()` (engine), same keys (a spot field also gives its parts: `partsOf`, `give_spot`; keys kept only for saved text go in `old`).
- [ ] A step with lanes: the four walkers (N30), `state.js` `LANE_STEPS`.
- [ ] `agent.js`: `SPECS`; `riskOf` ([pill-builder-agent](pill-builder-agent.md)) if it acts on the PC; both `AUTO_ICONS` (N29).
- [ ] A mock Try it case (`mockTryStep`) as Rust's lines; tests (`new-steps.test.js`, engine tests).
- [ ] Pane standard: a `desc` of ≤ 10 words (`about` per mode when they differ), short labels, a `VARIANTS` entry in `step-panes.test.js`.
- [ ] A row in the step table of the [manual](manual.md).

### Editor panes, per step
One layout ([pill-editor](pill-editor.md), N65).
- Function names in `steps.js`: `ai` panel switches ([pill-editor](pill-editor.md)); `screenshot` `SHOT_AREAS`; `media` `mediaOutput` (op `audioOutputs`); `box`, `click` `whereRow`; `panel` `PANEL_DO`; `transform` `TEXT_OPS`, `TEXT_WHAT`, `textMore` (`regex`, or Pull out's `what: "pattern"`); `set` `setProblem` (a `--danger` line); `ask` `askList`; `if` `ifSourcePick`, `IF_NOW_TESTS`, `TEXT_TESTS`, `ifValue`, `ifMore` (`test: "regex"`); `window` `winPct`.
  - The App pickers (`window`'s App, `run`'s Program): `appPick`, a searchable `dropdown` of `appRows` over op `programs` ([find-files](find-files.md)): open apps, then installed ones (Window's: with an exe), saved value first; footer *Type a name…* / *Type a path…*; Run's also *Browse…* (`programBrowse` → `launch::start_name`); `progNames` / `progShown` name the card lines.

## Rules
- **N29** A new step type goes into `STEPS`, `run_step`, `SPECS`, the step table in [manual](manual.md) and both `AUTO_ICONS` together.
- **N30** A lane-holding step goes into all four lane walkers: `pill_steps`, `has_lanes` (Rust), `flatSteps`, `lanesOf` (page), to depth 3. Otherwise ids, references or lanes differ; they do on a pick-one Input's ([data-flow](data-flow.md) B6).
- **N31** Try it never acts for a step touching other apps or the PC: it notes "Would …".
- **N32** `run`'s program is never a template, and `open`/`run` variable rules stay as `core/engine/text.rs` enforces them (no `file:`, no variables for shells, the `--` rule).

## Related
- [data-flow](data-flow.md) · [pill-editor](pill-editor.md) · [pill-builder-agent](pill-builder-agent.md) · [actions-step](actions-step.md) · [jev-and-find-on-screen](jev-and-find-on-screen.md)
