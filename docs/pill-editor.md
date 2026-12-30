# Pill editor

The pill editor (`.pill-panel.editor`) is Settings' page for one pill: a title row, the trigger row, a dotted canvas with the pill's flow (the pill, its steps as cards, lanes side by side), the builder and a 348 px inspector, each a container on the sky. It fills the Rings page (a library pill's: Shortcuts).

## Key files
- `editor.js` — `openPill`, `closePill`, `morph`, `renderEditor` (frame, cards, lanes, picker, inspector, Try it's painting), `runTo`/`askBar` (Try it), `undo*` (Undo)
- `pills.js` — `pillShareText`/`sharePill`/`sharedPill`/`readSharedPill`/`pasteDialog`/`riskNotes` (sharing)
- `steps.js` — `STEPS`/`STEP_GROUPS` (the step table); `controls.js` — `tokNode` (template tokens)
- `settings.css` — `.pill-panel.editor`, `.ed-top`, `.ed-canvas`, `.ed-pill`, `.step`, `.lanes`, `.insp`, `::view-transition-*(pill-hero)`
- `core/engine/mod.rs` — `pill_try` (the dry run), `trace_line`, `step_out`, `run_before`
- `settings.rs` — routes `pillTry` to `UiEvent::PillTry`, `pill_tried` sends `pillTried` back, `focus` op
- `app.rs` / `core/mod.rs` — `Msg::EditPill` → `App::open_settings`
- `tests/pill-editor.test.js` (plus `canvas-controls`, `settings-pages`, `settings-ring*`, `settings-editor`, `settings-subrings`, `branching`, `data-flow`, `new-steps`, `motion`, `actions`)

## How it works

The page is all in `editor.js`: `renderEditor(rg, p)` and what it nests. Try it is the `pillTry` op, answered by a Rust worker. A step card's Run button starts it.

### Opening a pill
- From the ring: a click on a ring pill is `openPillFromRing(id)`: a folder pill (`folderTarget`) opens its sub ring; any other `morph`s into the editor. The nav's pill rows, the tap pill's click, `duplicatePill`, a pasted pill, Edit in a toast and a deep link call `openPill(id)` directly (a fade, no morph).
- `openPill(id, select)` sets `S.ringId`, `S.pillId`, clears the shelf and add-pill state, goes to `rings`, `renderPage()`, focuses `#pillName` after 60 ms (`select`: its text too).
- Right-click on a ring pill: `app.rs` `Msg::EditPill(i)` dismisses the ring and emits `UiEvent::EditPill{pill}`; `core/mod.rs` calls `app.open_settings(Some(&pill), None)` unless the pill is an Input choice (`engine::ask_pick`: no editor). `Settings::open` (`settings.rs`) sends `{op: "focus", pill}` to a loaded page, else `loaded` carries `focus: "<id>"`; the page's `focus` case calls `openPill`.
- Deep link `#page=rings&ring=<id>&edit=<pill id>&open=1`: `deepLink`/`applyDeepLink` call `openEdit` (= `openPill`); `open=1` (`S.deepOpen`) picks the first step, not the pill's card.
- A library pill (`renderEditor(null, p, box)`, `.editor.lib`) opens on Shortcuts (`openLibPill(p, fresh, at)`: a Library row's name; Add a pill's `fresh`: a Basic or ready-made on its first step, Build with agent's empty, `at` the bar), `S.page` staying.
  - Back ("Back to Shortcuts"), Escape, the nav's Shortcuts: `closeLibPill`. Top card "Runs with" + key (`keysOnly`); no ring chip, dial, Show it when / in, Where, Under; the builder edits it (`AGENT_LIB`); acts Copy as text, Delete pill (`deleteLibPill`); Look reads Global. Held: Places.
- `S.sel = {pill, path}` is the picked card, by the step's path in `pill.steps` (`null`: the pill's own card, where a pill opens). `stepPath(list, st)` and `stepAt(p, path)` convert (`[i]`, `[i, "yesSteps" | "noSteps", j]`).
- Leaving: Back (the title row's `.ed-back` or the trigger row's ring chip `.fs-ring`), Escape or Rings in the nav → `closePillToRing()` → `morph(..., closePill)`; `closePill` calls `leaveEditor()` (clears `S.pillId`, popups, `editorHooks`, the paint hooks), repaints the ring and focuses the pill. Escape order: popup, modal, the builder's running request, the open step picker (`editorHooks.back`), then the pill.
- `morph(fromSel, toSel, change)`: the ring pill, then the editor's `.ed-pill`, carry `view-transition-name: pill-hero`, `#view` `pill-page`; the new page drops `fade-in`; 430 ms `--spring-flat`. Still, calm, no `startViewTransition` or source: `change()` at once.

### Frame
- Grid, the Rings page's frame: `minmax(0,1fr) 348px` columns (320 px at 1075 px and under; at 1035 px and under the canvas stacks over the inspector and the page scrolls), so the canvas holds a card and its hover controls; rows `var(--bar)`, the trigger row (min 58 px), the canvas, the builder. Children of `.pill-panel.editor`: `.ed-top`, `.flow-start`, `.ed-main`, `.ag-wrap` (the bar's host `.ed-agent`: [pill-builder-agent](pill-builder-agent.md)), `aside.insp#edInsp` (rows 2 to 4).
- Title row (`.ed-top.page-top.drag-zone`): Back (`.icon-btn.fill.ed-back`, aria-label "Back to <ring>") and the pill's name (`h2.ed-name`), nothing else.
- `.ed-canvas` (in `.ed-main`): dots (white 7 % every 24 px); `div.ed-steps` holds `pillBtn`, `stepsHost` (`div.steps`) and the end gap (`endGap`, with `.add-step`). It scrolls both ways and opens centred on the main column.
- The trigger row `.flow-start` (a container, in the Rings page's Opens when row's place; `startCard`) wraps: "Picked from [ring chip] or with [shortcut]". "Picked from" is plain text, the row opens nothing; the chip (`.fs-ring`; no slot: "· quick tap" or "· not in the ring") goes back; the shortcut is `shortcutControl` (the pill's `hotkey`/`abbrev`/`gesture`; see [hotkeys-and-gestures](hotkeys-and-gestures.md)).
- The pill `button.rpill.ed-pill` (`pillBtn`) opens the flow: its icon (`pillIcon`) and `.rl` name, colour `colorVars(pillColor(p))`; 40 high, the model colour at 20 % with a 55 % rim, its icon or logo in the model colour (`--hot` on hover); no name: the icon centred; `.only`: a 40 circle. A click is `pick(null)`, which opens the pill pane; picked (`.hot`, `.sel`) its rim takes the full colour.
- The pill's own card in the inspector (`pillFields`): Name (`#pillName`, max 28; renames a sub ring it alone opens; picks a named site's icon: `followName`), then rows:
  - Icon (`openIconPicker`: a pick sets `iconSet`; its footer's Colour `colorSeg` sets `iconColor`), Only the icon, Hover colour (`colorSeg`), Look (`lookPicker`), Show it when (`SHOW_IF` + `SHOW_BY` in `.si-row` beside it if room, a value as an If step's; no file source; no "Selected text" in an `empty` ring), Show it in (`appsButton`), Where / Under (`cursorConds`), then
  - `div.ed-acts`: Duplicate, Copy as text, Take out of the ring (only with a shortcut or as the tap) / Put in the ring (`ringAct`; off while the ring is full), Save to library, Move to library (ring-editor → The library), Delete pill.
  - `previewPaint` repaints the canvas pill, the crumb and the trigger row; `pillColorPaint` repaints colour and icon. Screen readers get `pillName(p)` (first step, else "Pill").
- "The bar says" (`barLine`, `#barHint`, `p.hint`) sits in the step body of the first step asking for what you type (`stepAsks`), above More options. No "ask me to type first" switch: `changed()` calls `syncInput(p)`, which sets `p.input = 'prompt'` when `usesPrompt(p)` (a `{prompt}` anywhere, a panel Ask AI (`panel`) with no question, a Find files with no query, Find on screen, an Input choice with `{prompt}`, a number field set to it), else `'none'`.

### Step cards
- `stepRows(list, depth, prior, owner)` → `stepCard(st, i, list, depth, prior, owner)` makes `div.step` (`card.st = st`; `data-open`, `data-depth`; `cardOf`: step → card).
  - Parts: a `.flow-gap` above it (with `.gap-add` and, when the step before gives something, the chip `.o-chip`; an Ask AI's one per answer, `qChip`, past three a "+N" menu, `.o-more`), `.step-head` = grip (`.grip`, drag and move menu), `.step-main` (`.step-ico`, `.step-sum` one nowrap line: `stepLine(st, kind)` (base.js) = `.step-name`, `.step-dot` (" · ", cards hide it) and `.step-set` from `STEPS[t].short(st, kind)` ('' = name alone); 
  - `stepProblems` (`problemsOf` + the line's `.warn` marks) is a 16 px `--warn` glyph `.step-warn`; an If card reads its condition (`ifSubject` + `ifTestText`, values cut at 24); `.st-run`), Run (`.st-go`, see Try it), trash.
  - `.step-main` calls `pick(st)`.
- `pick(st)` sets `sel`, `S.sel.path`, closes the picker, repaints card marks (`paintPicked`), the inspector (in from 6 px right).
- Adding (`addStep`), removing (`removeStep`: card fades to .96 in 120 ms, then `removeStepNow`; a step with lane steps raises a toast with Undo → `restoreStep`) and moving (`moveTo` by drag, grip arrow keys, `moveMenu`: Move up/down, Into step n · lane, Out of lane, To other lane) all end in `paintSteps()` + `changed()`. A dropped card flashes (`.flash`, 700 ms).
- `glideSteps(before)`: from each `.step-head`'s old rect, a new card rises from .95 (240 ms), others translate on `--spring-flat` (430 ms), a lane card less its owner's offset.
- `landCards(paths)`: `agentOpenDraft`'s `landSteps`, once (`renderSteps`): cards (`paths` null: all) rise 8 px and fade, `--spring-flat` 1040 ms, ≤ 200 ms apart; wires, lane parts fade along in 480 ms.
- Dragging a card (HTML5 drag from the grip): drop target = before/after by the half of the card under the pointer (`.drop-before`/`.drop-after`: a 2 px t1 line, 8 px ring at its start) or a lane's label (`.lane-h.over`). `canDrop` refuses a step into itself or past `MAX_DEPTH`.
- Step-pane fields (`STEPS[t].fields(st, api)`) get `api` from `stepApi`: `before()` (steps run before it, lanes too), `path()` (those on its path), `resolve`/`tok`/`pick` (data), `refresh()` (card line, Takes/Gives, chips, `changed()`), `rerender()` (`paintSteps`), `insertBefore(steps)`, `pill`.

### Lanes
- `LANES = [['yes','yesSteps','If yes'], ['no','noSteps','If no']]`, `LANE_STEPS = ['if','jev','ask','ai']`, `MAX_DEPTH = 3` (lanes nest twice).
  - `hasLanes(st, depth)` decides (`laneStep`: Ask AI only with one yes/no question, `askLanes`; with more its lanes stay saved and hidden, `problemsOf` warns); `laneLabel(st, side)` names a lane, on the canvas without "If " (`wireName`). `ends(list, depth)`: a lane ending in `stop`, `files` or `ring` (or in lanes that all end) ends the pill. An empty one carries on. Lanes have no outcome.
- `div.lanes`: two equal grid columns, the wider lane plus 38 px each side (N66); on a canvas under 768 px every card narrows (cqi), to 200 px. One `div.lane[data-side][data-ends]` each. The card's line forks on 10 px corners to each lane's middle and meets under the card.
  - A lane: `.lane-h` on the wire, `.lane-l` its name (a pill; drop target), `div.steps` (cards 330 wide), then, unless it ends, `.flow-gap.lane-tail` (+ `.lane-add` adds at its end; `into()` makes the array) down to the lanes' bottom and back to the middle, to `div.lane-join` (after `.lanes`), the dot the next gap leaves from (none when all end, `.no-join`). One + per segment, centred.
- Lanes are plain arrays on the step (`yesSteps`/`noSteps`), made on first use; a type outside `LANE_STEPS` gets none; `levels`/`canDrop` enforce `MAX_DEPTH` only for drags and the move menu.
- A lane's `prior` for Takes/data is the steps before the owner plus a copy of the owner without lanes (`lanePrior`); a step in a lane never reads another lane's steps.

### The pane every step uses (`paintInsp`)
- `adding` set: the step picker. No `sel`: the pill's fields (`pillFields`) + `runHost`.
  - Else, one layout for every kind: `div.ins-head` (kind title with its `…` stripped; `p.ins-desc` = `T.about(st)` or `T.desc`, so no pane is empty), then
  - `div.step-body` = lead fields (the first `T.lead` fields, or fields with `data-sec="lead"`: the Jev mode, an AI step's Model), **Takes** (`takesEl`), the settings (the other fields), **More options** (`moreOpts`, `T.more`; closed by default, `MORE_OPEN` remembers the kinds opened while Settings is open; a pick opens it, unremembered, over a notice; closed over one it shows `.more-w`), **Gives** (`givesEl`, last, right above what the run shows), then `runHost` (Last run).
- What a step lacks: each `stepProblems` item is a warn mark (`helpTip`, `.df-need`; one per field, made once, `paintIO` `sayTip`s it) after the field's label (`data-f`: `tpl`, `inRow`, `atF`; rim warn), else Takes'; the first with a step to add gets a `NEED_ADD` button, an unsaved key **Add key** (`.df-fix`, under it). `fld` puts `note`, a control's mark there.
- Takes: a row per datum it reads by itself (`T.takes`, `.df-row` with a `dataTok`).
  - Then its input rows (fields with `data-sec="takes"`, built once so typing keeps focus; `paintIO` repaints only the rest). Gives: a `.gv-row` per field of `givesOf(st)` under the name its data token uses (the field's `name`, else its `label`) with the last run's value (`tryOut`, `fmtVal`); before a run no kind word, only a `px`/`pic` unit.
  - A picture shows full width (`dthumb`), Find on screen's box over its Screenshot. References, kinds, `dataName`, `openData`, chips: [data-flow](data-flow.md); fields: [steps](steps.md).
#### Pane standard
- Order: head, lead fields, Takes, settings, More options, Gives, Last run. The only headings are Takes, Gives and Last run (plus the More options toggle and the Result label in Last run). Takes holds what the step works on (data it reads, template inputs, plain inputs naming the text, file, app, address, keys, question or choices); settings hold how it does it (switches, Sure at, timing).
- Description: one sentence of at most 10 words, present tense, starts with a verb, ends with a period; no colon, semicolon or parentheses; no jargon (template, field, lane, payload, variable, regex, token). A step whose modes differ has `about(st)`, one per mode. A card's short setting (`short`) never repeats its step name's first word ("Window · In front", not "Window · Window in front").
- Labels: short noun phrase, sentence case; no question mark, parentheses or unit (the unit follows the value: `span.hint`, `.in-u`, `.gv-u`). The lead dropdown that picks an action is "What to do".
- Last run lines: plain past tense; "Would …" for what Try it doesn't do; no raw `{selection}` or `^v`; no final period; time only in the Last run heading. A deciding step (If, a check, Input) gives the decision, then why, then what ran: `Yes, the chat panel was open, so the yes actions ran`, `Took English, the first choice (Try it doesn't ask)`. The card chip (`.st-run`) is the line up to its first ", " (cut at 22).
- Data (no code): a step gives whole, named values (AI answer, File text, Your choice), never loose parts or internal formats; an input fills itself from the nearest earlier value of its kind (`fill`, `{result}`), else has a default or a card warning; a part of a value is picked with + Add data or a dropdown, never typed as `{…}` or worked out; Rondell converts units; a step that acts on something visual shows it after a run; one step type, set by options.
- `tests/step-panes.test.js` checks every step type against this (inputs shown or warned, no unit or internal term in a label, the fill through the + picker) and renders contact sheets (`node tests/step-panes.test.js [out dir] [name]`, by default into `tests/out/`). `mock.js`'s lines mirror Rust's.

- Hovering or focusing a data token, chip or Gives row calls `lit(el)`: the giving step gets `.src` (`--sel`, `--line-hi` rim), every reader `.use` (`--accent-soft`, `--line` rim), the rest drop to 50 %; same-datum tokens get `.hi`.

### Step picker (`stepPicker`)
- A `.gap-add` or `.add-step` calls `addMenu(btn, into, at)`.
  - `adding = {btn, into, at}` turns the inspector into the Add pill tab's layout: `paneHead('Add an action', closeAdding)`, a Search input (matches title + `desc`), `ul.sh-grid` of the shelf's picker tiles under group headings (`.sh-list.step-pick`, scrolls).
  - A card click is `addStep(c)`: `STEPS[t].make(firstModelId())` (or the card's `make(prev)`), spliced at `at`, then `giveIds`, `fillText`, `fillPlace`, picked, shown, focused.
  - `fillText`: a `STEPS[t].fill` input (ai `message`, transform, append `text`, if `source`) still at `make()`'s value takes the nearest named text datum on its path (not Window's App/Title); `insertBefore` fills the steps it adds the same way. Back or Escape (`closeAdding`) restores the inspector and focuses the +.
- Groups, in order: Suggested next, then `STEP_GROUPS`: Ask [ai, `ANSWER_CARD` ("Show an answer": an Ask AI with the panel on), then `ASK_CARDS`: Check, Sort into, Rate, Find on screen, each an Ask AI asking Jev one question of that kind (`askMake`)] · Logic [if, stop, set, ask] · Screen [screenshot, readtext, pickcolor, box] · Text [transform, paste, copy, notify] · Files [readfile, append, savefile, rename, convert] · Open [open, api, run, files, panel, note, ring, bookmarks, clipboard] · Do [click, window, system, media, keys, actions, wait].
  - `STEP_ORDER` (the table order, also the agent's catalog) has every type once. Saved `jev` and `find` steps load as Ask AI. A new type goes into `STEP_ORDER`, `STEP_GROUPS` and `STEPS` together, with `desc` and `icon` (checklist in [steps](steps.md)); one missing from `STEP_GROUPS` never shows in the picker.
- `STEP_NEXT` is `[test(prevStep), cards]`, first match wins: no step (pill top) → Ask AI; Screenshot → Read text, Find on screen (the shortcut), Ask AI; Read text or a picked colour → Copy, Paste; a step with a find question (`findQ`) → Render element, Click; a writing Ask AI → Paste text, Copy to clipboard, Show an answer; Text → Paste and Copy taking `{<id>.text}`; Read a file → Ask AI and Copy taking `{<id>.text}`. None at the top of a lane (`prev` empty and the list isn't `p.steps`).

### Tokens in templates (`.token`)
- `tokNode(v, tok)` renders `{selection}`, `{s2.x}`, a Set a value's `{id}` (by its name) … inside `.tpl-edit` fields as `span.token[contenteditable=false][data-v]`: the datum's one name and its number when another step shares the name (`dataNo`), after a run its value in `.tv` (cut at 24 chars; the tooltip has it whole).
  - A datum nothing gives (or of a wrong kind) is `.token.warn` with the reason as tooltip. `serialize(root)` turns the editor back into the template string (zero-width spaces dropped). One **+ Add data** button (`.add-data`) under the field opens the data picker and inserts the pick at the caret.
  - A list of templates (Input's choices, `.ask-row`) puts each row's + Add data beside its field. Colours: `--accent-soft` background, `--accent-text` text, no border.

### Try it
- Run: each step card has a Run button (`button.st-go`, `runTo(st)`; play icon, title "Run up to here"), outside the card beside the trash, shown on hover and on focus in the card (over the trash's row, so lane cards work).
  - It runs Try it up to and including that step. The top bar has no Try it control. A pill that uses `{prompt}` (`usesPrompt`) asks in Rondell's real prompt bar first (`askBar`): it posts `{op: "promptBar", id: "bar<n>", hint}` (hint = the pill's hint, else "") and `TRY.ask` holds it.
  - Rust answers once, `promptBarSent {id, text}` (the text runs it as `prompt`) or `promptBarCancelled {id}` (Escape, focus lost, another bar or ring, failing to open; focus back on Run), both to `barDone`; no answer in 5 min is cancelled.
- Running: every Run is disabled (`TRY.busy`, or `TRY.ask` while the bar is up; one at a time); the target card's `.st-run` reads "Running <seconds>" (`TRY.busy.to`, `tryTick`). Another pill's run ending later is dropped; the page gives up after 130 s (Rust's cap: 100 s) with "No answer from Rondell. Is it running?". The inspector opens on the target step (`pick`).
- `runTry(p, st, prompt)`: remembers the steps by path (`TRY.busy.at`; `TRY.busy.past` = steps after the target, its own lanes and the other lane of each step on its path, which say nothing; lanes of steps before it run as usual and can show Skipped), clones the pill, `normSteps`, and posts `{op: "pillTry", id: "try<n>", pill, upTo, prompt?}`.
  - `upTo` = `stepPath(p.steps, st)` (`[i]` / `[i, "yesSteps", j]`). `settings.rs` → `UiEvent::PillTry(req)` → `core/mod.rs` `reply_later("try it", "pillTried", …, engine::pill_try(&req, &settings, Some(kept_file)))` on a worker → `CoreMsg::Reply` → `Settings::pill_tried` → page `pillTried` → `tryDone(m)`.
- `pill_try(req, settings, kept)` (`core/engine/mod.rs`): `ctx.dry = true`, `{selection}` is `req.sample` when given, else the clipboard's text (the editor sends no `sample`), `{prompt}` from `req.prompt`, the clipboard is only read, deadline `req.timeout` (default 100 000 ms; the whole run).
  - Dry: AI, Jev, If, Text, Set a value (reads its kept values, never writes) and Read a file run for real; Find files only searches the index; Screenshot, Find on screen and Render element run as in a pill (see [jev-and-find-on-screen](jev-and-find-on-screen.md)); Input takes its first choice.
  - Anything that changes something (paste, copy, keys, run, open, …) only adds a "Would …" line (`dry_step`; Record and replay via `actions::dry_lines`, see [actions-step](actions-step.md)).
- `req.upTo` (`Exec::up_to`): `run_steps` stops after the step at that path; `run_lane` runs only the lane on the path whatever the If / check / Input decided, ending its line with ", but the yes actions ran to reach your action" (or "no") when it decided otherwise; other lanes and later steps don't run; absent: the whole pill. A panic still answers, with `error` set (`spawn_job`).
- Reply: `{op: "pillTried", id, trace: [{step, text, ok, ms, path, out?}], result, error}`. `path` is the step's place in `pill.steps`; a lane's lines follow its step's. `out` = `{id, of?, fields}` (what the step gave; text cut to `OUT_TEXT_MAX` = 2000 chars; `of` = the Screenshot a Find on screen looked in; fields per step in [data-flow](data-flow.md)). A step that gives nothing has no `out`.
- `tryDone` groups lines by path onto the steps the run started with (`TRY.res = {trace, result, error, of (step → lines), last, ran}`), so lines follow a step that moved.
  - `paintRuns()` paints each card's `.st-run`: ✓ and seconds, or for a deciding step (`LANE_STEPS`) what it decided (the line up to its first ", ": "Yes", "No", "Not sure", "Took English"; cut to 22 chars; Find on screen keeps "Found · Confidence 85%"), ⚠ in `--danger` for a failed line, "Skipped" for a step started but without lines (card at 45 %). A step added since says nothing. `.st-run`'s title: the lines' texts joined with " · ".
- Landing motion (`TRY.fresh`): results land top down 70 ms apart; ✓ springs from .6 (510 ms, `--spring`), a skipped card dims (240 ms), a failed one shakes once (400 ms).
- Inspector **Last run** (`runHost`, `paintRun`): for a step, its lines (`traceList`: an ok or danger status dot `.tt-i.sdot` named Done / Failed; the time once, in the heading), "Not reached in the last run" or "Added since the last run".
  - A step changed since the run sent it (`runTry` keeps `stepSnap`, the step without its lanes, by path; `tryDone` maps it to `TRY.res.was`; `staleRun`) shows "From before your last change" first (`p.hint`), its lines (`.try-trace.old`) and card status (`.step.stale .st-run`) at .6 opacity.
  - `changed()` repaints it (`editorHooks.stale` → `paintStale`), the next run clears it. The result field (`resultField`, `.try-out`; Copy) shows on the step the result came from (`lastRun()`); the pill's own card lists the whole trace and the result; an error in `--danger`.
- A generating model: `S.makes` (op `modelMakes`, `askMakes`: on load, a model dialog's save, an editor with an unknown preset; T18) holds `outs`, `takes`, `problem` per preset.
  - `steps.js` `aiMade(st)` makes the gives: `picture`, and `file` (a video or sound) of the `file` kind; `takes` is Pictures (every Screenshot) when the model takes images, else none. Its pane hides the `.ai-talk` fields, wants no Instruction, shows `problem`. Save as a file has "Open it when saved" (`st.open`).
  - Mock Try it says "Would generate <what> with <model>" (`mem.would`, `mockWould`), calling no model.
- Mock host: `case 'pillTry'` walks the steps with `mockTryStep`, honours `upTo` (stops after it, forces the path's lane) and `prompt`, a mock clipboard text as `{selection}` without a `sample`; `window.rondellMock` options `onTry`, `shot`, `tryError` (the first AI step fails with it, the reply's `error`). `case 'promptBar'` sends `rondellMock.barText` (else "x") after 300 ms, or cancels on `rondellMock.barCancel`.

### Sharing a pill as text
- `pillShareText(p)` → `{"rondellPill": 3, note?, pill, models}`: the pill without `id`, `hotkey`, `gesture`, `abbrev`, `slot`, `dontAskFiles`, steps normalized, every Ask AI's `pics` and Note's `noteTitle` (N71) left out (lanes too), an API call's secrets (`blankApis`) and key-shaped text anywhere but its icon and `apps` lists (`stripKeys`) gone (`{key.name}` stays).
  - A `file:` icon, named after a user's file, goes to `auto`; `note` (`shareNote`) says so; `models` = the presets its steps use, hidden lanes too. Copy: Copy as text → `copyPillText`, its toast gives `note`. A ring: ring-editor → Sharing a ring as text.
- Paste: **Paste** / **Paste…** → `pasteDialog(rg)` → `readPaste(text, 'pill')` (no ring) → `readSharedPill(text)`: takes `rondellPill` or a bare pill with `steps`.
  - Refuses nesting past `SHARE_DEPTH` (first), over `RING_SHARE_MAX`, an own `toString` (`parseShare`), a step with no text `type` in any lane (`oddSteps`), over `SHARE_STEPS_MAX`; `rondellPill` ≤ 2 runs `migratePillKeys` (keys to scan codes).
  - A model id not set up here (but `jev`), hidden lanes too, maps as rings-and-pills → Sharing a pill as text; an old share's lost `file:` icon: `auto`; `hotkey`, `gesture`, `abbrev`, `dontAskFiles` dropped.
- Review, worked out before the dialog closes (a throw stays an error in it): `riskNotes([pill])` (`Agent.riskOf`) and `needKeyNotes` walk `keptSteps`, an Ask AI's hidden lanes too. Any line opens a confirm ("Add anyway"; flags: [pill-builder-agent](pill-builder-agent.md); only `lowRisk` lines fold into "+N more"; a ring's lines are grouped); the pill is appended and opened.

### Follow up recent answers
- An Ask AI's pane: *System prompt* (`Standard answer` placeholder with the panel on), *Prompt*; *Show in the chat panel* (`st.panel`), while on with *Search the web* (`web`) and *Follow up recent answers* (`followUpFlag`, `continue`, deleted when off); then *Send the selected files*. The card reads `<model> · <panel icon> Chat panel`. A new Ask AI from the picker has the panel on (`web` true); `ST.ai` and paste/copy recipes set `panel: false`.
- `usesPrompt`, `syncInput` and the bar hint read the panel Ask AI. In a ring for nothing selected the files switch is off and locked.
  - Don't ask is disabled while files are off or the pill opens the bar (`filesFlags`). In a ring for selected text the ? adds "Only when nothing is selected". While on and the small built-in or embedding model is missing, `followUpModels` shows a `.io-row.fu-model` "Recent answers" (Download, a percentage, a × sending `builtinCancel`). Runtime: `core/answers/session.rs`, [answer-panel](answer-panel.md).

### Undo
- The editor holds its edits until left (Save / Don't save / Cancel), with its own Undo history and button (`.ed-main > .undo-b`, foot left; Discard / Save right): [settings-window](settings-window.md) → Places. Undo covers `rings` and `rules` (`undoState`, plus each named key's name and host, never its key). `undoBreak()` closes a burst early (adding, moving, removing a pill or step, pasting).

### Look
- Step card `.step-head`: 380 x 56 (330 wide in a lane), radius 12, `--s1` with a `--hair` rim (`--rim-sh`), on the shared hover rule; `.step-main` padding 0 16, gap 12: `.step-ico` a 30 px `--s3` tile, glyph 16 t2; name t1 600 left, `.step-set` t2 500 right (cut first; a model's `em` too), then `.st-run`. Trigger card `.flow-start`: the Rings page's trigger card look. Connectors `--line`.
- Grip, Run and trash are bare 26 px icon buttons 6 px outside the card (Run over the trash's row, half a row up), visible on hover or focus only; a disabled Run is dimmed. Hover or focus (`reveal`) scrolls a card's controls into view. `tests/canvas-controls.test.js` walks every card: no shown control overlaps a card, control or label or is clipped (N66). The picked card is `--sel` with a 1 px `--line-hi` rim; `.stale` status 60 %. `.step.fill` (problems): a `--warn` rim.
- Inspector groups: `markRows` tags a pane's row fields (a control beside its label, a switch row, an input's row) `.g-row`; a run of them, Takes' `.df-row`s, Gives' `.gv-row`s and an If's `.jv-outs` are each one `--s0` group (radius 12, `--grp-rim` white 7 %, rows 44 with padding 0 12, a hairline from x 12); a text field, heading, picture or More options ends a run, a hidden row doesn't. The pill pane's `.ed-rows` is one group too.
- `.gv-row` (Gives): glyph `--t3`, label `--t2`, value 13/600, a `--t3` unit.
- `.more-b` (More options): a quiet 44 px row, 13/600 `--t2`, its chevron turns 180 deg (`aria-expanded`).
- Lane lines 1 px `--line`, 10 px corners; `.lane-l` a 22 px `--chip` pill with a `--line` rim, 12 / 600 t1 (`--sel` + `--line-hi` under a drag); `.lane-join` a 9 px ring (1.5 px `--t3`, `--chip` inside).
- Data chip `.o-chip` (a `button.token`): 26 high, pill, `--chip` with a `--line` rim, padding 0 10, gap 6, icon 13, 12/600 t2; `.hi` `--sel` with a `--line-hi` rim. `.dthumb` radius 8, `--hair` edge; `.dbox` keeps `--box-red` with its `--box-halo`, Click's dot `--box-halo-hi`.

## Rules
- **N27** `TRY.res.of` and `S.sel.path` address steps by path, never by index or object. The flat order shifts when a lane changes, and a path survives Undo and repaints.
- Try it never executes a step that changes something. A new step type needs a dry line in `run_step`/`dry_step` and an entry in the trace with its `path`.
- **N28** A pill edit goes through `changed()` (or `touch()` plus `refreshPills()`) so ids are given, `p.input` follows `usesPrompt`, and Undo and saving see it.
- **N65** Every step pane follows the pane standard (section order, one ≤10-word description, short labels, past-tense Last run lines); `tests/step-panes.test.js` checks every step type.
- **T17** `morph` only works between the ring on screen and the editor; a nav click, a deep link or the tap pill fades instead, so a test waiting on `pill-hero` hangs there.
- **T18** Takes' input fields are built once per pick; repaint them with `paintIO`, never rebuild them in `paintInsp` on a refresh, or a field being typed in loses focus.

## Related
- [steps](steps.md) · [data-flow](data-flow.md)
- [actions-step](actions-step.md)
- [pill-builder-agent](pill-builder-agent.md) · [ring-editor](ring-editor.md)
- [rings-and-pills](rings-and-pills.md) · [design-core](design-core.md)
- [settings-window](settings-window.md)
