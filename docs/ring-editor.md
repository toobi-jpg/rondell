# Ring editor (Settings → Rings)

The Rings page: canvas and right pane (Add pill, Edit ring). Saves use `touch()` ([settings-and-store](settings-and-store.md)).

## Key files
- `rings.js` — `renderRings` / `paintRings` (page), `paintWhen` / `paintWhenPane` / `whenOpen` / `condEditor` / `appsButton` / `cursorConds` (trigger), `ringLayout` (mirrors `pure::ring_layout`), `ringCanMove` / `ringMove` / `duplicateRing` / `createRing` / `copyRing` / `subRing`
- `pills.js` — `paintRing` / `ringPill` / `tapSlot` / `elastic` (preview), `paintAdd` / `addFromRecipe` (Add pill), slot writers (Order helpers), `pointerDrag` / `dragBegin` … `dragEnd` / `ARC` (drag)
- `look.js` — `paintLook` / `motionStage` / `pickSection` (Edit ring)
- `steps.js` — `RECIPES` · `editor.js` — `removePill`, `openIconPicker`, `undo`
- `settings.css` — `.rb`, `.when`, `.ring-stage`, `.rpill`, `.tap-slot`, `.insp`, `.scard`, `.lk-*`
- Tests: `ring-caps`, `tests/ring-drag-*.test.js` (`ring`, `swap`, `tap`, `modes`, `layouts`, `press`, `back`, `glide*`), `settings-pages`, `settings-ring*`, `settings-editor`, `settings-subrings`, `ring-hover-look`, `ring-spot`, `motion`, `exclude-apps`, `full-ring`, `ring-share`, `new-ring-paste`

## How it works

### Page layout
- Title row (`.rb-top`): the ring's name (`h2.rb-title`) alone (N64).
  - The left nav (`paintNav`; `+` opens `newRingDialog`: a **New** | **Paste** `segmented` (`.nr-tabs`); New: Name ≤ 28, **Start from** Empty or a copy; Paste: below) lists rings. The nav nests sub rings (`ringTree`, `.nav-ring` indented 14 px per level).
  - Its right-click menu (`ringNavMenu`): Edit, Rename (in the row), Duplicate, Copy / Link as sub ring, Copy command / link, Copy as text (`copyRingText`), Delete (N85). Copy command / link post `copyLaunch {kind: ring|link|pill, name}`; a toast warns of a shared name.
- Nav reorder (`navReorder`, `nav-reorder.test.js`): a top-level ring row with rules drags up or down.
  - A drop is `navMoveTo` (repeated `ringMove` guarded by `ringCanMove`, one Undo step), like Order Earlier / Later. Past `DRAG.start`: `.nav-drop` snaps to places the steps reach (`navReach`); Escape cancels. Sub rings move with their parent only. Leaving the nav over the canvas with `navDrag(g)` non-null hands the press to `dragBegin`.
  - Alt+Up / Down on the focused row (`navMoveKey`) moves it one place, keeps focus, announces by `say`. Held like any edit (N85).
- `.rb.has-pane` is a grid, columns `1fr 348px` (320 px at 1020 px and under; one column under 760): `.rb-top`, the **Opens when** row (`.when`, a container), the canvas (`.rb-main`), the builder (`.ag-wrap`, a container: pill-builder-agent), the pane (`aside.insp`, always open, from the row under the title to the foot).
- Canvas (`.rb-main`: `--ring-photo`, `bg.jpg` 25 % brighter and cropped so the peak stands in the ring; `color-scheme: dark` on a light page too, so the pills' glass shows as on a desktop): `.ring-count` top right, the ring (`.ring-fit` > `.ring-stage`), the quick tap slot; Undo foot left, Discard / Save right. The count, the slot's label, Undo and Discard are on `--canvas-glass`, whatever the ring's theme. A slot leaving them under 174 px, or hidden: `placeFoot`'s `.foot-row` puts them under it.
- `S.pane` (`'add'` | `'edit'`) keeps the tab; `S.when` shows the trigger's pane instead. `S.shelf` / `S.replaceId` / `S.addTap` make the pane list Add pill for **Replace…** or **New tap action…**; they belong to one ring (`S.shelfRing`), cleared when another shows.
- Another ring repaints in place (`paintRings(keep)`): the pane stays (Edit ring repainted; `lookRest`); a trigger pane, Replace or tap list closes.
- No rings: a New ring button. `S.pillId` set: `renderEditor`; Back returns (`closePillToRing`). `openRing(id)` / Enter on a folder pill opens its sub ring.

### The canvas: ring preview
- `stageSize()`: the stage (px space and glides) fits the widest look at every count to the cap; it may outgrow the fit, which clips it (past 10 round only; sphere: `sphereGeom`). `fitRing` scales only for the real pills: `ringReach` (their `ringLayout`, name tags, sphere, `RING_MARGIN` 12), `min(1, w / 2x, (h − COUNT_H) / tall)`, floor `.45`; a drop aims inside it (`dragAim`).
- Count (`.ring-count`, `aria-hidden`): `n/M` (M: `ringMax`), top right by CSS; `fitRing` leaves it a `COUNT_H` line.
- `paintRing` rebuilds the stage from `ringOrder(rg)`: `ringPill(p, i, n)` per pill; `placeRing` sets each box from `ringLayout(order.map(pillW))`. `pillW` / `pillH`: `iconD(look)` (`round(h × 1.15)`) for an icon-only pill (`onlyIcon`), else `look.w` × `look.h`. A staying pill glides (`arcGlide`, by id), a gone one shrinks out (`leave`), a new one pops in (`.rpill.new`).
- Circle layout (`ringCircle`, twin of `pure::ring_circle`: middle, `look.middle`, order in native-ui The ring): every pill's inner edge on one round middle, an even gap apart, clockwise from the top; each moves out by `look.distance`. `ringLine`: a column always; a row only when every width is below `look.w`, else a circle. Hexagon / Square (`ringGrid`, same rule to 10 pills, past it always): rings of 6k / 8k cells round an empty middle (`gridCell`).
- Click: `openPillFromRing` (morphs into the editor's first card; a folder pill goes to its ring). Right-click: `pillMenu` (**Edit**, **Replace…**, **Move to library**, **Copy command** (with a label), **Remove**). **Alt + arrow keys** on a focused pill call `movePillTo` one place, announced by `say` (`#live`).
- Hover: `elastic(el)` gives the pointed pill the native feel (`ELASTIC` = `pure::ELASTIC`), in the pill's own px. None under `calm()`, `still()` or switched off (`look.magnet`; `.only`: `magnetIcons`); `dragbegin` / `pointercancel` end it.
- Sphere: `sphereStage` draws the ball at rest as native does (`sphereRest`: 32 slots, `SPHERE_PX` 150; native-ui `make_slots`, `sphere_assign`, `disc_pose`); hover or focus names it (`.sph-cap`). Nothing glides; a drop on another disc swaps (`sphereSpots`).
- Icon-only pill: `.rpill.only`, a circle with an `onlyIconPx()` icon; with `look.iconBg` false (`.ring-stage.bare`) no glass unless hovered, hot or `.sel`.
  - `look.hoverName`: a named pill hovered or focused shows `.name-tag` (`nameTag`) off a side clear of other pills' resting boxes (`nameTagAt` = `pure::name_tag`, rows in `tests/fixtures/name-tag.txt`); no tooltip.
  - Look: `ringGlass` sets the pill tokens from the native glass's numbers for that look (tap slot too), `stageLook` the ink, hover colour and `--hover-edge` border; `.sel`: `--teal-rim`, `--teal-sel`.

### The trigger (`paintWhen`, `paintWhenPane`)
- Row (`.when`, above the canvas): read-only `div.when-s` (one line, `.when-t` cut with …), **Edit** (`.when-edit`, selected with the pane open).
  - Sentence (`whenSentence`, `ruleBits`): "Opens when text has **todo** in **notepad +1**, or any text, not in **calc**" (`whenApps` icons), a warn mark (never opening, the note), keys and gestures as `.keychip.when-k` (`whenKeys`; global ones if a rule can pick it and it shares them).
  - `fitWhen` (`paintWhen`, `fonts.ready`, `fitRing`) hides chips from the end for a `.when-more` "+N", keeping one. No rule: "Opens from **Tools** in Links or" + keys (`openersOf`), "Opens with" + keys, or "Opens with no key" + a Never opens mark (not for a sub ring). Off: "Off" (`.ring-off`) after the sentence and in its nav row. Edit: `openWhen`.
- Pane (`.insp.when-pane`, `S.when`; `closeWhen`: another ring shown, Back, Escape outside a field): **Opens when**, **Active** (`off: true`), 44 px hairlined rows (`.lrow.when-f`: label, controls right).
  - `.lg.when-rules` in file order: a `condEditor` per own rule, another ring's between them a read-only `.when-other` (`ruleText`). **+ Or**; **Not in** (`NOT_IN`: the ring's rules and keys); Keys (below); **Order** (a `?`). Problems are marks, no lines: never opening (`sharesNothing`) after Keys.
  - The note (`placeWhenTip`) by its rule's field label (no words, question), else its **Selected**; a closed rule's after the heading. `paintTrigger` repaints both; `paintWhenNote` sentence, lines, mark.
- Keys (`keysCard`): `h3.kt-gh` **Keys** in a 60 px column left of `.when-keys` (`shortcutControl` list mode; [hotkeys-and-gestures](hotkeys-and-gestures.md)) holding `.lg.kt`: `.when-shared` rows first (`sharedRows`; **Shared**, `?` and the switch on the first only; off: `shared: false`, 40 %; none without global keys or gesture), a `.kt-row` per own key, the gesture's row, `.kt-add` (**+ Key**, the recorder's place, and **+ Gesture**, hidden while recording).
- Open rules (`whenOpen(rg)`: `S.whenOpen` `{ring, ids}`, reset by `openWhen`): a lone or unmatchable (`canMatch`) rule starts open; **+ Or** opens its rule; a line toggles.
- No rule: **Opens with**: **From** (`.when-from`, pills that open it; a click opens one), **Keys** (its mark), **When** with **Add a condition** / **Also open it when…** (`.when-foot`). A sub ring: From and Keys.
- `condEditor(rule, removable, i, open)` (`.when-rule[data-rule]`): its line `button.lrow.when-sum` (**When**, then **Or**; `ruleLine`: `ruleBits` capitalised; caret, `aria-expanded`).
  - Open (`.open`): **Selected** (`.inline` dropdown `RULE_PICKS`: **Anything** first, `KINDS` as `kind:<kind>`; × with 2+ rules), **App** (`RULE_APPS`), **Site** (`siteChips`, `normSites`; 200 px, row-wide with sites), **Cursor at** / **Cursor over**, its field: `contains` words (`chipInput`); `files` extensions (`normTypes`, `.when-types`).
  - `regex` `patternField` (broken: a mark); `jev` a question. A rule naming a model: `jev:<model id>`, warn rim, an Only Jev mark; an unknown `when` stays ("Unknown condition").
- `whenIssue` (`whenNote`: its text): empty words or Jev question; unknown condition; an earlier sharing ring catching the press ("… comes first …"); `kind` rules: the embedding model missing or downloading, or for `foreign` / `prose` "Your languages: …".
- Apps chip (`appsButton`; `dd`: a dropdown): "Any app" / "In notepad +1", the first app's icon (`appLead`: an open app's own, else by its `run`, else exe; op `programs` once). `openAppsPicker`: the Run step's list (`appRows`, search), picked first; *Browse…* (op `appBrowse`: an `.exe` on top; `appPaths` its path), reset. Kinds: `ONLY_IN` (`apps`, reset **Any app**; `RULE_APPS` without "In"), `NOT_IN` (`notApps`, reset **None**), `EXCLUDED` (`excludedApps`, System, kept `[]`). `normApps`.
- Apps clear (`appsClearable`): a round × (`.apps-x`, "Clear apps" / "Clear Not in apps") left of a rule's App and the Not in picker while apps are set, on hover or focus; one Undo.
- Where / Under (`cursorConds(owner, onChange)` → `{where, under}`, also the pill editor's rows): two `.inline` dropdowns: Corner / Edge / Monitor (op `monitors`) a dropdown; Drawn area **Draw** (`regionDialog` on `coverModal`: `cover` names the monitor; release keeps `rect` fractions, 1 px from an edge = 0 or 1); An app's window an apps dropdown (`UNDER_APP`). Anywhere / Anything delete `at` / `under` (`normAt`, `normUnder`); words: `cursorBits`.
- Rule order = nav order (nav drag, **Order**): Earlier / Later move the ring's rules as a block past the neighbour's; a new ring's rule goes before the first `any` / `text` / `nothing` rule not at a corner or edge (`catchAllAt`; pasted: [share-review](share-review.md)); `orderRings` sorts by first rule; `syncRules` drops deleted rings'.
- Tests: `opens-with`, `apps-chip-x`, `cursor-conds`.

### The ring's own rows (Edit ring, `.lk-ring`)
**Name** (inline field, ≤ 28; Enter or blur renames by `renameRing`, empty reverts), **Add** Paste… (`pasteDialog`, a pill).
- **Ring** **Duplicate** (`duplicateRing` → `createRing(copyName, source)` ("… copy 2") → `copyRing`: all but id, rules, `hotkeys` / `gesture`; new pill ids, no pill key, gesture or abbrev) / **Delete** (`deleteRing`: confirm, saved at once; a sub ring's folder pills go too, the page goes to its parent.
  - Undo restores the ring, rules, folder pills if the parent has room). `createRing` copies the source's rules after its last, else adds a `contains` one. **Library** Save to library (below).

### Quick tap slot (`tapSlot`, `.tap-slot`)
- In flow under the ring, near the canvas's foot, centred: "Quick tap", then `.rpill.tap-p`. With a tap pill (`rg.tap` = a pill id) it is a button, always a full pill (look's width × height, icon and label), never a circle (icons-only rings too). Click edits; right-click is `pillMenu`; it leans (`elastic`), drags (`pointerDrag`, `{id, tap: true}`). Never in the real ring. Hidden on a sub ring with `tap: 'ring'` and no key or gesture of its own.
- With no tap pill (`tap: 'ring'`) label and a small `+` are one glass pill (the whole of it takes a dropped pill): click lists **Open the ring**, every non-folder pill (`folderPill`: a tap ignores them; a tap-only one reads "(not in the ring)") and **New tap action…** (`openShelf({tap: true})`: title **Quick tap**). `setTap` writes `rg.tap`.
- Dragged over (`.over`) or list open (`.picked`): `--sel`, `--line-hi` rim, no accent.
- A ring pill or card dropped on the slot becomes the tap (`makeTapPill`: `rg.tap = id; slot = ""`; a card via `addFromRecipe(..., null)` with `S.addTap`). The tap pill dragged onto the ring goes in (`tapIntoRing`).
- A new tap (`setTap`, `makeTapPill`, a new tap pill) never strands the old one: if it was only the tap (no slot, no shortcut) `retireTap` puts it into the ring (a dragged ring pill's place, traded; else the end) with a toast; Undo and Discard take it back. A full ring refuses it (`tapStuck`, `tapFull`).

### The Add pill tab (`paintAdd`)
- Top: the `.pane-tabs` control (`segmented`, `.seg.fill`: **Add pill** | **Edit ring**). While Replace / the quick tap's list shows, `.pane-head` (back chevron, title) replaces the tabs; Back or Escape returns (`closeShelf`).
- Then a search (`.search`, 36 px) and one list (`.sh-list`): **Library** (`libCards`: not while replacing or picking the quick tap), **Basics** (`BASICS`: Ask AI, Rewrite, Open a website, Run a program, Press keys, Record and replay, Find files, Media, **Ring**, **Bookmarks**: a click asks Browser and Folder in a modal, [bookmarks](bookmarks.md), **Clipboard**) and **Ready-made** (`READY`), each a two-column grid of picker tiles (`.scard` > `.sc-main`, design-core's picker tile: recipe icon, title, a long name leading the tooltip).
  - A card is a draggable button (Enter adds).
- Under the search, **All** | **AI** | **No AI** (`segmented`, `.sh-ai`, `SHELF.ai`) filters every group: a card uses AI when its build has an Ask AI step (`recipeAi` / `stepsAi` in `steps.js`, `cardAi`). Typing a search sets All.
- The list is the pane's one scroller. A search lists all matches. Pinned `.btn`s: **Paste** (`pasteDialog`) and **Blank** (`addFromRecipe(blank, …, open = true)`); neither shows while replacing. No match: "No action like that."
- Cards come from `RECIPES`; `RECIPE_CARD` gives each `lib` (Iconoir name) and `short`. **Translate** and **Google Translate** target English. `next`, `prev`, `volup`, `voldown` and `last` stay in `RECIPES` but aren't cards (**Media** adds `playpause`). **Chat panel** (`chat_panel`) toggles it. `open: true` recipes (Rewrite, Open app or focus it, Blank) open their editor once added.
- `READY`: 78 cards in groups; `READY_TITLE` overrides a title. `hold` holds and pastes in one pill: a kept value reads as unknown in a pill without its Set. A yes/no Input shows no question: a confirmation is a Pick one with worded choices. Tests: `settings-ring`; Rust `clean_up_recipes`.
- `addFromRecipe(r, rg, at = Infinity, option, open)`: builds the pill (`r.build(ringKind(rg), firstModelId(), option, rg)`; `ringKind`: `empty` if all rules are `nothing`, else `selection`), `normPill`s it with the recipe's icon (`recipeIcon`: `"auto"` only for `auto: true`): Replace → the old pill's `slot` and `tap`.
  - `at == null` or `S.addTap` → tap-only (the tap when `addTap`); else `insertPill(rg, p, at)`. A full ring refuses first (`ringFull`); a Basics or Ready-made card click (not Ring or Blank) asks to save it to the library (`offerLibrary`). A toast "Added …" has **Edit**; a recipe's `open` opens the editor instead.
- **Ring** card (recipe `folder`, `hidden: true`): a drag drops an empty `subRing(rg)`: **Ring** (**Ring 2**… when taken), no rules, the parent's look, sound, cursor and pick (`newRingStyle(from)`), and the pill `{label: <ring name>, steps: [{type: "ring", ring: <id>}]}`, icon Auto (`AUTO_ICONS.ring`). Click, Enter or right-click lists (`subRingList`): Empty, copies, links (`canLink`: no loops), library rings (`subRecipe(src, link)`). Toast: **Open its ring**.
- One name (sub rings only): `renameRing` (Edit ring's Name) renames the sub ring's folder pills (all with one opener; with several, those named as it was or unnamed); the pill editor's Name renames the sub ring `ownSub` gives (its only opener; not an empty name or the builder's draft); a nameless folder pill shows its ring's name (`pillName`). `openRing` and From's `openOpener` between a ring and its sub ring (`ringKin`) don't ask (`ringLeave`); `syncPlaces` keeps the edits.

### The library (`pills.js`)
- `S.settings.library` `{pills, rings}` (`state.js` `normLibrary`): pills and rings out of every ring, saved at once (held only in a pill's editor on Shortcuts). `libItem`: a new id, no `slot` or shortcuts.
- In (one card per pill; an identical one, `libKey`, isn't added twice): **Save to library** (`libraryAdd`), **Move to library** (`moveToLibrary`: out of its ring, not deleted; never a ring pill; toast Undo puts it back), a ring's **Library** row in Edit ring (`ringToLibrary`: `copyRing` plus its rules).
- Out: the shelf's Library cards (`libCard`).
  - A pill card adds a whole copy (`libRecipe`), a ring card brings a copy back as its own ring, rules before the catch-alls (none: a `contains` rule), saved at once (`ringFromLibrary`); dragged into the ring, a sub ring copy (`subRecipe`).
  - Right-click: **Key…** on a pill (`libraryKey`: a modal, `shortcutControl` `keysOnly`; full editor: Shortcuts; a ring copy has no key: `recipePill`), **Remove from library** (`libraryRemove`, toast Undo). A library ring's folder pills keep their sub rings.
### Edit ring tab (`paintLook`)
The shown ring's own `look`, `sound`, `hideCursor`, `pick` (pane `.insp` > `.lk`; `ringPane` guarantees they exist). Order:
1. **Layout** — choice cards, two rows of three (`radios`, `.lk-forms`, `.mode-card`) for `FORMATIONS` (`circle`, `row`, `column`, `hexagon`, `square`, `sphere`) with an SVG drawing (`ringArt`, `sphereArt`): 10 pills by `ringLayout` (a grid: its first ring and some of the next), round when icons only or `ROUND_LAYOUTS`, centred to fit (`artCentre`). One whose cap (`formCap`) is below the ring's pill count is `aria-disabled`, tooltip "Holds up to N pills".
2. **Icons only** — switch (`rg.iconsOnly`). Row, Hexagon and Square (`ROUND_LAYOUTS`) round the pills themselves (`ringIconsOnly`, core `round_formation`; no icon keeps the label) and never write it. On those and Sphere it shows on, disabled (`syncOnly`); Circle and Column show the ring's choice (none: labels).
3. **Position** — Row, Column, Square only (`FIXED_LAYOUTS` = `pure::fixed_spot`): Cursor | Fixed (`look.position` `"fixed"`, else absent). Fixed adds **Pick on screen…** (`placeStart`, `PLACE`): op `ringPlace {id, ring, pills}` (as edited, `ringOrder`); **Done** (focused) / **Cancel** / Escape / leaving the row post `ringPlaceEnd {id, save}`. `ringPlaced {id, spot}` sets `look.spot` (`normSpot`: 0–1, 4 decimals); `ringPlaceCancelled` nothing. Cursor or another layout keeps the spot; a new ring starts at Cursor (`newRingStyle`).
4. **Open/close animation** — hidden for Sphere. A stage (`motionStage`, `.lk-anim`: 6 `.rpill` in the ring's look, `ringGlass`, posed by `mPose`, a port of `pure.rs`/`app.rs` motion) and a Replay `icon-btn`. Plays once (open, `M_HOLD` 650 ms, close, `M_FADE` 280 ms) on first show, a chip picked, hovered or focused, Replay or Duration let go, not a ring switch; at rest no frames; `#still=1` stops it; `calm()`: a fade (`Motion::Still`). Then chips (`.chip-grid.lk-motion`, `MOTIONS`: `today` = **Fade**, `spring`, `liquid`, `frost`, `orbit`) and **Duration** (`look.ms`).
5. **Pills** (Width `look.w`, Height `look.h`; round pills (Icons only, `ROUND_LAYOUTS`): one **Size** slider, `look.h` as `iconD`, `syncRound`) and **Spacing**: **Between pills**: `look.middle` (Snug / Medium / Roomy) on Circle, a `look.gap` slider on `GAP_LAYOUTS` (they hide From the centre) (`look.distance`, circle and sphere only: `ringSpread` = `RingLook::spread`; Row or Column zeroes it).
  - Actions ends with **Hover border** (`look.hoverEdge`, 1–4 in halves), switches **Background**, **Show name on hover** (`look.iconBg`, `look.hoverName`; round), **Magnetic pills** / **icons** (`look.magnet` / `magnetIcons`; `lookSwitch`; Reset sets); not on Sphere. `LOOK_LIMITS` = `RingLook::parse`.
6. **Picking** (`pickSection`) — sub ring: **Sub ring opening** Hover / Release, with Hover **Hover time**; every ring: **Pick by dragging past** (**Distance**, 40 = `PICK_PAST_ON`); sub ring: **Open beside** (`pick.beside`, absent on; off and disabled if the first parent is a Sphere), **Swipe back**, **Back arrow**, **Back from the middle** (native-ui). Sphere hides Past and those four, Release without past Beside, Swipe, Arrow; the middle needs Hover. None on a plain Sphere.
7. **Sound** (`soundPicker`) — **Off** and the six sounds (`RING_SOUNDS` = `pure::RING_SOUNDS`) as chips, then `.lk-vol`: Volume 0–100 % and a ▶ `icon-btn` (disabled while Off) posting `{op: "soundPlay", sound, volume}`; switches **On open**, **On choose** (`sound.open` / `choose`; turned on, played once).
8. **Cursor** — **Hide while a ring is open**.
9. **Reset** (`.lk-foot`): sizes, spacing, hover to defaults; keeps the rest (Position too).
- The ring wears its look (Edit ring's **Look**, `lookPicker`; a pill's own: settings-and-store Named looks). A slider moves the ring's pills in place (`reflowRing`).
- Saved fields and ranges: native-ui, settings-and-store; `normRing` / `store.rs` fill gaps except `pick.beside`.

### Dragging a pill
- Sources: a ring pill (`ringPill`), the tap pill (`tapSlot`), an Add pill card (`shelfCard`; not in Replace / the quick tap's list), a library card, a nav ring (`navDrag`). `pointerDrag(el, what)` arms a press; after `DRAG.start` = 6 px of movement `dragBegin` starts (eats the next click, 80 ms). `what()` returns `{id}`, `{id, tap: true}` or `{recipe: {r, opt}}` (a nav ring's also `ask`).
- The float: a real pill (`.rpill.hot.float` on the body, `--pop-shadow`) at stage scale × `DRAG.lift` 1.04, reaching the pointer in `DRAG.morph` 180 ms.
- Aim (`dragAim`, every frame): over the tap slot (hysteresis 12 px) → mode `tap`; over the stage → mode `ring`, `idx` = `dropIndex(at, spots, cur)`: the spot whose centre is nearest the pointer (stage px) (`spots`: the ring's `ringLayout` for a ring pill, of N + 1 for a card or the tap; a sphere's `sphereSpots`); the current spot stays until another is nearer by `DRAG.hold` (.2 gap). Elsewhere → `out`.
- `dragPlan`: a carried ring pill leaves its place empty; over another pill it swaps: that one glides round to the carried pill's place (layout of the swapped widths), the rest stay; over its own place or off the ring all stay. A card or the tap pill over the ring: the others take the layout for N + 1 widths with a gap at `idx`; off it, the N layout. A card over a full ring shakes it.
- Gliding (`ARC`): a pill's angle round the centre and its distance over the circle's track (`arcAsp` / `arcTrack`) are two critically damped springs on its `translate`, settled in `--glide` 500 ms, the short way; a line or grid springs x and y. A repaint hands a running glide on (`arcGlide`).
- Drop (`dragDrop`): on the ring the change is made at the release (`dragInsert`: `swapPills` / `addFromRecipe(…, idx)` / `tapIntoRing`).
  - The float flies into the gap while the real pill waits there hidden (`dragHandover`, `dragLanded`): round the centre (`flyArc`; x and y on a line), two springs (`SETTLE`); going home likewise. Tap slot: `dragTap` (`DRAG.fly`). Full ring: `ringFull()`, home. Escape: `dragHome`.
  - With `ask` (a nav ring), `dragAsk` first: the float waits under the menu (Copy here / Link here); a pick runs `dragPut`.
- Watched until pointerup or cancel, blur, lost capture, no button down, or Escape. `calm()`: `CALM_PACE` 1.6× sooner, no hover lean. `#still=1`: no glide or flight.

### Order helpers (`insertPill` is the only one that names a slot)
`ringOrder(rg)`: slotted pills in `CLOCKWISE` order. `insertPill(rg, pill, index = Infinity)`: data only, gives the k-th pill the k-th slot name; past the cap: false after `ringFull` (shake, toast). `movePillTo(rg, id, index)` moves a pill (ring or tap-only) there; `swapPills(rg, a, b)` trades two ring pills (two `insertPill`s); both save, repaint. 

These, `makeTapPill` and `tapIntoRing` begin with `undoBreak()`. Other `slot` writes: `''` in `makeTapPill`, **Take out of the ring**, `duplicatePill`, a deleted pill's Undo; Replace copies; `normRing` sets them. **Take out of the ring** and **Only the icon**: pill-editor.

### Remove, Replace, paste
- **Replace…** (pill menu): the Add pill list, title **Replace**; a card swaps it in place (`slot`, quick tap kept). A folder pill's `ownSub` goes too, as in Remove: empty along, else asked (**Keep the ring** / **Replace both**, `subGo`).
- **Remove** (`removePill`): confirm, `deletePill`, toast with **Undo**. A folder pill whose sub ring nothing else opens (`ownSub`) goes along (with pills: **Keep the ring** / **Remove both**).
- **Paste…** / **Paste**: `pasteDialog`: a pill (rings-and-pills → Sharing a pill as text); a ring (even broken) is refused, naming New ring.

### Sharing a ring as text
- Copy: `copyRingText` → `ringShareText(g)` (`tests/fixtures/shared-ring.json`; limit `RING_SHARE_MAX`). `name` loses key shapes (`note`). Pills (`sharePill`) in ring order, a tap-only tap last, `tap` an index; key-only pills stay out (`note`). A `ring` step names a sub ring's `ref` (gone ring: `""`; a loop: nothing copied). `opens`: its rules that `canMatch`, as `saveRule` less `id`, `ring`, `model`, a monitor or area `at`. No `look.position`, `spot`.
- Paste: New ring's **Paste** tab: `pasteField`; **Add ring** (off while blank): `readPaste(text, 'ring')`, `reviewPaste`, `addSharedRing`.
  - A pill: refused, naming Add pill. `readSharedRing` (no `rondellRing`: null) changes nothing; checks depth (`SHARE_DEPTH`), `parseShare`, size, version, shape (`oddSteps`), refs, `opens` (`OPENS_MAX`, known `when` and `kind`, `EXE_NAME`, `normSites`; old `opensIn`: one `any` rule), sub rings (`SUB_RINGS_MAX`), caps, on what it reaches. Over the cap with a `tap`: that pill leaves the ring (N120).
- `addSharedRing`: rings land off, free names (`copyName`, any case); rules (`sharedRule`) in order at `catchAllAt`, none: an empty `contains`; saved, shown (`showRing`), toast. Review: `ringRiskNotes` (`keptSteps`), `opensLines`.

### Icon picker (`openIconPicker(cur, onPick)`)
A wide modal: tiles **Auto**, **None**, every `LOGO_NAMES` logo, a **Library** / **Your icons** `segmented`, a search (names, old Lucide names). No search: `ICON_POPULAR`; a search: `window.ICONS` matches, at most `ICON_PAGE` = 240. Your icons: uploads, an **Upload** tile, a round × on hover (`.icon-btn.round`, `deleteIcon`: confirm; its pills return to Auto). Stored: rings-and-pills → User icons.

### Undo
The ring holds its edits until left (Save / Don't save / Cancel) or saved with **Discard** / **Save** (`saveBar`): settings-window → Places. `touch()` calls `undoMark()`; `undoBreak()` gives add, move, remove, replace, fill and a saved, left pill editor their own Undos. Ctrl+Z and the ring's Undo (`.undo-b`, canvas foot left; over the quick tap's row on a canvas 860 px wide or less) call `undo()` (settings-window → Undo).

## Rules
- **N26** Only `insertPill` gives a pill a slot name; other code only clears `slot` or copies a replaced pill's. Loading fills a missing or unknown one (first free, `store.rs` `ring_slots`, `normRing`); `""` stays tap only. `insertPill` renames the ring's pills so the k-th gets `CLOCKWISE[k]`; callers `undoBreak()` first, then `touch()`.
- `ringLayout` in `rings.js` must lay out exactly as `pure::ring_layout`. Change both and `tests/fixtures/ring-layout.txt`; `settings-ring-layout.test.js` and a `pure.rs` test read it.
- **T15** A drop changes the data first, then flies the float. Never defer `dragInsert` to the landing: a repaint in flight would lose it; the `arcGlide` handover keeps the others from jumping.
- **T16** Read a ring's look through `ringLook()` or `ringPane`, never `S.settings.ringLook`. `ringPane(rg)` copies the globals into a ring that lacks them; via the global an edit lands on every ring.
- **N120** A pasted ring and its sub rings are `off: true` with no key or gesture; a quick tap opens it (`tap: 'ring'`); no rule, key, link or command reaches them until Active, which wakes rule-less sub rings (`wakeSubs`). A `ring` step to a ref not in the file is dropped, a loop refused.
- **P2** Dragging moves only transforms and opacity, from `requestAnimationFrame` loops that stop when still, with no layout reads; `ring-drag-glide.test.js` samples every frame for jumps.

Other constraints:
- A ring holds its formation's cap (`RING_CAPS`: Hexagon 36, Square 48, else 10; `ringMax(rg)`; 48 `CLOCKWISE` names; fixture `ring-caps.json` = pure.rs): `insertPill` refuses more, `addFromRecipe` before building (no orphan sub ring). Loading: a slot past the cap goes to a free one, else tap only. Look: Global is glass only (`lookId`), `ringLook` a new ring's template: nothing shrinks a ring.
- No pill is left out of reach (no slot, not the tap, no shortcut). A new pill on a full ring (builder Apply, Paste, Duplicate, a card click) gets `offerLibrary` (**Save to library** → `libraryAdd(p, note)`, or Cancel); Undo of a delete on a full ring waits in a toast for room; of Move to library, leaves it; **Take out of the ring** shows only while a shortcut or the tap reaches the pill; loading moves a full ring's stray non-folder pill to the library (`normalize`), never a folder pill alone.
- `iconsOnly` on `ROUND_LAYOUTS` or Sphere shows locked on, the saved value kept: a layout change never writes or clears `rg.iconsOnly`; read roundness through `ringIconsOnly` (pills: `onlyIcon`).

## The light build
`src/light/rings.rs` and `ui/light/rings.slint` are its Rings page and pill editor in one native page: the ring's picture (`pure::ring_layout`), name, on/off, keys, quick tap, rules, and a pill's name, icon, colour, key and actions (`light/steps.rs`).
- It edits the saved JSON in place through `settings::save`, so what it doesn't show stays: a ring's look, sound and gesture, a pill's `showIf`, `apps`, `iconColor` and `dial`, an action's unknown fields.
- A rule with a place of the cursor, a Jev question, an unknown `when` or a word with a comma reads **Custom rule** and can only be removed.
- A pill dropped on another trades places with it: only their two `slot`s change.
- One Undo, after a deletion, until the rings or rules change again.
- Not in it: Edit ring (look, sound, picking), gestures, sharing, the builder, saving to the library, Try it.

## Related
- [rings-and-pills](rings-and-pills.md)
- [pill-editor](pill-editor.md)
- [pill-builder-agent](pill-builder-agent.md)
- [native-ui](native-ui.md)
- [settings-window](settings-window.md)
- [design-core](design-core.md)
