# Record and replay (`actions`)

The `actions` pill step, shown as **Record and replay**, replays clicks, typing, scrolling and (optionally) mouse movement recorded in any app. Rust is `core/actions.rs` (recorder and replayer, UI Automation via COM) with `core/hook.rs` (input), `core/engine/mod.rs` (the step, `run_before`) and `pure.rs` (tested logic). The editor is `actionsFields` in `steps.js`. Replay runs on the pill's worker, recording on its own job thread; neither on the UI thread or in the hook callback.

## Key files
- `core/actions.rs` — `record`, `recording`, `replay`, `dry_lines`, `stop`, `recording_on`; the gate (one recording or replay at a time)
- `core/engine/mod.rs` — `"actions"` case in `run_step` (dry: `dry_lines`; real: `replay`), `run_before`, `steps_before`
- `core/hook.rs` — recording and replay input modes (`watch`, `release_stuck`, `TAG`, `NUDGE`)
- `pure.rs` — `role_name`, `findable_role`, `path_likeness`, `list_level`, `focus_safe`, `typing_kept`, `simplify_path`, `TYPE_PAUSE`, `action_speed`, `replay_wait`
- `state.js` — `normAction`/`normActions`; `steps.js` — `actionsFields`, `actionsRecord`/`actionsDone`, `actionText`, `STEPS.actions`; `mock.js` — mock host ops
- `settings.rs` — `actionsRecord` (hides Settings, emits `UiEvent::ActionsRecord`), `actionsStop` (`core::actions::stop`), `actions_recorded`
- `agent.js` — `SPECS.actions` (no fields), `riskOf` tag
- `tests/actions.test.js` — agent spec, normalization, Record round trip, editor; Rust unit tests in `core/actions.rs`, `pure.rs`

## How it works

### Step JSON
```json
{ "type": "actions", "moves": false, "speed": 1, "actions": [] }
```
- `moves`: record and replay mouse movement (off: the pointer jumps to each click). `speed`: 0.5 / 1 / 2 / 4 (default 1) scales gaps and movement.
- `actions` in order. Each has `do` and `gap` (ms since the previous action, as recorded, 0–10000).

| `do` | Fields | Replay |
| :--- | :--- | :--- |
| `click` | `button` (`left`/`right`/`middle`), `count` (1/2), `mods` (any of `ctrl`, `alt`, `shift`, `win`, in that order; absent = none), `app` (lowercase exe), `win` (title at record time, display only), `at` ([x, y] in the window's client area, physical px at 96 DPI), `el`, `match`, `text` | Find the element, click the centre of its bounds with `mods` held. No `el`: click `at`. |
| `type` | `text` (the `keys` step's grammar, AHK v2 Send syntax), `app` | `capture::send_typing` to the app: a combo's letter or digit is its key (N124), a bare character stays text. |
| `scroll` | `delta` (wheel units, 120 = one notch, + = up or right), `horizontal` (true for a sideways wheel, else absent), `at`, `app` | Wheel at `at`, notch by notch. Notches in one window within 600 ms (`SCROLL_PAUSE`) are one scroll. |
| `move` | `path`: [[x, y, ms], …] client px, simplified (RDP, 2 px, `pure::simplify_path`); `app` (the next action's window) | Only when `moves`; along the path at the recorded pace / `speed`. |

- `el` is the UI Automation element under the pointer at button-down: `{role, name, id (AutomationId), cls (ClassName), path: [[role, index], …]}`.
  - `role` is the control type's name (`pure::role_name`); `path` runs from the top-level window (not included) down to the element through the ControlViewWalker; `index` is the position among siblings of the same role. A Text or Image inside a link, button or list item (up to 3 levels up) is recorded as that element.
  - A container (Window, Pane, Document, Group, Custom, List, Table, toolbar …: `pure::findable_role`) gets no `el` (its centre isn't where it was clicked): the click keeps only `at`.
- `match` (clicks with `el` only; absent = `exact`; the page writes only `first` / `contains`):
  - `exact`: the element with this role and name (and id when it has one; when that finds none, the same role and name without the id: web ids are made anew on each load), nearest to `path` (`pure::path_likeness`). With neither name nor id: the element `path` leads to. Not found within 10 s: falls back to `at`.
  - `first`: the first element of the same role in the element's list: of the ancestors `path` names (found again by role and index), the nearest with two or more children of the role its path continues with (`pure::list_level`; none: its parent). The name is ignored.
  - `contains`: the first element of this role whose name contains `text` (a template: `{selection}`, `{result}` … expanded with the pill's variables).
  - `first` and `contains` do not fall back to `at`: they fail with "Record and replay: couldn't find the first link" / "… the link containing "…"".

### Replay (`actions::replay`)
- Waits up to 10 s (`WAIT`, polled every 250 ms) for an action's window and element. Recorded `gap`s are kept only before actions that are not a click with `el`, divided by `speed`. `move` actions are skipped unless `moves`.
- One replay at a time and none while a recording runs (the hook's modes are global): "Record and replay: another one is running" / "… a recording is running". A replay among a recording's earlier steps isn't refused.
- Before each action the app's window must be in front. If another app is, it is brought forward once (`capture::force_foreground`). If the app had the front for the action before and lost it, replay stops with "Record and replay: <app> lost focus" (also while waiting, and right before a click). No window in 10 s: "Record and replay: <app> isn't open" / "… didn't come to the front".
- Stops at once on Esc (swallowed) or on input that is not Rondell's own (`hook::TAG` marks ours): a key or button down (not the repeat of a key held at the start), the wheel, or the pointer drifting more than 8 px (`hook::NUDGE`) from where the replay last put it (`hook::watch(true)`): "Record and replay: stopped". Esc held past the end reaches the app (never a stuck Esc). When the pill or a recording ends, a key left down that nobody holds is let go (`hook::release_stuck`).
- Input Rondell can't deliver fails with a message: the window's process is elevated and Rondell isn't → "Record and replay: <app> runs as administrator; Rondell can't click in it"; a process it can't query → "Record and replay: Rondell can't tell whether <app> takes its input"; `SendInput` took fewer events than sent → "Record and replay: Windows didn't take the input for <app>". A failure shows as the step's HUD line (`step_hud`) and ends the pill.
- Try it (`dry_lines`): one "Would click "Next" (link) in chrome.exe" / "Would type 6 keys in notepad.exe" note per action, joined with " · ".

### Recording
1. Record sends `{op: "actionsRecord", pill, step, moves}` (the page sends no `sample`; one given is the selection, else the clipboard's text). `pill` is the whole pill as the editor holds it (unsaved edits included, normalized as for `pillTry`): no store lookup. `step` is the step's path in `pill.steps` (`[i]`, or `[i, "yesSteps", j]` / `"noSteps"`, nested for lanes in lanes).
2. `settings.rs` hides Settings (`hide(true)`) and emits `UiEvent::ActionsRecord`; the core calls `engine::set_host` and `actions::record(req, settings)`. Refused: "Record and replay: another one is running" / "Already recording".
3. Getting ready: status pill "Getting ready · Esc to stop" while `engine::run_before(pill, path, settings, sample, cancel)` runs the steps before the recorded one for real with `sample` as the selection (null: the clipboard's text, as in Try it).
   - "Before" = the top-level steps before `step[0]`, plus for a step in a lane the owner (If / Jev, run without its lanes) and the lane's earlier steps. Any other step that stops ends the run; recording starts anyway. A step that breaks off, or a path not in `pill` ("That action isn't in the pill any more"), becomes the reply's `error`.
   - Esc (swallowed), the status pill, the pill, `actionsStop` or Exit call it off: reply `error: "Stopped before recording"`.
4. Recording: status pill "Recording · Esc to stop" (clicking it stops too). Rondell's hotkeys are off. Nothing before the first action is kept; Esc (swallowed) or the pill ends it. Rondell's own windows are never recorded.
5. Reply `{op: "actionsRecorded", step, actions[, note]}` or `{op: "actionsRecorded", step, error}`; `step` is echoed unchanged; Settings is shown again. `note` is "Some typing wasn't recorded (a password field, or Rondell couldn't tell where it went)." and shows under Record.
- `{op: "actionsStop"}` (page → Rust) is the page giving up (Cancel, 30-minute timeout): a recording ends with what it has, one getting ready is called off.
- Input comes from the hook (`hook.rs` feeds `FEED`); the UIA element is read on the recorder thread at button-down, before the click changes the page.
- Clicks: left, right, middle (X buttons aren't kept); a second press within Windows' double-click time and box makes `count` 2; a drag is a click where the button went down; `mods` are the modifiers held then.
- The replay sends a click with `capture::click_at(x, y, button, count, mods)`; the Click step (`click_step`) calls the same function ([jev-and-find-on-screen](jev-and-find-on-screen.md)), so a change to it changes both.
- Typing: keys in a row in one app become one `type` action; a pause over 1.5 s (`pure::TYPE_PAUSE`) starts another. Modifier combos stay in the keys grammar (Ctrl+L → `^l`); characters come from the app's layout (`ToUnicodeEx`; Shift, AltGr, Caps Lock, dead keys); grammar symbols are escaped (`{+}`); a repeated named key is written once with a count (`{Backspace 3}`). Alt+Tab isn't kept; Tab, Shift+Tab and Enter always are.

### Privacy
- Typing is recorded only where UIA vouches it isn't a password, failing closed. A UIA focus-changed handler hears every focus move; the hook stamps each key with its time and window. `pure::focus_safe` passes a key only if the last move heard before it went to a non-password field and none within `SETTLE` (500 ms) went to a password or unknown one.
- `key_kept` (`pure::typing_kept`) then drops it if its top-level window is any terminal (`capture::window_terminal`, the paste's answer; VS Code and JetBrains IDEs too: editor and terminal panel can't be told apart; asked once per window a recording, `Recorder::terminals`, on the recorder thread) or its windows (top-level, front, keyboard focus; `key_classes`, which reads no focus once the window is gone) can't be read or one has a terminal's class (`capture::terminal_class`: a PuTTY inside mRemoteNG, an embedded console) or is in `TYPING_BLIND`: Remote Desktop (`TscShellContainerClass`, `IHWindowClass`), VMware (`VMUIFrame`).
  - Their prompts show UIA no password field. No UI Automation or focus handler: no typing. A drop adds the `note` above.
- Window titles (`win`), clicked names (`el.name`) and typed text (`text`) are stored in the settings file and go with exports and shared pills. Never log them.

### Settings editor (`actionsFields`)
- `STEPS.actions`: title "Record and replay" (recipe and Basics card too; the recipe's pill is named "Replay"), auto icon `square-cursor` (`AUTO_ICONS` in `pills.js` and `rings.rs` must agree). Card line: "Record and replay · 4 in chrome.exe and game.exe"; empty: a "(record them)" warning. The builder adds it empty; an edit keeps a recording on the step naming its number (`Agent.keepSetups`).
- Rows: **Record** (`.act-rec`: primary small button, ghost "Record again" with actions; while recording `.act-live` with a pulsing `.rec-dot`, ghost Cancel; an error or note as a warn mark after the button, `helpTip` "Recording problem"), **Record mouse movement** switch (`moves`), **Speed** dropdown (`.act-speed`), then **Steps** (`ul.act-list` "Recorded steps", hidden when empty).
- Action row (`li.act-row`): 26 px `--s2` tile (`ACT_ICONS`), the sentence from `actionText` (13.5 px, elided; tooltip = `win` + sentence), a `position only` `.badge` for a click without `el`, a **Which one** dropdown (`.act-which` "Which one, action 3", 170 px; clicks with `el`: This item = exact, First in its list = first, Item with text… = contains, which opens a "Text contains" template field `.act-more`), and a trash button ("Remove action 3").
- Flow: `actionsRecord(st, api, paint)` posts the request with the step's path (`stepPath`) and sets `ACT.rec = {pillId, path, timer}` (30-minute `ACT_WAIT`, then `actionsStop` and an error). `actionsDone(m)` ignores a reply whose path isn't `ACT.rec.path`; on success it replaces `st.actions` (after `normAction`) and shows `m.note`; on error or an empty list it keeps the earlier actions and shows the error.
- `normActions(st)` (on load, save and every reply): `moves` a bool, `speed` in 0.5 / 1 / 2 / 4 else 1, `app` lowercase, `gap` 0–10000, `mods` only the four names in order, `match` written only when not `exact` (`text` only with `contains`), `button` default left, `count` 1 or 2. An action Rondell couldn't replay is dropped: a click without `app` or `at`, an empty `type`, a scroll of 0 or without `at`, a move without points.
- Mock host: `actionsRecord` answers after 600 ms with sample actions; `rondellMock.recordError` fails it.

## Rules
- **N36** Record and replay never records a password field. A key is kept only when `pure::focus_safe` saw a non-password focus and `pure::typing_kept` finds no terminal (`capture::window_terminal` on the top-level window, VS Code and JetBrains IDEs included; `capture::terminal_class` on each window) or remote-session window; anything else drops it, as their prompts show UIA no password field.
- **N37** One recording or replay at a time. `GATE` in `core/actions.rs` guards both because the hook's modes are global.
- The `actionsRecord` request carries the editor's whole `pill` and the step's path. The reply echoes `step`; the page ignores a reply for another path.
- `AUTO_ICONS` in `pills.js` and `rings.rs` must both carry `actions` → `square-cursor`; the pill's auto icon silently differs otherwise.
- **T22** Normalization lives in two places (`normAction` in `state.js`, replay's reads in `actions.rs`); a new field needs both and a test.
- **B7** Recorded titles, names and text travel with exports and shared pills; add nothing more sensitive to an action.

## Related
- [pill-editor](pill-editor.md) — step path, cards, Try it · [steps](steps.md) — the `keys` grammar `type` reuses
- [hotkeys-and-gestures](hotkeys-and-gestures.md) — the hook's modes, Esc · [pill-builder-agent](pill-builder-agent.md) — adds the step empty
- [settings-and-store](settings-and-store.md) — the settings file, export
