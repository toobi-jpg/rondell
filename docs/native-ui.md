# Native UI

What Rondell draws on the UI thread: the ring, prompt bar, status pill, volume overlay. `App` owns them; glass is Composition shapes, text and icons one transparent Slint window above.

## Key files
- `app.rs` — `App` (`show_ring`, `hover_tick`, `elastic_tick`, `sphere_tick`, `close_ring`, `choose`, `open_bar`, `fit_bar`, `status_pill`, `ask`, `volume`), `Msg`, `post`, `with`
- `ui/overlay.slint` — `Overlay`: `Pill`, `Chip`, `FileRow`, `PillLabel` (status pill), `VolumeLook`, the bar, its mic, `PopMenu` and `MenuRow`, Find files and Continue rows; text and controls only
- `comp.rs` — `Comp` (compositor, host `hwnd`), `Shape` (one glass surface), `Ghosts`, `R`; animations run on the compositor
- `win.rs` — Win32 helpers: monitors (`cursor_monitor`), `place`, `to_top`, `set_click_through`, `transparent_accent`, `hide_cursor` / `restore_cursors`, `watch_foreground`, `is_own`
- `sound.rs` — hover, event, tick sounds (`of`, `event`, `play`, `warm`); WAVs: `assets/sounds/`
- `pure.rs` — `RingLook`, `ring_layout`, `ring_line`, `RingPicker`, `back_slot`, `swipe_way`, `Motion`, `ring_open*`, `ELASTIC`, `Theme` / `THEMES` / `Glass` / `Surface`, `SphereCtl`, `sphere_*`, `disc_pose`, `ring_jump`
- `look.rs` — RustyFiles' look (below): `Look`, `sync`, `paint`, `css`, `zoom`
- `attach.rs` — bar files (Attachments)
- `core/rings.rs` — `ring_command` (the JSON `show_ring` reads), `pill_color`; `tests/fixtures/ring-layout.txt`, `sphere-rest.txt`

## How it works

### Windows, surfaces, ticking
- Two windows: the host (`Comp::new`, `WS_EX_NOREDIRECTIONBITMAP`, DWM backdrop, no corners/border) and the Slint `Overlay` it owns, on top (`attach_overlay`: `WS_EX_NOACTIVATE`, `transparent_accent`). Both cover the cursor monitor's work area (`move_to_monitor`); hidden 25 s (`SHRINK_IDLE`), the overlay shrinks to 1 px; a ring press's key-down grows it back (`App::prepare`).
- `Msg` (`app::post`): Slint callbacks, page messages, `Thumb`, `Picked`, `Foreground`, `Event(UiEvent)`, `Core(CoreMsg)`, `Call(closure)` (`app::with`). `App::command(json)` takes the core's UI commands (`ring`, `release`, `dismiss`, `hud`, `answer`, `find*`…). Direct: `hud`, `ask`, `volume`, `set_theme`.
- `App` works in device px (`scale` = DPI / 96; `px`, `to_logical`), Slint in logical px. `drain` logs a panicking message; nothing re-enters a borrowed `App`.
- The overlay is click-through unless a ring, bar, asking status or recording is up; `set_region` then limits clicks to the pills' rects (the parents' too; grown by `ELASTIC.lean · (1 + label)`), bar, status and volume (`update_region`; sets `hook::ring_open`; T50). Slint hits a press where it last saw a move: clicks begun under a still pointer send one (`pointer_news`).
- `reschedule` (each message, tick): `pure::FAST` (8 ms) while a ring, Liquid reach or moving bar (`pure::bar_moving`) is up, else next deadline. Rests at `CALM_TICKS` still ticks (cursor, `Ring::still`; messages keep the count): ≤ `REST` 250 ms till the hook's move (`app::moved`, no rest: `cursor_rests`), then FAST. `elastic_tick` sets only changed rows.
- Hidden, the overlay (`overlay_tick`) and header (`hide_header`) keep an empty region (T48), no `animation-tick()`; `let_go_foreground` returns the keyboard. Ring on another monitor: `clear_all`.
- `ensure_visible` lifts the glass, then the overlay, over every topmost window on each ring, bar, status or panel click; a panel's page and header only as it opens (`Panel::place`).
- `Comp::shape(r, max_radius, Surface, scale)` → a `Shape` at opacity 0 (`shape_wearing`: in a named look, dressed once). Animations: `rect` (ease), `grow`, `opacity`, `scale`, `tint`, `edge`, `edge_width`, `bare` / `dim` (the `lean` container's opacity), `spring`, `fall`, `frames`, `draw_disc`, `lean`, `outline`, `disc`, `ghosts*`. Corner radius `min(height / 2, max_radius)`.
- Layers (`shape_in`): visual > `lean` container > shadow under the clipped body (backdrop, tint, sheen, border, rim). Backdrop, tint and outline reach `STRETCH_ROOM` (16 px) past the shape (stretch stays glass). `set_kind` glides the tint to another kind; `restyle` re-dresses a shown shape.
- Slint's CPU renderer can't skew or round-clip: sphere icons stay upright (sized by `facing`), thumbnails corner-cut at decode, `VolumeLook` clips by rectangles.

### Settings read by the overlay (all in `Rondell.defaults.json`)
| Field | Meaning |
| :--- | :--- |
| `rings[].look`/`ringLook` | `formation` (`circle`/`row`/`column`/`hexagon`/`square`/`sphere`), `motion` (`today`/`spring`/`liquid`/`frost`/`orbit`), `ms` 100–1500 (740), `w` 100–220 (150), `h` 30–56 (40), `gap` 4–40 (12), `distance` 0–120 (0), `middle` `roomy`/`medium`/`snug`, `magnet`, `iconBg`, `hoverName` (true), `magnetIcons` (false), `hoverEdge` 1–4 (1) |
| `rings[].sound` / `ringSound` | `{sound, volume, open, choose}`: `off` or `pure::RING_SOUNDS`, 0–100 (default `clink` 50) |
| `rings[].hideCursor` / `hideCursor` | missing = off; the ring's value wins |
| `rings[].pick` / `ringPick` | `sub` `hover` / `release`, `hoverMs` 100–1500 step 50 (300), `past` 0 or 10–150 px (0), `backSwipe` (true), `backArrow`, `backCentre` (false) |
| `theme` | `name` (`clear` default, `acrylic`, `liquid`, `flat`) and values per theme, clamped to `THEMES`; `pillColor`, `hoverColor` |
| `pillColors`, a pill's `color` | hover tint (defaults: [design-core](design-core.md)); `rings::pill_color` resolves, a pill's `#rrggbb` wins |
| `iconsOnly` (ring) | round icon-only pills; Row, Hexagon, Square, Sphere always are |
| `media.volumeLook` / `volumeSound` | the volume overlay: [media](media.md) |
- `rings::ring_command` builds the `ring` command: `look`, `sound`, `pick` are the ring's own, else the global template (gaps and old looks: `store.rs` `normalize`, [settings-and-store](settings-and-store.md); unknown formation → Circle, motion → Spring).

### The ring (`App::show_ring`)
- Input: the `ring` command (items, `look`, `sound`, `pick`, `hideCursor`, `holdMs`, `at`, `nav`, `spot`, `place`). `nav`: `in` a held sub ring beside its parent (Beside) or in its place, `back` the parent again (`trail`), `swap` redraws it for late text (open progress, hover, sphere turn kept), `page` a bookmarks page (anew, `RingPicker::paged`).
- Layout (`pure::ring_layout`, circle `ring_circle`): every pill's inner edge on one round middle, neighbours an even gap apart (each bisected to the first angle `gap` clear of the last), clockwise from the top; 2, 6 and 10: a pair either side of the top, else one on it.
  - The middle is `TAP_R` (34) + `gap` at least and, from 5 pills, half a pill's width plus half its height (2–4 ramp up to it) × `middle` (Roomy 1, Medium 2/3, Snug 0); it grows only if the even gap is under `gap`. `distance` pushes a circle's and sphere's pills outward (`RingLook::spread`).
- `ring_line`: Row (only all icon-only, else Circle) and Column: one line through the centre in ring order (`line_layout`), the cursor on the middle pill or gap. `ring_grid` (same rule to 10 pills, past it always): Hexagon / Square cells round an empty middle cell, the widest pill + `gap` apart, 6 + 12 + 18 / 8 + 16 + 24 (`ring_max` 36 / 48), ring by ring clockwise from the top. Icon-only pills are circles `icon_d()` = `round(h · 1.15)`, icon `round(icon_d · 0.4075)`.
- Placement: the ring's box is clamped into the work area (`MARGIN` 12). Moved, the cursor moves as much (`win::set_cursor`) once the press is a hold (`holdMs`); till then `Ring::jump` shows the picker the moved cursor (`pure::ring_jump`). Pick and lean measure from there. Each pill: a `Shape` (`Surface::Pill`), a Slint `Pill` row (label, icon, fade, dx/dy), an `Item` (rect, colours `hot`/`deep`/`rest`/`edge`, springs).
  - Icon (`Look::of`): `iconMem` (`attach::mem_icon`, [clipboard](clipboard.md)), logo, brand (filled), library (stroked), `iconFile` PNG, else `initial` (a letter, `Ink.s3` tile); `iconColor` inks it. `Pill.pinned`: pin badge. Long names end in "…" (`Pill.elide`: 16 px in from each end, only in a row with a name, so an icon alone stays centred); right-to-left ones (`Pill.rtl`) on the left (Slint elides only right; `label_shots`).
- Fixed spot (`look.position`; `rings::with_spot` in `run_ring`, `open_folder_ring`; `pure::fixed_spot`: Row, Column, Square): at `spot` × work area (`spot_box`); cursor stays (swap, back too), shown; `RingPicker::pointed`; a release on nothing keeps it (`release_keeps`).
- Pick on screen (op `ringPlace`, [settings-window](settings-window.md)): `place_open` shows the page's ring (`rings::place_command`) at its spot on Settings' monitor, inert; `place_tick` drags it by a pill (`shift_ring`); `place_end` (`spot_of`); Esc, click outside, new ring, Settings closed: `place_gone`.
- Pick: `RingPicker`, each tick. Held: the pill under the pointer, else `pie_pick` past a 26 px dead zone; a line: the nearest along it; a grid (`on_grid`): the nearest centre.
  - Tapped (`Ring::tap`, `set_free()`): the pill under the cursor; only `past` acts: it picks once the pointer is that far past the pill's edge (a line: out of its box; a grid: no pill beyond, `ahead`); a folder opens its sub ring after `hoverMs` (tint `DWELL_TINT`) or, dragged past, where crossed. `pick.sub` `release`: only on release over the folder, then open for clicks; `hover` with `backCentre` (a sphere always): resting mid `hoverMs` goes back.
  - `pick_act` emits `UiEvent::Choose`/`SubRing`; a `ring` command answers.
- Beside (`pure::beside`; `App::stash`, `restore`): nav `in` with the sub ring's `pick.beside` (`opens_beside`; absent: on; never under a Sphere) lays it by its parent's shape (`Ring.placed`): by a circle or grid a half circle out through the folder, pushed `gap` clear of every ring shown, else turned ±30/60/90°; by a row or column a line on `at`'s side (on it: below, right), else the other. Off, no room, a sphere: the swap.
  - The parent (`App.parents`) stays: glass and rows (inert) 0.5, folder lit; mid-open, glided to rest. It never moves the cursor, picks from `at` (`Ring.opened`) no further than the folder's centre (`beside_pick_at`); back (`backSwipe`/`backArrow`, no arrow; the middle's too): `with_beside`, over a parent pill but the folder, or `SWIPE_MARGIN` past the dead zone `-away`; `restore` undims (`back_again`). Line tags: far side (`NameTag.from`).
  - `beside_shots` pictures it.
- The swap's ways back (held sub rings that rest or drag past) run along `Ring::toward` (folder → parent centre). `pure::back_slot`: n + 1 places, one pill-sized centred on the parent (`ring_circle` `start`, N23; tie: clockwise; a line: past that end; a grid: the free cell nearest that way, one ring past its pills).
  - `pick.backSwipe`: `ring_layout` as Settings (N17); `with_swipe` hovers nothing on the way (toward the parent if 90°/(n + 1) is clear, else the nearest gap's middle, `swipe_way`; `SWIPE_CORE` 72 % of its room, ≤ 180°/(n + 1); a line: 45°, 4 px off its pills, else across) and goes back `SWIPE_MARGIN` 20 px past the dead zone.
  - After a Back (`came_back`): that folder is unlit and inert till left; swipe is off till a 150 ms pause or an exit outside the way.
- `pick.backArrow` fills it instead: `Ring::back`, an `Item` out last, its Pill row after the items' (Iconoir `undo`). Hovered as row `pills.len()` (`back_hot`); rest `hoverMs`, `past`, or with swipe out past it → `PickAct::Back`. Nothing held: release on it lit (`App::release_back`) or click → `UiEvent::RingBack` (`Core::ring_back`). The ignored `back_shots`, `grid_shots` write pictures to `RONDELL_SHOTS`.
  - Release (`release_hovered`, `release(code, keep)`): choose, keep as a tap ring or dismiss. `HOVER` = hovered index + 1.
- Hover: the old pill's tint and edge glide back (140 ms); the new one's tint to `hot` (`hot_tint`: 30 % of its colour, else `PRIMARY`, over `rest`), its edge that hue (alpha 0x73); `sound::play` once per pill. `hover_glass`: an icon-only pill (a round back arrow too; no sphere) with `look.iconBg` false (`Item.bare`) has no glass at rest (`Comp::bare`), faded in while hovered and on `choose`; `Item.edge_w` (1 + (`hoverEdge` − 1) × scale) widens its border (`Comp::edge_width`; `set_kind` resets).
- Name tag (`look.hoverName`, `Ring.tag`, `name_tag`; no sphere): a hovered icon-only pill's label on `Surface::Pill` glass (`TAG_*`: 28 tall, ≤ 240; Slint `tag-*`, no TouchArea) 8 px off its outer side or, taken, the first side clear of the others (`pure::name_tag`), faded 120 ms; in `update_region` while seen, never picked.
- `choose`: the others (and the parents) close in the ring's motion; the chosen shape `set_kind`s to `Panel` (with a prompt) in 220 ms, unstretched, unleaned, as the bar or status pill (a pill of media steps only, item `media`, fades out: its card shows); a bar already up is cancelled. An open ring keeps its theme (`set_theme` skips ring pills). `dismiss_ring` (parents too): Esc, click outside, `Msg::Foreground` (tap ring), wheel.
- A dial ([rings-and-pills](rings-and-pills.md); `Item.dial`, `Pill.dial` / `level` / `level-text`, `App::dial_level`): an accent fill 30 % (hot 42 %) under icon and text to the level (from the left on a long pill, the bottom on a round one), a 1.5 px 85 % line at its end short of the content (`band`, `hole`), the number after the name (t2, hot t1); hovered, on-accent ink over the fill (`PillContent` twice).
  - It moves with the label (120 ms; none if reduced). A sphere's disc and an icon-only dial: the fill only. `dial_shots` pictures them.

### Open and close motions (`look.motion`)
- Spring (default), Fade (`today`), Liquid, Frost, Orbit are `pure::ring_open` frames sampled every 16 ms into `Comp::frames`; labels follow via `Pill.fade`, `dx`, `dy` (`elastic_tick` till `Ring::open`). Lines, grids, the sphere stagger in ring order, others clockwise. On a line Fade, Spring, Liquid come out of the cursor, Frost is in place, Orbit swings like a turnstile (middle pill widens).
  - `look.ms` is the whole open: each real ms (open, close, label fade `ring-speed`) / `ring_speed(ms, ring_open_ms(motion, n))` (`at_speed`).
- Close (`close_ring`): Today `retire`s in place, Spring `draw_in` (`Comp::fall`, `RING_IN` 200 ms, last pill first), Liquid `liquid_close` + `reach_tick`, Frost fades in place (no blur from nothing), Orbit `orbit_close` (numbers: Look). The bar has its own spring and plain fade, not `look.ms` (Prompt bar).
- Reduced motion (`store::reduced_motion` = only `reduceMotion`, per `show_ring`; Slint `reduce-motion`): any ring is `Still` (`pure::ring_motion`): a fade in place (180 ms in, 160 out, not `look.ms`), no lean or stretch, a sphere unswung. The bar shows at its size, fading in; status pill, volume, song, `retire` only fade.

### Hover feel
- Elastic (`elastic_tick`, `pure::ELASTIC`): only the hovered pill reacts. `Spring2` `lean` moves its glass (`Comp::lean`); `pull` stretches the nearest edge (`Comp::outline`, 96-point `pure::stadium` in `Item.outline`) once open. Held 117 ms, damping 0.9; let go 350 ms, bounce 35 %. `look.magnet` (`Item.round`: `magnetIcons`) off: as `Still` (`pure::leans`). `sphere_tick`, `elastic_tick` skip still discs and settled pills; only a stretch allocates.
- Sound (`sound.rs`): `PlaySound` from memory on a `sound` worker, latest only; while a ring with one is up, silence fills the gaps (`warm`/`cool`, `pure::SoundPlan`). Samples scale by (v/100)² (`pure::wav_at`). `open`, `choose`: [rings-and-pills](rings-and-pills.md). Hide cursor: `win::hide_cursor(true)` swaps 16 system cursors for blank ones while `ring.hide && !ring.tap` (`reschedule`); `restore_cursors` reloads the scheme on exit, panic, `end_session`, startup.

### Sphere (`look.formation: "sphere"`)
- 32 even slots (`SPHERE_SLOTS`, `sphere_slots`), a disc on each: n pills on `sphere_assign(n)` (front at rest, apart, clockwise; n keeps n-1's), dashed ghosts on the rest (`Comp::ghosts`). Ignores `look.w/h/motion/ms/middle`, `pick.past`. Radius `SPHERE_R` 150 px a radian + `distance`; 1–10 pills (`ring_max`), icons only; moving toward a pill brings it to the front. At rest (`make_slots` `base`): a gap faces you, as many discs as fit, yaw then pitch so up stays up.
- `SphereCtl`: the pointer's offset from the press centre turns it (yaw 0.72°/px, pitch 0.55°/px past `SPHERE_DEAD` 10 px, to 185° / 80°; 26 px while it may be a tap), eased 70 ms; `hover_tick` runs `sphere_tick` (no lean or stretch). Under 40 px/s for 0.12 s it settles on one pill, chosen once (`sphere_rests_between_two_pills`), in 140 ms, out 40 ms, till the pointer moves 5 px. A flipped aim sign breaks silently (`sphere_aims_toward_the_pill`).
  - `sphere_pick`: the front-most visible pill outside the dead zone, kept till another is 4° nearer, never behind the outline; into `RingPicker::step_on`.
- `sphere_tick`: per slot `disc_pose` → `Comp::disc` (a 2D affine: clip, blur, border squash into an ellipse) and `Comp::ghost`; opacity 0 once a disc's centre is behind the outline (`SPHERE_RIM` = 1/camera). Depths re-sort only when they cross; moves under 0.1 px / 0.002 are skipped; a still ball returns early (`Sphere::still`). Clamp box: `SPHERE_EXTENT` 1.05 radii each way plus the caption.
- Open: discs on springs (380 ms / 0.6, from 55 %), pills 14 ms apart, ghosts 8.4 ms, 900 ms in all (`sphere_open_ms`), swinging in 0.9 rad. Close (`sphere_draw_in`, `Comp::draw_disc`): into the cursor over `RING_IN`, last first, 12 ms apart; unpicked, the selected disc swells `SPHERE_SWELL` 1.12 and leaves `SPHERE_LAST` 80 ms after the rest; a chosen one `unskew`s into the bar.
  - `sphere_caption`: the selected pill's icon and name, flat glass tinted as the disc, `CAPTION_GAP` 20 px under the ball, `CAPTION_PAD` 16 px, elided.
- A tapped sphere stays turned; `Sphere::under` hit-tests discs by affine (front wins). Settings draws the ball at rest (`sphereStage`, `sphereRest`), checked by `sphere-rest.txt` (`sphere_rest_matches_page`, `tests/settings-ring.test.js`).

### Prompt bar
- A chosen prompt pill's shape springs into the bar (`BAR_SPRING`, `BAR_W` × `BAR_H`: Look) at the pill's left, clamped into the work area; it takes the keyboard at once (`bar_takes_keys`; early keys land in it).
  - It closes when another window takes the foreground: at once, or as the primary button comes up if the bar takes files (`prompt_focus_tick`; released within `DROP_SLACK` 24 px it waits `DROP_WAIT` 400 ms for the drop, `away_until`), on a click outside if it never had the keyboard, or at its pill's hotkey (`close_bar_of`, no copy). `fold` fades in place, 100 ms.
- `fit_bar` (every tick): height = `max(text + 20, 40)` capped at 40 % of the work height, plus chips (`chips_h`) and the Find files list or Continue row (`find_h`); it grows down over 160 ms. Corners: `max_radius(BAR_H / 2)`.
- Enter submits (`UiEvent::Prompt`; the shape becomes the chat panel (`bar_to_panel`) or the busy status pill), Shift+Enter adds a line, Escape (`Msg::Cancel`) closes the mic's menu, then the Continue row, else cancels (`UiEvent::Cancel{bar}`: only this opening's runs and take) and `fold`s the bar. A hotkey held over the bar types nothing: `capture-key-pressed` drops its trigger key (`chord-key` → `hook::chord_text`).
- Attachments: picked (`attach::pick`), dropped or pasted (Ctrl+V: `from_clipboard`: copied files or a bitmap saved as `%TEMP%\Rondell paste <ms>.png`; `None` leaves text paste alone). `chip_layout`: 48 px thumbnails, 210 px file chips, 8 px gap; red for a file the pill's `Accept` refuses (`attach::problems`): nothing sends. Thumbnails (`attach::thumbnails`): WIC on a thread, `Msg::Thumb` each. Pasted PNGs go with their chip or the bar (`discard_paste`), sent ones a day on (`sweep_pastes`).
- Continue a recent conversation (the check, `CONT_PAUSE`, `CONT_HOLD`: [answer-history](answer-history.md)): the `continue` command sets `Cont::answer`; Enter by `pure::cont_enter` (Show / Continue / Wait / Send). Enter or a click continues (`ContGo`), Left sends as new (`ContNew`), Escape hides it till the text changes.
- Settings' Run on a `{prompt}` pill (op `promptBar` → `try-bar`, `try_open`): a bar at the cursor with the pill's hint (none: "Ask anything"), no files, nothing run; `drop_try` (`Prompt.try_id`) sends the page one `promptBarSent {text}` (Enter) or `promptBarCancelled` (Escape, focus loss, `choose`, `clear_all`, a ring or bar up, no shape); both return the keyboard to Settings.
- Bookmarks' Search ([bookmarks](bookmarks.md)): `field_open` puts the bar on its pill (`Prompt.bm`), its size and glass, no Send or mic.
- The bar's mic and its partials: [voice](voice.md) Bar mic (`Prompt.mic`, `paint_mic`'s `mic-*`).
- *Answer it* (a quick Ask AI) before the panel Ask AI step shows Jev's answer as a verdict pill with an `Enter` keycap (`jev_state` 1 checking, 2 answered; Enter runs the next steps).

### Status pill
- `status_pill(text, ms, [verdict, pct, tone])`: a `Surface::Pill` 10 px right of, 8 px above the cursor, resized to its text (`show_status_text`, 260 ms); long text wraps (`pure::status_box`): `BAR_W` (in the work area), ≤ 4 lines, rest elided, corners `PILL_H / 2`. Busy text (ends `…`/`...`) shows dots, hides after 60 s unless `core::running()` (checked every 5 s); a message after `store::notice_ms` (`hud` only).
  - While a ring is open it stands clear of its pills (`clear_of_ring`, `pure::clear_of`: over the ring, else under, right or left; one on screen steps aside as the ring opens): a message is never held back. A recording (`set_recording`) holds it and takes clicks; else clicks pass through.
- While a pill runs (`App::set_running`) a busy pill ends in a × (`STOP_W`; `UiEvent::StopRuns` stops all runs, as Esc): the overlay takes clicks only with the cursor on it (`on_stop`: `STOP_POLL` 30 ms while it moves, else `wake_on_move`); the hook's `Click` on it leaves the pill. `ask(text, id, wait)` before a pill sends files: Cancel and Send (`ASK_W`), takes clicks, not focus; a message or click cancels. Hidden, buttons' `hit` is off (`PillLabel.live`): faded, they'd get a ring's clicks.

### Themes and glass (`comp.rs`, `pure::Theme`)
- `App::set_theme` (`SettingsChanged`) calls `Comp::set_theme`; later shapes wear it; bar, status, volume, chat panel are `restyle`d at once. A ring or pill may wear a named look (`Comp::wear`; [settings-and-store](settings-and-store.md) Named looks). Surfaces: `Pill` (ring pills, status pill, volume), `Panel` (bar, Find files, chat panel), `LightPanel` (chat panel, light), `Note` (Panel, tint raised to `NOTE_LEVEL` over white, sheen ≤ `NOTE_SHEEN`; [notes](notes.md) Look).
- `Theme::glass(surface, scale)` → `Glass` (tint, `frost` (backdrop opacity, extra blur px), `sat`, border, rim, highlight, shadow). Clear (default): black at the tint % (light: `CLEAR_LIGHT`), host blur only. Acrylic: `#1E1D1C` (light `#F5F3EE`) at the tint %, host blur 30 px (`HOST_BLUR`; extra adds in quadrature), white border. Liquid: + rim light, sheen (170°), shadow. Flat: opaque `hsl(30 3% L)` (light `hsl(45 23% …)`), no backdrop.
  - `pill_color` (`theme.pillColor`, `theme_of`): a Pill's tint, inherited too (Flat: `hue_sat`). Bend: none. Shadow: blurred fill (σ 15), shape cut out; baked per size at rest (`Comp::bake`), live bent or resizing (`pure::shadow_way`). Cost of one layer: `RONDELL_GLASS_OFF` ([build-and-test](build-and-test.md)).
- No blur: `win::blur_off()` (`windows10`, `effects`; test build `RONDELL_NOBLUR=1|windows10`) makes every surface wear Flat with the user's values (`Theme::as_flat`, `with_flat`, `Comp::worn_as`); saved theme stays. Logs `glass: blur` / `glass: flat (<why>)`; `App::fresh_glass` re-checks (`refresh_blur`) on open and `Msg::ColorsChanged`, re-dresses, tells the page (`Settings::set_no_blur`).
- `THEMES` (= `rings.js`; key min–max (default), a repeat keeps its range; unknown: the first): Clear `tint` 0–100 (20), `pillTint` (55: white text stays readable over a white window), `blur` 30–60 (30) · Acrylic `tint` (70), `pillTint` (35), `blur` (30), `sat` 100–250 (110), `border` 0–40 (0) · Liquid `tint` 35, `pillTint` 30, `blur` 30, `sat` 171, `bend` 0–80 (30), `edge` 4–40 (16), `rim` 45, `highlight` 0–60 (18), `border` 5, `shadow` 0–60 (25) · Flat `light` 4–30 (10), `pillLight` 4–36 (15), `border` 0, `shadow` (30).
  - `pillTint` / `pillLight` (`PILL_KEYS`) style pill surfaces (`pillsInherit`: the panel's); text colours never change.
- Settings → Theme (`themePage`, `.th-card`): ring pills, bar, notes panel (`notesPanel`), chat panel on the photo desktop in a fixed `.tp-stage` (`ringGlass`, [design-core](design-core.md)). Inspector: Look's four cards (`THEME_ART`), theme sliders, **Pills** (Same as panels or `PILL_KEYS` sliders; Colour, Hover colour `colorSeg`s), **Reset**.
  - Without blur: Flat in use (`used()`; previews, the welcome desk too), glass cards disabled, a note; only a Flat click saves. `settings.css` `:root` keeps stock Acrylic's `--pill-*` / `--gl-*` for shelf and File search preview.

### RustyFiles' look (`look.rs`)
Only in the copy of [RustyFiles' store](rustyfiles.md), unless `rustyfilesLook` is off: Rondell wears that file manager's look and follows each change. Any other copy reads and watches nothing.
- File: `look::file`: `RUSTYFILES_LOOK` (store's copy and test builds only: an installed Rondell can inherit it), else `<root>\look.json`. Version 1, at most 64 KB; numbers clamped, unknown keys skipped. A missing or broken file changes nothing: the last look stays, or Rondell's own.
- `look::sync` (`App::set_theme`: at start, before a window shows, and on each save) reads it and starts or stops the worker `follow`. That waits on a change notification of the folder and a stop event, and sends `CoreMsg::Look` when the look differs. `App::relook` puts it on everything on screen; a held ring keeps its pills' own colours until it closes.
- Glass: `Look::theme` replaces settings `theme`. `Theme::base` (the window colour, light or dark) lies under every surface, a named look's too: the text on it is RustyFiles'. A light base has black edges and a light `NOTE_LEVEL` floor.

| Material | Worn as | Panel, pill tint | Blur, saturation |
| :--- | :--- | :--- | :--- |
| `solid`, theme `black` | Flat | opaque | none |
| `acrylic` | Acrylic | 70 %, 55 % | host, 110 % |
| `mica`, `mica_alt` | Acrylic | 85 %, 80 % | host, 110 % |
| `glass` | Liquid (rim, sheen, border, shadow) | 30 + tint / 2, 25 + tint / 2 | 30 + 0.3 × frost, 100 + 1.15 × saturation |

  - `refraction` is not drawn: Composition has no displacement.
- Native inks: `look::paint` sets `Ink` and `Type` on the `Overlay` and the `PanelHeader`, each with its own globals. A light look turns white alphas black. Rust takes `look::t1`, `t2`, `accent`; `look::mark` gives a white provider mark the text colour. A pill without AI hovers in the accent, as does a white model colour in a light look (`Look::hover_color`); other model colours stay.
- Text on the accent and the accent as text keep 4.5:1 for any accent (`on_accent`, `accent_ink`).
- Font: the file's when installed (`fonts::valid`), else Geist; `Type.k` is 0.96 for Geist, else 1, times the text size (87–125 %). Ring pills grow with a larger text, never shrink.
- Pages: every scheme serves `look.css` (`look::css`; empty without a look), the last sheet in each page's head. `Panel::relook` swaps it with no reload. Text size: page zoom with the window grown alike (`look::zoomed`, `Frame::set_zoom`); the chat panel by `--look-size`, times its own text size (`template.html` `--fs`); its `look` event refits the composer. A page's `screenX` stays in the screen's px under zoom, so a drag counts the monitor's scale alone (`Settings::drag`, `Frame::resized`).
- Settings' window is opaque in every material.
- Tests: `cargo test look::`, `tests/rustyfiles-look.test.js` (its sheets: `RONDELL_FIXTURES=1 cargo test page_tests`), `noblur_shots`.

## Look
Logical px unless noted. Nothing draws in the `TAP_R` circle around the cursor.

Slint colours come only from `Ink` in `ui/tokens.slint` (Rust: `pure::palette`; `tests/tokens-native.test.js` fails on a literal in `overlay.slint` or `app.rs`, `palette_matches_tokens` on drift). Dark, hex `#rrggbbaa`:
- Text: `t1` `#edebe7` (labels, names, status text), hot pill `#ffffff`, `t2` `#9b9995` (hint, meta, quiet glyphs, status dots), `t3` `#888683`.
- Accent `#eeeae3` (hover `#f7f4ee`, pressed `#dcd7cf`) with `on-accent` `#141311`: primary buttons, the busy line, volume and song fills, dial levels, text selection (28 %).
- White alphas: chips, icon tiles 8 %, chip rim 12 %, picked row, key caps, quiet "on", busy track 10 %, hovered row 6 %, button hover 14 %, pressed `#ffffff10`. Light panel header `#1b1a17` / `#5f5d59`.
- Chip error (prompt bar): fill `#e5484d33` (20 %), border `#e5484d99` (60 %), text `#ff9b9b`; remove button fill `#e5484d40`, glyph `#ffb4b4`.
- Bar mic: words not final `faded` `#ffffffa0`; no memory `warn` `#f0c987`, blocked `danger` `#f2998d`; menu `pop` `#232323` with a `sel` rim, hairline `s3`, `switch-off` `#ffffff29` (16 %).

| Thing | Value |
| :--- | :--- |
| Pill (default) | 150 × 40, gap 12, label 13 / 600, icon 16 beside a label; seed circle 40 (`PILL_H`, `pure::SEED`) |
| Spring | open 380 ms / 0.6 from the seed at 0.85, fade 120 ms, 20 ms apart clockwise from the top left; close 200 ms `fall`, 12 ms apart |
| Fade | open 300 ms ease from 0.9, fade 180 ms, 15 ms apart; close fade to 0.92 over 160 ms |
| Liquid | spring 420 ms / 0.6 from 0.9; trailing edge speed × distance × 14, width 60, stops at `LIQUID_PULL` 16; close 120 ms reach, 200 ms in |
| Frost | in place, 25 ms apart, from 0.96 over 320 ms; close 200 ms at once |
| Orbit | from 40° back and 55 % of its distance, spring 420 ms / 0.65, 20 ms apart; close swings 35°, in to 65 %, 220 ms, 10 ms apart |
| Labels | closing: fade first (140 ms); Fade in over 140 ms from 40 ms; Liquid from 120 ms; Frost rises 4 px |
| Elastic | lean `20 · tanh(0.15 d / 20)`, label 60 % further, stretch to 10, gaussian width 60; no scale |
| Compositor curves | as [design-core](design-core.md); `smooth` runs 460 ms on the panel header |
| Bar | 640 × 40, corners 20, text 14, 18 in; paperclip and send 32 bottom right, 4 apart (`RoundButton`: 18 glyph, 1.5 line) |
| Bar mic | wave 30 bars 2 wide, 2 apart, 2–22 tall (t2, newest 5 t1; silence 2 dots t3 at 70 %), 10 from the text, 6 from the paperclip; Stop a filled 10 square; loading dots 4, 4 apart, 6 after the text (t2 at 100 / 60 / 30 %); catching up a 6 t2 dot in a 14 white 8 % ring, pulsing (also with reduce-motion) |
| Mic menu | 288 wide, 6 off the bar, radius 12, 6 in; rows 34, radius 8, hover `sel`, 20 check column (16 check, 1.8 line), 13 / 500 t1; hairline 13 tall, 8 in; switch 38 × 22, knob 16 |
| Bar open / close | spring 420 ms / 0.62, content slides in from 10 right (300 ms ease) at 140 ms; close: `fold` |
| Continue row | bar grows 58 (`CONT_H`); row 8 in, radius 12, white 10 % (hover 14 %); 32 tile (white 8 %, radius 8) with `long-arrow-down-right` 16 t1; "Continue: title" 14 / 600 t1, the model 13 t2 (title elides first); keycaps (`Keycap`, also Jev's `Enter`) `Enter` Continue · `←` New (11.5 / 600 t1 on white 10 %, radius 6; words 12.5 t2, the dot t3) |
| Status pill | 40 (wrapped: 640 wide, ≤ 4 lines, corners 20); text 13 / 600 t1, dots t2; Cancel (white 10 %, hover 14 %, t1) and Send (accent, on-accent) 64 × 28, 6 apart and from the right edge, 12.5 / 600; × a quiet `RoundButton` 28 (xmark t2, hover t1 on white 14 %) 10 after the text, 6 from the right edge; in: 160 ms opacity, 260 ms scale 0.9 → 1 |
| Sphere | camera 4.2 radii; disc radius 0.46 of the nearest-neighbour angle; hot disc ×1.14, its icon ×1.35, icon 0.36 of the disc; glass dims to 72 % (ghost 35 %) toward the rim; ghost: dashed white 28 % hairline (4) over white 4 %; caption 13 / 600, 40 tall |

## Rules
- **N14** Touch `App` only on the UI thread: `app::post` and `app::with` are thread-local; other threads use `core::send`.
- **N15** A quick tap never moves the mouse: `ring_jump` waits for `holdMs` before `show_ring` moves it.
- **N16** Make glass only with `Comp::shape` in a `Surface` kind, so the theme and `restyle` reach it.
- **N106** Where Windows can't blur, every surface wears the Flat theme with the user's Flat values (`Theme::as_flat`), not the black host backdrop; the saved theme stays.
- **N17** Keep `pure.rs` and its `rings.js` / `look.js` twins equal: `THEMES`, `ring_layout` / `ringLayout` (`rings.js`), `sphere_slots` / `sphereRest` (`look.js`), `look_id` / `lookOf`, `name_tag` / `nameTagAt`, `fixed_spot` / `FIXED_LAYOUTS`. `tests/fixtures/` tie all but `THEMES` (keys, limits) and `FIXED_LAYOUTS`.
- **N137** Rust takes text and accent colours from `look.rs` (`t1`, `t2`, `accent`), never `pure::palette`, and a new `Ink` colour goes in `look.rs` `inks!`: else it stays dark in a light RustyFiles look.
- **T48** Never hide a Slint window with `win::show(h, false)`: without WM_PAINT its throttle wakes the UI thread every frame; keep it shown, region empty.
- **T50** The region clips Slint's partial presents, so a part new to it shows what was drawn there before (a closed ring's labels): `update_region` moves the empty `repaint-*` box over it (`pure::repaint_box`).
- **T10** A sphere's `Item::rect` must stay the ellipse's box (`sphere_tick`); the close, hit tests and `update_region` read it.
- **B3** `win::transparent_accent` calls undocumented `SetWindowCompositionAttribute`; `comp.rs`, `win::plain_frame` set DWM attributes 17, 33, 34 (Win 10 refuses).

## Related
- [design-core](design-core.md) tokens, components · [ring-editor](ring-editor.md) the controls · [rings-and-pills](rings-and-pills.md) items, tap pill, sub rings · [hotkeys-and-gestures](hotkeys-and-gestures.md) the hold · [media](media.md) · [find-files](find-files.md), [answer-history](answer-history.md), [answer-panel](answer-panel.md): the bar's rows, Continue, panel
