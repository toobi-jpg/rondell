# Pill builder agent (Build with agent)

Settings → Rings (and a library pill's editor on Shortcuts) has a bar at the foot to describe a pill in words. Gemini writes it, on the user's Google key or through their Antigravity CLI. The page opens the reply as a draft in the pill editor, and nothing changes until **Apply**. The page half is `agent.js` (`window.RondellAgent`) plus the bar in `builder.js`; the Rust half, `engine::agent_build`, runs on a worker and only calls the model.

## Key files
- `settings/agent.js` — `SPECS`, `schemaFor`, `parseReply` / `normStep`, `riskOf`, the mock replies
- `settings/builder.js` — the bar and state `AG`: `paintAgent`, `agentSend`, `agentPost`, `agentDone`, `agentApply`, `agentSansDraft`, `agentDraftLeft`, `agentCancel`; `pills.js` — `riskNotes`; `settings/settings.css` — `.ag-bar`
- `src/core/engine/mod.rs` — `agent_build(req, settings)`; `core/engine/model.rs` — `request` / `build`: schema slot, Claude cache block, Gemini retry waits
- `src/core/mod.rs` — `UiEvent::AgentBuild` → `reply_later`; `src/settings.rs` — `"agentBuild"` op, `agent_built`
- `tests/agent-builder.test.js` (`agent.js` units, the bar in Chromium), `tests/branching.test.js`, `tests/new-steps.test.js`; `tests/agent-eval.js` + `tests/agent-eval.catalog.json` — real-API eval

## How it works

### Model and modes
- `AGENT_LLMS` (`{provider, model}` by builder): Gemini 3.5 Flash Lite on the user's Google key (the free tier works), or `gemini-4-hydrogen-low` through the Antigravity CLI ([models-and-providers](models-and-providers.md)), its default model when it doesn't have that one.
- Who builds (`agentBy`): the saved `buildWith`, else the Google key if there is one, else the Antigravity CLI; without that program always the key. Without either, Build shows the `key` error below. The request goes to Google both ways.
  - `.ag-by` beside Build shows it, the shared dropdown (*Google key*, *Antigravity CLI*), only while the program is there (`agentChoice`). `paintAgentBy` puts it in place without repainting the input. A build and its repair keep the builder they started with (`AG.busy.by`).
- The builder never picks a model: `make_ai` (Ask, Ask AI with no model, Paste `{s2.answer}`; `open: true`) leaves it to the user, other AI steps get the default (`defaultModel` = `firstModelId()`).
  - `aiMade` gives a generating step `picture` / `file` (catalog `makes`, from `S.makes`). `parseReply` puts the default on any step whose model (not Jev, not deciding) the user didn't name (`cat.asked`, `namesModel`) and the open pill didn't use (`ownModels`), and drops a note's sentence naming a swapped-out model (`mentionsModel`).
- **No pill open**: `create`. Apply puts it last in the ring; a full ring offers the library (`offerLibrary` → `libraryAdd`; Cancel keeps the draft).
- **A pill open**: `edit` (unless a new pill is asked for). Apply replaces name and steps, and `input`, `hint`, `icon`, `iconOnly`, `apps`, `runsOn` / `notch` (a dial), `showIf`, `at`, `under` if the reply sets or clears them; id, spot, colour, hotkey stay.
  - Undo 20 s (`AGENT_UNDO`). A set-up on an `actions`, `api` or `run` step stays by its number: `Agent.keepSetups`. A monitor or drawn `at` is hidden and kept (`userAt`). No `steps` in an edit keeps the open pill's. `"icon":"auto"`, `"apps":[]` … clear a field.
- **Library pill** (Shortcuts; `AGENT_LIB`): edits the open pill; one as made (`agentNew`: **Build with agent**) goes as none, a create fills it; a create on one the file has fills a new one (`agentLibCreate`, `askLeave` first); a late reply is dropped; Apply as an edit; no `showIf`, `apps`, `dial`, `at`, `under`.
- `icon`: Iconoir name (old Lucide names map, `renamedIcon`) or logo (unknown dropped with a warning, `iconKnown`). An uploaded `file:*.png` reaches the model as `uploaded icon`; its echo restores it; a `file:` name from the model is unknown.
  - `showIf` = `{test, values | pattern | n}` on the selected text, or with `source`: `clipboard` / `title` (same tests), `panel` (`open` / `closed`), `app` (`is` / `is-not` `apps`), `site` (`is` / `is-not` `sites`), `time` (`weekday` `days`; `between` `from` `to`); never a file. `Agent.showIfOf` must match `normShowIf`; unknown dropped with a warning.
- **Follow-ups**: `AG.turns` lasts until Apply, Discard, or switching ring or pill. Each request is one user message (`message`): the request, or `Earlier in this conversation: User: … / You: {reply} … Now the user says: …`; providers stay stateless.

### The bar (`paintAgent`): five states
1. **Idle** — input (`maxlength` 2,000) and **Build**, disabled (40 %) while empty or blocked.
2. **Building… / Fixing…** — text read-only, no row around the bar: its edge glows (`.ag-bar.busy`), the spinner takes Build's spot; keyboard focus or hover once the pointer moved (`.armed`) shows **Cancel** (`html.calm`: always); `.sr-only` says it.
   - Click or Esc cancels (Esc never closes a pill). A create opens its empty pill in the editor at send (`b.placeholder`; `agentCatalog` skips it, `agentEmpty`); cancel or failure drops it (`agentBack`). Switching ring or pill keeps the text. Success clears it; cancel or failure restores both.
3. **Question** — the question, **Build anyway** (answers `AGENT_GUESS` = "Use your best guess.") and **Discard** (a create's empty pill goes too). If the answer fails, the question returns with the error.
4. **Draft** (`agentOpenDraft`) — the reply fills the pill in the editor: a new one at the ring's end, or the open pill (`AG.open = {id, ring, orig}`); a follow-up changes the same draft.
   - `.ag-draft` under the bar holds only **Discard** (`agentDiscard`: a new pill goes, an edit's `orig` is back) and **Apply**; a step's card and pane say what it lacks (`Agent.lacks`). Leaving it (Back, ring chip, nav, a person's ×, `focus` op) asks *Discard this pill?* (`askLeave`). No pill actions (`.ed-acts`), no Undo. It builds in (`landCards`): a new pill's cards land top-down.
   - An edit or follow-up, only new and changed steps (`agentLanding` on `Agent.diffPill`).
5. **Error** — icon, title, detail line, at most one button.

### Flow
1. `agentSend(text)`: a key in the text stops here (a rate limit's wait too, `agentWaiting`); `flushSave()`; `agentCatalog()`; `schemaFor(cat, provider, {need})` (schema text or `"json"`, always that for the Antigravity CLI, which takes no schema); `message(turns)`; `agentPost`: `systemParts`.
2. `agentPost` → `ipc.postMessage({op:'agentBuild', …})` → `settings.rs` → `core::emit(UiEvent::AgentBuild)` → `reply_later` worker → `engine::agent_build`; the reply returns as `CoreMsg::Reply({op:"agentBuilt"})` → `agent_built` → `window.settingsHost` → `agentDone(m)`.
3. `agentDone`: `parseReply` → draft | question | error. `needsRepair(r)` → one more `agentBuild` ("Fixing…"), then `better(r, r2)`.
4. `agentApply()`: the draft becomes the pill (a new one `insertPill`, a full ring as above; an edit gets a 20 s Undo toast), held by the places like any edit; one click. The reply's pill goes through `normPill` when the draft opens.
- **The draft is never saved before Apply (N59):** `undoState` and `savePayload` see the rings through `agentSansDraft` (draft out, an edit's `orig` in), so no Undo entry, `base`, Save, `keepPlaces`, export or autosave carries it; `syncPlaces` calls `agentDraftLeft`, which drops it (and the conversation) once the page is off it, unasked (window hidden and shown, Alt+F4, a deleted pill).
- The page ignores an `agentBuilt` whose `id` it doesn't await. Any exception ends in Error; `reply_later` answers a worker panic.

### Messages
Page → core (`UiEvent::AgentBuild`): `{op:"agentBuild", id, modelId, preset (an `AGENT_LLMS` entry), system:[stable, volatile], schema (JSON Schema text), message, timeout:45000}`.
Core → page (`CoreMsg::Reply`): `{op:"agentBuilt", id, text, error, status, detail, retry, quota}`.
- `error` set and `text` empty: failed. `error` = `model::request`'s short text (40 chars); `detail` the provider's whole message; `status` the HTTP status (0 without one); `retry` seconds Gemini asks to wait (429).
- The model answers in the schema's shape (below): a pill and note, or `{action: "ask", question}`.

### `engine::agent_build`
- Preset from the page, `effort: "low"`, no web search; the key from saved settings (`model::provider_key`). Empty `schema` → `"json"`. `timeout` ms (default 100,000) sets one deadline.
- `model::build` puts the schema into the body as written (`SLOT` swapped for the text): re-serializing would reorder keys, and properties are generated in schema order (`type` first).
- Retry: text empty, schema not `"json"`, status 400, over 5 s left, and `detail` matches `schema|response_format|output_config|grammar|too complex|too many states|invalid argument` → one more `model::request` with `"json"` in the same deadline.
- `"json"` = Gemini `responseMimeType: application/json`, OpenAI `json_object`, Claude only the prompt.
- Every Gemini call: a 429 naming a per-day quota (or a limit of 0) is not retried; Google's `retryDelay` replaces the fixed 1 s / 3 s waits when ≤ 10 s (`GOOGLE_WAIT_MAX`) and the deadline leaves 5 s (`GOOGLE_SPARE`) after it; a longer one ends the call with `retry` set (the bar counts it down).

### The system prompt
`systemParts(catalog)` → `[stable, volatile]` (`systemPrompt` joins them), rebuilt per send from `agentCatalog()`: `steps` (`STEP_ORDER` / `STEPS`: type, title, desc, `make(model)`, `agent` spec, `gives`, see [data-flow](data-flow.md)); `enums` (`media`, `ifTest`, `transformOp`, `ringIds`: from `MEDIA_ACTIONS`, `IF_TESTS`, `TEXT_OPS`, the other rings); `vars` (`VARS`); `recipes`; `models`, `defaultModel`; `rings`, `rules`, `kind`; `pill`. An If's `source` is a variable, a Set a value name, `s2.x`, or `panel` / `app` / `title` / `file` / `time`.

**Stable part** (about 42 KB; same per models and ring kind), in order:
1. What Rondell and a pill are; the reply format; `ask` only when nothing sensible can be built (else a best guess, `note` assumptions).
   - Gaps (N92): a part no step does (email with files, a video download, a service, an app) gets one unfilled `api`, `actions` or `run` step, no fields (their `SPECS`: only the edit handle `setup` / `recording`, `run`'s `newCopy`; anything else is dropped and repaired); no note on it.
2. Rules: only listed steps and fields (left out, `""`, `null` = default); `model` left out unless the user names one, never in `note`; fewest steps; short label; `input:"prompt"` only if typing is needed; follow-ups resend the whole pill.
   - No API keys or personal data; `note` only for an assumption or something it couldn't do, never a step's lack or a setup; `edit` only with an open pill, returning all of it; "do X if …, otherwise Y" is one `if` step with lanes, 3 levels deep at most.
   - "answer yes/no questions quickly before asking the AI" is an `ai` step with `quick: true` (top-only) and yes/no questions, an `if` on its answers, then Ask AI with `panel` (an edit that leaves `quick` out keeps the open pill's, `keepUnseen`).
   - Speech (transcribe, dictate, "what I say"; no video, link or file named) starts with an Input `{"mode":"type","listen":true}` whose `{s1.text}` the next steps read, not `input:"prompt"`. A video's or file's sound is a gap.
3. Template variables (`VAR_DOCS`), step ids and references: a step that gives something has an `id` (`s1`, `s2` …, unique; the open pill's kept, a new one the lowest unused); `{s2.x}` only from a step before it on its path (not inside an earlier step's lane), never a picture in text. With Render element or Click in the catalog, a line teaches that a find question gives the spot, taken whole as `"where": "{s2.spot}"` from the nearest one before it, never X/Y numbers.
4. Steps, one line each: `- type: Title. Desc. Doc. Fields: name: values (doc; default "…"). Gives: spot (spot), spot_cx, … (number), found (yesno)`; Find on screen's old keys aren't in the catalog.
5. Models (`- id: Name, provider model`); examples: one recipe per step-type combination (no writing model), a branching pill if none showed one, the gap example (*No step prints*).

**Volatile part** (`This request:`): the default model; rings with what opens them (rules, the ring's own keys, "its mouse gesture") and pills (current marked; a no-selection ring gets a `{prompt}` line); in edit mode `Open pill (JSON):` = `shown(steps)` (no id/spot/colour, no `noteTitle` (N71); a set-up Record and replay, API call or Run a program: its number only, `"recording":"#1"` / `"setup":"#2"`; panel Ask AI without the standard system prompt; ids only on steps that give something), else "No open pill: use create".

**Caching.** Claude gets two system blocks, `cache_control: {type: "ephemeral"}` on the first (`model::build`), caching prefix and schema for follow-ups and the repair. Rest get the parts joined.

### Checking the reply (`parseReply(text, cat)`)
1. JSON from a code fence if any, else first `{` to last `}`; none → "The reply wasn't an action".
2. `ask` needs a question; `create` / `edit` need a pill; `edit` with no open pill becomes `create`.
3. A key refuses the pill and the repair masks it (`replyKeys`: no mixed run in a link); typed: `findSecret`.
4. Each step through `normStep`: unknown types dropped; starts from the type's `make()` defaults; fields checked by kind (`model`: id, name or model string, else default; `enum`: listed values, any case; `bool`; `number` clamped; `tpl` / `text`; `criteria`; `list`; `steps`; `json`); unknown fields dropped; each fix is a warning.
   - `steps` fields (`yesSteps` / `noSteps` of `if`, `jev`, `ask`): same checks; empty lanes dropped; lanes below level 3 dropped with a warning (`MAX_DEPTH`).
   - An Input with `listen: true` and no `mode` is Type it. No spec has outcome fields (`yes`, `no`, `yesText`, `noText`): a reply's are dropped (reported as ignored, so repaired), not migrated. `stop` has a spec with no fields and no risk; to end a pill the reply puts a `stop` in the lane.
   - An `ai` step with `questions` decides: `normQuestions` keeps a kind of `yesno`/`sort`/`rate`/`find`, an id `q1`… (missing or repeated: the next number), a name (else `qAutoName`), choices (≤ 255) and levels (≤ 10).
     - `model` is `"jev"` (also when missing), any other kept and a repair (N69); `input` defaults to `{selection}`; a Find on a text is a repair. Its deciding fields are `top` and its lanes `schema: false` (a pill with them gets plain JSON, Gemini's limit). Without questions the deciding fields go (a lane is a repair). An Ask AI's `panel`, `web` and `continue` are `bool`s.
     - No `panel` in a reply means none.
   - An `id` is kept when `s` + number without a leading zero; `giveIds` gives the rest the lowest unused number (as in `state.js` and `store.rs`).
5. `checkRefs`: each `{s2.x}` in any text field (and an If's `source`) must name a step before it on its path and a field it gives (a deciding `ai`'s by its questions, `askGives`: `q1`, `q1_confidence`, a find's spot, parts and `q1_found`), of a kind the field takes (a picture only in a deciding `ai`'s `input`, or a generating model's `file` alone in a Paste, Copy, Save as a file or Note field: `TAKES_MADE`, `alone`; a picture in Convert's `files`, `like`: `TAKES_PICTURE`; `same` needs `like` or a Screenshot; Render element's and Click's `where` takes a spot, so `{s2.found}` is refused).
   - `where` must be one reference or a literal spot of four numbers (`isSpot`). Else a warning → repair.
6. No steps left → error. Labels cut to 28 (`PILL_MAX`). Steps using `{prompt}` (or a panel Ask AI without a question, or a `find` step), lanes included, set `input:"prompt"`.
- `parseReply` backs up the schema: nulls and `""` mean the default; a number sent as text is matched to its enum. A non-pill reply shows *Couldn't build that* + the reason.

### The reply schema (`schemaFor(catalog, provider, {need})`, `buildSchema`)
- `{action: create|edit|ask, question, pill: {label, steps, input, hint, icon, iconOnly, apps, runsOn, notch, showIf, at, under}, note}`; `steps` items are an `anyOf` of one object per step type, `type` fixed, fields typed from the spec (`model` = enum of ids, `enum` = values, `criteria` = `{true,false}`, `list` = strings, `json` = JSON text, rest strings), no other properties.
- `steps`-kind fields are unrolled as `$defs` `step1` → `step2` → `step3`, never recursively; the last level has none. Only a step type that gives something has an `id`, only in the pill's own steps.
- `top: true` on a spec keeps the step out of a lane's union: Screenshot, Render element, Click (their fields made Gemini's schema too big per lane; the prompt teaches find-and-act), Control the music, Find files, Open a ring, Replay, Wait, Chat panel, Text, Read a file, Window, Input. A lane keeps Ask an AI, If, Stop, Paste, Copy, Show a message, Append, Open a website, Run a program, Press keys, Set a value.
- A field with `top: true` (If's `apps`, `path`, `days`, `from`, `to`, `conds`, `match`; Ask an AI's `files`, `continue` and deciding fields (`questions`, `input`, `sure`, `ifNotFound`, `quick`)) is only in the pill's own steps. Input's lanes (`schema: false`) are not in the schema.
- `schemaHolds` false (a pill in play has a top-only step or field in a lane, or Input's lanes) → plain `"json"`, as for an unknown provider. `need` = the deepest pill in play: a shallower schema would make the model drop a lane.

| Provider | Sent as | Shape |
| :--- | :--- | :--- |
| Claude | `output_config.format` `json_schema` | Every step field required (limits: 24 optional, 16 union-typed params), so `""` = default, an optional enum (`ask.mode`) gets `null`. Optional only: reply `question`, `pill`, `note`; pill `input`, `hint`, `icon`, `iconOnly`, `apps`, `runsOn`, `notch`, `showIf`, `at`, `under`. `type` is a `const`. |
| OpenAI | strict `json_schema`, `name: "result"` | Every property `required`, no type lists; step fields as Claude's, an optional enum takes `""`; `anyOf [x, null]` only on `pill`, `iconOnly`, `apps`, `notch`, `showIf`, `at`, `under`; `type` a one-value enum. |
| Gemini | `responseSchema` (OpenAPI subset) | No `$ref`, `const` or `additionalProperties`; enums are strings; `propertyOrdering`, `type` first. Required: `type` and a spec's `need` fields (`open.url`, `run.command`, `keys.keys` …); in an edit only the pill's `label`. |

`model::build` sends a schema with `propertyOrdering` as `responseSchema` (dropping `additionalProperties`), any other as `responseJsonSchema`.

### Schema limits and level choice
- `schemaStats` counts with every `$ref` written out; `schemaFor` picks the deepest lanes within `SCHEMA_LIMITS`: Claude ≤ 16 unions, ≤ 24 optional; OpenAI ≤ 5,000 properties, 10 levels, 1,000 enum values, 120,000 chars; Gemini ≤ 24,000 bytes, ≤ 330 properties written out.
- Stock steps: Gemini **two levels** (18.1 KB, 280 properties), Claude and OpenAI three. Claude (Haiku 5.5) refuses even one; the json retry builds it.

### Repair, diff, risk
- **Repair.** `needsRepair(r)`: no JSON / question / pill / steps, an API key, or warnings on dropped or fixed content (unknown steps, fields, models, values; an empty `need` field); not "Asks you to type first" / "Fill in the …". One more `agentBuild`: `repairMessage` (the message, `Your last reply was:` + the reply minus keys, its problems). `better(r, r2)` keeps the one with fewer problems (a tie: the first).
- **Risk.** Only a pasted or imported pill's review (`riskNotes`), not a draft. `costOf(st, cat)`: "Costs money each run" for a writing `ai` step whose model makes something. `riskOf(step)` tags: run a program, send keys, click, close windows, read a file, open a non-web target, screenshot to the AI or TypeSafe, write to Startup, a script or outside Documents. `shareRisk`: [share-review](share-review.md).
  - A web link carrying a variable (`SENT`; other `{word}`s are "the result"; not date, time, uuid, `{key.x}`) or step field says what it sends where (`isSend`); a leading variable isn't counted (`open_url` opens only web links), later ones go to "a website". A lead the pill writes (`setsOf`) or another reviewed pill keeps (`keptOf`) is judged by every web value it can hold (`setLead`).

### Errors and time
`Agent.errorText(m, by)` → `{kind, title, detail, retry}` from an `agentBuilt` (or `{error:"noreply"}`, `{error, parse:true}`); detail `HTTP <status> · <message>`, ≤ 3 lines.
- `key` "Add a Gemini key" / "Enter your Gemini key again", **Add key** (`agentToKey`: Models, Google row); `badkey` (401, 403, "API key not valid") "Gemini didn't accept the key", **Check key**.
- `rate` (429 a minute) "Too many requests", **Try again in N s** from `retry`, never sends itself; `quota` (429 a day) "Today's Gemini limit is used up", *Back at HH:MM* (`quotaBack`; midnight Pacific), no button.
- No button: `region`, `gone` (404: "… Update Rondell."), `refused` ("Gemini wouldn't build this"), a key in the text ("Remove the key first").
- Through the Antigravity CLI: its own line and **Try again**, never read as Gemini's: `signin` "Antigravity CLI isn't signed in: run agy in a terminal" (it goes once the program is signed in), `timeout`, `refused` (no button), `failed`. An error goes when another builder is picked.
- **Try again** (resends the text): `busy` (5xx), `offline`, `timeout`, `noreply`, `failed` ("Couldn't build that" + reason).

Time (`builder.js`): an `agentBuild` gets `timeout` 45 s (`AGENT_CALL`, json retry included; `model::request` closes it then); the page waits 15 s more (`AGENT_SLACK`) before `noreply`. A request and its repair share 75 s (`AGENT_BUDGET`); the repair gets the rest (≤ 45 s), none under 20 s (`AGENT_MIN`).

### Mock host
Without `window.ipc` (browser, tests) the page answers `agentBuild` with `RondellAgent.mockReply()`: canned keyword replies, or "No API key set" without a Google key (`#mock=nokey`). `rondellMock.antigravity` (`"in"`, `"out"`; none: not found) is the program's state. The mock host logs `agentCatalog()` for `agent-eval.js --refresh`. `mockError` fakes failures ("error 401", "rate minute", "quota day", "timeout", "silent" = no `agentBuilt`).

### Real-API eval (`tests/agent-eval.js`)
A model benchmark: Rondell's request (in step with `model::build`, `agentSend`; Anthropic: no schema) on machine-checked cases, each with a `cat`; `noSetup` allows a note on the unfilled step's set-up. Keys and flags: the file's head. Proxy: `NODE_USE_ENV_PROXY=1`.

### Adding a step type
1. `STEPS`, `STEP_ORDER`, a `STEP_GROUPS` group in `steps.js` ([steps](steps.md)): the agent sees it, fields guessed from `make()`.
2. Better: a spec in `SPECS` (`agent.js`) or `agent: { doc, fields }` on its `STEPS` entry (wins). Kinds: `model`, `tpl`, `text`, `bool`, `enum` (`values`, or `of` = a key of `catalog.enums`), `number`, `criteria`, `list`, `steps` (a lane; `schema: false` leaves it out), `json`. The schema comes from the spec. `top: true` keeps it out of lanes (Gemini's 330 properties).
3. A list from the Settings scripts: `enums` in `agentCatalog()`. If it gives something, `STEPS[t].gives` (its fields shown, an `id`, references checked).
4. If it acts on the computer, `riskOf`.
5. A case in `tests/agent-builder.test.js`, a `mockReply` keyword; `run_step`, the [manual](manual.md); refresh the eval catalog (T33).

## Look
Tokens: [design-core](design-core.md).
- **Bar** (`.ag-bar`): 44 high, padding 0 6 0 16, gap 10; **Build** (`.btn.primary.ag-go`) 32 high, ≥ 72 wide, `.ag-by` before it as high, 160 wide or less. In `.ag-wrap` (`--s1`, `--hair` rim, `--line-hi` on input focus), the last row of the Rings page and pill editor, canvas-wide; the bar flat. State row (`.ag-err`, `.ag-q`) and draft row (`.ag-join`) under it, in the box.
- **Busy edge**: the box on the bar's surface (`--accent-soft` over `--bar-base`), 56 high (+ `--row` with a draft row); a `--t2` glow (`.ag-wrap::before`, `agEdge`, 2.8 s) circles it; `.save-bar` hides at ≤ 1020 px. `html.calm`: a still `--line-hi` rim.
- State rows: `--pop`, radius 12, `--pop-shadow`, 13 px `--t2`; error's first line `--danger`, detail 12 px `--t2`.
- **Draft row** (`.ag-draft`): 44 high, `--hair` above; Discard ghost, Apply primary, right.

## Rules
- **N59** Nothing in a ring or the library changes before Apply (`agentApply`, one click). The draft in the editor reaches no save, place or Undo: they read the rings through `agentSansDraft`, a library pill through `libHeld`.
- **N60** A key in the user's text or in a reply is never sent or applied: `agentSend` stops it, `parseReply` refuses it. An open pill's API calls go into the prompt as their number only (`shown()`), key-shaped values elsewhere stripped (T44); `keepSetups` puts each call back whole and `keepApiSecrets` the stripped values (by step id, else order) on preview and Apply.
- **N61** Never re-serialize the schema in `model::build`. It is swapped in as written (`SLOT`): property order (`type` first) is generation order.
- **N92** The builder never refuses, asks about or drops a part of a request no step does: it leaves an unfilled `api`, `actions` or `run` step there, with no fields: it never writes a request, program or script.
- **N122** A review (`stepRisks`) judges steps as if hidden lanes ran, a live one also as it runs: waking a lane is an unreviewed edit. A known step reading what a step gives is new, unless its whole pill is here. `Convert {result}` is quiet only if a picture on every path (`pictureAt`).
- **T32** Gemini fails a schema over about 330 written-out properties with a bare 400. `top: true` keeps two levels; `tests/agent-builder.test.js` guards it.
- **T33** `tests/agent-eval.catalog.json` copies `agentCatalog()`: run `node tests/agent-eval.js --refresh` after changing steps.
- **T46** Every step the prompt shows (examples, rule lines, the open pill) has its schema's field order (`inOrder`; the pill's: label, steps, input …). Gemini writes only in `propertyOrdering`: an example starting with `panel` or `id` made it skip `instruction` and `message`. Tested in `tests/agent-builder.test.js`.
- **B10** `giveIds`, `showIfOf`, `MAX_DEPTH`, `isSpot`, `askGives`, `aiMade`, `lonePicture`, `qAutoName` in `agent.js` copy `state.js` (`giveIds`, `qAutoName`), `steps.js` (`askGives`, `qKeys`, `loneDatum`, `convertPicture`; `store.rs` for ids) and `base.js` `parseSpot` (`isSpot` also takes a negative size). Change them together.

## Related
- [steps](steps.md) · [data-flow](data-flow.md) · [models-and-providers](models-and-providers.md) · [pill-editor](pill-editor.md) · [settings-window](settings-window.md) · [design-core](design-core.md)
