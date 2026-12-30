# Rings and pills

The data model behind rings: `rings` (pills up to their formation's cap, a `tap` each), `rules` (which ring a press opens), the pill fields the ring reads (`icon`, `slot`, `iconOnly`, `showIf`, `apps`, `at`, `under`, `color`), icons and the app list. Rules (`rule_ring`) run on the copy's worker (a `jev` rule makes an HTTP call); `ring_items` / `pill_item` / `ring_command` run on the UI thread. Settings side: [ring-editor](ring-editor.md), [pill-editor](pill-editor.md).

## Key files
- `core/launcher/icon.rs` — a Run pill's program icon, an Open pill's browser icon (`file`, `browser`, `sync`, `page_url`)
- `core/rings.rs` — `rule_ring`, `ring_items`, `pill_item`, `ring_command`, `tap_pill`, `pill_icon`, `auto_program`, `auto_browser`, `pill_color`, `pill_family`, `pill_shown`, `sites_ok`, `app_in` / `app_out` / `stays_out`; unit tests inside
- `core/route/mod.rs` — "the selection is …": `classify`, `rule_kind` (base64/hash/token words: code), centroids, lingua, `user_languages`; `train.jsonl`; `yesno.rs` (routing's yes/no): [answer-history](answer-history.md)
- `pure.rs` — `site_host`, `site_in` (the page's `normSites` / `siteIn` in `state.js` twin them; `tests/fixtures/site-cases.json` binds both), `SLOTS`, `slot_rank`, `ring_layout`, `ring_line`, `RingLook`, `RingPick`, `icon_file`, `app_list`, `nearest`, `language_codes`, `prose_or_foreign`
- `icons.rs` — provider logos (`get`), the library (`library`, `include_str!` of `settings/icons.js`) and the prefixed libraries (`prefixed`, `sync`)
- `settings.rs` — `save_icon`, `user_icons`, the `iconSave` / `iconDelete` ops; `store.rs` `normalize` fills each ring's `look`, `sound`, `hideCursor`, `pick` and keeps a rule's and a condition's `sites` through `site_host` (`norm_sites`: no empties or repeats, ≤ 50; none left: removed)
- `state.js` — `normRing`, `normPill`, `normRule`, `normShowIf`, `normApps`, `normIcon`; `pills.js` — `autoIcon`, `AUTO_ICONS`
- `tests/settings-ring.test.js` (auto icons agree, `ringLayout` vs `ring_layout`), `tests/fixtures/ring-layout.txt`
- `core/dial.rs` — dial pills: `turn`, its per-dial workers; `engine::run_dial`, `dial_notch`, `LEVEL_FIELD`; `tests/dial.test.js`

## How it works

### Rings and rules (settings file)
- `rings`: `[{id, name, tap, pills[], iconsOnly?, look, sound, hideCursor, pick, hotkeys?, gesture?, notApps?, off?, shared?}]`; up to `pure::ring_max` pills (Hexagon 36, Square 48, else 10: `tests/fixtures/ring-caps.json`). Defaults: `text` (Text selected, 6 pills), `nothing` (Nothing selected, 8), `files` (File selected, 7) and the sub rings `ai` (4) and `programs` (4), each with `tap` `"ring"`.
- `tap`: `"ring"` (default: the quick tap leaves the ring open for clicking) or the id of one of the ring's pills, which a quick tap runs. `tap_pill` ignores a pill with `input: "prompt"` (its bar grows out of the pill) and a folder pill: the ring stays open. A pill with `slot: ""` is tap-only and can still be the tap.
- `look`, `sound`, `hideCursor`, `pick` are per ring. The top-level `ringLook`, `ringSound`, `hideCursor`, `ringPick` are the template: a new ring starts from copies (a duplicate's from its source, a sub ring's from its parent); `store.rs` `normalize` fills what a ring lacks. `ring_command` sends the ring's own, else the global (`own` closure). Fields and limits: [ring-editor](ring-editor.md) → Edit ring; the picker: [native-ui](native-ui.md).
- `sound`: `{sound, volume, open, choose}`. `sound` (`off` or a `pure::RING_SOUNDS` name) plays as the hover reaches a pill.
  - `open` (bool, default off) plays `assets/sounds/Open.wav` as the ring opens anew (a press's, once: `Session::opened`; the ring step's: no `nav`; not a sub ring, way back or swap), `choose` (`Choose.wav`) as a pill is chosen (`App::choose`: click, release, drag past; not a quick tap's pill), both at `volume`.
  - A missing or non-bool one takes the template's (`ring_events`, `soundEvents`). A pill hotkey's ring (`pill_direct`) sends no `sound`; `ask_ring` only the hover one.
- `hotkeys` and `gesture` on a ring open it where its own rules match, `sites` too (`own_ring`; none that `can_match`: anywhere); `notApps`: never there ([hotkeys-and-gestures](hotkeys-and-gestures.md)).
- `off`: `true` turns a ring off (missing = on). `find_ring` never returns an off ring (`any_ring` is the plain lookup; `ring_off(settings, id)`); so every opening route sees it missing: `hook::build` and `gestures()` register none of its or its pills' keys (not reported taken), `ring_items` hides a folder pill to it (one to a missing ring shows), and a `ring` step says "Open a ring: that ring is off". A sub ring can be off.
- `rules`: ordered `[{id, when, ring, apps?, sites?, ...}]`. On every press the selection is copied and `rule_ring` returns the first rule that matches (no match: nothing opens). It returns `(ring id, asked_jev)`.
  - A rule is skipped silently, before any kind guess or Jev call, when its ring is gone or off (`find_ring`), when `when != "any" && (when == "nothing") != selection.is_empty()`, when its `apps` don't include the press's app, its `sites` (a list) don't include the press's site (`sites_ok`: `pure::site_in`; none or empty = any site; an unknown site is in none; its source: `core/site.rs`), its `at` / `under` don't hold (below), or its ring's `notApps` do or `shared: false` (`shares`).
  - `when`: `any` (anything, nothing too), `nothing`, `text` (any text; copied files' paths too), `files` (files or folders copied, `Press.folders`; `types` = extensions, `pdf`/`.PDF`/`*.pdf` alike, all must match: a folder or other type falls through; none = any), `contains` (`values`, any, case-folded), `regex` (PCRE `pattern`, `i)` prefix; reads 4000, `TIGHT`; bad or gives up: no match), `kind` (`kind` in `route::KINDS`: `url code email address phone math date foreign prose`), `jev` (`question`, optional `model`, `sure`, `criteria`; see below).
    - Any other `when` never matches; Settings keeps it (`orig`): "Unknown condition".
  - A `jev` rule needs a non-empty `question` and an existing ring. It shows a HUD busy line (1100 ms), then the answer decides; an error (no key, a rule still naming a `model`: "Only Jev answers yes/no checks: pick Jev") shows on the HUD for 3000 ms, the rule does not match and the next is checked.
  - Several rules may point at one ring; rule order decides which ring opens. A new ring's rule goes before the first `any`, `text` or `nothing` rule that isn't at a corner or edge.
- Slow copy: the nothing-selected ring opens first and swaps to the text's ring once the text arrives; if the target is the same ring (always for a ring's own hotkey; an `any` rule first in order) it stays and shows the text's pills.

### The ring's order and items
- A pill's `slot` is its rank. `ring_items` walks `ring.pills`, keeps the first pill per slot name, drops `slot == ""`, drops pills that fail `pill_shown`, sorts by `pure::slot_rank` (clockwise from the top) and truncates to its formation's cap.
- `app.rs` `show_ring` lays the shown pills out by count with `pure::ring_layout`, so a pill hidden by `apps` / `showIf` leaves no gap (N23).
- Settings writes slots only through the helpers in [ring-editor](ring-editor.md) (the k-th pill gets the k-th name).
- Layout: `pure::ring_layout` (`ringLayout` in `rings.js` mirrors it); formations and the maths: [native-ui](native-ui.md).

### The `ring` command
`ring_command(settings, ring, items)` builds `App::command`'s input: `cmd: "ring"`, `hideCursor`, `panel` (`panel.mode`, default `last`), `monitor`, `theme` (`panel.theme`; `system` reads Windows' app theme), `types` (`provider::file_kinds()`), `look`, `sound`, `pick`, `ring` (id: a sub ring goes back to it), `items`. `pill_item` builds each item:

| Field | Meaning |
| :--- | :--- |
| `id`, `label`, `slot` | the pill's; `label` may be `""` (icon centred) |
| `icon`, `iconFile`, `iconOnly` | resolved icon name; absolute path for a `file:` icon or an Auto Run pill's program icon (an Auto web-link Open pill's: the browser's); `iconOnly` = icon set and (ring `iconsOnly`, a Row / Hexagon / Square ring (`round_formation`) or pill `iconOnly`) |
| `color` | `pill_color`: the pill's own `#rrggbb`, else its theme's `hoverColor` (`look_theme`; a look's own only), else its AI family's `pillColors[family]`, else a built-in ([design-core](design-core.md) Model colours) |
| `prompt`, `search`, `find`, `jev`, `route` | prompt-bar state (`pill_hint`: the pill's `hint`, else "<label> · ask anything", else "Ask anything"; `route` only with nothing selected and a pill that continues a conversation) |
| `accept`, `files` | the file kinds the pill's model takes; the press's copied files when the pill attaches the selection |
| `folder`, `folderPick` | the sub ring's id when the pill's only step is `{type: "ring"}` (`folder_of`; a lone `bookmarks` step: `:bm:<pill id>`, [bookmarks](bookmarks.md); `clipboard` with `show: "ring"`: `:clip:…`, [clipboard](clipboard.md)), and that ring's `pick` (else the template `ringPick`); null / `""` otherwise |

- `pill_family`: `claude` (provider `anthropic`) / `gemini` (`google`) / `openai` / `local` (provider `local` or `builtin`) / `jev` (its writing AI step's provider `typesafe`, or none and a `jev`, `find` or deciding Ask AI step first) / `none`; an Ask AI a check model answers, first among those, takes that model's family (`local`), as `pill_icon` its icon. `pillFamily` in `state.js` is the same. A compatible provider's model takes its logo's family (`model_icon`), else `none`.
- `pill_shown`: `apps` via `app_in`, `at` / `under`, then `showIf`. Selection tests need a selection; other sources come from the press (`engine::text::condition`). UI thread: no file test; `regex` reads 500 characters with `pattern::TIGHT` limits. A test that can't run (or PCRE gives up) doesn't match; unknown `source` → hidden.
- Apps: `app_in(list, app)` — names are exe file names, lowercase, compared without case, `.exe` added when missing; no list or only blanks = any app; an unknown app (`""`) is in no named list. `app_out` is the "not in" form (no list = none). `stays_out(settings, ring, app)`: Rondell does nothing in `excludedApps` apps, and a ring's own key / gesture does nothing in its `notApps`.

### Cursor conditions (`at`, `under`)
- Rules and pills, with `apps`; absent or null = any, malformed = fails (`store.rs` keeps them). `cursor_in` only compares (N25) the Press's `cursor` (`trigger_down`; a gesture's first matched point, `HookEvent::Gesture.from`), `monitor` (`pure::Monitor`) and `under` (`Under`), both read on the copy's worker (`capture.rs`). `Press::empty`: no `at` holds; a ring gesture's failed copy keeps its point and monitor.
- `at` (`pure::at_holds`, physical px): `corner` (64 DIP square) or `edge` (24 DIP band; corners in both) of any monitor, × its scale; `monitor` (device); `region` (`monitor`, `rect`: fractions of its rect, x0 < x1, y0 < y1 in 0..1, kept through scale and resolution changes; edges to the nearest px, inclusive). A gone or renumbered monitor fails.
- `under` (root at the point): `taskbar`, `desktop` (shell classes), `titlebar` (`WM_NCHITTEST`, 50 ms; not ours; only while used: `titlebar_used`; `site_used` for the site), `app` (`apps`, `app_in`, front or not; not the taskbar or desktop).
- Ops: `monitors` → `{monitors: [{id, name, primary, w, h}]}`; `cover {on: true}` replies `{op: "cover", monitor}`.

### Pill fields the ring reads
| Field | Values | Missing = |
| :--- | :--- | :--- |
| `icon` | `"auto"`; `""` none; a logo (`claude`, `gemini`, `openai`, `typesafe`, or a compatible provider's id from `provider::COMPAT`); a library name (key of `window.ICONS`); `lucide:<name>`, `tabler:<name>`, `brand:<slug>`; `"file:<name>.png"`. The page's `iconSet`: `true` picked by hand, `false` not (premades); with `false`, or none and `"auto"`, renaming (`followName`, `nameIcon`) sets the icon the name names (a curated `NAME_ICONS` site or app, else a logo), a name naming none gives back the one before; a `file:` icon is never replaced | `"auto"` |
| `slot` | one of `pure::SLOTS` (clockwise: `top`, `top-right`, `right`, `bottom-right`, `bottom`, `bottom-left`, `left`, `top-left`, `ninth`, `tenth`), then `"11"`…`"48"` (`slot_name`); `""` = tap-only | the first free one, filled on load (`store.rs` `ring_slots`, `normRing`; past the cap, or a repeated name's second pill: tap only, logged) |
| `iconOnly` | `true`: round pill with only the icon; ignored without an icon | `false` |
| `iconColor` | `#rrggbb`: the icon's ink at rest, a library icon's stroke or a logo's fill (item `iconColor`, "" for none; hovered: the hot ink); a picture keeps its own; not an icon pick (`iconSet`) | Auto: library icons in the label's ink, logos their own |
| `showIf` | `{source?, test, values?, pattern?, n?, apps?, sites?, days?, from?, to?}` | always shown |
| `apps` | exe names; the ring leaves the pill out in other apps | any app |
| `color` | `#rrggbb` hover colour | Auto |
| `dial` | `{notch}` (1-100, store.rs `dial`): a dial, its steps its On scroll lane | not a dial |

- `showIf` tests.
  - No `source` = the selected text: `contains` / `not-contains` (`values`, any), `regex` (`pattern`), `link`, `email`, `number`, `longer` / `shorter` (`n` characters), `above` / `below` / `equals` (`n`). `clipboard` and `title` (the front window's title): same tests plus `empty`. `panel`: `open` / `closed`.
  - `app`: `is` / `is-not` one of `apps`. `site` (`Facts.site`): `is` / `is-not` one of `sites`; none known: `is-not`. `time`: `weekday` (`days`: `mon`…`sun`) / `between` (`from`, `to`: `HH:MM`). Same tests as the If step; editor row **Show it when**: [pill-editor](pill-editor.md). `normShowIf` drops anything else.
- A pill's `apps` and `showIf` only decide whether the ring shows it: its own `hotkey` / `gesture` ([hotkeys-and-gestures](hotkeys-and-gestures.md)) and the ring's `tap` still run it.
- A folder pill (sub ring; Settings nests a ring no rule opens under the first whose pill opens it: `parentRing`, `ringTree`, [ring-editor](ring-editor.md)): a pill whose only step is `{type: "ring", ring: "<id>"}` (Open a ring; [steps](steps.md)).
  - Held, it opens that ring's pills beside its own ([native-ui](native-ui.md) Beside; no room or a sphere: in its place at the cursor); released on or clicked, at the cursor; same selection, prompt, files; its quick tap is ignored. Picker (`pure::RingPicker`): [native-ui](native-ui.md).
  - A ring's `pick` is `{sub: "hover"|"release", hoverMs: 100–1500 in 50s, past: 0 or 10–150, back: bool}`, and `sub` / `hoverMs` / `back` belong to the sub ring (older files: `store.rs` `sub_picks_from_parents`).

### Pill icons
- `pill_icon(settings, pill)`: `icon` absent or `"auto"` → resolve; any other string as is; a non-string → `""`. `pills.js` `autoIcon` is the same.
  1. The first AI step that writes (an `ai` without `questions`, panel or not) in `engine::pill_steps` order (lanes included): `preset_icon` of its model: provider `local` → `server`; `builtin` → `box`; else the logo by `model_icon` (the name after its last `/`: `claude…` → `claude`, `gemini…` → `gemini`, `gpt…` / `chatgpt…` / `o<digit>…` → `openai`); else a compatible provider's id; else `message` (another provider's model, or a model not set up).
  2. Else the first step in order with an entry in `AUTO_ICONS`; a `jev` step or deciding Ask AI with a `model` other than `"jev"` uses that model's icon as in 1, a deciding Ask AI asking Jev is `jev`'s; `media` by `action` (`MEDIA_ICONS`); `system` wireless by `radio` (`RADIO_ICONS`: wifi, bluetooth).
  3. Else `""`.
- `AUTO_ICONS` (N24): `open` globe · `run` app-window · `keys` key-command · `append` page-plus · `copy` copy · `paste` paste-clipboard · `notify` bell · `files` page-search · `jev` typesafe · `ring` color-wheel · `actions` square-cursor · `screenshot` frame-simple · `box` square-dashed · `panel` by its fields (open history clock · open newest message · else layout-right) · `transform` type · `set` code-brackets · `window` app-window · `ask` help-circle · `readfile` page · `note` notes · `bookmarks` bookmark · `clipboard` paste-clipboard.
  - `MEDIA_ICONS`: playpause play · next skip-next · previous skip-prev · volup sound-high · voldown sound-low · mute sound-off · mic microphone-mute · output headset.
- A Run pill wears its program's own icon while its icon is Auto and the Run step gives it (`auto_program` = `autoProgram` in `steps.js`: no writing AI step, the first step with an icon is a `run` with a command); `app-window` (what Auto shows for Run, and the icon of earlier Run cards) counts as Auto; any other own icon wins.
- An Auto-icon pill whose icon would be its Open step's globe on a plain `http(s)://` or `www.` link (`auto_browser`, same step order; a link with a `{name}`, such as the stock Search or Translate, is a site's and keeps the globe) wears the default browser's program icon (`icon::browser`, re-read on each `sync` and when the ring asks 60 s after the last read: `launch::default_browser`); unread, or a Store browser: the globe. The Settings page keeps the globe.
- `core/launcher/icon.rs`: a worker (one at a time, COM STA; background-priority lookups, `files::Background`, never holding the `ICONS` lock the ring waits on) finds the file as `plan_run` does (`launch::program_file`).
  - A shortcut (`IShellLinkW`) wears its `IconLocation` (`SHDefExtractIconW` at its index, 64 px), else its target's, else its own. A Start menu app (`shell:AppsFolder\<id>`, any case): a Store app (a `PackageFullName`) wears its shell item's image; a desktop app's entry its target's icon as above (N57), none without a target. Others get the shell's icon (`thumbs::shell_image`, scaled down to 64 px, never up).
- Kept as `%LOCALAPPDATA%\Rondell\program-icons\<fnv of source>-<stamp>.png` (source: the file, icon file and index, or Store app id; stamp: mtime or package hash; written whole then renamed; older ones removed).
  - The ring (UI thread, N1) only reads what a worker found (`icon::file` → `iconFile`); one not looked up is queued and shows `app-window` until then; one looked up over 60 s ago keeps its icon while looked up again.
  - `icon::sync` looks up every Auto Run pill (and the browser) at start, after each save and as the welcome practice's rings start or rebuild. Missing ones, failures: `app-window`.
- Never looked at (N57's checks, `thumbs::remote` / `may_fetch`, before anything reads the file): a program, shortcut, shortcut target or `IconLocation`, or a Start menu app's id or target on a share or network drive, offline, a cloud placeholder or a reparse point.
  - They keep `app-window`, so a shared pill naming `\\host\share\x.exe` opens no connection. Settings: `pillIcon` asks `{op: "programIcon", id: <program, lowercase>}` once per program (a miss again after `PROG_RETRY` 60 s; not while a path is typed (`typingPath`)); a background worker answers `{id, url}` (`page_url`: PNG data URL or null). `gotProgramIcon` swaps the glyph in place.
- A pill from an Add pill card gets the recipe's task icon (`recipeIcon`: its `lib`), never a logo; only `auto: true` (Basics' **Ask AI**, **Run a program**) keeps `"auto"`.
- Drawing: a library icon is a stroked path (24 × 24, 1.5 px, round caps and joins, no fill) in the label colour `#e6e4df` (white when hot); logos keep their brand colour (`icons::get` → `{path, color}`); a `file:` icon is untinted. An icon-only pill is a circle `1.15 ×` the ring's pill height (46 px at the default 40) with the icon a third of that (15 px). `iconD` / `onlyIconPx` / `.rpill.only` in the page copy it.
- `settings.rs` sends the logos in `loaded.icons` (`claude`, `gemini`, `openai`, `typesafe`, every `COMPAT` id) with colours.

### The icon library
`tools/icons.js <iconoir package dir>` builds `icons.js` (Iconoir 7.12.1's regular icons, MIT: `settings/icons-LICENSE.txt`). Its `window.ICON_RENAMES` line maps every old Lucide name to an Iconoir icon (`tools/icon-renames.json`; else `circle`). `state.js` `normIcon` maps a renamed name before its library check (saved with the next change, B2); `icons.rs` `library(name)` parses both lines (`pure::icons_json`, `pure::icon_renames_json`) once and resolves a renamed name alike, so an old settings file shows the same icon natively. A changed `icons.js` needs a rebuild.

Prefixed names come from three more libraries (`tools/icon-libs.js` builds them, `{name: [pathData, searchWords]}` as `icons.js`, on a `window.<VAR>` line): `lucide:<name>` (`settings/icons-lucide.js`, `ICONS_LUCIDE`) and `tabler:<name>` (`settings/icons-tabler.js`, `ICONS_TABLER`) are stroked like Iconoir; `brand:<slug>` (Simple Icons, `settings/icons-brands.js`, `ICONS_BRANDS`) is filled in the label's ink (`palette::T1`, white when hot), never a brand colour. `ICON_RENAMES` applies to plain names only; an unknown name draws no icon.

They aren't embedded (megabytes): `icons::sync` (beside `icon::sync`: start, each save, the welcome practice's rings) collects the prefixed names the rings' pills use (`pill_icon`; Auto never gives one) and a `pill icons` worker (one at a time) parses each needed file once (`pure::js_var_json`), keeping only those names' paths (leaked once each, for `Look.path`). The ring (`icons::prefixed`, UI thread, N1) only reads that map: a name not read yet draws no icon (a labelled pill) until the next open after the worker lands.

### User icons
- Upload (icon picker's Upload tile): the page scales the image to fit 96 × 96 on a canvas and posts `{op: "iconSave", id, name, data}` (`data`: PNG base64, no `data:` prefix; `name` is cleaned to letters, digits, `-`, `_`, at most 40).
- `settings.rs` `save_icon` writes `Icons\<name>.png` next to the settings file (`paths::icons_dir`; a taken name gets `-2`, `-3`… up to 999, via `create_new`, so a file is never overwritten). It refuses non-PNG and over 512 KB (`ICON_MAX_BYTES`). Reply: `{op: "iconSaved", ok, icon: "file:<name>.png", url: "data:…"}` or `{ok: false, error}`.
- `{op: "iconDelete", icon}` removes the file (a plain `.png` name in `Icons\`, `pure::icon_file`), answers `{op: "iconDeleted", icon}`; pills using it go back to `"auto"`.
- `loaded.userIcons`: `[{icon, url}]`, PNGs in `Icons\` by name, at most 200, each ≤ 512 KB.
- Ring: `pill_icon_file` returns the absolute path only for a plain `.png` name (letters, digits, `_`, `-`, at most 80) that exists; `pill_item` puts it in `iconFile` (a missing file clears `icon`, so the pill draws none); `app.rs` decodes it (WIC).

### Active app
- Rules, pills, rings (`notApps`) and Settings → System (`excludedApps`) carry exe names via `normApps` (trim, lowercase, strip path, add `.exe`).
- Their pickers list op `programs` (the Run step's list, [find-files](find-files.md)): an open app saves its `exe`, an installed one its `window` value's exe name; neither: not listed.

### Sharing a pill as text
`{"rondellPill": 3, "pill": {...}, "models": [{id, name, provider, model}]}` (`pillShareText`): the pill without `id`, `slot`, `hotkey`, `gesture`, `abbrev`, `dontAskFiles`; `models` = the presets its AI steps use. `readSharedPill`: [pill-editor](pill-editor.md). Copy: `navigator.clipboard`, else `{op: "clipboard", text}`; over `RING_SHARE_MAX`, a toast. On paste a model id not set up here (but `jev`) maps to the preset of that provider and model, else its first, else the first; a missing `file:` icon becomes `"auto"`; `insertPill` puts it at the ring's end (full: tap-only), its editor opens.
- Paste and import are reviewed like the agent's: `riskNotes` calls `Agent.riskOf` per step, hidden lanes too (flags: [pill-builder-agent](pill-builder-agent.md)).
  - Any note opens a confirm (**Add anyway**); only `lowRisk` lines (a GET, not a POST) and keys not here fold into "+N more"; kept lines (`confirmDialog` `keep`) wear `alert` in `--warn`, text normal. A settings import adds any provider whose key would come from another environment variable, or none. A whole ring: ring-editor → Sharing a ring as text.

### "The selection is …" (`core/route/`)
`route::classify(settings, text)` returns one of `KINDS`; `rule_matches` keeps one guess per press (`guess`), shared by every `kind` rule.
1. `rule_kind(text)` — regex rules (PCRE, Unicode, `pattern::TIGHT`): url, email, date, phone (only ≤ 4000 characters, `RULE_CHARS`), code, math (the first 4000; a sentence end: the last), so a select-all can't stall the worker. A bare host is a link only with a `/` or a `TLDS` ending; a phone needs 7+ digits and a prefix word, `+`, a leading `0`, `(` or `-`; 6+ words that only mention code are prose.
2. `embedded_kind` — the built-in embedding model (Multilingual E5 small, role `embed`; `builtin::embedder`) embeds the text and takes the nearest centroid (`pure::nearest`) of the 90 examples in `train.jsonl` (10 per kind). Only once loaded with centroids cached; waits ≤ `EMBED_WAIT` (300 ms). Otherwise `warm` starts the model and centroids on a `route warm-up` worker for the next press (one at a time; none for 60 s after a failure). `WARM_LIMIT` = 120 s.
3. Language: when step 2 answers `prose`, `foreign`, a pattern kind (url, email, phone: `kept` drops it) or nothing, `language_kind` runs lingua over the first 2000 characters (`LANG_CHARS`), their words only (`pure::language_words`: no letter-and-digit codes, no all-caps words beside lowercase ones): `prose` in one of `user_languages`, else `foreign`. Edge cases (`pure::prose_or_foreign`): no letters is never foreign; text lingua can't place is foreign only in a script none of the 21 use or at 20+ letters; with a user language outside the 21, only one lingua names is another.
- Languages: `LANGUAGES` (21: en cs da nl et fi fr de is it lv lt nb nn pl pt ro ru es sv uk), models in `vendor/lingua` ([build-and-test](build-and-test.md)).
- `user_languages`: `languages` (ISO 639-1; `pure::language_codes` folds `de-DE`, and `no` becomes `nb` + `nn`), else Windows' display languages (read once), else `en`. The detector is built on a `kind` rule's first press (`detector_cold_build`).
- Centroid cache: in memory and `%LOCALAPPDATA%\Rondell\route.centroids.json`: `model` = `builtin::embedder`'s cache key, `train` = FNV hash of `train.jsonl`. A mismatch or a file without 9 labels recomputes.
- Classification is local (no key, no network). Without the embedding model only steps 1 and 3 run (addresses go unrecognised); Settings says so (`whenNote`).

### Dial pills
A pill with `dial` is turned, never chosen: the wheel over it in an open ring runs its steps with `{scroll}` (the notches × `notch`, up +, down −), and it fills to the level its last step gives (`LEVEL_FIELD`: media `level`, system `brightness`, 0-100). Look: [native-ui](native-ui.md).
- Wheel: over a dial in an open ring, held or a tap (`RING` + `DIAL`, the App's `set_hover` → `hook::dial_hover`), the hook swallows it as `HookEvent::Wheel{dial}` before the held trigger's volume; `Core::on_hook` asks `App::hovered_dial`, then `dial::turn(pill, ±1)`; the ring stays, and a `dial` notch is never volume or brightness (held trigger, `SESSION`: same lookup first). Elsewhere the wheel is volume or brightness as before ([media](media.md)).
- `dial::turn`: one worker per dial id (30 s idle ends it), queued notches are summed into one run (`summed`, as T13); the lane runs as `run_dial` (`ctx.dial`: no overlay; a status pill only for a turn's miss, `miss_hud`) and its level goes back as `CoreMsg::DialLevel` → `App::dial_level`. The ring opening (`UiEvent::Dials`) turns each dial by 0 to show its level: only its last step runs, made a read (`dial_read`: volume by 0, mute never toggles; brightness up by 0), none when it reads no level.
- The pointer hides at a notch over a dial (`App::dial_notched`, `Ring.dial_hide`) and shows again when it moves 3 px, the hover leaves the dial or the ring goes (`pure::dial_hide_keeps`, `reschedule`). It is `win::hide_cursor` (system-wide, as the ring's hideCursor); a panic, quitting and the next start restore it.
- A click or a release over a dial chooses nothing (`PillClicked`, `release_hovered`, `PickAct::Pick`); `start_run` never runs one (a ring's tap). A dial has no hotkey, gesture or abbrev (store.rs `dial`, `normPill`, Scroll drops them). A dial's notch clears `SCROLLED`, so a held ring's release still chooses. Try it (`pill_try`) takes one notch up: `{scroll}` = `notch`.
- Editor: **Runs on** Click | Scroll and **Per notch** in the pill's settings; the steps show under an *On scroll* lane label; `{scroll}` (*Scroll*) is data only in a dial (`ownHere`). Builder: `"runsOn":"scroll"` (+ `notch`) makes a dial, `"click"` clears it (`dial: null` → `agentApply`), left out keeps it (`parseReply`). Recipes `dial_volume` (Windows volume), `dial_bright`.
- Latency: `cargo test dial_latency -- --ignored --nocapture`.

## Rules
- **N78** A dial's steps run only on its dial worker (`core/dial.rs`), its notches summed; never on the UI or hook thread (Core Audio, DDC/CI: N1).
- **N23** A pill's place in the ring comes from the ring's pill count (`pure::ring_layout`), never from its `slot` name. `slot` is only a rank, so a file with gaps lays out like one without.
- **N24** `AUTO_ICONS` / `MEDIA_ICONS` / `pill_icon` in `core/rings.rs` and `AUTO_ICONS` / `autoIcon` in `pills.js` must name the same icons. `tests/settings-ring.test.js` compares them and checks each exists in the library.
- **N25** `pill_shown` and `rule_ring` must never block or wait on I/O beyond the embedding's 300 ms. `showIf` runs on the UI thread: no file test, a capped `regex`.
- **T14** A `kind` rule falls back to rules plus lingua while the embedding model is unloaded, so the same text can match a different ring on the first press after a pause.
- **B5** `ring_layout` exists twice (`pure.rs`, `rings.js` `ringLayout`) and `LANGUAGES` twice (`route/mod.rs`, `base.js`). Change both with `tests/fixtures/ring-layout.txt` and the language test.

## Related
- [ring-editor](ring-editor.md) — the Rings page
- [pill-editor](pill-editor.md) — editing one pill (Icon, Show it when, Try it)
- [native-ui](native-ui.md) — drawing the ring, formations, `RingPicker`, sphere
- [hotkeys-and-gestures](hotkeys-and-gestures.md) — `hotkey` / `gesture` / `abbrev`, the press, the copy
- [jev-and-find-on-screen](jev-and-find-on-screen.md) — `jev` rules
- [models-and-providers](models-and-providers.md) — `provider::COMPAT`, the embedding model
- [settings-and-store](settings-and-store.md) — `store.rs` normalization
