// Everything from outside arrives as a Msg through post(), so nothing re-enters App while it is borrowed.
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, VecDeque},
    panic::{catch_unwind, AssertUnwindSafe},
    path::{Path, PathBuf},
    rc::Rc,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use serde_json::Value;
use slint::{ComponentHandle, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, Timer, TimerMode, VecModel};
use windows::{
    core::w,
    Win32::{
        Foundation::{HWND, RECT},
        UI::{
            Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON},
            WindowsAndMessaging::{
                GetForegroundWindow, GetSystemMetrics, GetWindowRect, IsIconic, IsWindow, IsWindowVisible, MessageBoxW, SetForegroundWindow, IDYES,
                MB_ICONINFORMATION, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO, SM_SWAPBUTTON, WS_EX_NOACTIVATE,
            },
        },
    },
    UI::Color,
};

use crate::{
    answer::AnswerPanel,
    attach::{self, Accept},
    clip_panel::ClipPanel,
    comp::{Comp, Ghosts, Shape, R},
    core::{self, bookmarks::ring::Typed, voice, CoreMsg, UiEvent},
    icons, look,
    notes::Notes,
    pure::{self, Surface},
    settings::Settings,
    sound, store, win, Band, Chip, FileRow, MicRow, Overlay, PeekEntry, PeekLine, Pill,
};

// Sizes in logical px
const PILL_H: f32 = 40.0;
pub const BAR_W: f32 = 640.0;
const BAR_H: f32 = 40.0; // the pills' height
pub const PANEL_RADIUS: f32 = 28.0;
const PILL_RADIUS: f32 = 10_000.0; // always half the height
pub const MARGIN: f32 = 12.0;
const QS_TITLE: &str = "Quick Search"; // the answer panel header's title until the "answer" command names the conversation's
const DEAD_ZONE: f32 = 26.0;
const SWIPE_MARGIN: f32 = 20.0; // swipe back goes back this far out past the dead zone (pure::RingPicker::with_swipe)
const CAPTION_GAP: f32 = 20.0; // a sphere ring's caption sits this far under the ball
const CAPTION_PAD: f32 = 16.0; // and has this much room either side of its icon and name
                               // A hovered icon-only pill's name tag (look.hoverName, App::name_tag): this tall, this much room either side of the
                               // name, at most this wide (a longer name is cut with …), this far off the pill, fading in and out over TAG_FADE ms
const TAG_H: f32 = 28.0;
const TAG_PAD: f32 = 12.0;
const TAG_MAX_W: f32 = 240.0;
const TAG_GAP: f32 = 8.0;
const TAG_FADE: u32 = 120;
// A ring a sub ring opened beside: its glass and rows at this opacity (its folder pill stays lit), dimmed in DIM_MS
const PARENT_DIM: f32 = 0.5;
const DIM_MS: u32 = 120;
// The open and close: the ring's in settings rings[].look.motion (pure::Motion; Spring's close
// draws the pills back in over RING_IN ms, the last one first); the prompt bar grows from the pill on its own spring
// (response ms, damping ratio) and closes into a circle at its left end that pops
const RING_IN: u32 = 200;
// A sphere's selected disc, closing without a pick, grows this much and sets off this many ms after the others
const SPHERE_SWELL: f32 = 1.12;
const SPHERE_LAST: u32 = 80;
const BAR_SPRING: (f32, f32) = (420.0, 0.62);
const OUTLINE_POINTS: usize = 96; // a stretched ring pill's outline (pure::stadium)
                                  // Attachment chips: thumbnails are square, files are wider; rows start CHIPS_TOP below the bar's top
const CHIP_H: f32 = 48.0;
const FILE_CHIP_W: f32 = 210.0;
const CHIP_GAP: f32 = 8.0;
const CHIPS_X: f32 = 16.0;
const CHIPS_TOP: f32 = 12.0;
// A status pill that asks: its Cancel and Send (overlay.slint, 64 px each, 6 apart) after a 10 px gap, with 6 px to its
// right edge instead of 16
const ASK_W: f32 = 134.0;
// A busy status pill while a pill runs: its × (overlay.slint, 28 px) after a 10 px gap, 6 px from its right edge; the
// overlay takes clicks only while the cursor is on it, checked this often while the cursor moves
const STOP_W: f32 = 28.0;
const STOP_POLL: Duration = Duration::from_millis(30);
const LATE_BACK: Duration = Duration::from_millis(50); // after a step's screen copy, for a next Screenshot to hold it again
                                                       // Exit waits this long at most for the answer turns it stopped to write their pages
const QUIT_WAIT: Duration = Duration::from_secs(2);
// Find files' list under the bar (overlay.slint draws rows at these sizes)
const FIND_ROW: f32 = 50.0;
const FIND_MORE: f32 = 30.0; // the "More matches" line
const FIND_PAD: f32 = 8.0; // under the list
const FIND_NOTE: f32 = 44.0; // a line instead of rows
const FIND_SHOWN: f32 = 5.5; // rows in view before it scrolls (the half row says there's more)
const FIND_WAIT: Duration = Duration::from_millis(120); // typing pauses this long before the text is searched
const FIND_SLOW: Duration = Duration::from_millis(250); // a search takes this long before the bar shows it's on its way
const FIND_HINT: &str = "Find a file…";
// A bar that may continue a recent conversation: its text is checked once typing pauses this long; Enter waits this
// long at most for a check still out; the option's row under the text (overlay.slint: 50 px and the list's 8 px pad)
const CONT_PAUSE: Duration = Duration::from_millis(300);
const CONT_HOLD: Duration = Duration::from_millis(700);
const CONT_H: f32 = 58.0;
// Files dragged onto a bar that lost the foreground: the drop comes this long after a release this close to it (px)
const DROP_WAIT: Duration = Duration::from_millis(400);
const DROP_SLACK: i32 = 24;
// An open bar ticks fast this long after a message (its height follows the text a tick later; open_bar's 140 ms focus
// is in it), else checks the foreground this often
const BAR_SETTLE: Duration = Duration::from_millis(250);
const BAR_FOCUS_CHECK: Duration = Duration::from_millis(100);
// Hidden this long, the overlay shrinks to 1 px (shrink_overlay); rings opened in a row reuse the full-size window
const SHRINK_IDLE: Duration = Duration::from_secs(25);
// The bar mic's menu (overlay.slint MenuRow): 288 wide, 6 px in, 34 px rows, the hairline's 13 px; 6 px off the bar
const MENU_W: f32 = 288.0;
const MENU_PAD: f32 = 6.0;
const MENU_ROW: f32 = 34.0;
const MENU_LINE: f32 = 13.0;
const MENU_GAP: f32 = 6.0;
// A Find files row's actions on that surface (overlay.slint): 180 wide, 4 px under (or over) the row, its labels lined up
// with the row's name (62 px in; MenuRow's text is 16 px into the list)
const ACTS_W: f32 = 180.0;
const ACTS_GAP: f32 = 4.0;
const ACTS_X: f32 = 46.0;
// The volume overlay (overlay.slint VolumeLook draws in these): round, an 88 px circle with the player's 40 px circle
// 10 px to its left; bar, a 40 x 248 capsule; 24 px right of the cursor. In 140 ms, gone media.overlayMs (900 ms) after
// the last change (out in 200 ms; store::overlay_ms).
const VOL_KNOB: f32 = 88.0;
const VOL_CHIP: f32 = 40.0;
const VOL_CHIP_GAP: f32 = 10.0;
const VOL_BAR: (f32, f32) = (40.0, 248.0);
const VOL_GAP: f32 = 24.0;
const VOL_IN: u32 = 140;
const VOL_OUT: u32 = 200;
// The song's glass beside the volume: a pill unclips from the volume's side 60 ms
// after it, from a circle its height; a tray slides 24 px out from behind it 80 ms after it
const SONG_PILL_IN: (u32, u32) = (220, 60);
const SONG_TRAY_IN: (u32, u32) = (240, 80);
const SONG_SLIDE: f32 = 24.0;

pub enum Msg {
    PillClicked(usize),
    EditPill(usize), // right click on a ring pill
    Submit(String),
    Cancel,
    PromptEdited,
    Page(String),
    ClosePanel,
    HeaderPress,
    HeaderDrag(f32, f32),
    HeaderDragEnd,
    PanelHistory,   // the panel header's History button
    PanelPin(bool), // the panel header's pin: panel.pinned
    SettingsPage(String),
    CloseSettings,
    SettingsMinimized(bool), // the Settings window minimized (true) or restored: its page stops or starts drawing
    NotesPage(String),
    NotesDrop(String, Vec<PathBuf>), // files dropped on the note's page: its "drop:<token>" and their paths
    CloseNotes,                      // Alt+F4 on the note window
    ClipPage(String),
    CloseClip,            // Alt+F4 on the clipboard panel
    Attach(Vec<PathBuf>), // pasted or dropped on the prompt bar
    Pick,
    Picked(Vec<PathBuf>),
    RemoveChip(usize),
    Thumb(PathBuf, Option<SharedPixelBuffer<Rgba8Pixel>>), // a thumbnail decoded off the UI thread (None: not an image after all)
    Foreground(HWND),                                      // another window became the foreground window (win::watch_foreground)
    AskAnswer(bool),                                       // Send (true) / Cancel on a status pill that asks (App::ask)
    FindMove(String),                                      // Find files: a key that moves in the list (pure::list_move)
    FindOpen(i32, i32, bool),                              // a result clicked (row, its list's gen): opened, or shown in its folder (true)
    FindCopy(i32, i32),                                    // a result's copy button
    FindKey(Pick),                                         // Enter, Ctrl+Enter, Ctrl+C: for the picked row of the list the text asks for
    FindAct,                                               // the note's button (Open Settings)
    FindHover,                                             // the pointer came onto a result
    FindPeek,                                              // F1 or the picked row's eye: the preview panel shows or hides
    FindActs(i32, i32),                                    // a row's actions list: Ctrl+K (row -1: the picked one) or a right click on a row (row, gen)
    ActsMove(String),                                      // a key in it
    ActsRun(i32),                                          // an entry clicked (-1: Enter on the active one)
    ActsHover(i32),                                        // the pointer on an entry
    FindAway,                                              // a click on the bar outside the list or the name being edited
    FindRename,                                            // F2: the picked row's name is edited
    RenameDone(String),                                    // Enter in it
    RenameCancel,                                          // Escape or the focus left it
    FindRestore,                                           // Ctrl+Z after a delete in this bar
    ContGo,                                                // the option under the bar clicked: the prompt goes into that conversation
    ContNew,                                               // Left while the option shows: the prompt goes as a new conversation
    Mic(voice::MicIn),                                     // the bar's mic clicked, pressed or released (Hold to record)
    MicMenu,                                               // a right click on it
    MicPick(i32),                                          // a microphone in its menu
    MicHold,                                               // Hold to record in its menu
    MicMenuClose,                                          // a click on the bar outside the menu
    ColorsChanged,                   // Windows' colours or transparency effects changed (WM_SETTINGCHANGE "ImmersiveColorSet", core/tray.rs)
    Event(UiEvent),                  // for the core, once App's current message is done (core::emit)
    Core(CoreMsg),                   // from workers, the hook thread, the store (core::send)
    Call(Box<dyn FnOnce(&mut App)>), // with() while App was busy
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    static INBOX: RefCell<VecDeque<Msg>> = const { RefCell::new(VecDeque::new()) };
    static SCHEDULED: Cell<bool> = const { Cell::new(false) };
    // Hovered ring pill as index + 1 (0 = none): what a release chooses
    pub static HOVER: Cell<i32> = const { Cell::new(0) };
}

pub fn install(app: App) {
    APP.with(|a| *a.borrow_mut() = Some(app));
}

// Exit, after the event loop (main.rs): taken out, so it's dropped while every thread still runs
pub fn uninstall() -> Option<App> {
    APP.with(|a| a.borrow_mut().take())
}

// Runs `f` on App now, or once it's free (a timer or a thread's reply arriving inside a nested message loop, while App
// is busy, is queued, never dropped)
pub fn with(f: impl FnOnce(&mut App) + 'static) {
    if let Some(f) = try_with(f) {
        post(Msg::Call(Box::new(f)));
    }
}

// Some(f): App was busy
fn try_with<F: FnOnce(&mut App)>(f: F) -> Option<F> {
    APP.with(|a| match a.try_borrow_mut() {
        Ok(mut a) => {
            if let Some(a) = a.as_mut() {
                f(a);
            }
            None
        }
        Err(_) => Some(f),
    })
}

pub fn post(m: Msg) {
    INBOX.with(|q| q.borrow_mut().push_back(m));
    schedule();
}

fn schedule() {
    if !SCHEDULED.with(|s| s.replace(true)) {
        Timer::single_shot(Duration::ZERO, drain);
    }
}

fn drain() {
    SCHEDULED.with(|s| s.set(false));
    loop {
        let Some(m) = INBOX.with(|q| q.borrow_mut().pop_front()) else { break };
        let handled = APP.with(|a| match a.try_borrow_mut() {
            Ok(mut a) => {
                if let Some(a) = a.as_mut() {
                    // A bug in one message must not end the app (the panic hook has logged it)
                    if catch_unwind(AssertUnwindSafe(|| a.handle(m))).is_err() {
                        crate::log("ui: a message failed, carrying on");
                    }
                }
                None
            }
            Err(_) => Some(m),
        });
        if let Some(m) = handled {
            INBOX.with(|q| q.borrow_mut().push_front(m));
            schedule();
            return;
        }
    }
}

// A tick while App is busy is skipped: the next one comes soon
fn tick() {
    let _ = try_with(|a| a.tick());
}

// The mouse moved while the ticker rested (posted from the hook, core::hook::wake_on_move): a tick now, then FAST
// again. Busy, App reschedules after its message anyway
pub fn moved() {
    let _ = try_with(|a| {
        crate::perf::count("tick.woken");
        a.woken = true;
        a.tick();
    });
}

// A Slint window hidden with an empty region keeps the keyboard, which a Win32 hide handed on: it goes back to the window
// that had it before (`back`, which may be one of ours, as Settings), else to the last other program's
pub fn let_go_foreground(h: HWND, back: HWND) {
    if unsafe { GetForegroundWindow() } != h {
        return;
    }
    give_foreground(h, back);
}

fn give_foreground(h: HWND, back: HWND) {
    let up = unsafe { back != h && !back.is_invalid() && IsWindow(Some(back)).as_bool() && IsWindowVisible(back).as_bool() && !IsIconic(back).as_bool() };
    win::activate(if up { back } else { HWND(win::last_other_foreground() as _) });
}

// The ring's hover (HOVER: index + 1, 0 none) and whether a dial has it (the hook's wheel: core::hook::dial_hover)
fn set_hover(code: i32, dial: bool) {
    HOVER.with(|h| h.set(code));
    core::hook::dial_hover(dial);
}

// The primary mouse button is down (GetAsyncKeyState reads the physical buttons: swapped, the primary one is the right)
fn primary_down() -> bool {
    let primary = if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 { VK_RBUTTON } else { VK_LBUTTON };
    unsafe { GetAsyncKeyState(primary.0 as i32) < 0 }
}

// A late run ended (App::late_done): whether the late pill's label goes (no other late run left) and whether the busy
// pill showing hides (no run at all left)
fn late_end(late_left: bool, any_left: bool, busy_shown: bool) -> (bool, bool) {
    (!late_left, !late_left && !any_left && busy_shown)
}

// Every way a late run's busy pill shows goes through this: never while a step copies the screen (held), which the pill
// would be in, nor while the overlay is taken
pub(crate) fn late_pill_may_show(held: u32, overlay_taken: bool) -> bool {
    held == 0 && !overlay_taken
}

// A late-hold message: steps holding the pill off the screen, nested for a Screenshot's picker
pub(crate) fn late_hold_next(held: u32, on: bool) -> u32 {
    if on {
        held + 1
    } else {
        held.saturating_sub(1)
    }
}

// The overlay began taking clicks under a resting pointer (`turned`: click-through just went off, or its region just
// grew under it): Slint hit-tests a button press where the overlay last got a move, and a still pointer, or one that
// jumped there while the overlay let clicks through (a synthetic move), gave it none, so the click would land elsewhere
fn pointer_news(turned: bool, (x, y): (f32, f32), old: &[R], new: &[R]) -> bool {
    let inside = |rects: &[R]| rects.iter().any(|r| r.contains(x, y));
    inside(new) && (turned || !inside(old))
}

// The cursor rests where the last tick saw it. Never in a tick the hook's move woke (moved): the hook runs before
// Windows moves the cursor, so that tick may still read the old spot, and resting again would leave the move unseen (a
// jump onto the busy pill's × left it click-through, the click going to the window below)
fn cursor_rests(woken: bool, now: (i32, i32), last: (i32, i32)) -> bool {
    !woken && now == last
}

struct Item {
    id: String,
    prompt: String,
    search: bool,
    find: bool,  // a Find files pill: its bar searches as you type
    media: bool, // media steps only: they show their own card or overlay, so no busy status pill
    route: bool, // its bar may continue a recent conversation
    jev: bool,
    ask: String,
    accept: Option<Accept>,
    files: Vec<PathBuf>,
    folder: String,        // a folder pill: the ring it opens (a held ring opens it as a sub ring), else ""
    dial: bool,            // a dial (an On scroll lane): the wheel over it turns it, a click or release over it chooses nothing
    turn: bool,            // a Next or Previous pill (a ring of bookmarks' pages): a click turns the page in place, choosing nothing
    field: bool,           // a ring of bookmarks' Search: chosen, it becomes the prompt bar in its place (field_open), choosing nothing
    opens: pure::RingPick, // a folder: on hover (after how long) or on release, as its sub ring's pick says
    rect: R,
    shape: Shape,
    hot: Color,  // background while hovered
    deep: Color, // and as the hover rests on a folder pill that opens on hover
    rest: Color, // and otherwise (the theme's pill tint)
    edge: Color, // its border while hovered
    edge_w: f32, // and that border's width, device px (look.hoverEdge; 1: the hairline it has at rest)
    bare: bool,  // an icon-only pill without its background (look.iconBg off): its glass only while hovered (hover_glass)
    round: bool, // an icon-only pill: it leans with Magnetic icons, not Magnetic pills (pure::leans)
    order: u32,  // clockwise from the top left: when it springs out
    // The elastic hover (App::elastic_tick), logical px: the lean, the pull on the edge and where along it
    lean: pure::Spring2,
    pull: pure::Spring2,
    anchor: f32,
    still: bool,                                  // its springs have settled and are drawn so
    outline: Option<(Vec<(f32, f32, f32)>, f32)>, // its stadium (pure::stadium), built as elastic_tick first needs it: rect is fixed
}

struct Ring {
    id: String, // settings rings[].id
    items: Vec<Item>,
    origin: (f32, f32), // the ring's centre (the cursor is moved there when the ring had to move into the screen)
    hovered: Option<usize>,
    picker: pure::RingPicker, // held: the hover, sub rings and dragging past (settings rings[].pick)
    leaving: Option<usize>,   // the folder pill whose sub ring was asked for
    tap: bool,
    last: Instant,                // the last elastic tick
    motion: pure::Motion,         // settings rings[].look.motion (pure::ring_motion: Still under reduced motion)
    magnet: bool,                 // settings rings[].look.magnet (Magnetic pills): the hovered pill leans and stretches (elastic_tick)
    magnet_icons: bool,           // and look.magnetIcons (Magnetic icons, on only when true): an icon-only one does
    speed: f32,                   // settings rings[].look.ms (pure::ring_speed): open and close in 1 / speed of the motion's ms
    start: Instant,               // it began to open
    open: Instant,                // the pills have sprung out: their edges may stretch
    opening: bool,                // until the tick after `open`: every pill is drawn each tick (its label rides with its glass)
    sound: Option<sound::Sound>,  // settings rings[].sound: played as the hover reaches a pill
    choose: Option<sound::Sound>, // settings rings[].sound choose: played as a pill is chosen (App::choose)
    hide: bool,                   // settings rings[].hideCursor: no cursor while it's open, except as a tap ring (clicked)
    // Moved into the screen while the press may still be a tap: the cursor is moved by this (screen px) at this time if
    // the ring is still held, never for a tap (pure::ring_jump); till then the picker sees it moved
    jump: Option<((f32, f32), Instant)>,
    sphere: Option<Sphere>, // settings rings[].look.formation "sphere"
    held: Instant,          // the press is a hold from then on (holdMs); before, it may still be a quick tap
    // A dial turned by the wheel (dial_notched): its index and where the pointer was, hidden until it moves or leaves it
    dial_hide: Option<(usize, (f32, f32))>,
    // A held sub ring's back arrow (pick.backArrow, pure::back_slot): a pill's glass with only an icon, its Pill row after
    // the items' (never a sphere's: no caption there); hovered as no pill is (`back_hot`)
    back: Option<Item>,
    back_hot: bool,
    toward: Option<(f32, f32)>,   // a sub ring: the way to its parent its layout used (logical px; kept in the trail)
    going_back: bool,             // its picker asked to go back (PickAct::Back): only once
    tag: Option<NameTag>,         // look.hoverName with an icon-only pill (never a sphere: its caption names its pills)
    placed: Option<pure::Placed>, // how it lies for a sub ring beside it (pure::beside; None: a sphere)
    opened: (f32, f32),           // where it opened (overlay px): beside its parent, late text's pills lie from there too
    still: bool,                  // the last tick moved and drew nothing, and with the pointer where it is no clock runs: the ticker may rest
    fixed: bool,                  // at its look's fixed spot (pure::fixed_spot): the cursor stays, only the pill under it is hovered
}

// Pick on screen (Settings' ringPlace, App::place_open): the page's ring, open for clicking, dragged by any of its pills
// with the primary button; the page's one answer goes as it ends (place_end) or the ring goes (place_gone)
struct Place {
    id: String,
    grab: Option<((f32, f32), (f32, f32))>, // dragging: the cursor and the ring's centre as the button went down (overlay px)
    was_down: bool,                         // the button at the last tick (a drag starts on its down edge)
}

// A held ring a sub ring opened beside (App::stash): dimmed and inert till that one goes back to it (App::restore); its
// Slint rows as they were, shown after the sub ring's
struct Parent {
    ring: Ring,
    rows: Vec<Pill>,
}

// The hovered icon-only pill's name beside it (App::name_tag): one glass shape for the ring, moved to the pill it names;
// its text is overlay.slint's tag-*. Neither is a pill: the picker and the hit tests never see it.
struct NameTag {
    shape: Shape,
    rect: R,
    line: Option<pure::Line>, // the ring's line, if any (pure::name_tag puts a row's above, a column's right)
    from: Option<(f32, f32)>, // a row or a column beside its parent: the way from it (its tags go on the far side)
    on: Option<usize>,        // the pill it names
    until: Instant,           // its text stays in the overlay's region till it has faded out
}

// A sphere ring: a ball of discs, its pills on the slots in front and ghosts on the rest, and
// how it's turned (pure::SphereCtl), drawn by App::sphere_tick; the hover is its front pill (SphereCtl::pick), named
// in the caption under the ball
struct Sphere {
    ctl: pure::SphereCtl,
    q: pure::Quat,            // as drawn: the controller's turn after the open's swing
    radius: f32,              // px a radian at the front (pure::SPHERE_R and the distance)
    disc: f32,                // a disc's diameter at the front, px
    drawn: Vec<Disc>,         // each slot as last drawn (pure::SPHERE_SLOTS: the pills' and the ghosts')
    z: Vec<f32>,              // each pill's depth
    order: Vec<usize>,        // the pills back to front, as last stacked
    bbox: R,                  // what it may cover at any turn, its caption too (the overlay's region while it moves)
    names: Vec<SharedString>, // each pill's label (its disc shows only the icon)
    caption: Option<Shape>,   // the selected pill's icon and name, flat, under the ball (pill row items.len())
    caption_rect: R,
    still: Option<(pure::Quat, Option<usize>)>, // the turn and hover last drawn once it had opened: nothing to do
}

// A disc as last drawn: its centre (px), its affine with its size and the hover's growth in it, its opacity
#[derive(Clone, Copy, Default, PartialEq)]
struct Disc {
    x: f32,
    y: f32,
    m: [f32; 4],
    opacity: f32,
}

impl Sphere {
    // The front-most pill whose disc is under (x, y) and can be seen (a tapped sphere's hover and click)
    fn under(&self, (x, y): (f32, f32)) -> Option<usize> {
        self.order.iter().rev().copied().find(|&n| {
            let d = self.drawn[self.ctl.slots[n]];
            // (x, y) back through the disc's affine: inside its circle
            let (dx, dy, det) = (x - d.x, y - d.y, d.m[0] * d.m[3] - d.m[1] * d.m[2]);
            let r = self.disc / 2.0;
            let (u, v) = ((dx * d.m[3] - dy * d.m[2]) / det, (dy * d.m[0] - dx * d.m[1]) / det);
            d.opacity > 0.15 && det.abs() > 1e-4 && u * u + v * v <= r * r
        })
    }
}

// A Liquid ring pill closing (App::reach_tick): its edge facing the cursor reaches for it as it's drawn in
struct Reach {
    shape: Shape,
    start: Instant,
    size: (f32, f32),   // logical px, as it began
    toward: (f32, f32), // the cursor's direction from it
    speed: f32,         // its ring's
}

// Each rect's place clockwise from the top left around `origin`
fn clockwise(rects: &[R], origin: (f32, f32)) -> Vec<u32> {
    use std::f32::consts::{FRAC_PI_4, TAU};
    let at = |r: &R| ((r.cy() - origin.1).atan2(r.cx() - origin.0) + 3.0 * FRAC_PI_4).rem_euclid(TAU);
    rects.iter().map(|r| rects.iter().filter(|o| at(o) < at(r)).count() as u32).collect()
}

// A sphere ring's swing as it opens, `since` it began (pure::sphere_swing); none under reduced motion (Still)
fn swing(motion: pure::Motion, since: Duration) -> pure::Quat {
    if motion == pure::Motion::Still {
        pure::Quat::ID
    } else {
        pure::sphere_swing(since.as_secs_f32() * 1000.0)
    }
}

// What a ring pill's hover changes besides its tint and edge colour, lit (`on`) or let go over `dur` ms: an icon-only
// pill without its background (Item.bare) shows its glass only while hovered; a wider hover border (Item.edge_w) grows
// with the edge's colour and goes back to the hairline
fn hover_glass(comp: &Comp, it: &Item, on: bool, dur: u32) {
    if it.bare {
        let _ = comp.bare(&it.shape, !on, dur);
    }
    if it.edge_w != 1.0 {
        let _ = comp.edge_width(&it.shape, if on { it.edge_w } else { 1.0 }, dur);
    }
}

// An icon-only pill's icon: 0.4075 of its circle (19 px in the default 46 px circle), as overlay.slint draws it
fn only_icon_px(ring: &pure::RingLook) -> f32 {
    (ring.icon_d() * 0.4075).round()
}

// How a ring pill shows its icon (the ring JSON's icon / iconMem / iconFile / initial / iconOnly)
struct Look {
    path: &'static str,
    color: slint::Color, // a logo's fill
    stroke: bool,        // a library icon: stroked in the label's colour
    own: bool,           // the pill's own colour (iconColor) in `color`, a library icon's stroke too
    img: Option<slint::Image>,
    initial: String, // no icon: a letter on an icon tile in its place (a bookmark's site, core bookmarks::ring)
    icon_only: bool,
}

impl Look {
    // `disc`: a sphere's, its icon this big at most (logical px)
    fn of(spec: &Value, scale: f32, ring: &pure::RingLook, disc: Option<f32>) -> Self {
        let name = spec["icon"].as_str().unwrap_or("");
        let file = spec["iconFile"].as_str().unwrap_or("");
        let only = spec["iconOnly"].as_bool().unwrap_or(false);
        let mut look = Look { path: "", color: Default::default(), stroke: false, own: false, img: None, initial: String::new(), icon_only: false };
        // A picture is made at the size it's drawn (overlay.slint icon-size: 0.4075 of the circle alone, 16 px next to a
        // label)
        let px = (disc.unwrap_or(if only { only_icon_px(ring) } else { 16.0 }) * scale).round() as u32;
        // Held in memory only (clipboard history's thumbnails and file types, attach::mem_icon); gone: its library icon
        if let Some(img) = spec["iconMem"].as_str().filter(|k| !k.is_empty()).and_then(|k| attach::mem_icon(k, px)) {
            look.img = Some(img);
        } else if !file.is_empty() {
            // missing or broken: no icon
            look.img = attach::icon(std::path::Path::new(file), px);
        } else if let Some(logo) = icons::get(name) {
            (look.path, look.color) = (logo.path, look::mark(logo.color));
        } else if let Some((path, filled)) = icons::prefixed(name) {
            // Lucide and Tabler stroked like the library; a brand mark filled in the label's ink, not its brand colour
            (look.path, look.color, look.stroke) = (path, look::t1(), !filled);
        } else if let Some(path) = icons::library(name) {
            (look.path, look.stroke) = (path, true);
        }
        // Its own colour at rest (hot and dark keep their ink: overlay.slint); a picture is drawn as it is
        if let Some((r, g, b)) = spec["iconColor"].as_str().and_then(hex_rgb).filter(|_| !look.path.is_empty()) {
            (look.color, look.own) = (slint::Color::from_rgb_u8(r, g, b), true);
        }
        if look.img.is_none() && look.path.is_empty() {
            look.initial = spec["initial"].as_str().and_then(|s| s.chars().next()).map_or(String::new(), String::from);
        }
        // Without an icon it's a labelled pill after all
        look.icon_only = only && (look.img.is_some() || !look.path.is_empty() || !look.initial.is_empty());
        look
    }
}

struct Prompt {
    id: String,
    bar: core::BarId, // this opening of the bar: what it sends and its Escape name it
    search: bool,
    jev: bool,
    ask: String,
    jev_q: Option<String>, // the question Jev is checking or answered
    jev_answered: bool,
    rect: R,
    shape: Shape,
    was_active: bool,
    accept: Option<Accept>, // None: the pill can't take files
    files: Vec<attach::File>,
    chips_h: f32,
    picking: bool,                  // the file picker is open
    away_until: Option<Instant>,    // another window is active: the bar closes at this time
    find: Option<Find>,             // Find files' mode
    cont: Option<Cont>,             // it may continue a recent conversation
    try_id: Option<String>,         // Settings' Run asked for it: its text goes to that request, never to a pill (drop_try)
    ask_id: Option<u64>,            // an Input step's Type it asked for it: its text goes to that waiting run (drop_try)
    listen: bool,                   // that step's Listen right away: the bar listens as it opens
    mic: voice::BarMic,             // voice input's mic (mic_paint)
    menu: Option<(R, Vec<String>)>, // the mic's menu is open there, its rows' microphone ids
    bm: Option<String>,             // a ring of bookmarks' Search field (field_open): that ring's id
}

// A bar whose pill follows up recent answers (the ring item's `route`): its text is checked a moment after typing pauses
// (UiEvent::Draft → answers::session::route_later, the reply the "continue" command), and Enter on a text that
// continues a recent conversation first shows the option under the bar, "Continue: <title> · <model>"
// (pure::cont_enter): Enter again or a click sends it there, Left as a new conversation, Escape hides it. A check still
// out at Enter is waited for CONT_HOLD at most; typing meanwhile drops that Enter.
#[derive(Default)]
struct Cont {
    asked: u64,                           // the last check sent (numbered from 1)
    due: Option<Instant>,                 // the text changed: it's checked at this time
    answer: Option<(u64, String, Convo)>, // the latest check's reply: its number, its text and the conversation
    held: Option<Instant>,                // Enter waits for the check until this
    shown: bool,                          // the option shows
    dismissed: bool,                      // Escape hid it: Enter sends as new until the text changes
}

// The conversation a check found: its page, title and model's name (None: none)
type Convo = Option<(String, String, String)>;

impl Cont {
    // The check's answer for the text as it is (trimmed); None: typed and not checked yet, or the check is still out.
    // Nothing typed continues nothing.
    fn found(&self, text: &str) -> Option<bool> {
        if text.is_empty() {
            return Some(false);
        }
        let (seq, t, found) = self.answer.as_ref()?;
        (self.due.is_none() && *seq == self.asked && t == text).then(|| found.is_some())
    }

    // The conversation the option names
    fn page(&self) -> Option<String> {
        self.answer.as_ref().and_then(|(_, _, f)| f.as_ref()).map(|(page, _, _)| page.clone())
    }
}

// The bar in Find files' mode (a pill with a files step): its text is searched as it's typed, on a worker that runs only
// the latest query (files::find_later), and the files show under it. The rows name a file only by their place in the
// list `gen` names, so a click or key meant for an older list never opens a file of a newer one.
#[derive(Default)]
struct Find {
    asked: u64,                // the last search sent (numbered from 1)
    asked_at: Option<Instant>, // when
    shown: u64,                // the one on screen
    due: Option<Instant>,      // the text changed: it's searched at this time
    typed: bool,               // the text was edited, so it's no longer only the selection the bar opened with
    paths: Vec<PathBuf>,       // the rows' files (an app's or settings page's launcher id)
    dirs: Vec<PathBuf>,        // those of them that are folders (Tab puts a \ after one)
    apps: usize,               // the first rows are apps or settings pages: launched, never reranked
    gen: i32,
    picked: usize,
    more: Option<usize>,            // "More matches" before this row
    list_h: f32,                    // the list's (or the note's) height, logical px, before the screen caps it
    top: f32,                       // where the bar opened: it grows down from there
    then: Option<Pick>,             // a key pressed while the list was out of date: done on the first row of the new one
    settled: bool,                  // the list keeps its order: a key moved in it, the pointer was on it, a row was used, or it was reranked
    shown_at: Option<Instant>,      // when the list on screen appeared (a late rerank is dropped)
    later: bool,                    // it was searched by words alone while the meaning model loads: find-meaning follows
    terms: Vec<String>,             // the list's query words (marked in a text's preview)
    peek: bool,                     // the preview panel is on (files.preview; F1 or the eye toggles it)
    peek_seq: u64,                  // the preview last asked for (a reply for an older one is dropped)
    peek_path: Option<PathBuf>,     // its row's file
    peek_h: f32,                    // the panel's height (logical): a picture's or page's shape, else PEEK_H
    acts: Option<Acts>,             // a row's actions list is open
    renaming: Option<(usize, i32)>, // a row's name is being edited: the row, its list's gen
    undo: bool,                     // a file this bar opening deleted may come back (Ctrl+Z), until the text changes
    deleting: Vec<PathBuf>,         // files whose Delete hasn't answered: their rows' acts do nothing
}

// A row's actions list (Ctrl+K, a right click): the row of the list gen names, its entries, the one the keys are on,
// where it is (overlay px) and where Windows' menu would open (screen px: the right click's point, else the list's)
struct Acts {
    row: usize,
    gen: i32,
    items: Vec<Act>,
    picked: usize,
    rect: R,
    at: (i32, i32),
}

// What a row's list offers
#[derive(Clone, Copy, Debug, PartialEq)]
enum Act {
    Open,
    OpenWith,
    Reveal, // Show in folder
    CopyPath,
    CopyFile,
    Rename,
    Delete,
    Menu, // Windows' own menu (More options)
}

impl Act {
    fn label(self) -> &'static str {
        match self {
            Act::Open => "Open",
            Act::OpenWith => "Open with…",
            Act::Reveal => "Show in folder",
            Act::CopyPath => "Copy path",
            Act::CopyFile => "Copy file",
            Act::Rename => "Rename",
            Act::Delete => "Delete",
            Act::Menu => "More options",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum RowKind {
    File,
    Folder,
    App,
    Setting,
}

// A row's list: a file's all, but a program's, script's or shortcut's has no Open, Open with… or Windows' menu (N54,
// rowacts::row_acts); a folder's no Open with…, Show in folder (Enter opens it there) or Delete (its size isn't known to
// the Recycle Bin check: N98); an app opens or shows its file; a settings page only opens
fn row_menu(kind: RowKind, gate: core::engine::rowacts::RowActs) -> Vec<Act> {
    match kind {
        RowKind::App => vec![Act::Open, Act::Reveal],
        RowKind::Setting => vec![Act::Open],
        RowKind::Folder => [(true, Act::Open), (true, Act::CopyPath), (true, Act::CopyFile), (true, Act::Rename), (gate.menu, Act::Menu)]
            .into_iter()
            .filter_map(|(on, a)| on.then_some(a))
            .collect(),
        RowKind::File => [
            (gate.open_with, Act::Open),
            (gate.open_with, Act::OpenWith),
            (true, Act::Reveal),
            (true, Act::CopyPath),
            (true, Act::CopyFile),
            (true, Act::Rename),
            (true, Act::Delete),
            (gate.menu, Act::Menu),
        ]
        .into_iter()
        .filter_map(|(on, a)| on.then_some(a))
        .collect(),
    }
}

// What an entry does with its row's path: what Enter, Ctrl+Enter or Ctrl+C would (find_do: on an app Enter starts it,
// Ctrl+Enter shows its file), an event for the core, or the rename in the row
enum ActDo {
    Pick(Pick),
    Event(UiEvent),
    Rename,
}

fn act_do(act: Act, path: PathBuf, app: bool, at: (i32, i32)) -> ActDo {
    match act {
        Act::Open => ActDo::Pick(if app { Pick::Reveal } else { Pick::Open }),
        Act::Reveal => ActDo::Pick(if app { Pick::Open } else { Pick::Reveal }),
        Act::CopyPath => ActDo::Pick(Pick::Copy),
        Act::CopyFile => ActDo::Event(UiEvent::CopyFile { path }),
        Act::OpenWith => ActDo::Event(UiEvent::OpenWith { path }),
        Act::Delete => ActDo::Event(UiEvent::DeleteFile { path }),
        Act::Menu => ActDo::Event(UiEvent::FileMenu { path, at }),
        Act::Rename => ActDo::Rename,
    }
}

// Where a row's list goes (overlay px): just under the row, or over it when the window (bottom) has no room below
fn acts_rect(row: R, x: f32, w: f32, h: f32, gap: f32, bottom: f32) -> R {
    let below = row.y + row.h + gap;
    R::new(x, if below + h <= bottom { below } else { row.y - gap - h }, w, h)
}

// The bytes of a name Rename selects: without its extension, as Explorer (a name that starts with its only dot: all)
fn name_stem(name: &str) -> usize {
    name.rfind('.').filter(|&i| i > 0).unwrap_or(name.len())
}

// A row action's answer that failed: its short line ("Rename: A file with that name exists"); None when it's done
fn row_act_failed(v: &Value) -> Option<String> {
    if v["ok"] == true {
        return None;
    }
    let what = match v["act"].as_str().unwrap_or("") {
        "open-with" => "Open with",
        "copy-file" => "Copy file",
        "rename" => "Rename",
        "delete" => "Delete",
        "restore" => "Restore",
        _ => "More options",
    };
    Some(format!("{what}: {}", v["why"].as_str().unwrap_or("")))
}

// What a key or click does with a result
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pick {
    Open,
    Reveal,   // show it in its folder
    Copy,     // its path
    Complete, // its path becomes the bar's text (a folder's with a \ after it: its own list)
}

// A key on the list (overlay.slint find-key): Enter shows the file in its folder, Ctrl+Enter opens it (a program or
// script is only shown: core's OpenFile), Ctrl+C copies its path, Tab completes the text to it
pub fn find_pick(key: &str) -> Pick {
    match key {
        "ctrl+enter" => Pick::Open,
        "copy" => Pick::Copy,
        "tab" => Pick::Complete,
        _ => Pick::Reveal,
    }
}

// The same on an app or settings row: Launch's reveal (Ctrl+Enter; the core shows only an app's file), or None (Copy)
fn find_app_reveal(pick: Pick) -> Option<bool> {
    (pick != Pick::Copy).then_some(pick == Pick::Open)
}

impl Find {
    // A search's reply is shown only when it's newer than the one on screen
    fn take_reply(&mut self, seq: u64) -> bool {
        let newer = seq > self.shown;
        if newer {
            self.shown = seq;
        }
        newer
    }

    // The list doesn't answer the text yet: it changed and isn't searched, or its search is still out
    fn stale(&self) -> bool {
        self.due.is_some() || self.asked > self.shown
    }

    // The text changed: it's searched once typing pauses, a key pressed for the earlier text no longer counts, and
    // Ctrl+Z undoes typing again, not a delete from before it (true: it was the bar's)
    fn edited(&mut self, now: Instant) -> bool {
        self.due = Some(now + FIND_WAIT);
        self.typed = true;
        self.then = None;
        std::mem::take(&mut self.undo)
    }

    // Once the list answers the text: the key that waited for it
    fn waiting_key(&mut self) -> Option<Pick> {
        if self.stale() {
            None
        } else {
            self.then.take()
        }
    }

    // The reranker's order for search seq applies only to that list while it's on screen, answers the text and hasn't
    // been moved in, pointed at or used, the pointer isn't on it (hover only says the pointer moved there; a list can
    // grow under a still one), and it came within files::RERANK_WINDOW of the list (later, someone may be reading it
    // or about to press Enter): nothing moves under the user. Once.
    fn take_rank(&mut self, seq: u64, now: Instant, pointer_on_list: bool) -> bool {
        let soon = self.shown_at.is_some_and(|t| now.saturating_duration_since(t) <= core::files::RERANK_WINDOW);
        let ok = seq == self.shown && soon && !pointer_on_list && !self.settled && !self.stale();
        if ok {
            self.settled = true;
        }
        ok
    }

    // The file of a row in the list `gen` names (None: another list's, or gone)
    fn path(&self, i: i32, gen: i32) -> Option<PathBuf> {
        (self.gen == gen).then(|| usize::try_from(i).ok().and_then(|i| self.paths.get(i)).cloned())?
    }

    // A row's list (None: another list's row, or an app the launcher no longer has); `kind`: an app row's
    fn acts_for(&self, i: usize, gen: i32, kind: impl FnOnce(&std::path::Path) -> Option<RowKind>) -> Option<Vec<Act>> {
        let path = self.path(i as i32, gen)?;
        let kind = if i < self.apps {
            kind(&path)?
        } else if self.dirs.contains(&path) {
            RowKind::Folder
        } else {
            RowKind::File
        };
        Some(row_menu(kind, core::engine::rowacts::row_acts(&path)))
    }

    // The row a list opens for (row -1: the picked one) and its list; none while the list doesn't answer the text yet
    // (find_key's rule), for Ctrl+K and a right click alike
    fn acts_row(&self, row: i32, gen: i32) -> Option<(usize, i32)> {
        if self.stale() {
            return None;
        }
        Some(if row < 0 { (self.picked, self.gen) } else { (row as usize, gen) })
    }

    // The file an entry of a row's list acts on (N55); none while that file's Delete hasn't answered (a second one's
    // failure would clear what Ctrl+Z restores). A Delete marks it until its answer (row_act).
    fn act_on(&mut self, row: usize, gen: i32, act: Act) -> Option<PathBuf> {
        let path = self.path(row as i32, gen).filter(|p| !self.deleting.contains(p))?;
        if act == Act::Delete {
            self.deleting.push(path.clone());
        }
        Some(path)
    }

    // Up / Down / Page Up / Page Down / Home / End in the open list (a page is all of it)
    fn acts_move(&mut self, key: &str) -> Option<usize> {
        let a = self.acts.as_mut()?;
        a.picked = pure::list_move(a.picked, a.items.len(), key, a.items.len());
        Some(a.picked)
    }

    // The list closes with entry i (None: the one the keys are on): it, its row and list, where Windows' menu opens
    fn acts_take(&mut self, i: Option<usize>) -> Option<(Act, usize, i32, (i32, i32))> {
        let a = self.acts.take()?;
        Some((*a.items.get(i.unwrap_or(a.picked))?, a.row, a.gen, a.at))
    }

    // A file was renamed: its row's path is the new one (the row keeps its place); its row
    fn renamed(&mut self, from: &std::path::Path, to: PathBuf) -> Option<usize> {
        let i = self.paths.iter().skip(self.apps).position(|p| p == from)? + self.apps;
        // (a folder stays one; a late meaning reply would bring the old path back: find-meaning is dropped)
        for d in self.dirs.iter_mut().filter(|d| *d == from) {
            *d = to.clone();
        }
        (self.paths[i], self.later) = (to, false);
        Some(i)
    }

    // A file went to the Recycle Bin: its row leaves the list, which is list `gen` now (the rows after it move up, the
    // picked one stays on its file or the next, "More matches" stays between the same files), and Ctrl+Z may bring it
    // back; its row
    fn removed(&mut self, path: &std::path::Path, gen: i32) -> Option<usize> {
        let i = self.paths.iter().skip(self.apps).position(|p| p == path)? + self.apps;
        // (a late meaning reply would bring it back: find-meaning is dropped)
        (_, self.later) = (self.paths.remove(i), false);
        self.more = self.more.map(|m| if i < m { m - 1 } else { m }).filter(|&m| m > self.apps && m < self.paths.len());
        if self.picked > i {
            self.picked -= 1;
        }
        self.picked = self.picked.min(self.paths.len().saturating_sub(1));
        self.list_h = find_list_h(self.paths.len(), self.more.is_some(), false);
        (self.gen, self.acts, self.renaming, self.undo, self.settled) = (gen, None, None, true, true);
        Some(i)
    }
}

struct Status {
    rect: R,
    shape: Shape,
    hide_at: Instant,
    ask: Option<u64>, // it asks Send / Cancel for the core's question with this id (App::ask)
    pill: String,     // the pill it came from: it wears that pill's named look while it shows that pill's notices (status_for)
    said: String,     // the pill whose text it shows ("": the core's own): a call's repeat doesn't replace another's (pure::tick_shows)
}

// The volume overlay on screen (App::volume): its glass (round: the circle, then the player's; bar: the capsule; then
// the song's)
struct VolumeView {
    rect: R, // all of it
    shapes: Vec<Shape>,
    bar: bool,
    chip: bool,
    song: Option<(pure::SongLook, bool)>, // the song's look and, a tray, whether it has art (its size)
    alone: bool,                          // the song without the volume look (play / pause, a track change)
    opened: bool,                         // the song's text has been told to come out (the tick after its glass)
    hide_at: Instant,
    gone_at: Option<Instant>, // fading out: removed at this time
}

pub struct App {
    ui: Overlay,
    comp: Comp,
    answer: AnswerPanel,
    settings: Settings,
    notes: Notes,
    clip: ClipPanel,
    overlay: HWND,
    host: HWND,         // the app's message window (Rondell.Host): the tray, a second launch
    origin: (i32, i32), // screen position of the overlay windows (work area of their monitor)
    size: (f32, f32),
    scale: f32,
    visible: bool,
    overlay_at: Option<(RECT, f32)>, // the overlay's full-size work area and scale (None: shrunk to 1 px)
    shrink_at: Option<Instant>,      // hidden: when it shrinks (SHRINK_IDLE)
    panel_mode: String,
    panel_monitor: String,
    panel_light: bool,
    file_kinds: HashMap<String, String>, // extension -> kind, from the last ring
    pills: Rc<VecModel<Pill>>,
    ring: Option<Ring>,
    // the rings a held sub ring came through: id, centre (screen px), its folder pill, its own way back (Ring::toward),
    // Ring::fixed
    trail: Vec<(String, (f32, f32), Option<usize>, Option<(f32, f32)>, bool)>,
    parents: Vec<Parent>, // the held rings the ring is beside, its parent last
    place: Option<Place>, // the ring is Pick on screen's
    prompt: Option<Prompt>,
    status: Option<Status>,
    volume: Option<VolumeView>,
    dying: Vec<(Shape, Instant)>,
    peek: Option<(Shape, R)>, // the Find files preview panel's glass and where it is (peek_update)
    reaching: Vec<Reach>,
    ghosts: Option<Ghosts>, // a sphere ring's ghost discs, made with the first one and kept
    last_region: Vec<R>,
    repaint: (f32, f32, f32, f32), // Slint's repaint box, device px (pure::repaint_box)
    click_through: bool,
    ticker: Timer,
    tick_due: Option<Instant>,       // when the ticker fires next (None: stopped)
    last_cursor: (i32, i32),         // the cursor at the last tick
    woken: bool,                     // this tick is the hook's move waking a resting ticker (moved)
    calm: pure::Calm,                // still ticks in a row: the ticker rests after CALM_TICKS
    rested: bool,                    // it rested since the last tick: that tick's springs step one FAST, not the gap
    bar_busy_until: Option<Instant>, // the open bar ticks fast until then (BAR_SETTLE)
    bar_from: Cell<HWND>,            // the foreground window before the bar took the keyboard (let_go_foreground, give_back_front)
    warmed: bool,                    // a ring with a sound is up: the audio device kept running (sound::warm until sound::cool)
    find_gens: i32,                  // Find files lists shown so far (each gets the next number)
    quit_by: Option<Instant>,        // quitting: the event loop ends once the answer turns have stopped, or at this time
    recording: bool,                 // a Record and replay step records: the status pill says so until it ends
    running: bool,                   // a pill runs (the core says): a busy status pill has its × (set_running)
    late_busy: Option<String>,       // a run started without a ring still goes (busy_late): its busy pill's label
    late_hold: u32,                  // steps copying the screen now (late-hold): no late pill, or it would be in the copy
    voice: Value,                    // voice input's state for the bar's mic ({op: "voice", on, hold, device, devices})
}

impl App {
    pub fn new(ui: Overlay, comp: Comp, answer: AnswerPanel, settings: Settings, notes: Notes, clip: ClipPanel, host: HWND) -> Self {
        let pills = Rc::new(VecModel::default());
        ui.set_pills(ModelRc::from(pills.clone()));
        let icon = |name: &str| SharedString::from(icons::library(name).unwrap_or(""));
        ui.set_icon_open(icon("open-new-window"));
        ui.set_icon_copy(icon("copy"));
        ui.set_icon_check(icon("check"));
        ui.set_icon_eye(icon("eye"));
        ui.set_icon_corner(icon("long-arrow-down-right"));
        ui.set_icon_pin(icon("pin"));
        ui.set_icon_volume_x(icon("sound-off"));
        ui.set_icon_volume_1(icon("sound-low"));
        ui.set_icon_volume_2(icon("sound-high"));
        ui.set_icon_mic(icon("microphone"));
        ui.set_icon_mic_off(icon("microphone-mute"));
        ui.set_icon_mic_warn(icon("microphone-warning"));
        Self {
            ui,
            comp,
            answer,
            settings,
            notes,
            clip,
            overlay: HWND::default(),
            host,
            origin: (0, 0),
            size: (0.0, 0.0),
            scale: 1.0,
            visible: false,
            overlay_at: None,
            shrink_at: None,
            panel_mode: String::new(),
            panel_monitor: String::new(),
            panel_light: false,
            file_kinds: HashMap::new(),
            pills,
            ring: None,
            trail: Vec::new(),
            parents: Vec::new(),
            place: None,
            prompt: None,
            status: None,
            volume: None,
            dying: Vec::new(),
            peek: None,
            reaching: Vec::new(),
            ghosts: None,
            last_region: Vec::new(),
            repaint: (0.0, 0.0, 0.0, 0.0),
            click_through: false,
            ticker: Timer::default(),
            tick_due: None,
            last_cursor: (0, 0),
            woken: false,
            calm: pure::Calm::default(),
            rested: false,
            bar_busy_until: None,
            bar_from: Cell::new(HWND::default()),
            warmed: false,
            find_gens: 0,
            quit_by: None,
            recording: false,
            running: false,
            late_busy: None,
            late_hold: 0,
            voice: Value::Null,
        }
    }

    pub fn host(&self) -> isize {
        self.host.0 as isize
    }

    // Called once the Slint window exists
    pub fn attach_overlay(&mut self, h: HWND) {
        self.overlay = h;
        win::set_ex_style(h, WS_EX_NOACTIVATE | windows::Win32::UI::WindowsAndMessaging::WS_EX_TOOLWINDOW, Default::default());
        win::transparent_accent(h);
        win::plain_frame(h);
        win::set_owner(h, self.comp.hwnd);
        win::set_region(h, &[]);
        self.last_region.clear();
        if self.visible {
            // A ring or status arrived before the window existed: it shows them now
            win::place_slint(h, &self.work_rect());
            self.overlay_at = Some((self.work_rect(), self.scale));
            win::set_click_through(h, self.click_through);
            if self.prompt.is_some() {
                self.set_activatable(true);
                self.focus_bar();
            }
            self.update_region();
            win::show(h, true);
            win::raise(h);
        } else {
            // Hidden as overlay_tick hides it: shown, with the empty region above
            win::show(h, true);
            let_go_foreground(h, HWND::default());
            self.shrink_overlay();
        }
    }

    fn work_rect(&self) -> RECT {
        let (x, y) = self.origin;
        RECT { left: x, top: y, right: x + self.size.0 as i32, bottom: y + self.size.1 as i32 }
    }

    // Hidden SHRINK_IDLE (and at startup), the overlay goes to 1 px, so the software renderer doesn't keep a whole-screen
    // buffer (8 MB at 1080p, 32 MB at 4K); move_to_monitor gives it its size back. Same spot, so the DPI can't
    // change. Not at once on every hide: each regrow reallocates that buffer and repaints it whole.
    fn shrink_overlay(&mut self) {
        crate::perf::count("overlay.shrink");
        self.shrink_at = None;
        self.overlay_at = None;
        let (x, y) = self.origin;
        win::move_to(self.overlay, &RECT { left: x, top: y, right: x + 1, bottom: y + 1 });
    }

    // A ring press began (hook.rs trigger_down): a shrunk overlay grows back on the cursor's monitor now, its region still
    // empty, so the reallocation and whole repaint run while the copy waits, not before the ring's first frame. No ring:
    // it shrinks again after SHRINK_IDLE.
    pub fn prepare(&mut self) {
        if self.visible || self.overlay_at.is_some() {
            return;
        }
        self.move_to_monitor(win::cursor_monitor());
        self.shrink_at = Some(Instant::now() + SHRINK_IDLE);
    }

    // Once after startup (Core::started): the ring pills' shadow devices (Comp::warm_baker)
    pub fn warm_glass(&mut self) {
        self.comp.warm_baker();
    }

    fn move_to_monitor(&mut self, (work, scale): (RECT, f32)) {
        self.origin = (work.left, work.top);
        self.size = ((work.right - work.left) as f32, (work.bottom - work.top) as f32);
        self.scale = scale;
        win::place(self.comp.hwnd, &work);
        // Still full size where it was: left as it is, so its buffer is kept. Where it is, not only where it was put: a
        // display change while hidden can move it
        let mut now = RECT::default();
        let moved = unsafe { GetWindowRect(self.overlay, &mut now) }.is_err() || now != work;
        if !self.overlay.is_invalid() && (moved || self.overlay_at != Some((work, scale))) {
            crate::perf::count("overlay.regrow");
            win::place_slint(self.overlay, &work);
            self.overlay_at = Some((work, scale));
        }
    }

    fn cursor_local(&self) -> (f32, f32) {
        let (x, y) = win::cursor();
        ((x - self.origin.0) as f32, (y - self.origin.1) as f32)
    }

    fn px(&self, logical: f32) -> f32 {
        logical * self.scale
    }

    fn clamp(&self, r: R) -> R {
        let m = self.px(MARGIN);
        let x = r.x.max(m).min(self.size.0 - m - r.w);
        let y = r.y.max(m).min(self.size.1 - m - r.h);
        R { x, y, ..r }
    }

    fn to_logical(&self, r: R) -> (f32, f32, f32, f32) {
        (r.x / self.scale, r.y / self.scale, r.w / self.scale, r.h / self.scale)
    }

    fn screen_rect(&self, r: R) -> RECT {
        let (x, y) = (self.origin.0 + r.x.round() as i32, self.origin.1 + r.y.round() as i32);
        RECT { left: x, top: y, right: x + r.w.round() as i32, bottom: y + r.h.round() as i32 }
    }

    fn active(&self) -> bool {
        self.ring.is_some() || self.prompt.is_some() || self.status.is_some() || self.volume.is_some() || !self.dying.is_empty() || !self.reaching.is_empty()
    }

    fn ensure_visible(&mut self) {
        self.ensure_visible_on(win::cursor_monitor());
    }

    // On the monitor `on` (its work area and scale): the cursor's, or Pick on screen's the Settings window's
    fn ensure_visible_on(&mut self, on: (RECT, f32)) {
        // Opened on another monitor: whatever was open on the old one closes
        if self.visible {
            let work = on.0;
            if (work.left, work.top) != self.origin || (work.right - work.left) as f32 != self.size.0 {
                self.clear_all();
                self.visible = false;
            }
        }
        if !self.visible {
            self.shrink_at = None;
            self.move_to_monitor(on);
            win::show(self.comp.hwnd, true);
            win::show(self.overlay, true);
            self.visible = true;
            self.start_ticker();
        }
        // On top of every topmost window each time, not just when first shown: a click in the answer panel activates it,
        // which lifts it over the glass window (raising the text, an owned window, leaves its owner behind), and a ring
        // opened over the panel was drawn under it. The glass first, then its text
        win::raise(self.comp.hwnd);
        win::raise(self.overlay);
    }

    // Something changed: the ticker runs soon, then reschedule() picks its pace
    fn start_ticker(&mut self) {
        self.tick_in(Some(pure::FAST));
    }

    // Ticks fast only while something follows the cursor (ring hover), the prompt bar moves (pure::bar_moving) or a
    // Liquid pill reaches for it, otherwise at the next deadline: the bar's focus check, search and check, a fade ending,
    // a status pill hiding, the answer panel's reveal / resize and its "N s" counter
    fn reschedule(&mut self, after_tick: bool) {
        // After every message and tick, so the cursor is back however the ring went
        win::hide_cursor(pure::cursor_hidden(self.ring.as_ref().map(|r| (r.hide, r.tap, r.dial_hide.is_some()))));
        // and the audio device stops running for it
        if self.warmed && self.ring.is_none() {
            self.warmed = false;
            sound::cool();
        }
        let now = Instant::now();
        if !after_tick && self.prompt.is_some() {
            self.bar_busy_until = Some(now + BAR_SETTLE);
        }
        let bar = self.prompt.as_ref().is_some_and(|p| pure::bar_moving(now, p.mic.held(), p.away_until.is_some(), self.bar_busy_until));
        let fast = self.visible && (self.ring.is_some() || bar || !self.reaching.is_empty());
        let mut due: Vec<Instant> = self.dying.iter().map(|(_, t)| *t).collect();
        if let Some(p) = &self.prompt {
            due.push(now + BAR_FOCUS_CHECK);
            if let Some(f) = &p.find {
                due.extend(f.due);
                // the runner shows then; once it does, the results come as a message
                due.extend(f.asked_at.map(|t| t + FIND_SLOW).filter(|&t| f.asked > f.shown && t > now));
            }
            if let Some(c) = &p.cont {
                due.extend(c.due);
                due.extend(c.held);
            }
        }
        due.extend(self.quit_by.map(|_| now + Duration::from_millis(50))); // quitting: are the turns done?
        due.extend(self.status.as_ref().map(|s| s.hide_at));
        let woken = std::mem::take(&mut self.woken);
        let cursor_still = after_tick && {
            let c = win::cursor();
            cursor_rests(woken, c, std::mem::replace(&mut self.last_cursor, c))
        };
        // the busy pill's ×: whether the cursor is on it (update_region), checked while the cursor moves; under a still one
        // the hook's next move wakes it (a 300 s request costs no ticks). Esc stops the runs only while it shows
        let stop = self.stop_shown();
        core::hook::stop_shown(stop);
        let stop_rests = stop && cursor_still;
        due.extend((stop && !stop_rests).then(|| now + STOP_POLL));
        due.extend(self.volume.as_ref().map(|v| if v.opened { v.gone_at.unwrap_or(v.hide_at) } else { now }));
        if self.visible && !self.active() {
            due.push(now); // hide the overlay
        }
        due.extend(self.shrink_at.filter(|_| !self.visible));
        due.extend(self.answer.wakes(now));
        due.extend(self.settings.wake());
        due.extend(self.notes.wake());
        due.extend(self.clip.wake());
        // a name tag fading out keeps its text in the region till then (update_region)
        due.extend(self.ring.as_ref().and_then(|r| r.tag.as_ref()).map(|t| t.until).filter(|&t| t > now));
        // A settled ring rests: the cursor where the last tick saw it, nothing in the ring moving or waiting on the clock
        // (Ring::still), no bar moving, no Liquid reach. A message is never still. The hook's next move wakes it (moved)
        let still = cursor_still && self.ring.as_ref().is_some_and(|r| r.still) && !bar && self.reaching.is_empty();
        // A message gets a tick soon but keeps the count: that tick judges (one that changed the ring isn't still)
        let mut resting = after_tick && self.calm.step(fast && still);
        core::hook::wake_on_move(resting || stop_rests);
        // a move the hook saw before it was armed: the cursor has it by now (else the REST tick does)
        if (resting || stop_rests) && win::cursor() != self.last_cursor {
            resting = false;
            self.calm = pure::Calm::default();
            core::hook::wake_on_move(false);
            if stop_rests {
                due.push(now + STOP_POLL);
            }
        }
        self.rested |= resting;
        let next = pure::next_tick(now, fast, resting, due);
        crate::perf::count(match (fast, resting, next) {
            (true, false, _) => "reschedule.fast",
            (true, true, _) => "reschedule.rest",
            (false, _, Some(_)) => "reschedule.deadline",
            (false, _, None) => "reschedule.stopped",
        });
        if after_tick {
            self.tick_due = None; // it just fired
        }
        self.tick_in(next);
    }

    fn tick_in(&mut self, next: Option<Duration>) {
        let now = Instant::now();
        match next {
            None if self.tick_due.is_some() => {} // a later tick finds there's nothing to do
            None => self.ticker.stop(),
            Some(d) => {
                // Only ever sooner: a stream of messages must not keep pushing a deadline back
                if self.tick_due.is_none_or(|due| now + d + Duration::from_millis(1) < due) || !self.ticker.running() {
                    self.ticker.start(TimerMode::Repeated, d, tick);
                    self.tick_due = Some(now + d);
                }
            }
        }
    }

    // No fade: the windows are about to move
    fn clear_all(&mut self) {
        self.place_gone();
        let mut shapes: Vec<Shape> = self.dying.drain(..).map(|(s, _)| s).collect();
        shapes.extend(self.reaching.drain(..).map(|r| r.shape));
        for r in self.ring.take().into_iter().chain(self.parents.drain(..).map(|p| p.ring)) {
            shapes.extend(r.items.into_iter().chain(r.back).map(|i| i.shape));
            shapes.extend(r.sphere.and_then(|s| s.caption));
            shapes.extend(r.tag.map(|t| t.shape));
        }
        if let Some(g) = &self.ghosts {
            let _ = self.comp.ghosts_hide(g, 0);
        }
        shapes.extend(self.peek.take().map(|p| p.0));
        self.ui.set_peek_shown(false);
        if let Some(mut p) = self.prompt.take() {
            core::emit(UiEvent::Cancel { bar: p.bar });
            self.drop_try(&mut p, None, false);
            discard_pastes(&p);
            self.set_activatable(false);
            shapes.push(p.shape);
        }
        shapes.extend(self.status.take().map(|s| s.shape));
        shapes.extend(self.volume.take().into_iter().flat_map(|v| v.shapes));
        for s in &shapes {
            self.comp.remove(s);
        }
        self.find_clear();
        self.ui.set_pills_shown(false);
        self.ui.set_tag_shown(false);
        self.ui.set_prompt_shown(false);
        self.ui.set_prompt_typing(false);
        self.ui.set_status_shown(false);
        self.ui.set_volume_shown(false);
        set_hover(0, false);
        self.ui.set_song_shown(false);
    }

    fn update_region(&mut self) {
        // Only the ring, the prompt bar and a status pill that asks (or records) take clicks, and a busy one's × while the
        // cursor is on it; other status pills let them through
        core::hook::ring_open(self.ring.is_some()); // Esc closes it
        let interactive = self.ring.is_some() || self.prompt.is_some() || self.asking() || self.recording || self.on_stop();
        let turned = interactive && self.click_through;
        if interactive == self.click_through {
            self.click_through = !interactive;
            win::set_click_through(self.overlay, self.click_through);
            self.ui.window().request_redraw();
        }
        let mut rects = Vec::new();
        if let Some(r) = &self.ring {
            // With room for a leaning pill's label (elastic_tick), which the region would cut off
            let e = &pure::ELASTIC;
            let m = self.px(e.lean * (1.0 + e.label));
            // A sphere's discs move every tick: the box they stay in, until a tapped one has opened and holds still (then
            // its discs and its caption)
            match r.sphere.as_ref().filter(|_| !r.tap || Instant::now() < r.open) {
                Some(s) => rects.push(s.bbox),
                None => rects.extend(r.items.iter().chain(&r.back).map(|i| R::new(i.rect.x - m, i.rect.y - m, i.rect.w + 2.0 * m, i.rect.h + 2.0 * m))),
            }
            rects.extend(r.sphere.as_ref().filter(|_| r.tap && r.hovered.is_some() && Instant::now() >= r.open).map(|s| s.caption_rect));
            // (a name tag's text is drawn only inside the region: while it shows and fades out)
            rects.extend(r.tag.as_ref().filter(|t| t.on.is_some() || Instant::now() < t.until).map(|t| t.rect));
            // the rings it is beside: their labels show, and a click on them does nothing
            for p in &self.parents {
                rects.extend(p.ring.items.iter().chain(&p.ring.back).map(|i| i.rect));
            }
        }
        if let Some(p) = &self.prompt {
            rects.push(p.rect);
            rects.extend(p.menu.as_ref().map(|m| m.0));
            rects.extend(self.peek.as_ref().map(|p| p.1));
            rects.extend(p.find.as_ref().and_then(|f| f.acts.as_ref()).map(|a| a.rect));
        }
        if let Some(s) = &self.status {
            rects.push(s.rect);
        }
        if let Some(v) = &self.volume {
            rects.push(v.rect);
        }
        let (x, y) = self.cursor_local();
        if interactive && pointer_news(turned, (x, y), &self.last_region, &rects) {
            let position = slint::LogicalPosition::new(x / self.scale, y / self.scale);
            self.ui.window().dispatch_event(slint::platform::WindowEvent::PointerMoved { position });
        }
        if rects != self.last_region {
            win::set_region(self.overlay, &rects);
            let tuple = |r: &R| (r.x, r.y, r.w, r.h);
            let (old, new): (Vec<_>, Vec<_>) = (self.last_region.iter().map(tuple).collect(), rects.iter().map(tuple).collect());
            if let Some((x, y, w, h)) = pure::repaint_box(&old, &new, self.repaint) {
                self.repaint = (x, y, w, h);
                let (x, y, w, h) = self.to_logical(R::new(x, y, w, h));
                self.ui.set_repaint_x(x);
                self.ui.set_repaint_y(y);
                self.ui.set_repaint_w(w);
                self.ui.set_repaint_h(h);
            }
            self.last_region = rects;
        }
    }

    // A shape fades out where it is, shrinking to .92 (only fading under reduced motion)
    fn retire(&mut self, shape: Shape, fade_ms: u32) {
        let _ = self.comp.opacity(&shape, 0.0, fade_ms, 0);
        if !store::reduced_motion() {
            let _ = self.comp.scale(&shape, None, 0.92, fade_ms, 0);
        }
        self.dying.push((shape, Instant::now() + Duration::from_millis(fade_ms as u64 + 40)));
    }

    fn set_activatable(&self, yes: bool) {
        if yes {
            win::set_ex_style(self.overlay, Default::default(), WS_EX_NOACTIVATE);
        } else {
            win::set_ex_style(self.overlay, WS_EX_NOACTIVATE, Default::default());
        }
    }

    fn handle(&mut self, m: Msg) {
        match m {
            // Pick on screen's pills are only dragged (place_tick): a click chooses or edits nothing
            Msg::PillClicked(_) | Msg::EditPill(_) if self.place.is_some() => {}
            // A click on a sub ring's back arrow (the row after the items'): held, as entering it does; left open for
            // clicking, its ring opens for clicking (Core::ring_back)
            Msg::PillClicked(i) if self.ring.as_ref().is_some_and(|r| r.back.is_some() && i == r.items.len()) => {
                if let (Some(tap), Some((ring, at))) = (self.ring.as_ref().map(|r| r.tap), self.way_back()) {
                    core::emit(if tap { UiEvent::RingBack { ring, at } } else { UiEvent::SubRing { ring, at, back: true } });
                }
            }
            Msg::PillClicked(i) => {
                let i = self.clicked(i);
                match self.ring.as_ref().and_then(|r| r.items.get(i)).filter(|it| !it.dial).map(|it| (it.id.clone(), it.turn.then(|| it.folder.clone()))) {
                    // a Next or Previous pill: its page in place, the ring stays (Core::bookmarks_sub)
                    Some((_, Some(page))) => core::emit(UiEvent::SubRing { ring: page, at: (0.0, 0.0), back: false }),
                    Some(_) if self.ring.as_ref().is_some_and(|r| r.items[i].field) => self.field_open(i),
                    Some((id, None)) => {
                        self.choose(i);
                        core::emit(UiEvent::Choose { pill: id });
                    }
                    None => {}
                }
            }
            // The core opens Settings on that pill; in clipboard history's ring it pins or unpins the copy, the ring stays
            Msg::EditPill(i) => {
                let i = self.clicked(i);
                if let Some(id) = self.ring.as_ref().and_then(|r| r.items.get(i)).map(|it| it.id.clone()).filter(|id| core::clipboard::ring::is_clip(id)) {
                    core::emit(UiEvent::ClipPin { id });
                } else if let Some(id) = self.ring.as_ref().and_then(|r| r.items.get(i)).map(|it| it.id.clone()) {
                    self.dismiss_ring();
                    core::emit(UiEvent::EditPill { pill: id });
                }
            }
            Msg::Submit(text) => self.submit(text),
            // Escape: the mic's menu goes first, then the option under the bar, then the bar (listening is cancelled with
            // it: UiEvent::Cancel)
            Msg::Cancel => {
                if self.prompt.as_ref().and_then(|p| p.find.as_ref()).is_some_and(|f| f.acts.is_some()) {
                    self.acts_close(); // a row's actions list: only it
                } else if self.prompt.as_ref().is_some_and(|p| p.menu.is_some()) {
                    self.mic_menu_close();
                } else if let Some(c) = self.prompt.as_mut().and_then(|p| p.cont.as_mut()).filter(|c| c.shown) {
                    (c.shown, c.dismissed) = (false, true);
                    self.ui.set_cont_shown(false);
                } else if let Some(ring) = self.prompt.as_ref().and_then(|p| p.bm.clone()) {
                    // a ring of bookmarks' Search: the ring goes (the core's Escape; the bar has the keys, T35)
                    core::emit(UiEvent::BookmarkSearch { ring, typed: Typed::Esc });
                } else {
                    self.cancel_prompt();
                }
            }
            // Typing stops listening (the words on their way still come)
            Msg::PromptEdited => {
                self.mic(voice::MicIn::Typed);
                self.prompt_edited();
            }
            Msg::Mic(input) => {
                self.mic(input);
            }
            Msg::MicMenu => self.mic_menu(),
            Msg::MicPick(i) => {
                let id = self.prompt.as_ref().and_then(|p| p.menu.as_ref()).and_then(|m| m.1.get(i.max(0) as usize).cloned());
                if let Some(id) = id {
                    core::emit(UiEvent::Voice(voice::Ask::Device(id.clone())));
                    self.voice["device"] = id.into();
                }
                self.mic_menu_close();
            }
            Msg::MicHold => {
                let on = self.voice["hold"] != true;
                core::emit(UiEvent::Voice(voice::Ask::Hold(on)));
                self.voice["hold"] = on.into();
                self.ui.set_menu_hold(on);
            }
            Msg::MicMenuClose => self.mic_menu_close(),
            Msg::FindMove(key) => self.find_move(&key),
            Msg::FindOpen(i, gen, reveal) => self.find_do(i, gen, if reveal { Pick::Reveal } else { Pick::Open }),
            Msg::FindCopy(i, gen) => self.find_do(i, gen, Pick::Copy),
            Msg::FindKey(pick) => self.find_key(pick),
            Msg::FindAct => {
                if self.prompt.as_ref().is_some_and(|p| p.find.is_some()) {
                    core::emit(UiEvent::FilesSettings);
                    self.cancel_prompt();
                }
            }
            Msg::FindHover => {
                if let Some(f) = self.prompt.as_mut().and_then(|p| p.find.as_mut()) {
                    f.settled = true;
                }
            }
            Msg::FindPeek => self.find_peek(),
            Msg::FindActs(i, gen) => self.find_acts(i, gen),
            Msg::ActsMove(key) => {
                if let Some(i) = self.prompt.as_mut().and_then(|p| p.find.as_mut()).and_then(|f| f.acts_move(&key)) {
                    self.ui.set_acts_picked(i as i32);
                }
            }
            Msg::ActsRun(i) => self.acts_run(i),
            Msg::ActsHover(i) => {
                if let Some(a) = self.prompt.as_mut().and_then(|p| p.find.as_mut()).and_then(|f| f.acts.as_mut()).filter(|a| (i as usize) < a.items.len()) {
                    a.picked = i as usize;
                    self.ui.set_acts_picked(i);
                }
            }
            Msg::FindAway => {
                self.acts_close();
                self.rename_cancel();
            }
            Msg::FindRename => self.find_rename(),
            Msg::RenameDone(name) => self.rename_done(name),
            Msg::RenameCancel => self.rename_cancel(),
            Msg::FindRestore => self.find_restore(),
            Msg::ContGo => {
                if let Some(page) = self.prompt.as_ref().and_then(|p| p.cont.as_ref()).filter(|c| c.shown).and_then(Cont::page) {
                    self.send_prompt(self.ui.get_prompt_text().to_string(), Some(page));
                }
            }
            // As a new conversation: as Enter sends one (a Jev bar asks Jev first)
            Msg::ContNew => {
                if let Some(c) = self.prompt.as_mut().and_then(|p| p.cont.as_mut()).filter(|c| c.shown) {
                    (c.shown, c.dismissed) = (false, true);
                    self.ui.set_cont_shown(false);
                    self.submit(self.ui.get_prompt_text().to_string());
                }
            }
            Msg::Page(text) => self.answer.page_message(&self.comp, &text),
            Msg::ClosePanel => self.answer.close(&self.comp),
            Msg::HeaderPress => self.answer.header_press(),
            Msg::HeaderDrag(dx, dy) => self.answer.drag(&self.comp, dx, dy),
            Msg::HeaderDragEnd => self.answer.drag_end(&self.comp),
            Msg::PanelHistory => self.answer.history(),
            Msg::PanelPin(on) => self.pin_panel(on),
            Msg::SettingsPage(text) => self.settings.page_message(&text),
            Msg::CloseSettings => {
                self.settings.request_close();
                self.start_ticker();
            }
            Msg::SettingsMinimized(on) => self.settings.minimized(on),
            Msg::NotesPage(text) => {
                self.notes.page_message(&self.comp, &text);
                self.start_ticker(); // it may be fading out
            }
            Msg::NotesDrop(text, paths) => self.notes.dropped(&text, paths),
            Msg::CloseNotes => {
                self.notes.close(&self.comp, true);
                self.start_ticker();
            }
            Msg::ClipPage(text) => {
                self.clip.page_message(&self.comp, &text);
                self.start_ticker(); // it may be fading out
            }
            Msg::CloseClip => {
                self.clip.close(&self.comp, true);
                self.start_ticker();
            }
            Msg::Attach(paths) => {
                if self.prompt.as_ref().is_some_and(|p| p.accept.is_some()) {
                    self.add_files(paths);
                    self.focus_bar(); // a drop leaves Explorer active
                }
            }
            Msg::Pick => {
                let Some(p) = self.prompt.as_mut() else { return };
                let Some(acc) = &p.accept else { return };
                p.picking = true;
                attach::pick(self.overlay, format!("Files {} can read", acc.name), acc.extensions(&self.file_kinds));
            }
            Msg::Picked(paths) => {
                let Some(p) = self.prompt.as_mut() else { return };
                p.picking = false;
                self.add_files(paths);
                self.focus_bar();
            }
            Msg::RemoveChip(i) => {
                if let Some(p) = self.prompt.as_mut().filter(|p| i < p.files.len()) {
                    attach::discard_paste(&p.files.remove(i).path);
                    self.refresh_chips();
                }
            }
            Msg::Thumb(path, pixels) => {
                let Some(p) = self.prompt.as_mut() else { return };
                let Some(f) = p.files.iter_mut().find(|f| f.path == path && f.thumb_pending) else { return };
                f.set_thumb(pixels);
                self.refresh_chips();
            }
            Msg::Foreground(h) => {
                // A browser's address bar is found now (while sites are used), so a press there reads it at once
                core::site::warm(h.0 as isize);
                // A ring left open for clicking goes when another program comes to the front (Alt+Tab, the lock screen);
                // a held one is the hook's (its hold is given up)
                if self.ring.as_ref().is_some_and(|r| r.tap) && !win::is_own(h) {
                    self.dismiss_ring();
                }
                // Handed to the overlay with nothing of it up (a row act's menu or dialog closed): it goes back. Another
                // program's window the user went to since is the one to go back to then (last_other_foreground)
                if h == self.overlay || h == self.comp.hwnd {
                    self.give_back_front();
                } else if self.prompt.is_none() && !win::is_own(h) && unsafe { IsWindowVisible(h) }.as_bool() {
                    self.bar_from.set(HWND::default());
                }
                self.answer.foreground(&self.comp, h);
                self.notes.foreground(&self.comp, h);
                self.clip.foreground(&self.comp, h);
                self.settings.foreground(h);
            }
            Msg::AskAnswer(send) => self.answer_ask(send),
            Msg::ColorsChanged => {
                self.fresh_glass();
                self.settings.set_mode(&store::snapshot());
            }
            Msg::Event(ev) => core::with(|c| c.ui_event(self, ev)),
            Msg::Core(m) => core::with(|c| c.on_msg(self, m)),
            Msg::Call(f) => f(self),
        }
        self.update_region();
        self.reschedule(false);
    }

    // The core's UI commands as JSON (from a worker: core::CoreMsg::Command)
    pub fn command(&mut self, v: Value) {
        match v["cmd"].as_str().unwrap_or("") {
            "ring" => self.show_ring(&v),
            // `code` (index + 1) names the pill (a pill's own hotkey); without one the hovered pill is chosen
            "release" => {
                let code = v["code"].as_i64().unwrap_or_else(|| HOVER.with(|h| h.get()) as i64);
                self.release(code, v["keep"].as_bool().unwrap_or(false));
            }
            "dismiss" => self.dismiss_ring(),
            "hud" => {
                let s = |k: &str| v[k].as_str().unwrap_or("");
                let shown = self.status.as_ref().map(|st| (st.ask.is_some(), st.said.as_str()));
                // (another run's progress waits for its next tick while a step copies the screen: it would be in the copy)
                if v["tick"] == true && (self.late_hold > 0 || !pure::tick_shows(shown, s("pill"))) {
                    return;
                }
                let ms = store::notice_ms(&store::snapshot(), v["ms"].as_u64().unwrap_or(1100));
                if !s("text").is_empty() {
                    self.status_for(s("pill"));
                }
                self.status_pill(s("text"), ms, [s("verdict"), s("pct"), s("tone")]);
                if let Some(st) = self.status.as_mut() {
                    st.said = s("pill").to_string();
                }
            }
            "jev-bar" => {
                let text = self.ui.get_prompt_text().to_string();
                let Some(p) = self.prompt.as_mut().filter(|p| p.jev_q.as_deref() == Some(text.as_str()) && !p.jev_answered) else { return };
                p.jev_answered = true;
                let ask = p.ask.clone();
                let s = |k: &str| v[k].as_str().unwrap_or("").to_string();
                self.ui.set_jev_verdict(s("verdict").into());
                self.ui.set_jev_pct(s("pct").into());
                self.ui.set_jev_tone(s("tone").into());
                self.ui.set_jev_ask(ask.into());
                self.ui.set_jev_state(2);
            }
            "jev-pass" => {
                if let Some(p) = self.prompt.take_if(|p| p.jev_q.is_some()) {
                    self.bar_to_panel(p);
                }
            }
            // The run behind a bar waiting on Jev ended without Jev's answer (an error, a stop): the bar closes rather
            // than spin on. `bar`: only that opening of the bar.
            "jev-close" => {
                let bar = v["bar"].as_u64();
                if let Some(p) = self.prompt.take_if(|p| p.jev_q.is_some() && !p.jev_answered && bar.is_none_or(|b| p.bar == b)) {
                    self.close_bar(p);
                }
            }
            "answer" => self.answer_file(&v),
            "files" => self.find_open(&v),
            "try-bar" | "ask-bar" => self.try_open(&v),
            // a Type it run done without an answer (stopped, its wait was up): its bar goes
            "ask-bar-close" => {
                if let Some(mut p) = self.prompt.take_if(|p| p.ask_id.is_some() && p.ask_id == v["ask"].as_u64()) {
                    p.ask_id = None;
                    self.close_bar(p);
                }
            }
            // Voice input's ops for a bar that listens ({bar, op: voiceReady, voicePartial, …}, core/voice)
            "voice" => self.mic_heard(&v),
            "find" => self.find_reply(&v),
            "find-rank" => self.find_rank(&v),
            "find-more" => self.find_more(&v),
            "find-meaning" => self.find_meaning(&v),
            "row-act" => self.row_act(&v),
            "continue" => self.cont_reply(&v),
            // Render element's frame: `rect` (screen px, left, top, right, bottom: the target grown by the stroke),
            // `color` [r, g, b], `thickness` and `radius` in device px, `anim`, `ms` it stays
            "mark" => {
                let n = |i: usize| v["rect"][i].as_i64().unwrap_or(0) as i32;
                let c = |i: usize| v["color"][i].as_u64().unwrap_or(0) as u8;
                let px = |k: &str| v[k].as_f64().unwrap_or(0.0) as f32;
                let style = pure::BoxStyle {
                    color: (c(0), c(1), c(2)),
                    thickness: px("thickness"),
                    radius: px("radius"),
                    anim: pure::BoxAnim::named(v["anim"].as_str()),
                    stays_ms: v["ms"].as_u64().unwrap_or(0),
                };
                crate::mark::show(&self.comp, [n(0), n(1), n(2), n(3)], style);
            }
            "unmark" => crate::mark::hide(),                                 // a Screenshot step: the box isn't in it
            "mark-hold" => crate::mark::hold(v["ms"].as_u64().unwrap_or(0)), // a Pick one right after it is open
            // A step copies the screen (LateHold). The pill comes back a moment after: the next Screenshot may hold it at once
            "late-hold" => {
                let on = v["on"] == true;
                self.late_hold = late_hold_next(self.late_hold, on);
                if !on {
                    slint::Timer::single_shot(LATE_BACK, || {
                        with(|a| {
                            if a.status.is_none() && a.late_busy.is_some() && core::running() && a.late_pill() {
                                a.update_region();
                                a.reschedule(false);
                            }
                        })
                    });
                }
            }
            // The screen picker (a Screenshot's region, Pick a color's pixel) on the frame its step staged
            "pick" => {
                let id = v["id"].as_u64().unwrap_or(0);
                let mode = if v["mode"] == "point" { crate::picker::Mode::Point } else { crate::picker::Mode::Region };
                crate::picker::open(id, mode, move |picked| core::engine::pick_answer(id, picked));
            }
            "pick-close" => crate::picker::close(v["id"].as_u64().unwrap_or(0)),
            "cloak-settings" => self.settings.cloak(v["on"] == true), // Try it's Screenshot: nor is Settings
            "recording" => self.set_recording(v["on"] == true, v["text"].as_str().unwrap_or("")),
            // A follow-up the core couldn't start (answers::follow_up_later): the page gets its question back
            "followup-failed" => {
                self.answer.followup_failed(v["nonce"].as_str());
                let e: String = v["error"].as_str().unwrap_or("").chars().take(40).collect();
                self.hud(&format!("Follow-up: {e}"), 3000);
            }
            "cancel-search" => {
                if self.answer.waiting() {
                    self.answer.close(&self.comp);
                }
                if let Some(p) = self.prompt.take_if(|p| p.jev_q.is_some()) {
                    self.close_bar(p);
                }
            }
            // The Chat panel step's Close: whatever it shows (a turn still streaming goes on writing its page)
            "panel-close" => self.answer.close(&self.comp),
            // The conversation's title from the history (answers::panel_title, title.rs): the header, if it shows that page
            "panel-title" => self.answer.panel_title(v["file"].as_str().unwrap_or(""), v["title"].as_str().unwrap_or("")),
            // A Note step: {do, note, show, quote + src | text | files, hud, target (the press's window)} (Notes::step);
            // the status pill says how it went
            "note" => {
                self.fresh_glass();
                let (text, ms) = self.notes.step(&self.comp, &v);
                self.hud(&text, ms);
            }
            "notes-loaded" => {
                self.fresh_glass(); // (it runs the note steps that waited for the file)
                if let Some(problem) = self.notes.loaded(&self.comp, &v) {
                    self.hud(&problem, 4000);
                }
            }
            "notes-thumb" => self.notes.thumb(&v), // a note's file row's preview (files::thumbs::cards)
            // An Ask me step done without a pick (the run stopped, its wait was up): its ring goes, if still on screen
            "ask-close" => {
                let ring = format!("{}{}", core::engine::ASK, v["ask"].as_u64().unwrap_or(0));
                if self.ring.as_ref().is_some_and(|r| r.id == ring) {
                    self.dismiss_ring();
                }
            }
            "quit" => self.quit(),
            _ => {}
        }
    }

    // Exit (the tray's Exit and Restart, WM_CLOSE on the host window): the tray icon goes at once, the core stops what
    // runs, and answer turns are stopped so they write what arrived (their pages aren't left pending); an open note closes
    // so its last edit is saved; the event loop ends once they have, or after QUIT_WAIT
    pub fn quit(&mut self) {
        if self.quit_by.is_some() {
            return;
        }
        look::stop();
        core::tray::remove();
        core::emit(UiEvent::Exit);
        core::answers::stop_all();
        self.notes.quit(&self.comp);
        self.clip.close(&self.comp, false);
        self.quit_by = Some(Instant::now() + QUIT_WAIT);
        self.start_ticker();
    }

    // pill: a right click on a ring pill asked for its editor
    pub fn open_settings(&mut self, pill: Option<&str>) {
        if !self.settings.open(pill.filter(|p| !p.is_empty())) {
            offer_webview2();
        }
    }

    // The ring trigger came up: the hovered pill is chosen (its id), or the ring stays as a tap ring (keep) or goes
    pub fn release_hovered(&mut self, keep: bool) -> Option<String> {
        let code = HOVER.with(|h| h.get());
        // Released on a ring of bookmarks' Search: it opens; its field open, the ring stays for clicking (field_open)
        if let Some(n) = usize::try_from(code - 1).ok().filter(|&n| self.ring.as_ref().is_some_and(|r| r.items.get(n).is_some_and(|it| it.field))) {
            self.field_open(n);
        }
        if self.ring_field() {
            self.release(0, true);
            return None;
        }
        let it = self.ring.as_ref().and_then(|r| usize::try_from(code - 1).ok().and_then(|n| r.items.get(n)));
        // a dial is turned, never chosen: released over one, nothing is
        let (code, id) = match it {
            Some(it) if it.dial => (0, None),
            it => (code, it.map(|it| it.id.clone())),
        };
        self.release(code as i64, keep);
        id
    }

    // The hovered pill's id when it is a dial (the wheel turns it: Core::on_hook)
    pub fn hovered_dial(&self) -> Option<String> {
        let ring = self.ring.as_ref().filter(|_| self.place.is_none())?;
        ring.hovered.and_then(|n| ring.items.get(n)).filter(|it| it.dial).map(|it| it.id.clone())
    }

    // The wheel turned the hovered dial: the pointer hides (reschedule) until it moves or leaves the dial, or the ring goes.
    // Hidden as the ring's hideCursor is, system-wide (win::hide_cursor), so the ring's click-through areas don't matter
    pub fn dial_notched(&mut self) {
        let at = self.cursor_local();
        if let Some(ring) = self.ring.as_mut() {
            if let Some(n) = ring.hovered.filter(|&n| ring.items.get(n).is_some_and(|it| it.dial)) {
                ring.dial_hide = Some((n, at));
            }
        }
    }

    // A dial's lane gave its level (None: none): its pill fills to it and shows the number
    pub fn dial_level(&mut self, pill: &str, level: Option<f64>) {
        let Some(ring) = self.ring.as_ref() else { return };
        let Some(n) = ring.items.iter().position(|it| it.dial && it.id == pill) else { return };
        let Some(mut p) = self.pills.row_data(n) else { return };
        (p.level, p.level_text) = match level {
            Some(l) => ((l / 100.0) as f32, format!("{}", l.round() as i64).into()),
            None => (-1.0, SharedString::new()),
        };
        self.pills.set_row_data(n, p);
        if ring.hovered == Some(n) {
            self.sphere_caption();
        }
    }

    // The answer panel follows the settings: text size, details, font, source icons, the pin; the notes panel its pin and
    // where it opens; both pages reduceMotion (html.calm, their only reduced motion), the clipboard panel's too
    pub fn panel_restyle(&mut self, settings: &Value) {
        let p = &settings["panel"];
        let font = crate::fonts::valid(p["font"].as_str().unwrap_or(""));
        let calm = settings["reduceMotion"] == true;
        self.answer.set_look(
            p["view"].as_str().unwrap_or("advanced"),
            p["textSize"].as_str().unwrap_or("m"),
            &font,
            p["favicons"] != false,
            p["openui"] == true,
            calm,
        );
        self.answer.set_click_outside(p["pinned"] == false);
        self.answer.set_keep_ready(p["keepReady"] == true);
        self.notes.set_pinned(settings["notes"]["pinned"] == true);
        self.notes.set_calm(calm);
        self.clip.set_calm(calm);
        self.notes.set_place(settings["notes"]["place"] != "cursor");
    }

    // Every surface's glass follows settings theme; what's on screen takes a new one at once (an open ring keeps its own
    // until it closes). The Settings window has no glass: it follows settings appearance (Settings::set_mode). In the copy
    // of RustyFiles' store its look comes first, unless settings rustyfilesLook is off (look.rs).
    pub fn set_theme(&mut self, settings: &Value) {
        if look::sync(settings) {
            self.relook(settings);
        } else {
            self.dress(settings);
        }
    }

    // RustyFiles' look came, changed or went: its colours, font and text size on the native windows, its glass, and the
    // open pages. A held ring keeps its pills' own colours until it closes.
    pub fn relook(&mut self, settings: &Value) {
        look::paint(&self.ui);
        self.dress(settings);
        self.restyle_rings();
        self.answer.relook(&self.comp, core::answers::panel_theme(settings));
        self.notes.relook(&self.comp);
        self.clip.relook(&self.comp);
        self.settings.relook();
        if self.status.is_some() {
            self.show_status_text(&self.ui.get_status_text(), self.ui.get_status_busy());
        }
    }

    fn dress(&mut self, settings: &Value) {
        self.settings.set_mode(settings);
        let theme = look::current().map(|l| l.theme()).or_else(|| theme_of(&settings["theme"])).unwrap_or_default();
        let changed = self.comp.set_theme(theme);
        // A bar or status pill in its pill's named look takes that look's edits, or Global once the pill wears none
        let worn = self.prompt.iter().map(|p| (&p.id, &p.shape)).chain(self.status.iter().map(|s| (&s.pill, &s.shape)));
        for (pill, s) in worn {
            let Some(old) = self.comp.worn(s) else { continue };
            match theme_of(&core::rings::pill_glass(settings, pill)) {
                Some(t) if t == old => {}
                Some(t) => {
                    let _ = self.comp.wear(s, t);
                }
                None => {
                    let _ = self.comp.unwear(s);
                }
            }
        }
        if changed {
            self.restyle_shown();
        }
    }

    // The bar, the status pill, the volume overlay, the chat panel and the note take the glass again (a new theme, the
    // desktop blurred or not: Comp::refresh_blur)
    fn restyle_shown(&self) {
        let volume = self.volume.iter().flat_map(|v| &v.shapes);
        for s in self.prompt.as_ref().map(|p| &p.shape).into_iter().chain(self.status.as_ref().map(|s| &s.shape)).chain(volume) {
            let _ = self.comp.restyle(s);
        }
        self.answer.restyle(&self.comp);
        self.notes.restyle(&self.comp);
        self.clip.restyle(&self.comp);
    }

    // Windows' transparency effects may have changed (a ring, bar, overlay or panel about to make its glass, or Windows
    // said so: Msg::ColorsChanged). true when the desktop's blur came or went: what's on screen took it, and the held
    // rings (the one shown and those it's beside) their pills' tints, a lit pill lit again
    fn fresh_glass(&mut self) -> bool {
        if !self.comp.refresh_blur() {
            return false;
        }
        self.settings.set_no_blur(self.comp.no_blur());
        self.restyle_shown();
        self.restyle_rings();
        true
    }

    fn restyle_rings(&mut self) {
        let comp = &self.comp;
        let parents = self.parents.iter_mut().map(|p| (p.ring.leaving, false, &mut p.ring));
        for (lit, back_lit, ring) in self.ring.as_mut().map(|r| (r.hovered, r.back_hot, r)).into_iter().chain(parents) {
            if let Some(t) = &ring.tag {
                let _ = comp.restyle(&t.shape);
            }
            let arrow = ring.items.len();
            for (n, it) in ring.items.iter_mut().chain(ring.back.as_mut()).enumerate() {
                let rest = comp.tint_of(Surface::Pill, comp.worn(&it.shape));
                let Color { R: r, G: g, B: b, .. } = it.edge;
                (it.rest, it.hot, it.deep) = (rest, hot_tint(rest, r, g, b, HOT_TINT), hot_tint(rest, r, g, b, DWELL_TINT));
                let _ = comp.restyle(&it.shape);
                if lit == Some(n) || (back_lit && n == arrow) {
                    let _ = comp.tint(&it.shape, it.hot, 0);
                    let _ = comp.edge(&it.shape, Some(it.edge), 0);
                }
            }
        }
    }

    fn show_ring(&mut self, v: &Value) {
        self.fresh_glass();
        // A held ring's sub ring (nav "in", UiEvent::SubRing) or the ring it came from again ("back") replaces it,
        // centred at "at" (the overlay's px); the trail remembers the way back. "swap": the ring on screen again with its
        // pills for the same press's late text (core hook.rs late_copy): where it is, as far into its open, held or
        // tapped as it was. "page": another page of the same ring (a ring of bookmarks' Next or Previous, core
        // bookmarks::ring) in its place as "swap" does, its new pills opening anew and the one under the pointer waiting
        // for the hover to leave it (RingPicker::paged). Any other ring starts a new trail.
        // The way to the ring it came from (logical px, its ways back, RingPicker::with_swipe / back_slot): a sub ring's from
        // its folder pill to that ring's centre, whatever spot on the pill opened it, so its layout is the folder's; a
        // ring gone back to or swapped keeps the one it was laid out with.
        // A held sub ring opens beside its parent where there's room (pure::beside), which stays, dimmed (stash), and its
        // way back lights that ring again as it was (restore).
        if v["nav"] == "back" && self.restore(v) {
            return;
        }
        let page = v["nav"] == "page";
        let swap = page || v["nav"] == "swap";
        let (back_to, parent_way, was_fixed) = match (v["nav"].as_str().unwrap_or(""), &self.ring) {
            ("in" | "back" | "swap" | "page", None) => return, // closed meanwhile (Escape, a click)
            ("swap" | "page", Some(r)) if r.id != v["ring"].as_str().unwrap_or("") => return, // a sub ring took its place
            ("swap" | "page", Some(r)) => (None, r.toward, false),
            ("in", Some(r)) => {
                let centre = (self.origin.0 as f32 + r.origin.0, self.origin.1 as f32 + r.origin.1);
                let folder =
                    r.leaving.and_then(|n| r.items.get(n)).map(|it| ((r.origin.0 - it.rect.cx()) / self.scale, (r.origin.1 - it.rect.cy()) / self.scale));
                self.trail.push((r.id.clone(), centre, r.leaving, r.toward, r.fixed));
                (None, folder, false)
            }
            ("back", _) => self.trail.pop().map_or((None, None, false), |(_, _, from, way, fixed)| (from, way, fixed)),
            _ => {
                self.trail.clear();
                (None, None, false)
            }
        };
        let at = v["at"].as_array().and_then(|a| Some((a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32)));
        let at = at.map(|(x, y)| (self.origin.0 as f32 + x, self.origin.1 as f32 + y)); // screen px: the monitor may change
                                                                                        // A swapped ring's pills go at once: the new ones take their places as far into the open
        let mut kept = if swap { self.ring.take() } else { None };
        // At its look's fixed spot (core rings::with_spot, place_command; fractions of the work area), the cursor left
        // where it is; a swap stays as it opened, and one gone back to is fixed again at its centre (the trail's)
        let spot = v["spot"].as_object().filter(|_| !swap).and_then(|s| Some((s.get("x")?.as_f64()? as f32, s.get("y")?.as_f64()? as f32)));
        let fixed = kept.as_ref().map_or(spot.is_some() || was_fixed, |k| k.fixed);
        for it in kept.iter().flat_map(|k| k.items.iter().chain(&k.back)) {
            self.comp.remove(&it.shape);
        }
        if let Some(c) = kept.as_mut().and_then(|k| k.sphere.as_mut()).and_then(|s| s.caption.take()) {
            self.comp.remove(&c);
        }
        if let Some(t) = kept.as_mut().and_then(|k| k.tag.take()) {
            self.comp.remove(&t.shape);
            self.ui.set_tag_shown(false);
        }
        // A sub ring or the way back is a hold: the cursor the ring before was still to take along goes now (Ring::jump)
        if let Some(((dx, dy), _)) = self.ring.as_ref().and_then(|r| r.jump).filter(|_| matches!(v["nav"].as_str(), Some("in" | "back"))) {
            let (x, y) = win::cursor();
            win::set_cursor(x + dx.round() as i32, y + dy.round() as i32);
        }
        let carried = kept.as_ref().and_then(|k| k.jump);
        // (a sub ring's parent stays till it's known whether there's room beside it; a swap keeps the rings it's beside)
        if !matches!(v["nav"].as_str(), Some("in" | "swap" | "page")) {
            self.dismiss_ring();
        }
        self.panel_mode = v["panel"].as_str().unwrap_or("").to_string();
        self.panel_monitor = v["monitor"].as_str().unwrap_or("").to_string();
        self.panel_light = v["theme"].as_str() == Some("light");
        if let Some(types) = v["types"].as_object() {
            self.file_kinds = types.iter().map(|(ext, kind)| (ext.clone(), kind.as_str().unwrap_or("").to_string())).collect();
        }
        // (Pick on screen's on the Settings window's monitor)
        let on = if v["place"].is_string() { self.settings.monitor() } else { win::cursor_monitor() };
        self.ensure_visible_on(on);
        let mut parent = if v["nav"] == "in" { self.ring.take() } else { None };
        let cursor = self.cursor_local();
        let mut origin = kept.as_ref().map_or_else(|| at.map_or(cursor, |(x, y)| (x - self.origin.0 as f32, y - self.origin.1 as f32)), |k| k.origin);
        let specs: Vec<&Value> = v["items"].as_array().map(|a| a.iter().collect()).unwrap_or_default();
        // settings rings[].look: formation, pill size, gap, distance, middle (pure::ring_layout); the glass is the theme's
        let l = &v["look"];
        let mut ring_look = pure::RingLook {
            middle: pure::Middle::parse(l["middle"].as_str().unwrap_or("")),
            ..pure::RingLook::parse(l["formation"].as_str().unwrap_or(""), l["w"].as_f64(), l["h"].as_f64(), l["gap"].as_f64(), l["distance"].as_f64())
        };
        // Its pills grow with a larger text (RustyFiles' look), so the names keep their room
        let grown = look::zoom().max(1.0);
        (ring_look.w, ring_look.h) = (ring_look.w * grown, ring_look.h * grown);
        let sphere = ring_look.formation == pure::Formation::Sphere;
        // A sphere opens on its own (sphere_tick) and closes as Spring does: drawn back into the cursor; under reduced
        // motion any ring only fades in and out in place (Still)
        let reduced = store::reduced_motion();
        let motion = pure::ring_motion(l["motion"].as_str().unwrap_or(""), sphere, reduced);
        // look.iconBg off: its icon-only pills (and a round back arrow) have no glass at rest, only their icons; a sphere's
        // discs keep theirs
        let no_bg = l["iconBg"] == false && !sphere;
        // look.hoverEdge: the hovered pill's border, its px past the 1 px hairline scaled (a sphere's discs keep theirs)
        let edge_w = if sphere { 1.0 } else { 1.0 + (pure::hover_edge(l["hoverEdge"].as_f64()) - 1.0) * self.scale };
        // look.hoverName (on unless false): a hovered icon-only pill's name in a tag beside it (name_tag; a sphere has its caption)
        let names_on = l["hoverName"] != false && !sphere;
        // a named look's glass (core rings::ring_command): the ring's (its back arrow, a sphere's caption) and each pill's
        let ring_glass = theme_of(&v["glass"]);
        let rest = self.comp.tint_of(Surface::Pill, ring_glass);
        // A sphere: the ball is pure::SPHERE_R a radian at the front and the distance; its discs' size follows from that
        // (the pill size doesn't apply), and their icons are SPHERE_ICON of a disc, the selected one's SPHERE_HOT_ICON that
        let radius = self.px(pure::SPHERE_R + ring_look.distance);
        let disc = if sphere { 2.0 * pure::sphere_slots().radius * radius } else { 0.0 };
        let disc_icon = sphere.then(|| disc / self.scale * pure::SPHERE_ICON * pure::SPHERE_HOT_ICON);
        let looks: Vec<Look> = specs.iter().map(|it| Look::of(it, self.scale, &ring_look, disc_icon)).collect();
        // the items come in ring order (core::rings ring_items), laid out by their count
        let sizes: Vec<(f32, f32)> =
            looks.iter().map(|look| if look.icon_only { (ring_look.icon_d(), ring_look.icon_d()) } else { (ring_look.w, ring_look.h) }).collect();
        let widths: Vec<f32> = sizes.iter().map(|(w, _)| *w).collect();
        let tagged = names_on && looks.iter().any(|look| look.icon_only);
        // settings rings[].pick; past in the overlay's px
        let p = &v["pick"];
        let ways = ["backSwipe", "backArrow", "backCentre"].map(|k| p[k].as_bool());
        let pick = pure::RingPick::parse(p["sub"].as_str().unwrap_or(""), p["hoverMs"].as_f64(), p["past"].as_f64(), ways);
        // A held sub ring's ways back toward the ring it came from (logical px), where the ring can take them (it rests or
        // drags past): its back arrow's slot (pure::back_slot), else with swipe back a way out between its pills, laid out
        // as Settings shows them (RingPicker::with_swipe). A sphere picks by turning, so it has neither (its centre goes
        // back). Without its folder pill, from here.
        let way_up = parent_way
            .or_else(|| {
                let (x, y) = self.trail.last()?.1;
                Some(((x - self.origin.0 as f32 - origin.0) / self.scale, (y - self.origin.1 as f32 - origin.1) / self.scale))
            })
            .filter(|t| t.0.hypot(t.1) >= 1.0 && !self.trail.is_empty());
        let toward = way_up.filter(|_| !sphere && (pick.hover || pick.past > 0.0));
        // Beside the ring it came from, which stays (stash), laid out as that ring lies (pure::beside), if its pick.beside
        // says so (pure::opens_beside: never by a sphere); without room, off, or a sphere itself, it takes that ring's
        // place, and the rings that one was beside go too
        // (late text's pills for a ring beside its parent: placed again beside it, from where it first opened)
        let opened = kept.as_ref().map(|k| k.opened).or(at.map(|(x, y)| (x - self.origin.0 as f32, y - self.origin.1 as f32)));
        let on = |r: &Ring| pure::opens_beside(p["beside"].as_bool(), if r.sphere.is_some() { pure::Formation::Sphere } else { pure::Formation::Circle });
        let beside = match &parent {
            _ if sphere => None,
            Some(r) if on(r) => self.beside_of(r, opened, &sizes, &ring_look),
            None if swap => self.parents.last().filter(|q| on(&q.ring)).and_then(|q| self.beside_of(&q.ring, opened, &sizes, &ring_look)),
            _ => None,
        };
        if beside.is_none() {
            if let Some(p) = parent.take() {
                self.dismiss(p);
            }
            self.close_parents();
        }
        // (beside it, no arrow and no swipe: its parent's pills are its way back, RingPicker::with_beside)
        let swipe = toward.filter(|_| beside.is_none() && pick.back_swipe && !pick.back_arrow);
        let (centres, way) = match (&beside, toward.filter(|_| pick.back_arrow)) {
            (Some(b), _) => {
                origin = (self.px(b.origin.0), self.px(b.origin.1));
                (b.centres.clone(), None)
            }
            (None, Some(t)) => {
                let (k, w, mut pos) = pure::back_slot(&widths, &ring_look, t);
                let at = pos.remove(k);
                (pos, Some((at, if w < ring_look.w { (w, w) } else { (ring_look.w, ring_look.h) })))
            }
            (None, None) => (pure::ring_layout(&widths, &ring_look), None),
        };
        let mut rects: Vec<R> = centres
            .into_iter()
            .zip(&sizes)
            .map(|((dx, dy), (w, h))| R::centered(origin.0 + self.px(dx), origin.1 + self.px(dy), self.px(*w), self.px(*h)))
            .collect();
        let mut way_back = way.map(|((dx, dy), (w, h))| R::centered(origin.0 + self.px(dx), origin.1 + self.px(dy), self.px(w), self.px(h)));
        // Every disc starts on the centre (sphere_tick places them), and the box the ball moves into the screen by is
        // what its discs may cover at any turn and its caption under it, which leaves the pointer room to turn it all the
        // way in any direction
        if sphere {
            for r in &mut rects {
                *r = R::centered(origin.0, origin.1, disc, disc);
            }
        }
        let reach = radius * pure::SPHERE_EXTENT;
        let below = (radius * pure::SPHERE_LIMB + self.px(CAPTION_GAP + PILL_H)).max(reach);
        let mut sphere_box = R::new(origin.0 - reach, origin.1 - reach, 2.0 * reach, reach + below);
        let mut jump = carried;
        let tapped = kept.as_ref().is_some_and(|k| k.tap);
        // (beside its parent it is in the screen already, and the cursor never moves for it)
        let bbox = if beside.is_some() {
            None
        } else if sphere {
            (!rects.is_empty()).then_some(sphere_box)
        } else {
            rects.iter().chain(&way_back).copied().reduce(|a, b| a.union(&b))
        };
        if let Some(bbox) = bbox {
            // (a fixed ring: centred on its spot, kept inside as the clamp keeps it)
            let fit = match spot {
                Some(s) => {
                    let (x, y) = pure::spot_box((bbox.x, bbox.y, bbox.w, bbox.h), s, self.size, self.px(MARGIN));
                    R { x, y, ..bbox }
                }
                None => self.clamp(bbox),
            };
            let (dx, dy) = (fit.x - bbox.x, fit.y - bbox.y);
            sphere_box = fit;
            for r in rects.iter_mut().chain(&mut way_back) {
                r.x += dx;
                r.y += dy;
            }
            // Moved into the screen: so is the cursor, by as much (to its centre when it opened at the cursor), so a pick
            // is a move from there in any direction (Kando's "Move pointer to the menu center"). A press that may still be
            // a tap (holdMs: until the core's hold time is up) moves it only once it's held: a tap never moves the mouse.
            // A fixed ring never moves it, swapped or gone back to too: the user goes to its pills.
            let hold = Duration::from_millis(v["holdMs"].as_u64().unwrap_or(0));
            if (dx, dy) != (0.0, 0.0) {
                origin = (origin.0 + dx, origin.1 + dy);
                match pure::ring_jump((dx, dy), carried, hold, tapped, Instant::now()) {
                    _ if fixed => {}
                    pure::Jump::Now => win::set_cursor(self.origin.0 + (cursor.0 + dx).round() as i32, self.origin.1 + (cursor.1 + dy).round() as i32),
                    pure::Jump::Later(d, at) => jump = Some((d, at)),
                }
            }
        }

        // a row or a column opens and closes along itself, left to right or top to bottom, and a grid ring by ring (its
        // ring order); beside its parent, as it was laid out
        let line = match beside.as_ref().map(|b| b.kind) {
            Some(pure::Placed::Row) => Some(pure::Line::Row),
            Some(pure::Placed::Column) => Some(pure::Line::Column),
            Some(pure::Placed::Circle) => None,
            None => pure::ring_line(&widths, &ring_look),
        };
        let grid = beside.is_none() && pure::ring_grid(&widths, &ring_look).is_some();
        let orders = if line.is_some() || grid || sphere { (0..rects.len() as u32).collect() } else { clockwise(&rects, origin) };
        let n = rects.len();
        // settings rings[].look.ms: these n pills open in that long, whatever the motion (a sphere and Still keep their own
        // time)
        let speed = if sphere || reduced { 1.0 } else { pure::ring_speed(l["ms"].as_f64(), pure::ring_open_ms(motion, n)) };
        let since = kept.as_ref().filter(|_| !page).map_or(0.0, |k| k.start.elapsed().as_secs_f32() * 1000.0 * speed);
        let mut items = Vec::new();
        let mut names = Vec::new();
        if let Some(p) = parent.take() {
            self.stash(p);
        }
        self.pills.set_vec(Vec::new());
        for ((spec, look), (rect, order)) in specs.iter().zip(looks).zip(rects.into_iter().zip(orders)) {
            // its own named look, else the ring's (core rings::ring_command), worn from the start: its glass made once
            let glass = theme_of(&spec["glass"]);
            // A sphere's disc is drawn from the first tick on (a shape starts unseen)
            let shape = if sphere {
                self.comp.shape_wearing(rect, PILL_RADIUS, Surface::Pill, self.scale, glass)
            } else {
                let (place, size) = self.place(rect, origin);
                let (len, keys) = pure::ring_open_keys_from(motion, n, order, place, size, since);
                let keys: Vec<(f32, R, f32, f32)> = keys.iter().map(|(at, f)| (*at, self.frame_rect(origin, place, f), f.scale, f.opacity)).collect();
                self.comp.shape_wearing(keys[0].1, PILL_RADIUS, Surface::Pill, self.scale, glass).inspect(|s| {
                    let _ = self.comp.frames(s, &keys, pure::at_speed(len, speed), 0);
                })
            };
            let Ok(shape) = shape else { continue };
            let rest = self.comp.tint_of(Surface::Pill, glass);
            let bare = no_bg && look.icon_only;
            if bare {
                let _ = self.comp.bare(&shape, true, 0);
            }
            let (x, y, w, h) = self.to_logical(rect);
            let (r, g, b) = spec["color"].as_str().and_then(hex_rgb).unwrap_or_else(look::accent);
            let label = SharedString::from(spec["label"].as_str().unwrap_or(""));
            let rtl = pure::rtl(&label);
            // A sphere's disc shows only its icon (sized by sphere_tick); its name is the caption's
            if sphere {
                names.push(label.clone());
            }
            self.pills.push(Pill {
                x,
                y,
                w,
                h,
                label: if sphere { SharedString::new() } else { label },
                hot: false,
                icon: look.path.into(),
                icon_box: 24.0,
                icon_color: look.color,
                icon_stroke: look.stroke,
                icon_own: look.own,
                has_img: look.img.is_some(),
                img: look.img.unwrap_or_default(),
                initial: look.initial.into(),
                icon_only: look.icon_only && !sphere,
                elide: spec["elide"] != false, // a name longer than the pill is cut with …, never clipped past its edge
                rtl,
                dx: 0.0,
                dy: 0.0,
                fade: 0.0, // elastic_tick brings it in as the pill opens
                scale: 1.0,
                dial: spec["dial"] == true,
                level: -1.0, // until its lane has read it (UiEvent::Dials)
                level_text: SharedString::new(),
                pinned: spec["pinned"] == true, // a pinned copy of clipboard history (core clipboard::ring)
            });
            items.push(Item {
                id: spec["id"].as_str().unwrap_or("").to_string(),
                prompt: spec["prompt"].as_str().unwrap_or("").to_string(),
                search: spec["search"].as_bool().unwrap_or(false),
                find: spec["find"].as_bool().unwrap_or(false),
                media: spec["media"] == true,
                route: spec["route"].as_bool().unwrap_or(false),
                jev: spec["jev"].as_bool().unwrap_or(false),
                ask: match spec["icon"].as_str().unwrap_or("") {
                    "claude" => "Ask Claude",
                    "gemini" => "Ask Gemini",
                    "openai" => "Ask GPT",
                    _ => "Ask the AI",
                }
                .to_string(),
                accept: Accept::from_json(&spec["accept"]),
                files: spec["files"].as_array().map(|a| a.iter().filter_map(|f| f.as_str().map(PathBuf::from)).collect()).unwrap_or_default(),
                folder: spec["folder"].as_str().unwrap_or("").to_string(),
                dial: spec["dial"] == true,
                turn: spec["turn"] == true,
                field: spec["field"] == true,
                opens: pure::RingPick::parse(spec["folderPick"]["sub"].as_str().unwrap_or(""), spec["folderPick"]["hoverMs"].as_f64(), None, [None; 3]),
                rect,
                shape,
                hot: hot_tint(rest, r, g, b, HOT_TINT),
                deep: hot_tint(rest, r, g, b, DWELL_TINT),
                rest,
                edge: Color { A: 0x73, R: r, G: g, B: b },
                edge_w,
                bare,
                round: look.icon_only,
                order,
                lean: Default::default(),
                pull: Default::default(),
                anchor: 0.0,
                still: true,
                outline: None,
            });
        }
        // The back arrow: a pill's glass of its own, the ring's pills' size, with only Iconoir's undo; its row after the
        // items', out last
        let back = way_back.and_then(|rect| {
            let (place, size) = self.place(rect, origin);
            let (len, keys) = pure::ring_open_keys_from(motion, n + 1, n as u32, place, size, since);
            let keys: Vec<(f32, R, f32, f32)> = keys.iter().map(|(at, f)| (*at, self.frame_rect(origin, place, f), f.scale, f.opacity)).collect();
            let shape = self.comp.shape_wearing(keys[0].1, PILL_RADIUS, Surface::Pill, self.scale, ring_glass).ok()?;
            let _ = self.comp.frames(&shape, &keys, pure::at_speed(len, speed), 0);
            let (x, y, w, h) = self.to_logical(rect);
            let icon = icons::library("undo").unwrap_or("").into();
            self.pills.push(Pill { x, y, w, h, icon, icon_box: 24.0, icon_stroke: true, icon_only: w <= h, scale: 1.0, ..Default::default() });
            let bare = no_bg && w <= h;
            if bare {
                let _ = self.comp.bare(&shape, true, 0);
            }
            let (r, g, b) = look::accent();
            Some(Item {
                id: String::new(),
                prompt: String::new(),
                search: false,
                find: false,
                media: false,
                route: false,
                jev: false,
                ask: String::new(),
                accept: None,
                files: Vec::new(),
                folder: String::new(),
                dial: false,
                turn: false,
                field: false,
                opens: pure::RingPick::default(),
                rect,
                shape,
                hot: hot_tint(rest, r, g, b, HOT_TINT),
                deep: hot_tint(rest, r, g, b, DWELL_TINT),
                rest,
                edge: Color { A: 0x73, R: r, G: g, B: b },
                edge_w,
                bare,
                round: w <= h,
                order: n as u32,
                lean: Default::default(),
                pull: Default::default(),
                anchor: 0.0,
                still: true,
                outline: None,
            })
        });
        // The name tag's glass, unseen till an icon-only pill is hovered (name_tag), over the pills
        let tag_at = R::centered(origin.0, origin.1, self.px(TAG_H), self.px(TAG_H));
        // (a row or a column beside its parent names its pills on the side away from it, not over it)
        let from = beside.as_ref().filter(|b| b.kind != pure::Placed::Circle).map(|b| b.away);
        let tag = tagged.then(|| self.comp.shape_wearing(tag_at, PILL_RADIUS, Surface::Pill, self.scale, ring_glass).ok()).flatten().map(|shape| NameTag {
            shape,
            rect: R::new(0.0, 0.0, 0.0, 0.0),
            line: line.filter(|_| from.is_none()),
            from,
            on: None,
            until: Instant::now(),
        });
        // A sphere's caption: its own row after the pills', filled in as the hover moves (sphere_caption)
        if sphere {
            self.pills.push(Pill { label: SharedString::new(), hot: true, icon_box: 24.0, scale: 1.0, ..Default::default() });
        }
        // The rings it is beside, dimmed, after its own rows: no item has their indices, so a click on them does nothing
        for p in self.parents.iter().rev() {
            for row in &p.rows {
                self.pills.push(row.clone());
            }
        }
        // Each label fades in with its own pill (Pill.fade), and out at the ring's speed
        self.ui.set_ring_speed(speed);
        self.ui.set_reduce_motion(reduced);
        self.ui.set_pills_shown(true);
        let now = Instant::now();
        let start = kept.as_ref().filter(|_| !page).map_or(now, |k| k.start);
        let open_ms = if sphere && !reduced { pure::sphere_open_ms() } else { pure::at_speed(pure::ring_open_ms(motion, n), speed) };
        let open = start + Duration::from_millis(open_ms as u64);
        // (a fixed ring is reached with the cursor: it shows)
        let hide = v["hideCursor"].as_bool() == Some(true) && !fixed;
        let sound = sound::of(&v["sound"]);
        // Its open sound only as a ring opens anew: not for a sub ring, the way back or a swap (the same press's ring)
        let volume = v["sound"]["volume"].as_f64();
        if let Some(s) = sound::event(&v["sound"], "open", volume).filter(|_| v["nav"].is_null()) {
            sound::play(s);
        }
        let choose = sound::event(&v["sound"], "choose", volume);
        // The audio device runs while a ring with a sound is up, so its every hover is heard (reschedule ends it)
        if sound.is_some() != self.warmed {
            self.warmed = sound.is_some();
            if self.warmed {
                sound::warm()
            } else {
                sound::cool()
            }
        }
        let pills = items
            .iter()
            .map(|it| pure::PickPill {
                rect: (it.rect.x, it.rect.y, it.rect.w, it.rect.h),
                folder: !it.folder.is_empty(),
                hover: it.opens.hover,
                hover_ms: it.opens.hover_ms,
            })
            .collect();
        // A sphere has no dragging past (its pills move under the pointer), and its dead zone is its own
        let pick = pure::RingPick { past: if sphere { 0.0 } else { self.px(pick.past) }, ..pick };
        let dead = self.px(if sphere { pure::SPHERE_DEAD } else { DEAD_ZONE });
        // (a sphere's only way back is its centre: always)
        let centre_back = !self.trail.is_empty() && (pick.back_centre || sphere);
        // Beside its parent it picks from where it opened, but no further out than its folder pill's centre, however it
        // opened (pure::beside_pick_at). Swipe back or the Back arrow goes back by pointing at the parent (no arrow is
        // drawn: the parent is there), the way it lies from it (not the folder's: the middle pill of a row or column has
        // none)
        // (the folder's centre and the parent's)
        let folder = self.parents.last().map(|q| &q.ring).and_then(|p| Some((p.items.get(p.leaving?).map(|it| (it.rect.cx(), it.rect.cy()))?, p.origin)));
        let pick_at = match (&beside, opened, folder) {
            (Some(b), Some(a), Some((f, c))) => pure::beside_pick_at(a, f, c, b),
            (Some(_), Some(a), None) => a,
            _ => origin,
        };
        let beside_back = beside.as_ref().filter(|_| pick.back_swipe || pick.back_arrow).and_then(|b| {
            let p = &self.parents.last()?.ring;
            let parent = p.items.iter().chain(&p.back).map(|it| (it.rect.x, it.rect.y, it.rect.w, it.rect.h)).collect();
            Some(pure::BesideBack { parent, folder: p.leaving, toward: (-b.away.0, -b.away.1) })
        });
        let mut picker = pure::RingPicker::new(pick, pick_at, dead, pills, centre_back, back_to, now)
            .on_line(line)
            .on_grid(grid)
            .with_way_back(back.as_ref().map(|b| (b.rect.x, b.rect.y, b.rect.w, b.rect.h)))
            .with_swipe(swipe.map(|t| t.1.atan2(t.0)), self.px(SWIPE_MARGIN))
            .with_beside(beside_back, self.px(SWIPE_MARGIN));
        // shown by a Back (held or not, whichever folder it left through): its own swipe back waits (one per ring)
        if v["nav"] == "back" {
            picker = picker.came_back(back_to);
        }
        // (where the picker sees the pointer: hover_tick's)
        if page {
            picker = picker.paged(match jump {
                Some(((dx, dy), _)) if !tapped => (cursor.0 + dx, cursor.1 + dy),
                _ => cursor,
            });
        }
        if fixed {
            picker = picker.pointed(cursor);
        }
        let held = kept.as_ref().map_or(now + Duration::from_millis(v["holdMs"].as_u64().unwrap_or(0)), |k| k.held);
        // A swapped sphere (the same ring, its late text) keeps its turn, its selection and its ghosts as drawn
        let turned = kept
            .as_mut()
            .and_then(|k| k.sphere.take().map(|s| (s.ctl, s.q, k.hovered, s.drawn)))
            .filter(|(c, ..)| sphere && !page && c.pts.len() == items.len());
        let tap = kept.is_some_and(|k| k.tap);
        if tap {
            picker.set_free();
        }
        let hovered = turned.as_ref().and_then(|t| t.2);
        if sphere && turned.is_none() {
            if self.ghosts.is_none() {
                self.ghosts = self.comp.ghosts(pure::SPHERE_SLOTS).map_err(|e| crate::log(&format!("sphere: no ghost discs: {e}"))).ok();
            }
            if let Some(g) = &self.ghosts {
                let _ = self.comp.ghosts_open(g, disc, self.scale);
            }
        }
        let sphere = sphere.then(|| {
            let (ctl, q, mut drawn) = match turned {
                Some((c, q, _, d)) => (c, q, d),
                None => {
                    let c = pure::SphereCtl::new(items.len());
                    let q = c.base;
                    (c, q, vec![Disc::default(); pure::SPHERE_SLOTS])
                }
            };
            // (the pills' discs are new shapes: drawn from scratch)
            for &i in &ctl.slots {
                drawn[i] = Disc::default();
            }
            let at = (origin.0, origin.1 + radius * pure::SPHERE_LIMB + self.px(CAPTION_GAP + PILL_H / 2.0));
            let caption_rect = R::centered(at.0, at.1, self.px(PILL_H), self.px(PILL_H));
            Sphere {
                q,
                radius,
                disc,
                drawn,
                z: vec![0.0; ctl.pts.len()],
                order: (0..ctl.pts.len()).collect(),
                ctl,
                bbox: sphere_box,
                names,
                caption: self.comp.shape_wearing(caption_rect, PILL_RADIUS, Surface::Pill, self.scale, ring_glass).ok(),
                caption_rect,
                still: None,
            }
        });
        // (its selected pill lit at once: no new hover, no sound)
        if let Some(it) = hovered.and_then(|n| items.get(n)) {
            let _ = self.comp.tint(&it.shape, it.hot, 0);
            let _ = self.comp.edge(&it.shape, Some(it.edge), 0);
            hover_glass(&self.comp, it, true, 0);
        }
        let id = v["ring"].as_str().unwrap_or("").to_string();
        // A Search field open in this ring (swapped for what's typed) stays on its pill, blank under it; gone with it
        if let Some(p) = self.prompt.as_ref().filter(|p| p.bm.is_some()) {
            match items.iter().position(|it| it.field).filter(|_| p.bm.as_deref() == Some(id.as_str())) {
                Some(n) => {
                    let rect = items[n].rect;
                    self.place_bar(rect);
                    if let Some(p) = self.prompt.as_mut() {
                        p.rect = rect;
                    }
                }
                None => self.cancel_prompt(),
            }
        }
        let placed = beside.as_ref().map_or_else(|| pure::placed_of(&widths, &ring_look), |b| Some(b.kind));
        self.ring = Some(Ring {
            id,
            items,
            origin,
            hovered,
            picker,
            leaving: None,
            tap,
            last: now,
            motion,
            magnet: l["magnet"] != false,
            magnet_icons: l["magnetIcons"] == true,
            speed,
            start,
            open,
            opening: true,
            sound,
            choose,
            hide,
            jump,
            sphere,
            held,
            dial_hide: None,
            back,
            back_hot: false,
            toward: way_up,
            going_back: false,
            tag,
            placed,
            opened: opened.unwrap_or(origin),
            still: false,
            fixed,
        });
        if let Some(n) = hovered {
            self.set_hot(n, true);
        }
        self.sphere_caption();
        self.name_tag();
        // What a run shows steps clear of the ring's pills (clear_of_ring)
        if self.status.is_some() {
            let text = self.ui.get_status_text();
            self.show_status_text(&text, self.ui.get_status_busy());
        }
        // (Pick on screen's ring publishes no hover: the hook would choose or turn a dial by it)
        let hovered = hovered.filter(|_| !v["place"].is_string());
        let dial = hovered.and_then(|n| self.ring.as_ref()?.items.get(n)).is_some_and(|it| it.dial);
        set_hover(hovered.map_or(0, |n| n as i32 + 1), dial);
        let dials: Vec<String> = self.ring.as_ref().map(|r| r.items.iter().filter(|it| it.dial).map(|it| it.id.clone()).collect()).unwrap_or_default();
        if !dials.is_empty() {
            core::emit(UiEvent::Dials { pills: dials });
        }
    }

    fn hover_tick(&mut self) {
        self.place_tick();
        let (cx, cy) = self.cursor_local();
        // the pointer hidden over a turned dial shows again once it moves or the dial loses the hover
        if let Some(r) = self.ring.as_mut() {
            if r.dial_hide.is_some_and(|h| !pure::dial_hide_keeps(h, r.hovered, (cx, cy))) {
                r.dial_hide = None;
            }
        }
        // A ring moved into the screen (Ring::jump): the picker sees the cursor where the ring moved it, and still held
        // when its time is up the cursor really goes there; a tap leaves it where it is
        let mut at = (cx, cy);
        if let Some(ring) = self.ring.as_mut() {
            if let Some(((dx, dy), due)) = ring.jump {
                if !ring.tap && Instant::now() >= due {
                    ring.jump = None;
                    win::set_cursor(self.origin.0 + (cx + dx).round() as i32, self.origin.1 + (cy + dy).round() as i32);
                }
                at = (cx + dx, cy + dy);
            }
        }
        // Held: the pie-menu selection (the pill in the direction the cursor moved), its sub rings and dragging past
        // (pure::RingPicker); left open for clicking: the pill under the cursor
        let scale = self.scale;
        let step = match self.ring.as_mut() {
            None => return,
            // (and dragging past, the picker's only act there; none in a ring that moved without the cursor, which isn't
            // where a drag would start)
            Some(ring) if ring.tap => {
                let act = ring.picker.step((cx, cy), Instant::now()).act.filter(|_| ring.jump.is_none());
                at = (cx, cy); // the pill under the cursor leans toward it
                let hovered = match ring.sphere.as_mut() {
                    // A sphere stays as it was turned (its open plays on): the front-most pill under the cursor
                    Some(s) => {
                        s.q = swing(ring.motion, ring.start.elapsed()).mul(s.ctl.q);
                        s.under((cx, cy))
                    }
                    None => ring.items.iter().position(|i| i.rect.contains(cx, cy)),
                };
                // its back arrow lights under the cursor too: a click there goes back (Msg::PillClicked)
                let back = ring.back.as_ref().is_some_and(|b| b.rect.contains(cx, cy));
                pure::PickStep { hovered, dwell: None, act, back }
            }
            // A held sphere turns with the pointer's offset from the centre (logical px); its front pill is the hover
            Some(ring) if ring.sphere.is_some() => {
                let now = Instant::now();
                let dt = now.duration_since(ring.last).as_secs_f32();
                ring.last = now;
                let off = ((at.0 - ring.origin.0) / scale, (at.1 - ring.origin.1) / scale);
                let hovered = ring.sphere.as_mut().and_then(|s| {
                    s.q = swing(ring.motion, now.duration_since(ring.start)).mul(s.ctl.step(dt, off));
                    s.ctl.pick(s.q, ring.hovered, pure::sphere_away(off, now < ring.held))
                });
                ring.picker.step_on(at, hovered, now)
            }
            Some(ring) => ring.picker.step(at, Instant::now()),
        };
        let hovered = step.hovered;
        let Some(ring) = &self.ring else { return };
        // Still (Ring::still) with the springs: no new hover, no act, and nothing the clock alone would change with the
        // pointer where it is (a dwell, the jump, swipe back's pause, the open, a held sphere's tap dead zone)
        let now = Instant::now();
        let calm = hovered == ring.hovered
            && step.back == ring.back_hot
            && step.act.is_none()
            && step.dwell.is_none()
            && (ring.tap || ring.jump.is_none())
            && !ring.picker.waiting(now)
            && now >= ring.open
            && (ring.tap || ring.sphere.is_none() || now >= ring.held);
        if hovered != ring.hovered {
            if let Some(o) = ring.hovered {
                let _ = self.comp.tint(&ring.items[o].shape, ring.items[o].rest, 140);
                let _ = self.comp.edge(&ring.items[o].shape, None, 140);
                hover_glass(&self.comp, &ring.items[o], false, 140);
                self.set_hot(o, false);
            }
            if let Some(n) = hovered {
                if let Some(s) = ring.sound {
                    sound::play(s);
                }
                // A folder pill whose sub ring opens on hover deepens its tint as the hover rests on it
                let tint = if step.dwell.is_some() { (ring.items[n].deep, ring.picker.dwell_ms(Some(n))) } else { (ring.items[n].hot, 140) };
                let _ = self.comp.tint(&ring.items[n].shape, tint.0, tint.1);
                let _ = self.comp.edge(&ring.items[n].shape, Some(ring.items[n].edge), 140);
                hover_glass(&self.comp, &ring.items[n], true, 140);
                self.set_hot(n, true);
            }
            if let Some(r) = self.ring.as_mut() {
                r.hovered = hovered;
            }
            let hovered = hovered.filter(|_| self.place.is_none()); // (none published while placing: show_ring's)
            let dial = hovered.and_then(|n| self.ring.as_ref()?.items.get(n)).is_some_and(|it| it.dial);
            set_hover(hovered.map(|n| n as i32 + 1).unwrap_or(0), dial);
            self.sphere_caption();
            self.name_tag();
        }
        // The back arrow lights and is heard as a pill is
        if let Some(r) = self.ring.as_mut().filter(|r| r.back_hot != step.back) {
            r.back_hot = step.back;
            let (row, sound) = (r.items.len(), r.sound.filter(|_| step.back));
            if let Some(b) = &r.back {
                let _ = self.comp.tint(&b.shape, if step.back { b.hot } else { b.rest }, 140);
                let _ = self.comp.edge(&b.shape, step.back.then_some(b.edge), 140);
                hover_glass(&self.comp, b, step.back, 140);
            }
            self.set_hot(row, step.back);
            if let Some(s) = sound {
                sound::play(s);
            }
        }
        let settled = if self.ring.as_ref().is_some_and(|r| r.sphere.is_some()) { self.sphere_tick() } else { self.elastic_tick(at) };
        if let Some(r) = self.ring.as_mut() {
            r.still = calm && settled;
        }
        if let Some(act) = step.act {
            self.pick_act(act);
        }
    }

    // What the held ring's picker decided: a pill dragged past runs as a clicked one does; a folder's sub ring, or the
    // way back, comes from the core (the ring's pills for this press), which keeps the ring held
    fn pick_act(&mut self, act: pure::PickAct) {
        let Some(ring) = self.ring.as_mut() else { return };
        match act {
            // (a Next or Previous pill dragged past in a ring open for clicking: its page in place, as clicked)
            pure::PickAct::Pick(n) if ring.items.get(n).is_some_and(|it| it.turn) => {
                core::emit(UiEvent::SubRing { ring: ring.items[n].folder.clone(), at: (0.0, 0.0), back: false });
            }
            // (a ring of bookmarks' Search dwelt on or dragged past: its field)
            pure::PickAct::Pick(n) | pure::PickAct::OpenSub(n, _) if ring.items.get(n).is_some_and(|it| it.field) => self.field_open(n),
            pure::PickAct::Pick(n) => {
                // dragged past a dial: it's turned, never chosen
                let Some(id) = ring.items.get(n).filter(|it| !it.dial).map(|it| it.id.clone()) else { return };
                self.choose(n);
                core::emit(UiEvent::Choose { pill: id });
            }
            pure::PickAct::OpenSub(n, at) => {
                let Some(folder) = ring.items.get(n).map(|it| it.folder.clone()) else { return };
                ring.leaving = Some(n);
                core::emit(UiEvent::SubRing { ring: folder, at, back: false });
            }
            // once: the ticks till the core's ring arrives ask nothing more
            pure::PickAct::Back if !std::mem::replace(&mut ring.going_back, true) => {
                if let Some((ring, at)) = self.way_back() {
                    core::emit(UiEvent::SubRing { ring, at, back: true });
                }
            }
            pure::PickAct::Back => {}
        }
    }

    // A ring of bookmarks' Search chosen (clicked, released on, dwelt on or dragged past): the prompt bar opens in its
    // pill's place, on that pill's glass (its name and icon go), with the keyboard (the trigger's key dropped, T35); the
    // ring stays open for clicking, and what's typed narrows it (Core::bookmarks_search)
    fn field_open(&mut self, n: usize) {
        if self.ring_field() {
            return self.focus_bar();
        }
        let Some(ring) = self.ring.as_mut() else { return };
        let Some(rect) = ring.items.get(n).map(|it| it.rect) else { return };
        let id = ring.id.clone();
        ring.tap = true;
        ring.picker.set_free();
        if let Some(mut row) = self.pills.row_data(n) {
            (row.label, row.icon, row.initial) = Default::default();
            self.pills.set_row_data(n, row);
        }
        if self.prompt.is_some() {
            self.cancel_prompt();
        }
        let Ok(shape) = self.comp.shape(rect, PILL_RADIUS, Surface::Pill, self.scale) else { return };
        let p = Prompt {
            id: String::new(),
            bar: 0,
            search: false,
            jev: false,
            ask: String::new(),
            jev_q: None,
            jev_answered: false,
            rect,
            shape,
            was_active: false,
            accept: None,
            files: Vec::new(),
            chips_h: 0.0,
            picking: false,
            away_until: None,
            find: None,
            cont: None,
            try_id: None,
            ask_id: None,
            listen: false,
            mic: voice::BarMic::default(),
            menu: None,
            bm: Some(id.clone()),
        };
        self.open_bar(p, "Search", "", (Vec::new(), 0.0, false));
        core::emit(UiEvent::BookmarkSearch { ring: id, typed: Typed::Open });
    }

    // A ring of bookmarks' Search field is open (the trigger's release keeps the ring: Core::release)
    pub fn ring_field(&self) -> bool {
        self.prompt.as_ref().is_some_and(|p| p.bm.is_some())
    }

    // The ring a sub ring came from and its centre (the overlay's px): where its way back goes
    fn way_back(&self) -> Option<(String, (f32, f32))> {
        self.trail.last().map(|(id, (x, y), _, _, _)| (id.clone(), (x - self.origin.0 as f32, y - self.origin.1 as f32)))
    }

    // The trigger came up on a held sub ring's lit back arrow: where it goes (Core::release opens it for clicking)
    pub fn release_back(&self) -> Option<(String, (f32, f32))> {
        self.ring.as_ref().filter(|r| !r.tap && r.back.is_some() && r.back_hot)?;
        self.way_back()
    }

    // The hovered pill leans toward the cursor and the part of its edge nearest it stretches after it, its label further
    // still; the others spring back (pure::ELASTIC). Edges stretch once the ring has sprung
    // out: until then a pill's outline isn't where it will be. While it opens each label rides with its glass and fades
    // in as the motion has it, and a Liquid pill's trailing edge is pulled back by its speed. True once open, nothing
    // moved and nothing was drawn.
    fn elastic_tick(&mut self, (cx, cy): (f32, f32)) -> bool {
        let e = &pure::ELASTIC;
        let scale = self.scale;
        let Some(ring) = self.ring.as_mut() else { return false };
        let now = Instant::now();
        let dt = now.duration_since(ring.last).as_secs_f32();
        ring.last = now;
        let stretch = now >= ring.open;
        let opening = std::mem::replace(&mut ring.opening, !stretch);
        let t = now.duration_since(ring.start).as_secs_f32() * 1000.0 * ring.speed;
        let (motion, origin) = (ring.motion, ring.origin);
        // (the back arrow is the row after the items', hovered as `back_hot`)
        let (hovered, arrow, back_hot, magnet, magnet_icons) = (ring.hovered, ring.items.len(), ring.back_hot, ring.magnet, ring.magnet_icons);
        let stadium = |w: f32, h: f32| {
            crate::perf::count("elastic.stadium");
            pure::stadium(w, h, OUTLINE_POINTS)
        };
        let mut drawn = false;
        for (n, it) in ring.items.iter_mut().chain(ring.back.as_mut()).enumerate() {
            let held = if n == arrow { back_hot } else { hovered == Some(n) };
            let (w, h) = (it.rect.w / scale, it.rect.h / scale);
            // (under reduced motion or with its Magnetic switch off no lean and no stretch: only the tint and edge show the hover)
            let ((lx, ly), (px, py), anchor) = if held && pure::leans(magnet, magnet_icons, it.round, motion) {
                let (outline, _) = it.outline.get_or_insert_with(|| stadium(w, h));
                pure::elastic_aim(e, outline, w, h, ((cx - it.rect.cx()) / scale, (cy - it.rect.cy()) / scale))
            } else {
                ((0.0, 0.0), (0.0, 0.0), None)
            };
            (it.lean.tx, it.lean.ty) = (lx, ly);
            (it.pull.tx, it.pull.ty) = if stretch { (px, py) } else { (0.0, 0.0) };
            if let Some(a) = anchor.filter(|_| stretch) {
                it.anchor = a;
            }
            // Held it follows closely; let go it springs back with the bounce
            let (response, z) = if held { (e.speed / 3.0, 0.9) } else { (e.speed, 1.0 - e.bounce) };
            let moving = it.lean.step(dt, response, z) | it.pull.step(dt, response, z);
            if !moving && it.still && !opening {
                continue;
            }
            drawn = true;
            it.still = !moving;
            let _ = self.comp.lean(&it.shape, it.lean.x * scale, it.lean.y * scale);
            let place = ((it.rect.cx() - origin.0) / scale, (it.rect.cy() - origin.1) / scale);
            let f = if stretch { pure::PillFrame::rest((w, h)) } else { pure::ring_open(motion, t, it.order, place, (w, h)) };
            let points: Option<Vec<(f32, f32)>> = if f.pull.abs() > 0.05 {
                // Pulled back toward the cursor at the edge facing it (anchored 200 px behind it)
                let (o, olen) = stadium(f.w, f.h);
                let d = place.0.hypot(place.1).max(1e-3);
                let (ux, uy) = (place.0 / d, place.1 / d);
                let anchor = pure::nearest_at(&o, (-ux * 200.0, -uy * 200.0));
                Some(
                    pure::stretched(&o, olen, (-ux * f.pull, -uy * f.pull), anchor, e.width)
                        .into_iter()
                        .map(|(x, y)| ((x + f.w / 2.0) * scale, (y + f.h / 2.0) * scale))
                        .collect(),
                )
            } else {
                (it.pull.x.hypot(it.pull.y) > 0.05).then(|| {
                    let (outline, len) = it.outline.get_or_insert_with(|| stadium(w, h));
                    pure::stretched(outline, *len, (it.pull.x, it.pull.y), it.anchor, e.width)
                        .into_iter()
                        .map(|(x, y)| ((x + w / 2.0) * scale, (y + h / 2.0) * scale))
                        .collect()
                })
            };
            let _ = self.comp.outline(&it.shape, points.as_deref());
            // The row only when its label moved: a set row redraws the overlay even when it's the same
            if let Some(mut p) = self.pills.row_data(n) {
                let at = (it.lean.x * (1.0 + e.label) + f.label.0, it.lean.y * (1.0 + e.label) + f.label.1, f.label.2);
                if (p.dx, p.dy, p.fade) != at {
                    crate::perf::count("elastic.row");
                    (p.dx, p.dy, p.fade) = at;
                    self.pills.set_row_data(n, p);
                }
            }
        }
        stretch && !opening && !drawn
    }

    // A sphere ring's discs where its turn puts them (pure::disc_pose), growing out of the centre as it opens: each
    // pill's glass laid on the ball by its affine (Comp::disc) with its icon upright on it, sized by how much it faces the
    // viewer (Slint can't skew it), the selected one SPHERE_HOT bigger and its icon SPHERE_HOT_ICON; the ghosts on the
    // other slots (Comp::ghost); and the pills stacked back to front, the selected one on top. A disc that moved under a
    // tenth of a px is left as it is, and a ball that has opened and holds still isn't looked at, so a settled sphere
    // costs next to nothing. True when it was so.
    fn sphere_tick(&mut self) -> bool {
        let scale = self.scale;
        let Some(ring) = self.ring.as_mut() else { return false };
        let Some(s) = ring.sphere.as_mut() else { return false };
        let t = ring.start.elapsed().as_secs_f32() * 1000.0;
        let still = ring.motion == pure::Motion::Still;
        let opened = t >= (if still { pure::STILL_MS } else { pure::sphere_open_ms() }) as f32;
        if opened && s.still == Some((s.q, ring.hovered)) {
            return true;
        }
        s.still = opened.then_some((s.q, ring.hovered));
        let slots = pure::sphere_slots();
        let r = s.disc / 2.0;
        let near = |a: &Disc, b: &Disc| {
            (a.x - b.x).abs() < 0.1
                && (a.y - b.y).abs() < 0.1
                && a.m.iter().zip(b.m).all(|(p, q)| ((p - q) * r).abs() < 0.1)
                && (a.opacity - b.opacity).abs() < 0.002
        };
        for i in 0..pure::SPHERE_SLOTS {
            let pill = s.ctl.slots.iter().position(|&k| k == i);
            let pose = pure::disc_pose(s.q.rotate(slots.c[i]), s.q.rotate(slots.e[i]), s.q.rotate(slots.n[i]), pill.is_some());
            // (under reduced motion each disc is in its place from the start and only fades in)
            let (grow, fade) = if still {
                (1.0, pure::bezier(pure::EASE, t / pure::STILL_MS as f32))
            } else {
                let g = pure::sphere_open(t, pill.map_or(pure::ghost_order(i), |n| n as f32));
                (g, (g * 1.4).clamp(0.0, 1.0))
            };
            let hot = pill.is_some() && pill == ring.hovered;
            let ls = 0.55 + 0.45 * grow.clamp(0.0, 1.15);
            let k = ls * if hot { pure::SPHERE_HOT } else { 1.0 };
            let d = Disc {
                x: ring.origin.0 + pose.x * s.radius * grow,
                y: ring.origin.1 + pose.y * s.radius * grow,
                m: pose.m.map(|v| v * k),
                opacity: pose.opacity * fade,
            };
            if let Some(n) = pill {
                s.z[n] = pose.z + if hot { 3.0 } else { 0.0 };
            }
            let was = s.drawn[i];
            if near(&d, &was) || d.opacity <= 0.0 && was.opacity <= 0.0 {
                continue;
            }
            s.drawn[i] = d;
            let Some(n) = pill else {
                if let Some(g) = &self.ghosts {
                    let _ = self.comp.ghost(g, i, (d.x, d.y), d.m, d.opacity);
                }
                continue;
            };
            let it = &mut ring.items[n];
            let _ = self.comp.disc(&it.shape, (d.x, d.y), s.disc, d.m, d.opacity);
            // Its rect is the ellipse's box (the close and the overlay's region read it)
            let (hw, hh) = (r * d.m[0].hypot(d.m[2]), r * d.m[1].hypot(d.m[3]));
            it.rect = R::new(d.x - hw, d.y - hh, 2.0 * hw, 2.0 * hh);
            if let Some(mut p) = self.pills.row_data(n) {
                let icon = s.disc / scale * pure::SPHERE_ICON * pose.facing * ls * if hot { pure::SPHERE_HOT_ICON } else { 1.0 };
                (p.x, p.y, p.w, p.h) = (it.rect.x / scale, it.rect.y / scale, it.rect.w / scale, it.rect.h / scale);
                (p.scale, p.fade) = (icon / 16.0, d.opacity * pose.icon); // (overlay.slint: a 16 px icon at scale 1)
                self.pills.set_row_data(n, p);
            }
        }
        // Stacked again only when two depths have crossed; the caption stays over them
        if s.order.windows(2).any(|w| s.z[w[0]] > s.z[w[1]]) {
            s.order.sort_unstable_by(|&a, &b| s.z[a].total_cmp(&s.z[b]));
            for &n in &s.order {
                let _ = self.comp.raise(&ring.items[n].shape);
            }
            if let Some(c) = &s.caption {
                let _ = self.comp.raise(c);
            }
        }
        false
    }

    // A sphere ring's caption under the ball: the selected pill's icon and name in a flat glass pill tinted as its disc
    // (one visual that never turns), hidden while nothing is selected
    fn sphere_caption(&mut self) {
        let scale = self.scale;
        let Some(ring) = self.ring.as_mut() else { return };
        let Some(s) = ring.sphere.as_mut() else { return };
        let Some(shape) = s.caption.as_ref() else { return };
        let row = ring.items.len();
        let Some(mut p) = self.pills.row_data(row) else { return };
        match ring.hovered.and_then(|n| Some((n, self.pills.row_data(n)?))) {
            Some((n, pill)) => {
                let name = s.names.get(n).cloned().unwrap_or_default();
                // (a dial's number follows its name: measured with it, 8 px apart as two words)
                let shown = if pill.dial && !pill.level_text.is_empty() { format!("{name}  {}", pill.level_text) } else { name.to_string() };
                self.ui.set_caption_text(shown.into());
                // (overlay.slint's pill row: a 16 px icon, 8 px, the name)
                let icon_w = if pill.has_img || !pill.icon.is_empty() { 16.0 } else { 0.0 };
                let text_w = if name.is_empty() { 0.0 } else { self.ui.get_caption_text_width() + if icon_w > 0.0 { 8.0 } else { 0.0 } };
                // At most as wide as the ball's box (the overlay's region, the clamp): a longer name is cut with …
                let w = ((icon_w + text_w + 2.0 * CAPTION_PAD) * scale).max(PILL_H * scale).min(s.bbox.w);
                s.caption_rect = R::centered(s.caption_rect.cx(), s.caption_rect.cy(), w, PILL_H * scale);
                let it = &ring.items[n];
                let _ = self.comp.rect(shape, s.caption_rect, 0);
                let _ = self.comp.tint(shape, it.hot, 0);
                let _ = self.comp.edge(shape, Some(it.edge), 0);
                let _ = self.comp.opacity(shape, 1.0, 120, 0);
                // (an eliding row keeps CAPTION_PAD either side in overlay.slint, so a cut name stops short of the edge)
                let c = s.caption_rect;
                p = Pill { x: c.x / scale, y: c.y / scale, w: c.w / scale, h: c.h / scale, rtl: pure::rtl(&name), label: name, fade: 1.0, ..pill };
                (p.hot, p.icon_only, p.elide, p.scale, p.dx, p.dy) = (true, false, true, 1.0, 0.0, 0.0);
            }
            // Gone: no row left to catch a click either
            None => {
                let _ = self.comp.opacity(shape, 0.0, 120, 0);
                (p.fade, p.w, p.h) = (0.0, 0.0, 0.0);
            }
        }
        self.pills.set_row_data(row, p);
    }

    // look.hoverName: the hovered icon-only pill's name in its glass tag beside it, on its outer side or, where a pill is,
    // a side clear of the others (pure::name_tag, kept on the work area), fading in and out (TAG_FADE; only a fade, so the
    // same under reduced motion); from one pill to the next it moves at once. Gone while no named icon-only pill is hovered.
    fn name_tag(&mut self) {
        let (scale, m) = (self.scale, self.px(MARGIN));
        let area = (m, m, self.size.0 - m, self.size.1 - m);
        let parents: Vec<R> = self.parents.iter().flat_map(|p| p.ring.items.iter().chain(&p.ring.back)).map(|i| i.rect).collect();
        let Some(ring) = self.ring.as_mut() else { return };
        let Some(tag) = ring.tag.as_mut() else { return };
        let named = ring.hovered.and_then(|n| Some((n, self.pills.row_data(n)?))).filter(|(_, p)| p.icon_only && !p.label.is_empty());
        match named {
            Some((n, _)) if tag.on == Some(n) => {}
            Some((n, p)) => {
                self.ui.set_tag_text(p.label);
                let w = (self.ui.get_tag_text_width() + 2.0 * TAG_PAD).min(TAG_MAX_W) * scale;
                let r = ring.items[n].rect;
                // (beside a row or a column: as if its centre were far on the parent's side)
                let centre = tag.from.map_or(ring.origin, |(ux, uy)| (r.cx() - ux * 1e4, r.cy() - uy * 1e4));
                // clear of every other pill on screen, its parents' too, at rest (Item::rect; the lean is Comp::lean's)
                let others: Vec<(f32, f32, f32, f32)> = (ring.items.iter().enumerate().filter(|(i, _)| *i != n).map(|(_, it)| it.rect))
                    .chain(ring.back.as_ref().map(|b| b.rect))
                    .chain(parents)
                    .map(|o| (o.x, o.y, o.w, o.h))
                    .collect();
                let (x, y) = pure::name_tag((r.x, r.y, r.w, r.h), centre, tag.line, (w, TAG_H * scale), TAG_GAP * scale, area, &others);
                tag.rect = R::new(x, y, w, TAG_H * scale);
                tag.on = Some(n);
                let _ = self.comp.rect(&tag.shape, tag.rect, 0);
                let _ = self.comp.opacity(&tag.shape, 1.0, TAG_FADE, 0);
                // (the name inside the room either side, so a cut one stops short of the edge)
                self.ui.set_tag_x(x / scale + TAG_PAD);
                self.ui.set_tag_y(y / scale);
                self.ui.set_tag_w((w / scale - 2.0 * TAG_PAD).max(0.0));
                self.ui.set_tag_h(TAG_H);
                self.ui.set_tag_shown(true);
            }
            None if tag.on.is_some() => {
                tag.on = None;
                tag.until = Instant::now() + Duration::from_millis(TAG_FADE as u64);
                let _ = self.comp.opacity(&tag.shape, 0.0, TAG_FADE, 0);
                self.ui.set_tag_shown(false);
            }
            None => {}
        }
    }

    // A ring closing: its name tag fades where it is
    fn tag_close(&mut self, tag: Option<NameTag>) {
        if let Some(t) = tag {
            self.retire(t.shape, TAG_FADE);
            self.ui.set_tag_shown(false);
        }
    }

    // Spring's close for a ring pill: back into the cursor, shrinking to the circle it came from, fading as it lands
    fn draw_in(&mut self, it: Item, origin: (f32, f32), delay: u32, speed: f32) {
        let to = R::centered(origin.0, origin.1, self.px(PILL_H), self.px(PILL_H));
        let dur = pure::at_speed(RING_IN, speed);
        let _ = self.comp.outline(&it.shape, None);
        let _ = self.comp.unlean(&it.shape, dur);
        let _ = self.comp.fall(&it.shape, to, Some(0.85), dur, delay);
        let _ = self.comp.opacity(&it.shape, 0.0, dur / 2, delay + dur / 2);
        self.dying.push((it.shape, Instant::now() + Duration::from_millis((delay + dur + 40) as u64)));
    }

    // A sphere ring's discs (`d` px across) go as Spring's pills do, the last one out first, each drawn into the cursor
    // while it fades (Comp::draw_disc: it keeps its size and shrinks about its centre, so its tilt lands with it); the
    // selected one (`hot`) swells SPHERE_SWELL and leaves SPHERE_LAST ms after the last of the others has set off
    fn sphere_draw_in(&mut self, items: Vec<Item>, origin: (f32, f32), d: f32, hot: Option<usize>) {
        let last = items.iter().map(|i| i.order).max().unwrap_or(0);
        let to = R::centered(origin.0, origin.1, d, d);
        let k = 0.85 * self.px(PILL_H) / d.max(1.0);
        let now = Instant::now();
        for (n, it) in items.into_iter().enumerate() {
            let swell = (hot == Some(n)).then_some(SPHERE_SWELL);
            let delay = if swell.is_some() { last * 12 + SPHERE_LAST } else { (last - it.order) * 12 };
            let _ = self.comp.draw_disc(&it.shape, to, k, swell, RING_IN, delay);
            self.dying.push((it.shape, now + Duration::from_millis((delay + RING_IN + 40) as u64)));
        }
    }

    // The ring's pills go in its motion (their labels went already), its ms scaled by `speed`; `t`: ms on the motion's
    // clock since it began to open, so a pill still on its way leaves from where it is
    fn close_ring(&mut self, items: Vec<Item>, origin: (f32, f32), motion: pure::Motion, speed: f32, t: f32) {
        let last = items.iter().map(|i| i.order).max().unwrap_or(0);
        let now = Instant::now();
        let ms = |v: u32| pure::at_speed(v, speed);
        for it in items {
            let (place, size) = self.place(it.rect, origin);
            match motion {
                // Fades where it is (160 ms) to .92
                pure::Motion::Today => self.retire(it.shape, ms(160)),
                // Back into the cursor, the last one out first
                pure::Motion::Spring => {
                    let delay = ms((last - it.order) * 12);
                    self.draw_in(it, origin, delay, speed);
                }
                // Its inner edge reaches for the cursor (120 ms), then it's drawn in (200 ms) to .9, fading at the end
                pure::Motion::Liquid => {
                    let from = pure::ring_open(motion, t, it.order, place, size);
                    let (len, keys) = pure::liquid_close(&from, place);
                    let keys: Vec<(f32, R, f32, f32)> = keys.iter().map(|(at, f)| (*at, self.frame_rect(origin, place, f), f.scale, f.opacity)).collect();
                    let _ = self.comp.unlean(&it.shape, ms(120));
                    let _ = self.comp.frames(&it.shape, &keys, ms(len), 0);
                    let d = place.0.hypot(place.1).max(1e-3);
                    self.reaching.push(Reach { shape: it.shape, start: now, size: (from.w, from.h), toward: (-place.0 / d, -place.1 / d), speed });
                }
                // The glass thaws where it is, all at once (200 ms) to .96
                pure::Motion::Frost => {
                    let _ = self.comp.opacity(&it.shape, 0.0, ms(200), 0);
                    let _ = self.comp.scale(&it.shape, None, 0.96, ms(200), 0);
                    self.dying.push((it.shape, now + Duration::from_millis(ms(240) as u64)));
                }
                // Swings on along the ring and fades, 10 ms apart
                pure::Motion::Orbit => {
                    let from = pure::ring_open(motion, t, it.order, place, size);
                    let (len, keys) = pure::orbit_close(&from, place, size);
                    let keys: Vec<(f32, R, f32, f32)> = keys.iter().map(|(at, f)| (*at, self.frame_rect(origin, place, f), f.scale, f.opacity)).collect();
                    let (len, delay) = (ms(len), ms(it.order * 10));
                    let _ = self.comp.outline(&it.shape, None);
                    let _ = self.comp.unlean(&it.shape, len);
                    let _ = self.comp.frames(&it.shape, &keys, len, delay);
                    self.dying.push((it.shape, now + Duration::from_millis((delay + len + 40) as u64)));
                }
                // Reduced motion: fades where it is, all at once (a sphere's discs too)
                pure::Motion::Still => {
                    let _ = self.comp.opacity(&it.shape, 0.0, pure::STILL_OUT, 0);
                    self.dying.push((it.shape, now + Duration::from_millis(pure::STILL_OUT as u64 + 40)));
                }
            }
        }
    }

    // Liquid's close: each pill's edge facing the cursor reaches for it as it's drawn in (pure::liquid_reach); gone once
    // it has faded (Liquid in close_ring)
    fn reach_tick(&mut self) {
        let (e, scale, now) = (&pure::ELASTIC, self.scale, Instant::now());
        let mut i = 0;
        while i < self.reaching.len() {
            let r = &self.reaching[i];
            let t = now.duration_since(r.start).as_secs_f32() * 1000.0 * r.speed;
            if t >= (pure::LIQUID_CLOSE + 40) as f32 {
                let r = self.reaching.swap_remove(i);
                self.comp.remove(&r.shape);
                continue;
            }
            let (w, h, pull) = pure::liquid_reach(t, r.size);
            let (outline, len) = pure::stadium(w, h, OUTLINE_POINTS);
            let (ux, uy) = r.toward;
            let anchor = pure::nearest_at(&outline, (ux * 200.0, uy * 200.0));
            let points: Vec<(f32, f32)> = pure::stretched(&outline, len, (ux * pull, uy * pull), anchor, e.width)
                .into_iter()
                .map(|(x, y)| ((x + w / 2.0) * scale, (y + h / 2.0) * scale))
                .collect();
            let _ = self.comp.outline(&r.shape, Some(&points));
            i += 1;
        }
    }

    // A ring pill's centre from the ring's centre and its size, logical px (what pure::ring_open takes)
    fn place(&self, rect: R, origin: (f32, f32)) -> ((f32, f32), (f32, f32)) {
        (((rect.cx() - origin.0) / self.scale, (rect.cy() - origin.1) / self.scale), (rect.w / self.scale, rect.h / self.scale))
    }

    // Where a ring pill's glass is in a frame of its motion
    fn frame_rect(&self, origin: (f32, f32), (px, py): (f32, f32), f: &pure::PillFrame) -> R {
        R::centered(origin.0 + self.px(px + f.dx), origin.1 + self.px(py + f.dy), self.px(f.w), self.px(f.h))
    }

    // The pill a click on ring pill i is for: on a tapped sphere, where pills overlap, the one in front (its hover)
    fn clicked(&self, i: usize) -> usize {
        self.ring.as_ref().filter(|r| r.tap && r.sphere.is_some()).and_then(|r| r.hovered).unwrap_or(i)
    }

    fn set_hot(&self, n: usize, hot: bool) {
        if let Some(mut p) = self.pills.row_data(n) {
            p.hot = hot;
            self.pills.set_row_data(n, p);
        }
    }

    // `code`: the chosen pill (index + 1, 0 = none)
    fn release(&mut self, code: i64, keep: bool) {
        let Some(ring) = &self.ring else { return };
        let chosen = usize::try_from(code - 1).ok().filter(|&n| n < ring.items.len());
        match chosen {
            Some(n) => self.choose(n),
            None if keep => {
                if let Some(r) = self.ring.as_mut() {
                    r.tap = true;
                    r.picker.set_free();
                }
            }
            None => self.dismiss_ring(),
        }
    }

    // The ring goes, and the rings it is beside
    fn dismiss_ring(&mut self) {
        self.place_gone();
        if let Some(ring) = self.ring.take() {
            self.dismiss(ring);
        }
        self.close_parents();
        // (and a Search field in it)
        if self.ring_field() {
            self.cancel_prompt();
        }
    }

    fn close_parents(&mut self) {
        for p in std::mem::take(&mut self.parents) {
            self.dismiss(p.ring);
        }
    }

    // The ring on screen opened at its fixed spot (Core::release keeps it open on a release over nothing)
    pub fn ring_fixed(&self) -> bool {
        self.ring.as_ref().is_some_and(|r| r.fixed)
    }

    // Settings' Pick on screen ({id, ring, pills}): the page's ring at its spot on the Settings window's monitor, open
    // for clicking, for dragging by its pills; refused (cancelled) while a ring or bar is up. Settings keeps the keyboard.
    pub fn place_open(&mut self, v: &Value) {
        let id = v["id"].as_str().unwrap_or("").to_string();
        if self.ring.is_some() || self.prompt.is_some() {
            return self.settings.ring_placed(&id, None);
        }
        let pills = v["pills"].as_array().map_or(&[][..], |a| a.as_slice());
        let mut cmd = core::rings::place_command(&store::snapshot(), &v["ring"], pills);
        cmd["place"] = id.clone().into();
        self.show_ring(&cmd);
        if self.ring.as_ref().is_none_or(|r| r.items.is_empty()) {
            self.dismiss_ring();
            return self.settings.ring_placed(&id, None);
        }
        self.release(0, true);
        self.place = Some(Place { id, grab: None, was_down: primary_down() });
    }

    // The page's Done (save: the spot its ring's box is centred on now) or Cancel: its answer, and the ring goes
    pub fn place_end(&mut self, id: &str, save: bool) {
        let Some(p) = self.place.take_if(|p| p.id == id) else { return };
        let boxed = self.ring.as_ref().and_then(|r| r.items.iter().map(|it| it.rect).reduce(|a, b| a.union(&b)));
        let spot = boxed.filter(|_| save).map(|b| pure::spot_of((b.cx(), b.cy()), self.size));
        self.settings.ring_placed(&p.id, spot);
        self.dismiss_ring();
    }

    // Settings closed: Pick on screen's ring goes, cancelled
    pub fn place_cancel(&mut self) {
        if self.place.is_some() {
            self.dismiss_ring();
        }
    }

    // Pick on screen's ring went another way (Escape, a click outside, a new ring, another monitor): cancelled
    fn place_gone(&mut self) {
        if let Some(p) = self.place.take() {
            self.settings.ring_placed(&p.id, None);
        }
    }

    // Pick on screen's drag, each tick: the primary button going down over a pill once the ring has opened grabs it; held,
    // the ring follows the cursor, kept MARGIN inside the work area
    fn place_tick(&mut self) {
        let (down, at) = (primary_down(), self.cursor_local());
        let (Some(place), Some(ring)) = (self.place.as_mut(), self.ring.as_ref()) else { return };
        let edge = down && !std::mem::replace(&mut place.was_down, down);
        if edge && Instant::now() >= ring.open && ring.items.iter().any(|it| it.rect.contains(at.0, at.1)) {
            place.grab = Some((at, ring.origin));
        } else if !down {
            place.grab = None;
        }
        let Some((from, centre)) = place.grab else { return };
        let Some(boxed) = ring.items.iter().map(|it| it.rect).reduce(|a, b| a.union(&b)) else { return };
        let want = (centre.0 + at.0 - from.0 - ring.origin.0, centre.1 + at.1 - from.1 - ring.origin.1);
        let moved = R { x: boxed.x + want.0, y: boxed.y + want.1, ..boxed };
        let fit = self.clamp(moved);
        let d = (want.0 + fit.x - moved.x, want.1 + fit.y - moved.y);
        if d != (0.0, 0.0) {
            self.shift_ring(d);
        }
    }

    // The ring on screen moves by `d` (device px): its glass, its rows, its centre (overlay_tick's update_region moves
    // the region and repaints what it newly covers, T50)
    fn shift_ring(&mut self, (dx, dy): (f32, f32)) {
        let scale = self.scale;
        let Some(ring) = self.ring.as_mut() else { return };
        ring.origin = (ring.origin.0 + dx, ring.origin.1 + dy);
        ring.opened = (ring.opened.0 + dx, ring.opened.1 + dy);
        for (n, it) in ring.items.iter_mut().enumerate() {
            (it.rect.x, it.rect.y) = (it.rect.x + dx, it.rect.y + dy);
            let _ = self.comp.rect(&it.shape, it.rect, 0);
            let _ = self.comp.outline(&it.shape, None);
            if let Some(mut p) = self.pills.row_data(n) {
                (p.x, p.y) = (it.rect.x / scale, it.rect.y / scale);
                self.pills.set_row_data(n, p);
            }
        }
    }

    // A ring closes in its motion
    fn dismiss(&mut self, ring: Ring) {
        // An Ask me step's ring gone without a pick (Escape, a click elsewhere, another ring): its pill ends
        if let Some(ask) = ring.id.strip_prefix(core::engine::ASK).and_then(|n| n.parse().ok()) {
            core::emit(UiEvent::AskGone { ask });
        }
        let t = ring.start.elapsed().as_secs_f32() * 1000.0 * ring.speed;
        match ring.sphere.as_ref() {
            Some(s) if ring.motion != pure::Motion::Still => self.sphere_draw_in(ring.items, ring.origin, s.disc, ring.hovered),
            _ => self.close_ring(ring.items.into_iter().chain(ring.back).collect(), ring.origin, ring.motion, ring.speed, t),
        }
        self.sphere_close(ring.sphere);
        self.tag_close(ring.tag);
        self.ui.set_pills_shown(false);
        set_hover(0, false);
    }

    // A sphere ring closing: its caption and its ghosts fade (its discs go as Spring's pills do, close_ring)
    fn sphere_close(&mut self, sphere: Option<Sphere>) {
        let Some(s) = sphere else { return };
        if let Some(c) = s.caption {
            self.retire(c, 120);
        }
        if let Some(g) = &self.ghosts {
            let _ = self.comp.ghosts_hide(g, 160);
        }
    }

    // Where a sub ring of pills `sizes` (logical px) goes beside the held ring `parent`, from its folder pill, clear of
    // it and of the rings it is beside, on the side of a row or column the pointer opened it from (`at`, overlay px;
    // pure::beside); None without room (or by a sphere: opens_beside).
    fn beside_of(&self, parent: &Ring, at: Option<(f32, f32)>, sizes: &[(f32, f32)], look: &pure::RingLook) -> Option<pure::Beside> {
        let s = self.scale;
        let logical = |r: R| (r.x / s, r.y / s, r.w / s, r.h / s);
        let folder = parent.items.get(parent.leaving?)?.rect;
        let rings = std::iter::once(parent).chain(self.parents.iter().map(|p| &p.ring));
        let obstacles: Vec<_> = rings.flat_map(|r| r.items.iter().chain(&r.back)).map(|it| logical(it.rect)).collect();
        let area = (MARGIN, MARGIN, self.size.0 / s - MARGIN, self.size.1 / s - MARGIN);
        pure::beside(
            &obstacles,
            (parent.placed?, (parent.origin.0 / s, parent.origin.1 / s)),
            logical(folder),
            at.map(|(x, y)| (x / s, y / s)),
            sizes,
            look,
            area,
        )
    }

    // A held ring a sub ring opens beside stays where it is, dimmed to PARENT_DIM and inert (its rows are no item's),
    // the folder pill it opened from lit; nothing of it leans or is named. Its rows are kept for when the sub ring goes
    // back to it (restore).
    fn stash(&mut self, mut ring: Ring) {
        let folder = ring.leaving;
        let arrow = ring.items.len();
        // (what the hover reached since the folder acted lets go)
        let lit: Vec<usize> = ring.hovered.filter(|&h| Some(h) != folder).into_iter().chain(ring.back_hot.then_some(arrow)).collect();
        // Still opening: its glass glides the rest of the way at once (its labels are at rest from here on)
        let now = Instant::now();
        let glide = (now < ring.open).then(|| if store::reduced_motion() { 0 } else { DIM_MS });
        ring.open = ring.open.min(now);
        for (n, it) in ring.items.iter_mut().chain(ring.back.as_mut()).enumerate() {
            if let Some(ms) = glide {
                let _ = self.comp.rect(&it.shape, it.rect, ms);
            }
            if lit.contains(&n) {
                let _ = self.comp.tint(&it.shape, it.rest, DIM_MS);
                let _ = self.comp.edge(&it.shape, None, DIM_MS);
                hover_glass(&self.comp, it, false, DIM_MS);
            }
            // (the hover may have left the folder while the sub ring was on its way: its glass lights again with its row)
            if Some(n) == folder {
                let _ = self.comp.tint(&it.shape, it.hot, DIM_MS);
                let _ = self.comp.edge(&it.shape, Some(it.edge), DIM_MS);
                hover_glass(&self.comp, it, true, DIM_MS);
            }
            let _ = self.comp.outline(&it.shape, None);
            let _ = self.comp.unlean(&it.shape, DIM_MS);
            (it.lean, it.pull, it.still) = (Default::default(), Default::default(), true);
            // (one without its background has only its icon to dim: its row)
            if Some(n) != folder && !it.bare {
                let _ = self.comp.dim(&it.shape, PARENT_DIM, DIM_MS);
            }
        }
        let rows = (0..arrow + ring.back.is_some() as usize)
            .filter_map(|n| {
                let mut p = self.pills.row_data(n)?;
                let on = Some(n) == folder;
                (p.fade, p.hot, p.dx, p.dy) = (if on { 1.0 } else { PARENT_DIM }, on, 0.0, 0.0);
                Some(p)
            })
            .collect();
        if let Some(t) = ring.tag.as_mut().filter(|t| t.on.is_some()) {
            t.on = None;
            let _ = self.comp.opacity(&t.shape, 0.0, TAG_FADE, 0);
            self.ui.set_tag_shown(false);
        }
        // (the cursor took the ring's pending move as the sub ring opened: show_ring)
        (ring.back_hot, ring.jump, ring.dial_hide) = (false, None, None);
        self.parents.push(Parent { ring, rows });
    }

    // The way back (nav "back") to the ring a sub ring is beside, with the same pills: the sub ring closes and that ring
    // takes the hover again as it was, its folder pill unlit and quiet until the pointer leaves it
    // (RingPicker::back_again). Else (its pills changed) false: show_ring builds it anew.
    fn restore(&mut self, v: &Value) -> bool {
        let specs = v["items"].as_array().map_or(&[][..], |a| a.as_slice());
        let same = |r: &Ring| {
            r.id == v["ring"].as_str().unwrap_or("")
                && r.items.len() == specs.len()
                && r.items.iter().zip(specs).all(|(it, s)| it.id == s["id"].as_str().unwrap_or(""))
        };
        if self.ring.is_none() || !self.parents.last().is_some_and(|p| same(&p.ring)) {
            return false;
        }
        let Some(Parent { mut ring, mut rows }) = self.parents.pop() else { return false };
        self.trail.pop();
        if let Some(r) = self.ring.take() {
            self.dismiss(r);
        }
        let folder = ring.leaving.take();
        for (n, it) in ring.items.iter().chain(&ring.back).enumerate() {
            if Some(n) == folder {
                let _ = self.comp.tint(&it.shape, it.rest, DIM_MS);
                let _ = self.comp.edge(&it.shape, None, DIM_MS);
                hover_glass(&self.comp, it, false, DIM_MS);
            } else if !it.bare {
                let _ = self.comp.dim(&it.shape, 1.0, DIM_MS);
            }
        }
        for p in &mut rows {
            (p.fade, p.hot) = (1.0, false);
        }
        let now = Instant::now();
        (ring.hovered, ring.going_back, ring.last) = (None, false, now);
        ring.picker.back_again(folder, now);
        self.pills.set_vec(rows);
        for p in self.parents.iter().rev() {
            for row in &p.rows {
                self.pills.push(row.clone());
            }
        }
        self.ui.set_ring_speed(ring.speed);
        self.ui.set_pills_shown(true);
        if ring.sound.is_some() != self.warmed {
            self.warmed = ring.sound.is_some();
            if self.warmed {
                sound::warm()
            } else {
                sound::cool()
            }
        }
        self.ring = Some(ring);
        set_hover(0, false);
        true
    }

    fn choose(&mut self, n: usize) {
        let Some(mut ring) = self.ring.take() else { return };
        if let Some(s) = ring.choose {
            sound::play(s);
        }
        set_hover(0, false);
        self.ui.set_pills_shown(false);
        let chosen = ring.items.remove(n);
        let t = ring.start.elapsed().as_secs_f32() * 1000.0 * ring.speed;
        match ring.sphere.as_ref() {
            Some(s) if ring.motion != pure::Motion::Still => self.sphere_draw_in(ring.items, ring.origin, s.disc, None),
            _ => self.close_ring(ring.items.into_iter().chain(ring.back).collect(), ring.origin, ring.motion, ring.speed, t),
        }
        // A sphere's disc lies flat again, as big as it was drawn, and it may have been dimmed by its depth
        if ring.sphere.is_some() {
            let _ = self.comp.unskew(&chosen.shape);
            let _ = self.comp.rect(&chosen.shape, chosen.rect, 0);
            let _ = self.comp.opacity(&chosen.shape, 1.0, 140, 0);
        }
        self.sphere_close(ring.sphere);
        self.tag_close(ring.tag);
        self.close_parents();
        self.peek_close();
        if let Some(mut old) = self.prompt.take() {
            core::emit(UiEvent::Cancel { bar: old.bar });
            self.drop_try(&mut old, None, false);
            discard_pastes(&old);
            self.ui.set_prompt_shown(false);
            self.ui.set_prompt_typing(false);
            self.retire(old.shape, 150);
            self.find_clear(); // a Find files bar's rows go with it
        }
        // The bar is a panel; a status pill stays a pill
        let kind = if chosen.prompt.is_empty() { Surface::Pill } else { Surface::Panel };
        let _ = self.comp.set_kind(&chosen.shape, kind, 220);
        let _ = self.comp.scale(&chosen.shape, None, 1.0, 220, 0);
        // (a pill without its background becomes a bar or status pill with one, hovered or not: a click, a hotkey)
        if chosen.bare {
            let _ = self.comp.bare(&chosen.shape, false, 140);
        }
        // Its stretch goes, and its lean glides away as it opens
        let _ = self.comp.outline(&chosen.shape, None);
        let _ = self.comp.unlean(&chosen.shape, 300);

        if !chosen.prompt.is_empty() {
            // The selected files are attached as the bar opens, so it opens at its full height
            let files: Vec<attach::File> = match &chosen.accept {
                Some(_) => chosen.files.into_iter().filter_map(|f| attach::File::new(f, &self.file_kinds)).collect(),
                None => Vec::new(),
            };
            attach::thumbnails(&files, self.px(CHIP_H).round() as u32);
            let chips = chip_layout(&files, chosen.accept.as_ref());
            let (find, route) = (chosen.find, chosen.route);
            self.open_bar(
                Prompt {
                    id: chosen.id,
                    bar: 0,
                    search: chosen.search,
                    jev: chosen.jev,
                    ask: chosen.ask,
                    jev_q: None,
                    jev_answered: false,
                    rect: chosen.rect,
                    shape: chosen.shape,
                    was_active: false,
                    accept: chosen.accept,
                    files,
                    chips_h: chips.1,
                    picking: false,
                    away_until: None,
                    find: find.then(Find::default),
                    cont: route.then(Cont::default),
                    try_id: None,
                    ask_id: None,
                    listen: false,
                    mic: voice::BarMic::default(),
                    menu: None,
                    bm: None,
                },
                &chosen.prompt,
                "",
                chips,
            );
            // The models a check needs get ready as it opens
            if let Some(p) = self.prompt.as_ref().filter(|_| route) {
                core::emit(UiEvent::Draft { pill: p.id.clone(), bar: p.bar, seq: 0, text: String::new() });
            }
            // Find files: it starts on the selection, if any (the core knows the press)
            if let Some(p) = self.prompt.as_mut().filter(|_| find) {
                if let Some(f) = p.find.as_mut() {
                    (f.asked, f.asked_at) = (1, Some(Instant::now()));
                }
                core::emit(UiEvent::FindFiles { bar: p.bar, seq: 1, query: None, typed: false });
            }
        } else if chosen.media {
            // Its song card or volume overlay is what shows
            self.retire(chosen.shape, 120);
        } else {
            if let Some(old) = self.status.take() {
                self.retire(old.shape, 120);
            }
            self.late_busy = None; // the chosen pill's busy pill is the one now (its × stops every run)
            self.status = Some(Status {
                rect: chosen.rect,
                shape: chosen.shape,
                hide_at: Instant::now() + Duration::from_secs(3),
                ask: None,
                pill: chosen.id,
                said: String::new(),
            });
            self.show_status_text("", true);
        }
    }

    // The bar opens from a shape (the chosen pill, or the status pill a Find files step left): the shape morphs into it at
    // the shape's left, its text fades in once the shape is mostly open, and it takes the keyboard. `p.rect` is where it
    // comes from; it gets its bar number here.
    fn open_bar(&mut self, mut p: Prompt, hint: &str, text: &str, (chips, chips_h, blocked): (Vec<Chip>, f32, bool)) {
        // (its shape may be older than the change: a ring's pill)
        if self.fresh_glass() {
            let _ = self.comp.restyle(&p.shape);
        }
        let from = p.rect;
        // Under reduced motion it doesn't grow out of the pill: it's there at once and fades in. A ring of bookmarks'
        // Search stays the pill it was, on that pill's glass (field_open): its own shape is never seen.
        let reduced = store::reduced_motion();
        if p.bm.is_none() {
            p.rect = self.clamp(R::new(from.x, from.cy() - self.px(BAR_H) / 2.0, self.px(BAR_W), self.px(BAR_H + chips_h)));
            if reduced {
                let _ = self.comp.frames(&p.shape, &[(0.0, p.rect, 1.0, 0.0), (1.0, p.rect, 1.0, 1.0)], 160, 0);
            } else {
                let _ = self.comp.spring(&p.shape, p.rect, None, BAR_SPRING.0, BAR_SPRING.1, 0);
            }
        }
        self.place_bar(p.rect);
        self.ui.set_hint(hint.into());
        self.ui.set_prompt_text(text.into());
        self.set_chips(chips, chips_h, blocked);
        self.ui.set_attach_shown(p.accept.is_some());
        let find = p.find.is_some();
        if let Some(f) = p.find.as_mut() {
            f.top = p.rect.y;
            f.peek = store::snapshot()["files"]["preview"] != false;
            self.ui.set_peek_on(f.peek);
        }
        // (Search's field has Find files' look: no Send; its Enter is find_key's)
        self.ui.set_find_shown(find || p.bm.is_some());
        self.find_clear();
        self.ui.set_cont_shown(false);
        self.ui.set_jev_state(0);
        p.bar = bar_number(p.bar);
        // Its text fades in; a bar opened since has its own timer
        let bar = p.bar;
        Timer::single_shot(Duration::from_millis(140), move || {
            with(move |a| {
                if a.prompt.as_ref().is_some_and(|p| p.bar != bar) {
                    return;
                }
                a.ui.set_prompt_typing(false);
                if a.prompt.is_some() {
                    a.ui.set_prompt_shown(true);
                }
            })
        });
        if p.bm.is_none() {
            core::emit(UiEvent::BarOpened { bar: p.bar, mic: !find });
        }
        let listen = p.listen;
        self.prompt = Some(p);
        self.ui.set_menu_shown(false);
        self.ui.set_reduce_motion(reduced);
        if !(listen && self.mic(voice::MicIn::Listen)) {
            self.mic_paint();
        }
        self.set_activatable(true);
        unsafe {
            // Already ours (a status pill's ask bar): the window before it stays recorded
            let fg = GetForegroundWindow();
            if fg != self.overlay {
                self.bar_from.set(fg);
            }
            let _ = SetForegroundWindow(self.overlay);
        }
        bar_takes_keys(&self.ui, !text.is_empty());
        // The core wins the foreground for it when Windows refuses this process
        core::emit(UiEvent::Focus(self.overlay.0 as isize));
    }

    // A Find files step's results (the "files" command: its query and what it found): the bar opens on them, from the
    // pill's status pill, or at the cursor when there's none. A search can take seconds (the model loading): a bar or
    // ring that opened meanwhile is what the user is on now, so the results are dropped then.
    fn find_open(&mut self, v: &Value) {
        if self.prompt.is_some() || self.ring.is_some() {
            return;
        }
        let (shape, from) = match self.status.take() {
            Some(s) => {
                self.ui.set_status_shown(false);
                let _ = self.comp.unwear(&s.shape); // a bar not opened from its pill wears Global
                (s.shape, s.rect)
            }
            None => {
                self.ensure_visible();
                let (cx, cy) = self.cursor_local();
                let rect = R::centered(cx, cy, self.px(PILL_H), self.px(PILL_H));
                let Ok(shape) = self.comp.shape(rect, PILL_RADIUS, Surface::Pill, self.scale) else { return };
                let _ = self.comp.opacity(&shape, 1.0, 160, 0);
                (shape, rect)
            }
        };
        let _ = self.comp.set_kind(&shape, Surface::Panel, 220);
        let p = Prompt {
            id: String::new(),
            // The number the step took for it (files::step_results): its list's rerank names this bar
            bar: v["bar"].as_u64().unwrap_or(0),
            search: false,
            jev: false,
            ask: String::new(),
            jev_q: None,
            jev_answered: false,
            rect: from,
            shape,
            was_active: false,
            accept: None,
            files: Vec::new(),
            chips_h: 0.0,
            picking: false,
            away_until: None,
            find: Some(Find::default()),
            cont: None,
            try_id: None,
            ask_id: None,
            listen: false,
            mic: voice::BarMic::default(),
            menu: None,
            bm: None,
        };
        self.open_bar(p, FIND_HINT, v["query"].as_str().unwrap_or(""), (Vec::new(), 0.0, false));
        self.find_show(&v["data"]);
    }

    // Settings' Run on a {prompt} pill (the "try-bar" command) or an Input step's Type it (the "ask-bar" command, {ask,
    // hint}: the step's question): the bar opens at the cursor as Find files' does, takes no files and runs nothing;
    // what's sent goes back to the page or the waiting run (drop_try). Over a ring or another bar it doesn't open.
    fn try_open(&mut self, v: &Value) {
        let id = v["id"].as_str().map(str::to_string);
        let ask = v["ask"].as_u64().filter(|_| id.is_none());
        let refuse = |a: &mut Self| match (&id, ask) {
            (Some(id), _) => a.settings.prompt_bar(id, None, false),
            (None, Some(ask)) => {
                a.hud("Input: the bar is busy", 2500);
                core::emit(UiEvent::AskTyped { ask, text: None })
            }
            _ => {}
        };
        if self.prompt.is_some() || self.ring.is_some() {
            return refuse(self);
        }
        self.ensure_visible();
        let (cx, cy) = self.cursor_local();
        let rect = R::centered(cx, cy, self.px(PILL_H), self.px(PILL_H));
        let Ok(shape) = self.comp.shape(rect, PILL_RADIUS, Surface::Pill, self.scale) else {
            return refuse(self);
        };
        let _ = self.comp.opacity(&shape, 1.0, 160, 0);
        let _ = self.comp.set_kind(&shape, Surface::Panel, 220);
        let p = Prompt {
            id: String::new(),
            bar: 0,
            search: false,
            jev: false,
            ask: String::new(),
            jev_q: None,
            jev_answered: false,
            rect,
            shape,
            was_active: false,
            accept: None,
            files: Vec::new(),
            chips_h: 0.0,
            picking: false,
            away_until: None,
            find: None,
            cont: None,
            try_id: id,
            ask_id: ask,
            listen: ask.is_some() && v["listen"] == true,
            mic: voice::BarMic::default(),
            menu: None,
            bm: None,
        };
        self.open_bar(p, v["hint"].as_str().unwrap_or(""), "", (Vec::new(), 0.0, false));
    }

    // A try bar's one answer to its page, or a Type it bar's to its run, whichever way it goes (its id is taken, so never
    // twice). back: it had the keyboard (Enter, Escape), so Settings takes it again
    fn drop_try(&self, p: &mut Prompt, sent: Option<&str>, back: bool) {
        if let Some(id) = p.try_id.take() {
            self.settings.prompt_bar(&id, sent, back);
        }
        if let Some(ask) = p.ask_id.take() {
            core::emit(UiEvent::AskTyped { ask, text: sent.map(str::to_string) });
        }
    }

    // A search's reply (the "find" command): shown when it's this bar's and newer than what's shown
    fn find_reply(&mut self, v: &Value) {
        let seq = v["seq"].as_u64().unwrap_or(0);
        let Some(p) = self.prompt.as_mut().filter(|p| v["bar"].as_u64() == Some(p.bar)) else { return };
        let Some(f) = p.find.as_mut() else { return };
        if !f.take_reply(seq) {
            return;
        }
        // The bar's first search was for its selection: that's its text, unless something was typed meanwhile
        let opened_on = (seq == 1 && f.asked == 1 && f.due.is_none()).then(|| v["query"].as_str().unwrap_or("")).filter(|q| !q.is_empty());
        if let Some(q) = opened_on.filter(|_| self.ui.get_prompt_text().is_empty()) {
            self.ui.set_prompt_text(q.into());
            self.ui.invoke_select_prompt();
        }
        self.find_show(&v["data"]);
        // Enter or Ctrl+C pressed before this list came: now, on its first row
        if let Some(pick) = self.prompt.as_mut().and_then(|p| p.find.as_mut()).and_then(Find::waiting_key) {
            self.find_do(0, self.find_gens, pick);
        }
    }

    // The reranker's order for the list's first rows (the "find-rank" command, after the search's own reply): applied
    // only to the list it was made for while that list is untouched (Find::take_rank), as a new list (gen) with its
    // first row picked; "More matches" stays where it was (the reranker keeps each part's files in it). Enter and
    // Ctrl+C never wait for it: they act on what's shown.
    fn find_rank(&mut self, v: &Value) {
        let seq = v["seq"].as_u64().unwrap_or(0);
        let order: Vec<usize> = v["order"].as_array().into_iter().flatten().filter_map(Value::as_u64).map(|i| i as usize).collect();
        let (cx, cy) = self.cursor_local();
        let list_h = self.px(self.ui.get_find_h());
        let Some(p) = self.prompt.as_mut().filter(|p| v["bar"].as_u64() == Some(p.bar)) else { return };
        let pointer_on_list = find_list_rect(p.rect, list_h).contains(cx, cy);
        let Some(f) = p.find.as_mut() else { return };
        // The order is the files'; the apps above them stay
        let order = find_files_order(f.apps, &order);
        let rebuild = crate::perf::span("find.rows.rank");
        let rows: Vec<FileRow> = self.ui.get_find_rows().iter().collect();
        let (Some(paths), Some(rows)) = (pure::reorder_head(&f.paths, &order), pure::reorder_head(&rows, &order)) else { return };
        if !f.take_rank(seq, Instant::now(), pointer_on_list) {
            return;
        }
        self.find_gens += 1;
        // The icons it has came with its rows; the rest are asked for this list
        let missing: Vec<PathBuf> = paths.iter().zip(&rows).filter(|(p, r)| !r.has_icon && !f.dirs.contains(*p)).map(|(p, _)| p.clone()).collect();
        (f.paths, f.gen, f.picked) = (paths, self.find_gens, 0);
        self.ui.set_find_rows(ModelRc::new(VecModel::from(rows)));
        drop(rebuild);
        self.ui.set_find_gen(f.gen);
        self.ui.set_find_picked(0);
        core::files::thumbs::request(f.gen, missing, self.scale);
        self.peek_update();
    }

    // The query's translation found other files (the "find-more" command, instead of find-rank): its list, in the
    // reranker's order, replaces the one on screen on find-rank's terms (Find::take_rank), the pointer off both the list
    // and where a longer one would reach; once, and it keeps its order after
    fn find_more(&mut self, v: &Value) {
        let seq = v["seq"].as_u64().unwrap_or(0);
        let view = find_view(&v["data"]);
        let (cx, cy) = self.cursor_local();
        let list_h = self.px(self.ui.get_find_h());
        let new_h = self.px(find_list_h(view.rows.len(), view.more.is_some(), false));
        let Some(p) = self.prompt.as_mut().filter(|p| v["bar"].as_u64() == Some(p.bar)) else { return };
        let pointer_on_list = find_reach(p.rect, list_h, new_h).contains(cx, cy);
        let Some(f) = p.find.as_mut() else { return };
        if view.rows.is_empty() || !f.take_rank(seq, Instant::now(), pointer_on_list) {
            return;
        }
        self.find_show(&v["data"]);
        if let Some(f) = self.prompt.as_mut().and_then(|p| p.find.as_mut()) {
            f.settled = true;
        }
    }

    // The search by meaning once its model loaded (the "find-meaning" command; the list on screen was searched by words
    // alone meanwhile, Find::later): an empty list, or one on find-rank's terms (Find::take_rank: new, untouched, the
    // pointer off where the new one reaches), is replaced; else only the files it lacks are added under it, its rows and
    // their numbers (gen) as they were, so nothing moves under the user, unless the pointer is where they would appear.
    // Once.
    fn find_meaning(&mut self, v: &Value) {
        let seq = v["seq"].as_u64().unwrap_or(0);
        let view = find_view(&v["data"]);
        let (cx, cy) = self.cursor_local();
        let (scale, list_h) = (self.scale, self.px(self.ui.get_find_h()));
        let Some(p) = self.prompt.as_mut().filter(|p| v["bar"].as_u64() == Some(p.bar)) else { return };
        let rect = p.rect;
        let Some(f) = p.find.as_mut().filter(|f| f.later && seq == f.shown && !f.stale()) else { return };
        f.later = false;
        let whole_h = find_list_h(view.rows.len(), view.more.is_some(), !view.note[0].is_empty()) * scale;
        if f.paths.is_empty() || f.take_rank(seq, Instant::now(), find_reach(rect, list_h, whole_h).contains(cx, cy)) {
            self.find_show(&v["data"]);
            if let Some(f) = self.prompt.as_mut().and_then(|p| p.find.as_mut()) {
                f.settled = true;
            }
            return;
        }
        let added = find_added(&f.paths, f.apps, &view);
        let rows = f.paths.len() + added.len();
        let new_h = find_list_h(rows, f.more.is_some(), false);
        let grows_under = find_reach(rect, list_h, new_h * scale).contains(cx, cy) && !find_list_rect(rect, list_h).contains(cx, cy);
        if added.is_empty() || grows_under {
            return;
        }
        let rebuild = crate::perf::span("find.rows.more");
        let mut all: Vec<FileRow> = self.ui.get_find_rows().iter().collect();
        let paths: Vec<PathBuf> = added.iter().map(|&i| view.paths[i].clone()).collect();
        let mut fresh = view.rows;
        all.extend(added.iter().map(|&i| std::mem::take(&mut fresh[i])));
        f.paths.extend(paths.iter().cloned());
        f.dirs.extend(view.dirs);
        f.list_h = new_h;
        let gen = f.gen;
        self.ui.set_find_rows(ModelRc::new(VecModel::from(all)));
        drop(rebuild);
        core::files::thumbs::request_more(gen, find_icon_paths(&paths, &f.dirs), scale);
    }

    // A key for the picked row (Enter, Ctrl+Enter, Ctrl+C). While the list is out of date (the text changed and isn't
    // searched yet, or its search is out), the text is searched now and the key waits for that list.
    fn find_key(&mut self, pick: Pick) {
        // a ring of bookmarks' Search: Enter opens the first match (Ctrl+C copies nothing)
        if let Some(ring) = self.prompt.as_ref().and_then(|p| p.bm.clone()).filter(|_| !matches!(pick, Pick::Copy | Pick::Complete)) {
            core::emit(UiEvent::BookmarkSearch { ring, typed: Typed::Enter(self.ui.get_prompt_text().to_string()) });
            return;
        }
        let Some(f) = self.prompt.as_mut().and_then(|p| p.find.as_mut()) else { return };
        if f.stale() {
            f.then = Some(pick);
            if f.due.is_some() {
                f.due = Some(Instant::now());
                self.find_tick();
            }
            return;
        }
        let (i, gen) = (f.picked as i32, f.gen);
        self.find_do(i, gen, pick);
    }

    // A result of the list `gen` names opened (the bar closes), shown in its folder, or its path copied
    fn find_do(&mut self, i: i32, gen: i32, pick: Pick) {
        let Some(path) = self.find_path(i, gen) else { return };
        let Some(f) = self.prompt.as_mut().and_then(|p| p.find.as_mut()) else { return };
        f.settled = true;
        // Tab on a file or folder (an app has no path): its path is the text, searched as typed
        if pick == Pick::Complete {
            if (i as usize) >= f.apps {
                let text = find_completed(&path, f.dirs.contains(&path));
                self.ui.set_prompt_text(text.as_str().into());
                self.ui.invoke_set_prompt_caret(text.len() as i32);
                self.prompt_edited();
            }
            return;
        }
        // An app or settings page: Enter and a click start it, Ctrl+Enter shows an app's file; it has no path to copy
        if (i as usize) < f.apps {
            if let Some(reveal) = find_app_reveal(pick) {
                core::emit(UiEvent::Launch { id: path.to_string_lossy().into_owned(), reveal });
                self.cancel_prompt();
            }
            return;
        }
        if pick != Pick::Copy {
            core::emit(UiEvent::OpenFile { path, reveal: pick == Pick::Reveal });
            self.cancel_prompt();
            return;
        }
        core::emit(UiEvent::CopyPath { path });
        self.find_copied(i, gen);
    }

    // A tick on a row's copy button for a moment
    fn find_copied(&self, i: i32, gen: i32) {
        self.ui.set_find_copied(i);
        Timer::single_shot(Duration::from_millis(1400), move || {
            with(move |a| {
                if a.ui.get_find_gen() == gen && a.ui.get_find_copied() == i {
                    a.ui.set_find_copied(-1);
                }
            })
        });
    }

    // What a search found, or why nothing, under the bar; the first row is picked
    fn find_show(&mut self, data: &Value) {
        let _p = crate::perf::span("find.show");
        let view = find_view(data);
        self.find_gens += 1;
        let gen = self.find_gens;
        let Some(f) = self.prompt.as_mut().and_then(|p| p.find.as_mut()) else { return };
        f.list_h = find_list_h(view.rows.len(), view.more.is_some(), !view.note[0].is_empty());
        (f.paths, f.dirs, f.apps, f.gen, f.picked, f.more, f.settled, f.shown_at) =
            (view.paths, view.dirs, view.apps, gen, 0, view.more, false, Some(Instant::now()));
        f.later = data["later"] == true;
        let terms: Vec<String> = data["terms"].as_array().into_iter().flatten().filter_map(|t| t.as_str().map(String::from)).collect();
        // Other words mark a text's preview anew
        if terms != f.terms {
            (f.terms, f.peek_path) = (terms, None);
        }
        // A row's actions or rename were the old list's
        f.acts = None;
        if f.renaming.take().is_some() {
            self.ui.set_find_renaming(-1);
            self.ui.invoke_focus_prompt();
        }
        self.ui.set_acts_shown(false);
        let [note, sub, action] = view.note;
        {
            let _p = crate::perf::span("find.rows");
            self.ui.set_find_rows(ModelRc::new(VecModel::from(view.rows)));
        }
        self.ui.set_find_gen(gen);
        self.ui.set_find_picked(0);
        self.ui.set_find_more(view.more.map_or(-1, |m| m as i32));
        self.ui.set_find_copied(-1);
        self.ui.set_find_scroll(0.0);
        self.ui.set_find_note(note.into());
        self.ui.set_find_sub(sub.into());
        self.ui.set_find_action(action.into());
        // The files' own icons, made on workers in row order (the rows in view first)
        core::files::thumbs::request(gen, find_icon_paths(&f.paths, &f.dirs), self.scale);
        self.peek_update();
    }

    // A row's thumbnail or icon (files::thumbs) replaces its glyph, if its list is still the one on screen
    pub fn find_icon(&mut self, gen: i32, path: &std::path::Path, pixels: SharedPixelBuffer<Rgba8Pixel>, thumb: bool) {
        let Some(f) = self.prompt.as_ref().and_then(|p| p.find.as_ref()).filter(|f| f.gen == gen) else { return };
        let rows = self.ui.get_find_rows();
        let icon = slint::Image::from_rgba8_premultiplied(pixels);
        for (i, _) in f.paths.iter().enumerate().filter(|(_, p)| *p == path) {
            if let Some(row) = rows.row_data(i) {
                rows.set_row_data(i, FileRow { icon: icon.clone(), has_icon: true, thumb, ..row });
            }
        }
    }

    // F1 or the picked row's eye: the preview panel shows or hides, for this bar
    fn find_peek(&mut self) {
        let Some(f) = self.prompt.as_mut().and_then(|p| p.find.as_mut()) else { return };
        f.peek = !f.peek;
        f.peek_path = None;
        self.ui.set_peek_on(f.peek);
        self.peek_update();
    }

    // The preview panel follows the picked row: on its own glass beside the bar while it's on and the row is a file or
    // folder (an app or settings page, no rows or a note: hidden). A new row's look is asked of the core
    // (files::preview, on a worker); until it comes the panel shows the row's icon.
    fn peek_update(&mut self) {
        let want = self.prompt.as_ref().and_then(|p| {
            let f = p.find.as_ref().filter(|f| f.peek && f.picked >= f.apps)?;
            let path = f.paths.get(f.picked)?.clone();
            // (0: none shown yet)
            let h = if f.peek_h > 0.0 { f.peek_h } else { PEEK_H };
            Some((p.bar, p.rect, f.dirs.contains(&path), path, h))
        });
        let Some((bar, bar_rect, folder, path, h)) = want.filter(|_| self.ui.get_find_note().is_empty()) else { return self.peek_close() };
        let rect = peek_rect(bar_rect, self.size, self.px(PEEK_W), self.px(h), self.px(PEEK_GAP), self.px(MARGIN));
        match &mut self.peek {
            Some((s, r)) => {
                let _ = self.comp.rect(s, rect, 0);
                *r = rect;
            }
            None => {
                let Ok(s) = self.comp.shape(rect, PANEL_RADIUS, Surface::Panel, self.scale) else { return };
                let _ = self.comp.opacity(&s, 1.0, 120, 0);
                self.peek = Some((s, rect));
            }
        }
        let (x, y, w, h) = self.to_logical(rect);
        self.ui.set_peek_x(x);
        self.ui.set_peek_y(y);
        self.ui.set_peek_w(w);
        self.ui.set_peek_h(h);
        self.ui.set_peek_shown(true);
        let Some(f) = self.prompt.as_mut().and_then(|p| p.find.as_mut()) else { return };
        if f.peek_path.as_ref() == Some(&path) {
            return;
        }
        f.peek_seq += 1;
        f.peek_path = Some(path.clone());
        let (seq, terms) = (f.peek_seq, f.terms.clone());
        // Empty until its look comes; the row's icon and name for a file that has nothing more to show
        let row = self.ui.get_find_rows().row_data(self.ui.get_find_picked() as usize).unwrap_or_default();
        self.ui.set_peek_name(row.name.clone());
        self.ui.set_peek_glyph(row.glyph.clone());
        self.ui.set_peek_icon(row.icon.clone());
        self.ui.set_peek_has_icon(row.has_icon);
        self.ui.set_peek_kind("".into());
        let px = (self.px(PEEK_W - 28.0) as u32, self.px(PEEK_MAX_H - 56.0) as u32);
        core::files::preview::request(core::files::preview::Ask { bar, seq, path, folder, terms, px });
    }

    // A preview made (files::preview): shown if it's for this bar's latest pick
    pub fn find_preview(&mut self, bar: core::BarId, seq: u64, look: core::files::preview::Look) {
        use core::files::preview::Look;
        let Some(f) = self.prompt.as_ref().filter(|p| p.bar == bar).and_then(|p| p.find.as_ref()).filter(|f| f.peek && f.peek_seq == seq) else { return };
        let terms = f.terms.clone();
        // A picture or page gives the panel its shape, a text its lines; anything else the panel's own
        let mut h = PEEK_H;
        let kind = match look {
            Look::Picture { pixels, line } => {
                h = peek_fit(pixels.width(), pixels.height(), !line.is_empty());
                self.ui.set_peek_image(slint::Image::from_rgba8_premultiplied(pixels));
                self.ui.set_peek_line(line.into());
                "picture"
            }
            Look::Page { pixels, pages } => {
                h = peek_fit(pixels.width(), pixels.height(), true);
                self.ui.set_peek_image(slint::Image::from_rgba8_premultiplied(pixels));
                self.ui.set_peek_line(format!("1 / {pages}").into());
                "page"
            }
            Look::Lines(lines) => {
                h = peek_text_h(lines.len());
                self.ui.set_peek_lines(ModelRc::new(VecModel::from(peek_lines(&lines, &terms))));
                "lines"
            }
            Look::Entries(entries) => {
                let rows: Vec<PeekEntry> = entries.iter().map(|(name, kind)| PeekEntry { name: name.into(), glyph: kind_glyph(kind).into() }).collect();
                self.ui.set_peek_entries(ModelRc::new(VecModel::from(rows)));
                "entries"
            }
            Look::Icon => "icon",
        };
        self.ui.set_peek_kind(kind.into());
        if let Some(f) = self.prompt.as_mut().and_then(|p| p.find.as_mut()).filter(|f| f.peek_h != h) {
            f.peek_h = h;
            self.peek_update();
        }
    }

    // The panel goes (its glass fades), and with it what it showed
    fn peek_close(&mut self) {
        if let Some((s, _)) = self.peek.take() {
            self.retire(s, 100);
        }
        if let Some(f) = self.prompt.as_mut().and_then(|p| p.find.as_mut()) {
            f.peek_path = None;
        }
        self.ui.set_peek_shown(false);
        self.ui.set_peek_image(Default::default());
        self.ui.set_peek_icon(Default::default());
        self.ui.set_peek_lines(ModelRc::default());
        self.ui.set_peek_entries(ModelRc::default());
    }

    // No rows, no note (a bar that opens, or one that has closed: the names aren't kept)
    fn find_clear(&self) {
        core::files::thumbs::forget();
        self.ui.set_find_rows(ModelRc::default());
        self.ui.set_find_note("".into());
        self.ui.set_find_sub("".into());
        self.ui.set_find_action("".into());
        self.ui.set_find_busy(false);
        self.ui.set_find_h(0.0);
        self.ui.set_acts_shown(false);
        self.ui.set_find_renaming(-1);
        self.ui.set_find_undo(false);
    }

    // The file of a row in the list `gen` names (None: another list's, or gone)
    fn find_path(&self, i: i32, gen: i32) -> Option<PathBuf> {
        self.prompt.as_ref()?.find.as_ref()?.path(i, gen)
    }

    // Up / Down, Page Up / Down, Home, End: the picked row moves and scrolls into view; a row's list closes (it was the
    // row's that was picked)
    fn find_move(&mut self, key: &str) {
        self.acts_close();
        let view = self.ui.get_find_h() - FIND_PAD;
        let Some(f) = self.prompt.as_mut().and_then(|p| p.find.as_mut()) else { return };
        if f.paths.is_empty() {
            return;
        }
        f.settled = true;
        f.picked = pure::list_move(f.picked, f.paths.len(), key, (view / FIND_ROW) as usize);
        let top = f.picked as f32 * FIND_ROW + if f.more.is_some_and(|m| f.picked >= m) { FIND_MORE } else { 0.0 };
        // Up to the first row: the "More matches" line of a list that starts with it shows too
        let top = if f.picked == 0 { 0.0 } else { top };
        let scroll = pure::scroll_into(top, FIND_ROW, view, -self.ui.get_find_scroll());
        self.ui.set_find_picked(f.picked as i32);
        self.ui.set_find_scroll(-scroll);
        self.peek_update();
    }

    // A row's actions list: Ctrl+K (row -1: the picked row's; open, it closes) or a right click on a row (it's picked,
    // and Windows' menu would open at the pointer). Just under the row (its labels under the name, or from the pointer),
    // over it without room below. Not for a list that doesn't answer the text yet (find_key's rule), nor "More
    // matches" or a note.
    fn find_acts(&mut self, row: i32, gen: i32) {
        let Some(f) = self.prompt.as_mut().and_then(|p| p.find.as_mut()) else { return };
        if row < 0 && f.acts.is_some() {
            return self.acts_close();
        }
        let Some((i, gen)) = f.acts_row(row, gen) else { return };
        let kind = |p: &std::path::Path| {
            core::launcher::get(&p.to_string_lossy()).map(|e| if e.kind == core::launcher::Kind::Setting { RowKind::Setting } else { RowKind::App })
        };
        let Some(items) = f.acts_for(i, gen, kind) else { return };
        let top = i as f32 * FIND_ROW + if f.more.is_some_and(|m| i >= m) { FIND_MORE } else { 0.0 };
        (f.settled, f.picked) = (true, i);
        self.ui.set_find_picked(i as i32);
        self.rename_cancel();
        // (a right click picks its row: the preview follows)
        self.peek_update();
        let Some(bar) = self.prompt.as_ref().map(|p| p.rect) else { return };
        let list_top = bar.y + bar.h - self.px(self.ui.get_find_h());
        let row_r = R::new(bar.x, list_top + self.px(top + self.ui.get_find_scroll()), bar.w, self.px(FIND_ROW));
        let (w, h) = (self.px(ACTS_W), self.px(2.0 * MENU_PAD + MENU_ROW * items.len() as f32));
        let pointer = (row >= 0).then(win::cursor);
        let x = if pointer.is_some() { self.cursor_local().0 } else { bar.x + self.px(ACTS_X) };
        let x = x.min(bar.x + bar.w - self.px(8.0) - w).max(bar.x + self.px(8.0));
        let rect = self.clamp(acts_rect(row_r, x, w, h, self.px(ACTS_GAP), self.size.1 - self.px(MARGIN)));
        let at = pointer.unwrap_or((self.origin.0 + rect.x.round() as i32, self.origin.1 + rect.y.round() as i32));
        let (x, y, _, _) = self.to_logical(rect);
        self.ui.set_acts_x(x);
        self.ui.set_acts_y(y);
        let labels: Vec<SharedString> = items.iter().map(|a| a.label().into()).collect();
        self.ui.set_acts_rows(ModelRc::new(VecModel::from(labels)));
        self.ui.set_acts_picked(0);
        self.ui.set_acts_shown(true);
        if let Some(f) = self.prompt.as_mut().and_then(|p| p.find.as_mut()) {
            f.acts = Some(Acts { row: i, gen, items, picked: 0, rect, at });
        }
    }

    fn acts_close(&mut self) {
        self.ui.set_acts_shown(false);
        if let Some(f) = self.prompt.as_mut().and_then(|p| p.find.as_mut()) {
            f.acts = None;
        }
    }

    // An entry of a row's list (i; -1: the one the keys are on) runs on its row's file, from find_path (N55): Open,
    // Show in folder and Copy path as Ctrl+Enter, Enter and Ctrl+C do (find_do); Open with… and More options leave the
    // bar to close as their window takes the foreground (any other window does that), so it stays when they fail
    fn acts_run(&mut self, i: i32) {
        let Some(f) = self.prompt.as_mut().and_then(|p| p.find.as_mut()) else { return };
        let (taken, apps) = (f.acts_take(usize::try_from(i).ok()), f.apps);
        self.ui.set_acts_shown(false);
        let Some((act, row, gen, at)) = taken else { return };
        let Some(path) = self.prompt.as_mut().and_then(|p| p.find.as_mut()).and_then(|f| f.act_on(row, gen, act)) else { return };
        match act_do(act, path, row < apps, at) {
            ActDo::Pick(pick) => self.find_do(row as i32, gen, pick),
            ActDo::Rename => self.rename_start(row, gen),
            ActDo::Event(ev) => {
                let copy = matches!(ev, UiEvent::CopyFile { .. });
                core::emit(ev);
                if copy {
                    self.find_copied(row as i32, gen);
                }
            }
        }
    }

    // F2: the picked row's name is edited (the list closes); not on a list that doesn't answer the text yet
    fn find_rename(&mut self) {
        let Some(f) = self.prompt.as_ref().and_then(|p| p.find.as_ref()).filter(|f| !f.stale()) else { return };
        let (row, gen) = (f.picked, f.gen);
        self.acts_close();
        self.rename_start(row, gen);
    }

    // A file row's name becomes a field over it, the name without its extension selected (as Explorer; a folder's all)
    fn rename_start(&mut self, row: usize, gen: i32) {
        let Some(f) = self.prompt.as_mut().and_then(|p| p.find.as_mut()) else { return };
        let Some(path) = f.path(row as i32, gen).filter(|p| row >= f.apps && !f.deleting.contains(p)) else { return };
        let name = path.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
        let selected = if f.dirs.contains(&path) { name.len() } else { name_stem(&name) };
        (f.renaming, f.settled) = (Some((row, gen)), true);
        self.ui.set_find_rename_text(name.as_str().into());
        self.ui.set_find_renaming(row as i32);
        self.ui.invoke_rename_start(selected as i32);
    }

    // Enter in it: the file is renamed (a name as it was: nothing); the row shows the new name once that's done (row_act)
    fn rename_done(&mut self, name: String) {
        let Some((row, gen)) = self.prompt.as_mut().and_then(|p| p.find.as_mut()).and_then(|f| f.renaming.take()) else { return };
        self.ui.set_find_renaming(-1);
        self.ui.invoke_focus_prompt();
        let Some(path) = self.find_path(row as i32, gen) else { return };
        if path.file_name().is_some_and(|n| n.to_string_lossy() == name.as_str()) {
            return;
        }
        core::emit(UiEvent::RenameFile { path, name });
    }

    fn rename_cancel(&mut self) {
        if self.prompt.as_mut().and_then(|p| p.find.as_mut()).and_then(|f| f.renaming.take()).is_some() {
            self.ui.set_find_renaming(-1);
            self.ui.invoke_focus_prompt();
        }
    }

    // Ctrl+Z: the file this bar opening deleted last goes back (once); its row comes back with the search after it
    fn find_restore(&mut self) {
        let Some(f) = self.prompt.as_mut().and_then(|p| p.find.as_mut()).filter(|f| f.undo) else { return };
        f.undo = false;
        self.ui.set_find_undo(false);
        core::emit(UiEvent::RestoreFile);
    }

    // A row action's answer (the "row-act" command, core/engine/rowacts.rs): a failure's short line where an open's
    // shows, the row unchanged; a rename's row shows its new name and holds its new path, a deleted file's row leaves,
    // and a restore searches the text again so its row comes back
    fn row_act(&mut self, v: &Value) {
        // Windows' menu (its helper has ended) or Open with… closed without a pick after the bar did
        if matches!(v["act"].as_str(), Some("menu" | "open-with")) && v["picked"] != true {
            self.give_back_front();
        }
        let path = PathBuf::from(v["path"].as_str().unwrap_or(""));
        // A Delete answered, done or not: its row's acts run again
        if let Some(f) = self.prompt.as_mut().and_then(|p| p.find.as_mut()).filter(|_| v["act"] == "delete") {
            f.deleting.retain(|p| *p != path);
        }
        if let Some(line) = row_act_failed(v) {
            return self.hud(&line, 2500);
        }
        let f = self.prompt.as_mut().and_then(|p| p.find.as_mut());
        match v["act"].as_str().unwrap_or("") {
            "rename" => {
                let (Some(to), Some(name)) = (v["to"].as_str().filter(|t| !t.is_empty()), v["name"].as_str()) else { return };
                let Some(i) = f.and_then(|f| f.renamed(&path, PathBuf::from(to))) else { return };
                let rows = self.ui.get_find_rows();
                if let Some(row) = rows.row_data(i) {
                    rows.set_row_data(i, FileRow { name: name.into(), name_marks: ModelRc::default(), ..row });
                }
                // The preview reads the file at its new path
                self.peek_update();
            }
            "delete" => self.find_deleted(&path),
            "restore" => {
                if let Some(f) = f {
                    f.due = Some(Instant::now());
                    self.find_tick();
                }
            }
            _ => {}
        }
    }

    // The foreground the overlay holds with nothing of it up, or nobody holds, goes back to the window before the bar, as
    // the bar's own close gives it (pure::front_back): while the overlay has it our keyboard hook isn't called (T35)
    fn give_back_front(&self) {
        let fg = unsafe { GetForegroundWindow() };
        let front = pure::Front::of(fg.is_invalid(), fg == self.overlay || fg == self.comp.hwnd, unsafe { IsWindowVisible(fg) }.as_bool());
        if pure::front_back(front, self.active()) {
            give_foreground(self.overlay, self.bar_from.get());
        }
    }

    // A file went to the Recycle Bin: its row leaves the list, which is a new list (find-gen: places changed, N55)
    fn find_deleted(&mut self, path: &std::path::Path) {
        let gen = self.find_gens + 1;
        let Some(f) = self.prompt.as_mut().and_then(|p| p.find.as_mut()) else { return };
        let Some(i) = f.removed(path, gen) else { return };
        self.find_gens = gen;
        let rebuild = crate::perf::span("find.rows.delete");
        let mut rows: Vec<FileRow> = self.ui.get_find_rows().iter().collect();
        if i < rows.len() {
            rows.remove(i);
        }
        // The icons it has came with its rows; the rest are asked for this list
        let missing: Vec<PathBuf> = f.paths.iter().zip(&rows).filter(|(p, r)| !r.has_icon && !f.dirs.contains(p)).map(|(p, _)| p.clone()).collect();
        self.ui.set_find_rows(ModelRc::new(VecModel::from(rows)));
        drop(rebuild);
        self.ui.set_find_gen(gen);
        self.ui.set_find_picked(f.picked as i32);
        self.ui.set_find_more(f.more.map_or(-1, |m| m as i32));
        self.ui.set_find_copied(-1);
        self.ui.set_find_undo(true);
        self.ui.set_acts_shown(false);
        if self.ui.get_find_renaming() >= 0 {
            self.ui.set_find_renaming(-1);
            self.ui.invoke_focus_prompt();
        }
        core::files::thumbs::request(gen, missing, self.scale);
        self.peek_update();
    }

    // The text changed and typing paused: it's searched; a search that takes a while shows the bar's runner
    fn find_tick(&mut self) {
        let now = Instant::now();
        let Some(p) = self.prompt.as_mut() else { return };
        let Some(f) = p.find.as_mut() else { return };
        if f.due.is_some_and(|t| now >= t) {
            f.due = None;
            f.asked += 1;
            f.asked_at = Some(now);
            // A search again of the text it opened with (after a Ctrl+Z restore) is still not typed
            core::emit(UiEvent::FindFiles { bar: p.bar, seq: f.asked, query: Some(self.ui.get_prompt_text().trim().to_string()), typed: f.typed });
        }
        let busy = (f.asked > f.shown && f.asked_at.is_some_and(|t| now >= t + FIND_SLOW)) || (f.later && !f.stale());
        if busy != self.ui.get_find_busy() {
            self.ui.set_find_busy(busy);
        }
    }

    // The text changed and typing paused: it's checked (an empty one needs no check); an Enter that waited for the check
    // goes on once it's in, or as a new conversation when it doesn't come in time
    fn cont_tick(&mut self) {
        let now = Instant::now();
        let text = self.ui.get_prompt_text().trim().to_string();
        let Some(p) = self.prompt.as_mut() else { return };
        let (pill, bar) = (p.id.clone(), p.bar);
        let Some(c) = p.cont.as_mut() else { return };
        if c.due.is_some_and(|t| now >= t) {
            c.due = None;
            c.asked += 1;
            if text.is_empty() {
                c.answer = Some((c.asked, String::new(), None));
            } else {
                core::emit(UiEvent::Draft { pill, bar, seq: c.asked, text: text.clone() });
            }
        }
        let Some(until) = c.held else { return };
        let answered = c.found(&text).is_some();
        if answered || now >= until {
            c.held = None;
            // Not in time: sent as new, as Enter sends one (a Jev bar asks Jev first)
            c.dismissed |= !answered;
            self.ui.set_find_busy(false);
            self.submit(self.ui.get_prompt_text().to_string());
        }
    }

    // A check's reply (the "continue" command): kept when it's this bar's latest and for the text as it is now
    fn cont_reply(&mut self, v: &Value) {
        let text = self.ui.get_prompt_text().trim().to_string();
        let Some(p) = self.prompt.as_mut().filter(|p| v["bar"].as_u64() == Some(p.bar)) else { return };
        let Some(c) = p.cont.as_mut() else { return };
        let seq = v["seq"].as_u64().unwrap_or(0);
        if seq != c.asked || v["text"].as_str() != Some(text.as_str()) {
            return;
        }
        let model = v["model"].as_str().unwrap_or("").to_string();
        let found = v["file"].as_str().zip(v["title"].as_str()).map(|(f, t)| (f.to_string(), t.to_string(), model));
        c.answer = Some((seq, text, found));
    }

    fn submit(&mut self, text: String) {
        if self.ui.get_chips_blocked() {
            return;
        }
        // What the mic heard and isn't final yet is dropped
        self.mic(voice::MicIn::Enter);
        // A bar that may continue a recent conversation: Enter on a text that continues one shows the option first
        if let Some(c) = self.prompt.as_mut().and_then(|p| p.cont.as_mut()) {
            match pure::cont_enter(c.shown, c.dismissed, c.found(text.trim())) {
                pure::ContEnter::Continue => {
                    let page = c.page();
                    self.send_prompt(text, page);
                    return;
                }
                pure::ContEnter::Show => {
                    c.shown = true;
                    let (title, model) = c.answer.as_ref().and_then(|(_, _, f)| f.as_ref()).map(|(_, t, m)| (t.clone(), m.clone())).unwrap_or_default();
                    self.ui.set_cont_title(title.into());
                    self.ui.set_cont_model(model.into());
                    self.ui.set_cont_shown(true);
                    return;
                }
                pure::ContEnter::Wait => {
                    if c.held.is_none() {
                        c.held = Some(Instant::now() + CONT_HOLD);
                        // Not checked yet: now
                        if c.due.is_some() {
                            c.due = Some(Instant::now());
                        }
                        self.ui.set_find_busy(true);
                        self.cont_tick();
                        self.start_ticker();
                    }
                    return;
                }
                pure::ContEnter::Send => {}
            }
        }
        if let Some(p) = self.prompt.as_mut().filter(|p| p.jev && p.search) {
            if p.jev_q.as_deref() == Some(text.as_str()) {
                if p.jev_answered {
                    core::emit(UiEvent::JevGo);
                    if let Some(p) = self.prompt.take() {
                        self.bar_to_panel(p);
                    }
                }
                return;
            }
            p.jev_q = Some(text.clone());
            p.jev_answered = false;
            let files = p.files.iter().map(|f| f.path.clone()).collect();
            core::emit(UiEvent::Prompt { pill: p.id.clone(), bar: p.bar, text, files, cont: None });
            self.ui.set_jev_state(1);
            self.start_ticker();
            return;
        }
        self.send_prompt(text, None);
    }

    // The bar sends what's typed (cont: into that recent conversation, else as the pill does) and becomes the waiting
    // answer panel or the pill's busy status pill
    fn send_prompt(&mut self, text: String, cont: Option<String>) {
        self.peek_close();
        let Some(mut p) = self.prompt.take() else { return };
        Self::mic_drop(&p);
        // Settings' Run or an Input step asked for it: the text is theirs, and the bar just closes
        if p.try_id.is_some() || p.ask_id.is_some() {
            self.drop_try(&mut p, Some(&text), true);
            return self.close_bar(p);
        }
        let files = p.files.iter().map(|f| f.path.clone()).collect();
        core::emit(UiEvent::Prompt { pill: p.id.clone(), bar: p.bar, text, files, cont });
        if p.search {
            self.bar_to_panel(p);
        } else {
            self.set_activatable(false);
            self.ui.set_prompt_shown(false);
            self.ui.set_prompt_typing(false);
            if let Some(old) = self.status.take() {
                self.retire(old.shape, 120);
            }
            self.status =
                Some(Status { rect: p.rect, shape: p.shape, hide_at: Instant::now() + Duration::from_secs(3), ask: None, pill: p.id, said: String::new() });
            self.show_status_text("", true);
        }
        self.start_ticker();
    }

    fn close_bar(&mut self, mut p: Prompt) {
        self.peek_close();
        Self::mic_drop(&p);
        self.drop_try(&mut p, None, false);
        self.ui.set_prompt_shown(false);
        self.ui.set_prompt_typing(false);
        self.ui.set_jev_state(0);
        self.set_activatable(false);
        self.fold(p.shape);
    }

    // The prompt bar's close: a short fade where it is, at once (no movement, so reduced motion needs nothing else)
    fn fold(&mut self, shape: Shape) {
        const FADE: u32 = 100;
        let _ = self.comp.opacity(&shape, 0.0, FADE, 0);
        self.dying.push((shape, Instant::now() + Duration::from_millis(FADE as u64 + 40)));
    }

    fn bar_to_panel(&mut self, mut p: Prompt) {
        self.peek_close();
        Self::mic_drop(&p);
        self.drop_try(&mut p, None, false);
        self.set_activatable(false);
        self.ui.set_prompt_shown(false);
        self.ui.set_prompt_typing(false);
        self.ui.set_jev_state(0);
        // The bar fades first; the header's title: "Quick Search" until the "answer" command names the conversation's
        self.fold(p.shape);
        let bar = self.screen_rect(p.rect);
        self.fresh_glass();
        self.answer.open(&self.comp, bar, QS_TITLE, &self.panel_mode, &self.panel_monitor, self.panel_light);
        self.start_ticker();
    }

    fn cancel_prompt(&mut self) {
        self.peek_close();
        let Some(mut p) = self.prompt.take() else { return };
        core::emit(UiEvent::Cancel { bar: p.bar });
        // Escape leaves it the keyboard; a click elsewhere or another window took it
        let back = unsafe { GetForegroundWindow() } == self.overlay;
        self.drop_try(&mut p, None, back);
        discard_pastes(&p);
        self.ui.set_prompt_shown(false);
        self.ui.set_prompt_typing(false);
        self.set_activatable(false);
        self.fold(p.shape);
        // Find files' rows go once the bar has faded (their names aren't kept)
        if p.find.is_some() {
            Timer::single_shot(Duration::from_millis(250), || {
                with(|a| {
                    if a.prompt.is_none() {
                        a.find_clear();
                    }
                })
            });
        }
    }

    // A pill's own hotkey while its bar is open closes the bar at the press (no copy, no new bar); false: not its bar
    pub fn close_bar_of(&mut self, pill: &str) -> bool {
        if !self.prompt.as_ref().is_some_and(|p| p.id == pill && p.try_id.is_none() && p.ask_id.is_none()) {
            return false;
        }
        self.cancel_prompt();
        true
    }

    // The welcome practice ended (UiEvent::Practice): its bar, if still open, closes as on Escape
    pub fn cancel_bar(&mut self, bar: core::BarId) {
        if self.prompt.as_ref().is_some_and(|p| p.bar == bar) {
            self.cancel_prompt();
        }
    }

    // A click outside Rondell's windows (the hook's): the ring closes, and so does a prompt bar Windows never let have the
    // keyboard (the foreground was refused it): its Escape can't reach it, and it closes on focus loss only once it had it
    pub fn click_outside(&mut self) {
        self.dismiss_ring();
        if self.prompt.as_ref().is_some_and(|p| !p.was_active && !p.picking) {
            self.cancel_prompt();
        }
    }

    fn prompt_focus_tick(&mut self) {
        let fg = unsafe { GetForegroundWindow() };
        let Some(bar) = self.prompt.as_ref().map(|p| self.screen_rect(p.rect)) else { return };
        let Some(p) = self.prompt.as_mut() else { return };
        if fg == self.overlay {
            p.was_active = true;
            p.away_until = None;
        } else if p.was_active && !p.picking {
            // Dragging files from Explorer activates it: a bar that takes files waits while the mouse button is down,
            // and a moment after a release over the bar, for the drop. A click elsewhere closes it as the button comes up.
            if p.accept.is_some() {
                let now = Instant::now();
                let primary = if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 { VK_RBUTTON } else { VK_LBUTTON };
                if unsafe { GetAsyncKeyState(primary.0 as i32) } < 0 {
                    p.away_until = Some(now + DROP_WAIT);
                    return;
                }
                let (x, y) = win::cursor();
                let over = x >= bar.left - DROP_SLACK && x < bar.right + DROP_SLACK && y >= bar.top - DROP_SLACK && y < bar.bottom + DROP_SLACK;
                if over && p.away_until.is_some_and(|t| now < t) {
                    return;
                }
            }
            // Another program's window the user went to: nothing goes back to the one before the bar (give_back_front)
            if !fg.is_invalid() && !win::is_own(fg) && unsafe { IsWindowVisible(fg) }.as_bool() {
                self.bar_from.set(HWND::default());
            }
            self.cancel_prompt();
        }
    }

    fn focus_bar(&self) {
        unsafe {
            let _ = SetForegroundWindow(self.overlay);
        }
        self.ui.invoke_focus_prompt();
        core::emit(UiEvent::Focus(self.overlay.0 as isize));
    }

    // The bar's text changed (typed, or a final's words): Find files and the check for a recent conversation follow it,
    // and Jev's answer no longer counts
    fn prompt_edited(&mut self) {
        if let Some(ring) = self.prompt.as_ref().and_then(|p| p.bm.clone()) {
            core::emit(UiEvent::BookmarkSearch { ring, typed: Typed::Text(self.ui.get_prompt_text().to_string()) });
        }
        if self.prompt.as_mut().and_then(|p| p.find.as_mut()).is_some_and(|f| f.edited(Instant::now())) {
            self.ui.set_find_undo(false);
        }
        // Checked again once typing pauses; an Enter that waited for the earlier text no longer counts
        if let Some(c) = self.prompt.as_mut().and_then(|p| p.cont.as_mut()) {
            c.due = Some(Instant::now() + CONT_PAUSE);
            (c.shown, c.dismissed) = (false, false);
            if c.held.take().is_some() {
                self.ui.set_find_busy(false);
            }
            self.ui.set_cont_shown(false);
        }
        if let Some(p) = self.prompt.as_mut().filter(|p| p.jev_q.is_some()) {
            p.jev_q = None;
            p.jev_answered = false;
            self.ui.set_jev_state(0);
        }
        self.mic_paint();
    }

    // Voice input's state for the bar's mic ({op: "voice", on, hold, device, devices}; voice::Client::state)
    pub fn voice_state(&mut self, op: Value) {
        self.voice = op;
        self.mic_paint();
    }

    // The mic shows when voice input may run, never in Find files' bar (it has no Send to stand in for)
    fn mic_on(&self) -> bool {
        self.voice["on"] == true && self.prompt.as_ref().is_some_and(|p| p.find.is_none() && p.bm.is_none())
    }

    // What the user did at the bar's mic, or a key that stops it: voice input is asked, the bar its owner. true: it
    // acted (Escape was the mic's)
    fn mic(&mut self, input: voice::MicIn) -> bool {
        let (on, hold) = (self.mic_on(), self.voice["hold"] == true);
        let Some(p) = self.prompt.as_mut().filter(|p| on || p.mic.busy()) else { return false };
        let owner = voice::Owner::Bar(p.bar);
        let ask = match p.mic.act(input, hold) {
            Some(voice::MicAct::Start) => voice::Ask::Start(owner),
            Some(voice::MicAct::Stop) => voice::Ask::Stop(owner),
            Some(voice::MicAct::Cancel) => voice::Ask::Cancel(owner),
            Some(voice::MicAct::Privacy) => voice::Ask::Privacy,
            None => return false,
        };
        core::emit(UiEvent::Voice(ask));
        self.mic_paint();
        true
    }

    // A bar that goes another way than cancel_prompt's (sent, into the chat panel, its run ended): its mic stops at once
    // (with no take on, the core does nothing)
    fn mic_drop(p: &Prompt) {
        core::emit(UiEvent::Voice(voice::Ask::Cancel(voice::Owner::Bar(p.bar))));
    }

    // Voice input's op for a bar ({bar, op: voiceReady, voicePartial, …}): a final's words go in at the caret, as typed
    // text does (but don't stop listening)
    fn mic_heard(&mut self, v: &Value) {
        let Some(p) = self.prompt.as_mut().filter(|p| v["bar"].as_u64() == Some(p.bar)) else { return };
        match p.mic.heard(v) {
            Some(words) => {
                let text = self.ui.get_prompt_text();
                let (text, caret) = voice::insert_at(&text, self.ui.invoke_prompt_caret().max(0) as usize, &words);
                self.ui.set_prompt_text(text.into());
                self.ui.invoke_set_prompt_caret(caret as i32);
                self.prompt_edited();
            }
            None => self.mic_paint(),
        }
    }

    fn mic_paint(&mut self) {
        if let Some(p) = &self.prompt {
            paint_mic(&self.ui, &p.mic, self.mic_on(), p.files.is_empty());
        }
    }

    // The mic's right-click menu: the microphones (a check on the chosen one) and Hold to record, under the bar's right
    // end, or over it when the screen has no room below
    fn mic_menu(&mut self) {
        if !self.mic_on() {
            return;
        }
        let rows = voice::mic_rows(&self.voice);
        let (w, h, gap) = (self.px(MENU_W), self.px(2.0 * MENU_PAD + MENU_ROW * (rows.len() + 1) as f32 + MENU_LINE), self.px(MENU_GAP));
        let Some(bar) = self.prompt.as_ref().map(|p| p.rect) else { return };
        let below = bar.y + bar.h + gap;
        let y = if below + h <= self.size.1 - self.px(MARGIN) { below } else { bar.y - gap - h };
        let rect = self.clamp(R::new(bar.x + bar.w - w, y, w, h));
        let (x, y, _, _) = self.to_logical(rect);
        self.ui.set_menu_x(x);
        self.ui.set_menu_y(y);
        let (ids, rows): (Vec<String>, Vec<MicRow>) = rows.into_iter().map(|(id, name, picked)| (id, MicRow { name: name.into(), picked })).unzip();
        self.ui.set_menu_rows(ModelRc::new(VecModel::from(rows)));
        self.ui.set_menu_hold(self.voice["hold"] == true);
        self.ui.set_menu_shown(true);
        if let Some(p) = self.prompt.as_mut() {
            p.menu = Some((rect, ids));
        }
    }

    fn mic_menu_close(&mut self) {
        self.ui.set_menu_shown(false);
        if let Some(p) = self.prompt.as_mut() {
            p.menu = None;
        }
    }

    fn add_files(&mut self, paths: Vec<PathBuf>) {
        let thumb_px = self.px(CHIP_H).round() as u32;
        let Some(p) = self.prompt.as_mut() else { return };
        let mut added = Vec::new();
        for path in paths {
            if !p.files.iter().any(|f| f.path == path) {
                added.extend(attach::File::new(path, &self.file_kinds));
            }
        }
        attach::thumbnails(&added, thumb_px);
        p.files.extend(added);
        self.refresh_chips();
    }

    fn refresh_chips(&mut self) {
        let Some(p) = &self.prompt else { return };
        let (chips, h, blocked) = chip_layout(&p.files, p.accept.as_ref());
        self.set_chips(chips, h, blocked);
        if let Some(p) = self.prompt.as_mut() {
            p.chips_h = h;
        }
        self.mic_paint(); // files and no text: Send, not the mic
    }

    fn set_chips(&self, chips: Vec<Chip>, h: f32, blocked: bool) {
        self.ui.set_chips(ModelRc::new(VecModel::from(chips)));
        self.ui.set_chips_h(h);
        self.ui.set_chips_blocked(blocked);
    }

    fn fit_bar(&mut self) {
        // (Search's field keeps its pill's size)
        let Some(p) = self.prompt.as_ref().filter(|p| p.bm.is_none()) else { return };
        let h = self.px((self.ui.get_prompt_text_height() + 20.0).max(BAR_H)).min(self.size.1 * 0.4) + self.px(p.chips_h);
        // Find files' list (or the option to continue a conversation) under the text takes what the screen has left at
        // most, and the bar grows down from where it opened
        let under = match (&p.find, &p.cont) {
            (Some(f), _) => f.list_h,
            (None, Some(c)) if c.shown => CONT_H,
            _ => 0.0,
        };
        let list = self.px(under).min((self.size.1 - self.px(2.0 * MARGIN) - h).max(0.0));
        if (self.ui.get_find_h() - list / self.scale).abs() > 0.01 {
            self.ui.set_find_h(list / self.scale);
        }
        let h = h + list;
        if (h - p.rect.h).abs() < 1.0 {
            return;
        }
        let y = p.find.as_ref().map_or(p.rect.y, |f| f.top);
        let rect = self.clamp(R { y, h, ..p.rect });
        // The mic's menu and a row's actions were placed by the bar as it was
        let acts = p.find.as_ref().is_some_and(|f| f.acts.is_some());
        if p.menu.is_some() {
            self.mic_menu_close();
        }
        if acts {
            self.acts_close();
        }
        let Some(p) = &self.prompt else { return };
        let _ = self.comp.max_radius(&p.shape, self.px(BAR_H) / 2.0); // rounded corners, not a stadium
        let _ = self.comp.rect(&p.shape, rect, if self.ui.get_reduce_motion() { 0 } else { 160 });
        self.place_bar(rect);
        if let Some(p) = self.prompt.as_mut() {
            p.rect = rect;
        }
        if self.peek.is_some() {
            self.peek_update();
        }
    }

    fn place_bar(&self, rect: R) {
        let (x, y, w, h) = self.to_logical(rect);
        self.ui.set_prompt_x(x);
        self.ui.set_prompt_y(y);
        self.ui.set_prompt_w(w);
        self.ui.set_prompt_h(h);
    }

    // A notice: ms is its own time, which the settings' Messages stay may lengthen (store::notice_ms)
    pub fn hud(&mut self, text: &str, ms: u64) {
        if !text.is_empty() {
            self.status_for("");
        }
        self.status_pill(text, store::notice_ms(&store::snapshot(), ms), ["", "", ""]);
    }

    // A notice for another pill (pill: its id, "" the core's own) than the one the status pill came from: back on Global
    // (not while a step records: nothing else shows on its pill)
    fn status_for(&mut self, pill: &str) {
        if let Some(s) = self.status.as_mut().filter(|s| s.pill != pill && !self.recording) {
            s.pill.clear();
            let _ = self.comp.unwear(&s.shape);
        }
    }

    // The status pill's text, and Jev's verdict, percent and tone after it (["", "", ""]: none, so an earlier verdict
    // doesn't stay with a new message)
    fn status_pill(&mut self, text: &str, ms: u64, [verdict, pct, tone]: [&str; 3]) {
        // While a step records, its pill stays: nothing else shows or hides it
        if self.recording {
            return;
        }
        self.ui.set_status_verdict(verdict.into());
        self.ui.set_status_pct(pct.into());
        self.ui.set_status_tone(tone.into());
        // Whatever shows next ends a question: it can't be answered any more, which is Cancel (the core lets it lapse)
        if let Some(s) = self.status.as_mut() {
            s.ask = None;
            s.said.clear();
        }
        if text.is_empty() {
            if let Some(s) = self.status.take() {
                self.ui.set_status_shown(false);
                self.retire(s.shape, 180);
            }
            return;
        }
        let busy = text.ends_with("...") || text.ends_with('…');
        if self.status.is_none() {
            // A ring or prompt bar on another monitor stays open: the status shows on theirs
            if self.ring.is_none() && self.prompt.is_none() {
                self.ensure_visible();
            }
            let (cx, cy) = self.cursor_local();
            let h = self.px(PILL_H);
            let rect = self.clear_of_ring(R::new(cx + self.px(10.0), cy - h - self.px(8.0), h, h));
            self.fresh_glass();
            let Ok(shape) = self.comp.shape(rect, PILL_RADIUS, Surface::Pill, self.scale) else { return };
            let _ = self.comp.opacity(&shape, 1.0, 160, 0);
            if !store::reduced_motion() {
                let _ = self.comp.scale(&shape, Some(0.9), 1.0, 260, 0);
            }
            self.status = Some(Status { rect, shape, hide_at: Instant::now(), ask: None, pill: String::new(), said: String::new() });
        }
        self.show_status_text(text, busy);
        if let Some(s) = self.status.as_mut() {
            s.hide_at = Instant::now() + if busy { Duration::from_secs(60) } else { Duration::from_millis(ms) };
        }
    }

    // The core's question before a pill sends copied files (core::start_run): the status pill asks with Send / Cancel
    // and takes clicks, without taking the focus (a paste or keys step after it must still reach the user's window).
    // Gone after `wait` or at any other click or message: then the pill doesn't run.
    pub fn ask(&mut self, text: &str, id: u64, wait: Duration, pill: &str) {
        if self.recording {
            return; // never answered: the pill doesn't run
        }
        self.status_for(pill);
        self.status_pill(text, wait.as_millis() as u64, ["", "", ""]);
        if let Some(s) = self.status.as_mut() {
            s.ask = Some(id);
        }
        self.show_status_text(text, false);
    }

    pub fn asking(&self) -> bool {
        self.status.as_ref().is_some_and(|s| s.ask.is_some())
    }

    // A Record and replay step gets ready to record, then records (core::actions): the status pill says so ("Getting
    // ready · Esc to stop", "Recording · Esc to stop"), and takes clicks, which stop it, until it ends
    fn set_recording(&mut self, on: bool, text: &str) {
        if !on && !self.recording {
            return;
        }
        self.recording = false;
        if on {
            self.status_pill(text, 0, ["", "", ""]);
            self.recording = true;
            self.hold_status();
        } else {
            self.hud("", 0);
        }
    }

    fn hold_status(&mut self) {
        if let Some(s) = self.status.as_mut() {
            s.hide_at = Instant::now() + Duration::from_secs(3600);
        }
    }

    // A click (screen px) on the recording's status pill
    pub fn recording_hit(&self, x: i32, y: i32) -> bool {
        self.recording
            && self.status.as_ref().is_some_and(|s| {
                let r = self.screen_rect(s.rect);
                x >= r.left && x < r.right && y >= r.top && y < r.bottom
            })
    }

    // The core's runs went from none to some or back: a busy status pill gets its × or loses it
    pub fn set_running(&mut self, on: bool) {
        if std::mem::replace(&mut self.running, on) != on && self.status.is_some() && self.ui.get_status_busy() {
            let text = self.ui.get_status_text();
            self.show_status_text(&text, true);
        }
    }

    // A run still goes after core's BUSY_LATE (one started without a ring: its hotkey, a quick tap, a gesture): it gets
    // the busy pill with its × at the cursor, as a pill chosen in a ring has from the start, so Esc and the × reach it.
    // Not over a message (it follows once that has had its time), a question, a bar, a ring or a recording (it follows
    // once they're gone: overlay_tick).
    pub fn busy_late(&mut self, label: &str) {
        self.late_busy = Some(label.to_string());
        if self.status.is_none() && self.late_pill() {
            self.update_region();
            self.reschedule(false);
        }
    }

    // A late run ended (RunDone, after its error's message): while another late run goes, its pill stays; else the busy
    // pill goes once no run is left (one still going keeps it, as a pill chosen in a ring keeps its own), unless the end
    // put a message there
    pub fn late_done(&mut self, late_left: bool, any_left: bool) {
        if self.late_busy.is_none() {
            return;
        }
        let (forget, hide) = late_end(late_left, any_left, self.status.is_some() && self.ui.get_status_busy());
        if forget {
            self.late_busy = None;
        }
        if hide {
            self.hud("", 0);
        }
    }

    // The late run's busy pill, unless a bar, a ring, a recording or a question has the overlay; true: it shows
    fn late_pill(&mut self) -> bool {
        let Some(label) = self.late_busy.clone() else { return false };
        if !late_pill_may_show(self.late_hold, self.prompt.is_some() || self.ring.is_some() || self.recording || self.asking()) {
            return false;
        }
        self.status_pill(&format!("{label}..."), 0, ["", "", ""]);
        if label.is_empty() {
            self.show_status_text("", true);
        }
        true
    }

    // The busy status pill's × (overlay px) while it shows
    fn stop_rect(&self) -> Option<R> {
        let s = self.status.as_ref().filter(|_| self.ui.get_status_stop())?;
        let d = self.px(STOP_W);
        Some(R::new(s.rect.x + s.rect.w - self.px(6.0) - d, s.rect.cy() - d / 2.0, d, d))
    }

    pub fn stop_shown(&self) -> bool {
        self.stop_rect().is_some()
    }

    // The cursor is on the ×: the overlay takes the click (update_region)
    fn on_stop(&self) -> bool {
        let (x, y) = self.cursor_local();
        self.stop_rect().is_some_and(|r| r.contains(x, y))
    }

    // Send / Cancel on the asking status pill: Send turns it busy for the run, Cancel hides it
    fn answer_ask(&mut self, send: bool) {
        let Some(ask) = self.status.as_mut().and_then(|s| s.ask.take()) else { return };
        core::emit(UiEvent::FilesAnswer { ask, send });
        if send {
            self.show_status_text("", true);
            if let Some(s) = self.status.as_mut() {
                s.hide_at = Instant::now() + Duration::from_secs(3);
            }
        } else {
            self.hud("", 0);
        }
    }

    // Also resizes the pill around its centre to fit the text (and the Send / Cancel buttons when it asks, the × while a
    // pill runs)
    fn show_status_text(&mut self, text: &str, busy: bool) {
        if busy {
            self.ui.set_status_verdict("".into());
        }
        let ask = self.asking();
        let stop = busy && self.running;
        self.ui.set_status_text(text.into());
        self.ui.set_status_busy(busy);
        self.ui.set_status_ask(ask);
        self.ui.set_status_stop(stop);
        let text_w = if text.is_empty() { 0.0 } else { self.ui.get_status_text_width() };
        let verdict_w = if self.ui.get_status_verdict().is_empty() { 0.0 } else { self.ui.get_status_verdict_width() + 36.0 };
        let ask_w = if ask {
            ASK_W
        } else if stop {
            STOP_W
        } else {
            0.0
        };
        let rest = 32.0 + verdict_w + ask_w + if busy { 26.0 + if text.is_empty() { 0.0 } else { 10.0 } } else { 0.0 };
        // A long message wraps on a pill as wide as the prompt bar (never past the work area), 4 lines at most
        let avail = BAR_W.min(self.size.0 / self.scale - 2.0 * MARGIN);
        self.ui.set_status_wrap_w(avail - rest);
        let line_h = self.ui.get_status_line_h();
        let (lw, lines) = pure::status_box(text_w, rest, avail, line_h, self.ui.get_status_wrap_h());
        self.ui.set_status_lines(lines as i32);
        let w = self.px(lw);
        let h = self.px(PILL_H + line_h * lines.saturating_sub(1) as f32);
        let Some(s) = &self.status else { return };
        if lines > 1 {
            let _ = self.comp.max_radius(&s.shape, self.px(PILL_H) / 2.0); // a rounded rectangle, not a stadium
        }
        let rect = self.clear_of_ring(self.clamp(R::centered(s.rect.cx(), s.rect.cy(), w, h)));
        // (at its new size at once under reduced motion)
        let _ = self.comp.rect(&s.shape, rect, if store::reduced_motion() { 0 } else { 260 });
        let (x, y, lw, lh) = self.to_logical(rect);
        self.ui.set_status_x(x);
        self.ui.set_status_y(y);
        self.ui.set_status_w(lw);
        self.ui.set_status_h(lh);
        self.ui.set_status_shown(true);
        if let Some(s) = self.status.as_mut() {
            s.rect = rect;
        }
    }

    // The status pill's place while a ring is open: clear of its pills and of the rings it is beside, with room for a name
    // tag or a leaning pill between (pure::clear_of)
    fn clear_of_ring(&self, r: R) -> R {
        let Some(ring) = &self.ring else { return r };
        let rings = self.parents.iter().map(|p| &p.ring).chain([ring]);
        let boxes = rings.flat_map(|g| g.sphere.iter().map(|s| s.bbox).chain(g.items.iter().chain(&g.back).map(|it| it.rect)));
        let Some(b) = boxes.reduce(|a, b| a.union(&b)) else { return r };
        let m = self.px(MARGIN);
        let area = (m, m, self.size.0 - m, self.size.1 - m);
        let (x, y) = pure::clear_of((r.x, r.y, r.w, r.h), (b.x, b.y, b.w, b.h), self.px(TAG_H + 2.0 * TAG_GAP), area);
        R { x, y, ..r }
    }

    // A volume change (the wheel, a volume step) as done: the volume overlay in the settings' look (bar: media.volumeLook
    // "bar", else round) shows it, beside the cursor where it first showed; the player's circle only with its icon. With
    // a song (media.showSong; core/media.rs found one) `look` places it: a pill or a tray beside the volume (on its left
    // when the overlay is on the cursor's left), a card in its place (pure::volume_parts). Click-through like the status
    // pill; it fades media.overlayMs after the last change.
    pub fn volume(&mut self, v: &core::media::Volume, bar: bool, look: pure::SongLook) {
        self.level_overlay(v, bar, look, false);
    }

    // The brightness wheel's change: the volume overlay, its level with the sun in place of the speaker; never a song
    pub fn brightness(&mut self, level: i32, bar: bool) {
        self.level_overlay(&core::media::Volume::bare(level), bar, pure::SongLook::Pill, true);
    }

    fn level_overlay(&mut self, v: &core::media::Volume, bar: bool, look: pure::SongLook, bright: bool) {
        let glyphs = if bright { ["sun-light"; 3] } else { ["sound-off", "sound-low", "sound-high"] };
        let icon = |name: &str| SharedString::from(icons::library(name).unwrap_or(""));
        self.ui.set_icon_volume_x(icon(glyphs[0]));
        self.ui.set_icon_volume_1(icon(glyphs[1]));
        self.ui.set_icon_volume_2(icon(glyphs[2]));
        // Art matters to the glass only in a tray (its size): art set a moment after the track doesn't remake a pill
        let song = v.song.as_ref().map(|s| (look, look == pure::SongLook::Tray && s.art.is_some()));
        // Play / pause and a track change show the song alone (core/media.rs Volume.track)
        let alone = v.track && song.is_some();
        let pill = look == pure::SongLook::Pill && song.is_some();
        let chip = !bar && v.icon.is_some() && !pill && !alone;
        // Another look, player or song: its glass is made anew
        if let Some(old) = self.volume.take_if(|o| o.bar != bar || o.chip != chip || o.song != song || o.alone != alone) {
            for s in &old.shapes {
                self.comp.remove(s);
            }
        }
        let now = Instant::now();
        let reduced = store::reduced_motion();
        let hold = Duration::from_millis(store::overlay_ms(&store::snapshot()["media"]["overlayMs"]));
        if let Some(o) = self.volume.as_mut() {
            // A change while it fades brings it back, without the scale
            if o.gone_at.take().is_some() {
                for s in &o.shapes {
                    let _ = self.comp.opacity(s, 1.0, VOL_IN, 0);
                }
            }
            o.hide_at = now + hold;
            self.ui.set_volume_fresh(false);
        } else {
            // A ring or prompt bar on another monitor stays open: it shows on theirs (as the status pill)
            if self.ring.is_none() && self.prompt.is_none() {
                self.ensure_visible();
            }
            let vol = if bar { VOL_BAR } else { (VOL_KNOB + if chip { VOL_CHIP + VOL_CHIP_GAP } else { 0.0 }, VOL_KNOB) };
            let parts_at = |left| match song.filter(|_| alone) {
                Some((look, art)) => pure::song_parts(look, art),
                None => pure::volume_parts(vol, bar, song, left),
            };
            let (w, h) = parts_at(false).size;
            let rect = self.volume_place(self.px(w), self.px(h));
            let left = rect.cx() < self.cursor_local().0;
            let parts = parts_at(left);
            let mut glass = Vec::new();
            if let Some((x, y)) = parts.volume {
                let vr = R::new(rect.x + self.px(x), rect.y + self.px(y), self.px(vol.0), self.px(vol.1));
                if bar {
                    glass.push((vr, vr.w / 2.0));
                } else {
                    let knob = self.px(VOL_KNOB);
                    glass.push((R::new(vr.x + vr.w - knob, vr.y, knob, knob), PILL_RADIUS));
                    if chip {
                        glass.push((R::centered(vr.x + self.px(VOL_CHIP) / 2.0, vr.cy(), self.px(VOL_CHIP), self.px(VOL_CHIP)), PILL_RADIUS));
                    }
                }
                let (lx, ly, _, _) = self.to_logical(vr);
                self.ui.set_volume_x(lx);
                self.ui.set_volume_y(ly);
            }
            self.fresh_glass();
            let mut shapes: Vec<Shape> = glass.into_iter().filter_map(|(r, radius)| self.comp.shape(r, radius, Surface::Pill, self.scale).ok()).collect();
            for s in &shapes {
                let _ = self.comp.opacity(s, 1.0, VOL_IN, 0);
                if !reduced {
                    let _ = self.comp.scale(s, Some(0.96), 1.0, VOL_IN, 0);
                }
            }
            if let (Some([x, y, sw, sh]), Some((look, art))) = (parts.song, song) {
                let sr = R::new(rect.x + self.px(x), rect.y + self.px(y), self.px(sw), self.px(sh));
                if let Ok(s) = self.comp.shape(sr, self.px(look.glass(art).2), Surface::Pill, self.scale) {
                    self.song_in(&s, sr, look, left, reduced);
                    shapes.push(s);
                }
                let (lx, ly, _, _) = self.to_logical(sr);
                self.ui.set_song_x(lx);
                self.ui.set_song_y(ly);
            }
            self.ui.set_volume_fresh(true);
            self.ui.set_volume_hidden(parts.volume.is_none());
            self.ui.set_volume_no_chip(pill && !bar);
            self.ui.set_song_left(left);
            self.ui.set_song_look(
                match look {
                    pure::SongLook::Pill => "pill",
                    pure::SongLook::Card => "card",
                    pure::SongLook::Tray => "tray",
                }
                .into(),
            );
            // Its text comes out on the next tick, so it plays from where it was drawn in
            self.ui.set_song_open(false);
            self.ui.set_song_shown(song.is_some());
            self.volume = Some(VolumeView { rect, shapes, bar, chip, song, alone, opened: song.is_none(), hide_at: now + hold, gone_at: None });
        }
        self.ui.set_volume_bar(bar);
        self.ui.set_volume_level(v.level.clamp(0, 100));
        self.ui.set_volume_muted(v.muted);
        self.ui.set_volume_has_icon(v.icon.is_some());
        if let Some(px) = &v.icon {
            self.ui.set_volume_icon(slint::Image::from_rgba8(px.clone()));
        }
        if let Some(s) = &v.song {
            self.ui.set_song_title(s.title.as_str().into());
            self.ui.set_song_artist(s.artist.as_str().into());
            self.ui.set_song_progress(s.progress.unwrap_or(-1.0));
            self.ui.set_song_track(v.track);
            if let Some(art) = &s.art {
                self.ui.set_song_art(slint::Image::from_rgba8_premultiplied(art.clone()));
            }
            self.ui.set_song_has_art(s.art.is_some());
        }
        // Play / pause took effect: its glyph over the card's art (the last one kept while it fades)
        if let Some(playing) = v.played {
            self.ui.set_song_glyph(icon(if playing { "play" } else { "pause" }));
        }
        self.ui.set_song_glyph_shown(v.played.is_some());
        self.ui.set_reduce_motion(reduced);
        self.ui.set_volume_shown(true);
    }

    // The song's glass coming out: a card as the volume's (opacity, scale .96 → 1); a pill from a circle its height at
    // the volume's side to its width; a tray from SONG_SLIDE px behind the volume, clear, to its place. On comp's ease.
    // Under reduced motion each only fades in, in place.
    fn song_in(&self, s: &Shape, r: R, look: pure::SongLook, left: bool, reduced: bool) {
        let ((len, delay), from) = match look {
            _ if reduced => {
                let _ = self.comp.opacity(s, 1.0, VOL_IN, 0);
                return;
            }
            pure::SongLook::Card => {
                let _ = self.comp.opacity(s, 1.0, VOL_IN, 0);
                let _ = self.comp.scale(s, Some(0.96), 1.0, VOL_IN, 0);
                return;
            }
            pure::SongLook::Pill => (SONG_PILL_IN, R::new(if left { r.x + r.w - r.h } else { r.x }, r.y, r.h, r.h)),
            pure::SongLook::Tray => (SONG_TRAY_IN, R::new(r.x + if left { 1.0 } else { -1.0 } * self.px(SONG_SLIDE), r.y, r.w, r.h)),
        };
        let lerp = |a: f32, b: f32, k: f32| a + (b - a) * k;
        let mut keys = vec![(0.0, from, 1.0, 0.0)];
        keys.extend((1..=8).map(|i| {
            let t = i as f32 / 8.0;
            let k = pure::bezier(pure::EASE, t);
            (t, R::new(lerp(from.x, r.x, k), r.y, lerp(from.w, r.w, k), r.h), 1.0, (k * 2.0).min(1.0))
        }));
        let _ = self.comp.frames(s, &keys, len, delay);
    }

    // VOL_GAP right of the cursor and centred on it, or left of it where the right edge would cut it off; inside the
    // work area
    fn volume_place(&self, w: f32, h: f32) -> R {
        let (cx, cy) = self.cursor_local();
        let gap = self.px(VOL_GAP);
        let x = if cx + gap + w > self.size.0 - self.px(MARGIN) { cx - gap - w } else { cx + gap };
        self.clamp(R::new(x, cy - h / 2.0, w, h))
    }

    pub fn answer_mut(&mut self) -> &mut AnswerPanel {
        &mut self.answer
    }

    pub fn settings_mut(&mut self) -> &mut Settings {
        &mut self.settings
    }

    pub fn notes_mut(&mut self) -> &mut Notes {
        &mut self.notes
    }

    pub fn clip_mut(&mut self) -> &mut ClipPanel {
        &mut self.clip
    }

    // A Clipboard history step showing the panel (Core::clip_panel_opened): it opens, `back` the press's window
    pub fn open_clip(&mut self, back: isize) {
        self.fresh_glass();
        if !self.clip.open(&self.comp, back) {
            self.hud("Clipboard history needs the WebView2 Runtime", 4000);
        }
    }

    // The pin in the panel's header: it applies at once and is saved as panel.pinned, so the next panel opens the
    // same way; the store announces the change (an open Settings page shows it)
    fn pin_panel(&mut self, pinned: bool) {
        self.answer.set_click_outside(!pinned);
        if let Err(e) = store::set_pinned("panel", pinned) {
            crate::log(&format!("pin: {e}"));
        }
    }

    fn answer_file(&mut self, v: &Value) {
        let Some(file) = v["file"].as_str() else { return };
        self.answer.set_click_outside(v["clickOutside"].as_bool().unwrap_or(true)); // missing: the default
        let title = v["title"].as_str().filter(|t| !t.trim().is_empty()).unwrap_or(QS_TITLE);
        if !self.answer.waiting() {
            // No prompt bar led here (a follow-up's page, the tray's Last answer): the panel opens with the question
            let (cx, cy) = win::cursor();
            let (_, scale) = win::monitor_at(cx, cy);
            let (left, top, right, bottom) = pure::centered_box(cx, cy, BAR_W, BAR_H, scale);
            let bar = RECT { left, top, right, bottom };
            let mode = v["panel"].as_str().unwrap_or("");
            let monitor = v["monitor"].as_str().unwrap_or("");
            let light = v["theme"].as_str() == Some("light");
            self.fresh_glass();
            self.answer.open(&self.comp, bar, title, mode, monitor, light);
            self.start_ticker();
        } else {
            self.answer.set_title(title);
        }
        let s = |k: &str, default: &'static str| v[k].as_str().unwrap_or(default).to_string();
        let font = crate::fonts::valid(v["font"].as_str().unwrap_or(""));
        self.answer.set_file(file, &s("view", "advanced"), &s("theme", "dark"), &s("size", "m"), &font, v["favicons"] != "off", v["openui"] == "on");
    }

    fn tick(&mut self) {
        let _p = crate::perf::span("tick");
        if self.quit_by.is_some_and(|by| (!self.answer.turns_running() && self.notes.settled()) || Instant::now() >= by) {
            let _ = slint::quit_event_loop();
        }
        self.answer.tick(&self.comp);
        self.settings.tick();
        self.notes.tick(&self.comp);
        self.clip.tick(&self.comp);
        // After a rest the springs step one FAST: the gap (clamped to 50 ms) would jump them
        if std::mem::take(&mut self.rested) {
            if let Some(r) = self.ring.as_mut() {
                r.last = Instant::now() - pure::FAST;
            }
        }
        if self.visible {
            self.overlay_tick();
        } else if self.shrink_at.is_some_and(|t| Instant::now() >= t) {
            self.shrink_overlay();
        }
        self.reschedule(true);
    }

    fn overlay_tick(&mut self) {
        // Hold to record: the mouse button let go anywhere (the mic it went down on may be gone: Stop takes its place).
        // GetAsyncKeyState reads the physical buttons: swapped, the primary one is the right
        if self.prompt.as_ref().is_some_and(|p| p.mic.held()) {
            let primary = if unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0 { VK_RBUTTON } else { VK_LBUTTON };
            if unsafe { GetAsyncKeyState(primary.0 as i32) } >= 0 {
                self.mic(voice::MicIn::Up);
            }
        }
        self.hover_tick();
        self.reach_tick();
        self.prompt_focus_tick();
        self.find_tick();
        self.cont_tick();
        self.fit_bar();
        if let Some(s) = self.status.as_mut() {
            if Instant::now() >= s.hide_at {
                // A recording's pill stays until it ends; a busy pill while a pill is still running (an AI step may
                // take minutes)
                if self.recording {
                    self.hold_status();
                } else if self.ui.get_status_busy() && core::running() {
                    s.hide_at = Instant::now() + Duration::from_secs(5);
                } else if !(self.late_busy.is_some() && core::running() && self.late_pill()) {
                    // (a late run's busy pill takes a message's place once it has had its time, unless the overlay is busy)
                    self.hud("", 0);
                }
            }
        }
        // A late run's busy pill a ring, a bar or a question covered comes back once they're gone
        if self.status.is_none() && self.late_busy.is_some() && core::running() && self.late_pill() {
            self.update_region();
        }
        let now = Instant::now();
        if let Some(v) = self.volume.as_mut().filter(|v| !v.opened) {
            v.opened = true;
            self.ui.set_song_open(true);
        }
        if let Some(v) = self.volume.as_mut().filter(|v| v.gone_at.is_none() && now >= v.hide_at) {
            for s in &v.shapes {
                let _ = self.comp.opacity(s, 0.0, VOL_OUT, 0);
            }
            v.gone_at = Some(now + Duration::from_millis(VOL_OUT as u64 + 40));
            self.ui.set_volume_shown(false);
        }
        if let Some(v) = self.volume.take_if(|v| v.gone_at.is_some_and(|t| now >= t)) {
            for s in &v.shapes {
                self.comp.remove(s);
            }
            self.ui.set_song_shown(false);
        }
        let mut i = 0;
        while i < self.dying.len() {
            if now >= self.dying[i].1 {
                let (shape, _) = self.dying.swap_remove(i);
                self.comp.remove(&shape);
            } else {
                i += 1;
            }
        }
        self.update_region();
        if !self.active() {
            // Hidden, the overlay stays shown with the empty region update_region just gave it: Windows sends no WM_PAINT
            // to a hidden window, so Slint (which still counts it as shown) couldn't finish a redraw and its frame
            // throttle would wake this thread at the refresh rate. Nor may an animation-tick() run on it unseen.
            self.ui.set_status_busy(false);
            self.ui.set_mic_mark(0);
            self.ui.set_jev_state(0);
            self.ui.set_find_busy(false);
            let_go_foreground(self.overlay, self.bar_from.get());
            win::show(self.comp.hwnd, false);
            self.visible = false;
            self.shrink_at = Some(now + SHRINK_IDLE);
        }
    }
}

// Windows is ending the session (WM_ENDSESSION): App::quit's work at once, since the process may end as soon as the host
// window has handled the message; the turns get a moment to write their pages. Skips what's busy in a nested loop.
pub fn end_session() {
    win::hide_cursor(false);
    core::tray::remove();
    core::with(|c| c.stop_all());
    core::answers::stop_all();
    std::thread::sleep(Duration::from_millis(500));
    core::hook::release_stuck();
    let _ = slint::quit_event_loop();
}

// A bar closed without sending: bitmaps pasted into it are deleted (sent ones are swept a day later, attach.rs)
fn discard_pastes(p: &Prompt) {
    for f in &p.files {
        attach::discard_paste(&f.path);
    }
}

// The bar's mic as its BarMic, voice input's state (on) and the bar's text and files say (overlay.slint mic-*)
fn paint_mic(ui: &Overlay, mic: &voice::BarMic, on: bool, no_files: bool) {
    let text = ui.get_prompt_text();
    let look = mic.look(on, text.is_empty() && no_files);
    ui.set_mic_main(look.main.into());
    ui.set_mic_quiet(look.quiet.into());
    ui.set_mic_hint(look.hint.into());
    ui.set_mic_wave_shown(look.wave);
    if look.wave {
        ui.set_mic_wave(ModelRc::new(VecModel::from(mic.wave(ui.get_reduce_motion()))));
    }
    let ghost = voice::ghost(&text, &look.partial);
    let end = if ghost.is_empty() { text.len() } else { ghost.len() };
    ui.set_mic_ghost(ghost.into());
    ui.set_mic_mark(look.mark);
    if look.mark != 0 {
        ui.invoke_mic_end(end as i32);
    }
}

// "#rrggbb" → (r, g, b)
fn hex_rgb(s: &str) -> Option<(u8, u8, u8)> {
    let h = s.strip_prefix('#').filter(|h| h.len() == 6)?;
    let c = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
    Some((c(0)?, c(2)?, c(4)?))
}

// A hovered pill is tinted glass: its color at HOT_TINT over its resting tint (the theme's pill tint), folded
// into the one tint brush the shape has (settings.css .rpill:hover shows the same). The label and logo stay light, so
// there is no ink to pick. A folder pill whose sub ring opens on hover deepens to DWELL_TINT while the hover rests on it.
const HOT_TINT: f32 = 0.30;
const DWELL_TINT: f32 = 0.55;
// A settings theme object (settings theme, a named look's theme, the ring command's glass) as pure::Theme, with its Flat
// values for where the desktop can't be blurred (Theme::as_flat); none: None. In RustyFiles' look it stands on that look's
// window colour, as the text on it is that look's
fn theme_of(t: &Value) -> Option<pure::Theme> {
    let name = t.is_object().then(|| t["name"].as_str().unwrap_or(""))?;
    let read = |n: &str, k: &str| t[n][k].as_f64().or(t[n][k].as_bool().map(f64::from));
    let mut theme = pure::Theme::parse(name, |k| read(name, k)).with_flat(|k| read("flat", k));
    theme.pill_color = t["pillColor"].as_str().and_then(hex_rgb).map(|(r, g, b)| [r, g, b]);
    theme.base = look::current().map(|l| l.base());
    Some(theme)
}

// Settings had no WebView2 to show it in. The installer gets the runtime; the ZIP of RustyFiles' store can't, so the first
// thing a new user would see is this question. One at a time, on a worker: it waits for its answer (N1)
fn offer_webview2() {
    static ASKING: AtomicBool = AtomicBool::new(false);
    if ASKING.swap(true, Ordering::Relaxed) {
        return;
    }
    let started = core::spawn_job("webview2", || {
        let text = w!("Rondell shows Settings, notes and the chat panel with Microsoft's WebView2 Runtime. It isn't on this PC, or it didn't start.\n\nOpen Microsoft's download page? Afterwards, open Settings again from Rondell's icon near the clock.");
        let flags = MB_YESNO | MB_ICONINFORMATION | MB_SETFOREGROUND | MB_TOPMOST;
        if unsafe { MessageBoxW(None, text, w!("Rondell"), flags) } == IDYES {
            win::open_external("https://developer.microsoft.com/microsoft-edge/webview2/consumer/");
        }
        ASKING.store(false, Ordering::Relaxed);
    });
    if !started {
        ASKING.store(false, Ordering::Relaxed);
    }
}

fn hot_tint(rest: Color, r: u8, g: u8, b: u8, tint: f32) -> Color {
    let base = rest.A as f32 / 255.0 * (1.0 - tint);
    let a = tint + base;
    let mix = |c: u8, k: u8| ((c as f32 * tint + k as f32 * base) / a).round() as u8;
    Color { A: (a * 255.0).round() as u8, R: mix(r, rest.R), G: mix(g, rest.G), B: mix(b, rest.B) }
}

// Find files under the bar, from files::results: a row per app or settings page the query names, then per file, their
// paths (an app's or page's launcher id), how many rows are apps, where "More matches" goes, and why there are none
// (the note, a line after it, its button; "" each: nothing to say)
struct FindView {
    rows: Vec<FileRow>,
    paths: Vec<PathBuf>,
    dirs: Vec<PathBuf>, // the folders among them
    apps: usize,
    more: Option<usize>,
    note: [String; 3],
}

fn find_view(data: &Value) -> FindView {
    use crate::core::files::query;
    let s = |v: &Value, k: &str| v[k].as_str().unwrap_or("").to_string();
    let files = data["files"].as_array().map_or(&[][..], Vec::as_slice);
    let apps = data["apps"].as_array().map_or(&[][..], Vec::as_slice);
    let terms: Vec<String> = data["terms"].as_array().into_iter().flatten().filter_map(|t| t.as_str().map(String::from)).collect();
    let note = |a: &str, b: &str, c: &str| [a.to_string(), b.to_string(), c.to_string()];
    let note = match data["state"].as_str() {
        // Apps or settings pages to show: they stand in for the note
        _ if !apps.is_empty() => Default::default(),
        Some("off") => note("File search is off", "", "Open Settings"),
        Some("empty") => note("File search is still listing your files", "Try again in a moment", ""),
        Some("error") => note("Couldn't search", pure::cut_chars(&s(data, "error"), 80), ""),
        // Searched by words alone while the meaning model loads: its search may still find some (the runner runs)
        _ if files.is_empty() && data["later"] == true => Default::default(),
        // Without the embedding model only the words typed are searched: say what would find more
        _ if files.is_empty() && !s(data, "query").trim().is_empty() && data["meaning"] == false => {
            let why = if data["fetching"] == true { "Search by meaning is downloading" } else { "Search by meaning isn't installed" };
            note("No files match", why, "Open Settings")
        }
        _ if files.is_empty() && !s(data, "query").trim().is_empty() => note("No files match", "", ""),
        _ => Default::default(),
    };
    let band = |pre: String, part: String, ink| Band { pre: pre.into(), part: part.into(), ink };
    let (t1, t2) = (look::t1(), look::t2()); // t1: the query's words, in a name and in the file's text (t2; where / when: t3)
    let mut rows = Vec::new();
    let mut paths = Vec::new();
    let mut dirs = Vec::new();
    // Their names marked by the words typed (the files' terms are missing while file search is off)
    let typed = query::terms(data["query"].as_str().unwrap_or(""));
    for a in apps {
        let name = s(a, "name");
        let marks: Vec<Band> = query::marks(&name, &typed).into_iter().map(|(pre, part)| band(pre, part, t1)).collect();
        let glyph = if a["kind"] == "setting" { "settings" } else { "app-window" };
        rows.push(FileRow {
            name: name.into(),
            name_marks: ModelRc::new(VecModel::from(marks)),
            line: s(a, "line").into(),
            glyph: icons::library(glyph).unwrap_or("").into(),
            app: true,
            ..Default::default()
        });
        paths.push(PathBuf::from(s(a, "id")));
    }
    for f in files {
        let (name, meta, snippet) = (s(f, "name"), s(f, "meta"), s(f, "snippet"));
        let marks: Vec<Band> = query::marks(&name, &terms).into_iter().map(|(pre, part)| band(pre, part, t1)).collect();
        // One line: where / when / size, then the text in a lighter ink with its words lighter still
        let mut bands = Vec::new();
        let line = if snippet.is_empty() {
            meta
        } else {
            let lead = format!("{meta} · ");
            bands.push(band(lead.clone(), snippet.clone(), t2));
            bands.extend(query::marks(&snippet, &terms).into_iter().map(|(pre, part)| band(format!("{lead}{pre}"), part, t1)));
            format!("{lead}{snippet}")
        };
        rows.push(FileRow {
            name: name.into(),
            name_marks: ModelRc::new(VecModel::from(marks)),
            line: line.into(),
            bands: ModelRc::new(VecModel::from(bands)),
            glyph: kind_glyph(f["kind"].as_str().unwrap_or("")).into(),
            ..Default::default()
        });
        paths.push(PathBuf::from(s(f, "path")));
        if f["kind"] == "folder" {
            dirs.push(PathBuf::from(s(f, "path")));
        }
    }
    let more = data["more"].as_u64().map(|m| m as usize).filter(|&m| m > 0 && m < files.len()).map(|m| m + apps.len());
    FindView { rows, paths, dirs, apps: apps.len(), more, note }
}

// The preview panel (logical px): beside the bar, PEEK_GAP from it
const PEEK_W: f32 = 440.0;
const PEEK_H: f32 = 460.0;
const PEEK_GAP: f32 = 12.0;
const PEEK_MAX_H: f32 = 600.0;
const PEEK_MIN_H: f32 = 160.0;

// The panel's height for a picture or page `w` × `h` px shown across its width (inset 14 px), with a line under it:
// a tall one stops at PEEK_MAX_H and is shown narrower
fn peek_fit(w: u32, h: u32, line: bool) -> f32 {
    let shown = (PEEK_W - 28.0) * h as f32 / w.max(1) as f32;
    (shown + 28.0 + if line { 28.0 } else { 0.0 }).clamp(PEEK_MIN_H, PEEK_MAX_H).round()
}

// The panel's height for a text's `n` lines (overlay.slint: 20 px each, inset 16 px)
fn peek_text_h(n: usize) -> f32 {
    (n as f32 * 20.0 + 32.0).clamp(PEEK_MIN_H, PEEK_MAX_H)
}

// Where the preview panel goes (overlay px): right of the bar, its top level with the bar's, else left of it when the
// screen (`size`, `margin` kept free) has no room there; moved up to stay on it
fn peek_rect(bar: R, size: (f32, f32), w: f32, h: f32, gap: f32, margin: f32) -> R {
    let right = bar.x + bar.w + gap;
    let x = if right + w <= size.0 - margin { right } else { (bar.x - gap - w).max(margin) };
    R { x, y: bar.y.min(size.1 - margin - h).max(margin), w, h }
}

// A text's preview lines with the query's words marked (t1 over the lines' t2, as a row's text)
fn peek_lines(lines: &[String], terms: &[String]) -> Vec<PeekLine> {
    use crate::core::files::query;
    let band = |(pre, part): (String, String)| Band { pre: pre.into(), part: part.into(), ink: look::t1() };
    lines
        .iter()
        .map(|l| PeekLine { text: l.into(), marks: ModelRc::new(VecModel::from(query::marks(l, terms).into_iter().map(band).collect::<Vec<_>>())) })
        .collect()
}

// The rows whose icons are asked for: a folder keeps its glyph (a share's folder would get a file type's icon)
fn find_icon_paths(paths: &[PathBuf], dirs: &[PathBuf]) -> Vec<PathBuf> {
    paths.iter().filter(|p| !dirs.contains(p)).cloned().collect()
}

// Tab's text for a row: its path, a folder's with a \ after it (its own list next)
fn find_completed(path: &Path, dir: bool) -> String {
    let p = path.to_string_lossy();
    if dir && !p.ends_with('\\') {
        format!("{p}\\")
    } else {
        p.into_owned()
    }
}

// Where the list is (overlay px): the bottom list_h of the bar, which grows down into it
fn find_list_rect(bar: R, list_h: f32) -> R {
    R { y: bar.y + bar.h - list_h, h: list_h, ..bar }
}

// Where a list that replaces the one on screen (find-more) may be: from the list's top, as far down as the longer one
fn find_reach(bar: R, list_h: f32, new_h: f32) -> R {
    let list = find_list_rect(bar, list_h);
    R { h: list.h.max(new_h), ..list }
}

// The rows of a newer list (find-meaning) to add under the one on screen (`paths`, its first `apps` rows apps): its files
// the list lacks, in its order, while the files stay within files::SHOWN
fn find_added(paths: &[PathBuf], apps: usize, view: &FindView) -> Vec<usize> {
    let room = core::files::SHOWN.saturating_sub(paths.len().saturating_sub(apps));
    (view.apps..view.paths.len()).filter(|&i| !paths.contains(&view.paths[i])).take(room).collect()
}

// The bar's input takes the keyboard as the bar opens, before its text fades in (prompt-shown), so the first keys typed
// land in it; a query it opened on is all selected, so typing replaces it
fn bar_takes_keys(ui: &Overlay, selected: bool) {
    ui.set_prompt_typing(true);
    ui.invoke_focus_prompt();
    if selected {
        ui.invoke_select_prompt();
    }
}

// A bar's number: the one a Find files step took for it (its list's rerank names it), else the next
fn bar_number(given: core::BarId) -> core::BarId {
    if given == 0 {
        core::new_bar()
    } else {
        given
    }
}

// The reranker's order of the files (find-rank) as the order of the whole list, whose first `apps` rows stay in place
fn find_files_order(apps: usize, order: &[usize]) -> Vec<usize> {
    (0..apps).chain(order.iter().map(|i| i + apps)).collect()
}

// The list's height (logical px) for its rows, or the note's
fn find_list_h(rows: usize, more: bool, note: bool) -> f32 {
    if note {
        FIND_NOTE
    } else if rows == 0 {
        0.0
    } else {
        (rows as f32 * FIND_ROW + if more { FIND_MORE } else { 0.0 }).min(FIND_SHOWN * FIND_ROW) + FIND_PAD
    }
}

// A file kind's icon (core/files rules::KINDS), from the Iconoir library
fn kind_glyph(kind: &str) -> &'static str {
    let name = match kind {
        "document" | "text" => "page",
        "spreadsheet" => "table",
        "presentation" => "presentation",
        "image" => "media-image",
        "audio" => "music-double-note",
        "video" => "movie",
        "code" => "code",
        "archive" => "archive",
        "program" => "app-window",
        "3d" => "box",
        "font" => "type",
        "folder" => "folder",
        _ => "empty-page",
    };
    icons::library(name).unwrap_or("")
}

// The chips in rows across the bar (logical px inside it), the height they take above the text, and whether one is red
fn chip_layout(files: &[attach::File], accept: Option<&Accept>) -> (Vec<Chip>, f32, bool) {
    let problems = accept.map(|a| attach::problems(files, a)).unwrap_or_default();
    let (mut x, mut y) = (CHIPS_X, CHIPS_TOP);
    let mut chips = Vec::new();
    for (n, f) in files.iter().enumerate() {
        let error = problems.get(n).cloned().unwrap_or_default();
        // A thumbnail still decoding keeps its square, blank until it arrives
        let thumb = f.thumb.clone().filter(|_| error.is_empty());
        let square = error.is_empty() && (thumb.is_some() || f.thumb_pending);
        let w = if square { CHIP_H } else { FILE_CHIP_W };
        if x > CHIPS_X && x + w > BAR_W - CHIPS_X {
            x = CHIPS_X;
            y += CHIP_H + CHIP_GAP;
        }
        chips.push(Chip {
            x,
            y,
            w,
            h: CHIP_H,
            name: f.name.as_str().into(),
            detail: f.detail().into(),
            error: error.as_str().into(),
            glyph: f.glyph().into(),
            has_thumb: square,
            thumb: thumb.unwrap_or_default(),
        });
        x += w + CHIP_GAP;
    }
    let h = if chips.is_empty() { 0.0 } else { y + CHIP_H };
    (chips, h, problems.iter().any(|p| !p.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn data(files: Value, more: i64) -> Value {
        json!({"query": "invoice electrician", "state": "ok", "error": "", "more": more, "terms": ["invoice", "electrician"], "files": files})
    }

    // The rows' text and marks, "More matches", and the notes that stand in for rows
    #[test]
    fn find_rows() {
        let files = json!([
            {"name": "Invoice electrician.pdf", "path": "C:/a/Invoice electrician.pdf", "kind": "document", "meta": "Documents · 3 Oct · 184 KB", "snippet": "Northwind invoice 2291"},
            {"name": "photo.jpg", "path": "C:/a/photo.jpg", "kind": "image", "meta": "Pictures · 1 Oct · 3.1 MB", "snippet": ""},
        ]);
        let v = find_view(&data(files.clone(), 1));
        assert_eq!((v.rows.len(), v.more, v.note[0].as_str()), (2, Some(1), ""));
        assert_eq!(v.paths[1], PathBuf::from("C:/a/photo.jpg"));
        let r = &v.rows[0];
        assert_eq!(r.line.as_str(), "Documents · 3 Oct · 184 KB · Northwind invoice 2291");
        let bands: Vec<(String, String)> = r.bands.iter().map(|b| (b.pre.to_string(), b.part.to_string())).collect();
        assert_eq!(bands[0], ("Documents · 3 Oct · 184 KB · ".into(), "Northwind invoice 2291".into()), "the text in its own ink");
        assert_eq!(bands[1], ("Documents · 3 Oct · 184 KB · Northwind ".into(), "invoice".into()), "then its words");
        assert_eq!(r.name_marks.iter().map(|b| b.part.to_string()).collect::<Vec<_>>(), ["Invoice", "electrician"]);
        assert_eq!((v.rows[1].line.as_str(), v.rows[1].bands.row_count()), ("Pictures · 1 Oct · 3.1 MB", 0), "no text: only where / when");
        assert!(!r.glyph.is_empty() && r.glyph != v.rows[1].glyph, "each kind its icon");
        assert_eq!(kind_glyph("folder"), icons::library("folder").unwrap(), "a folder's row: a folder, not a page");
        let dirs = find_view(&data(json!([{"name": "Проекты", "path": r"C:\a\Проекты", "kind": "folder", "meta": "", "snippet": ""}, files[1]]), 0)).dirs;
        assert_eq!(dirs, [PathBuf::from(r"C:\a\Проекты")], "Tab knows the folders");
        assert_eq!(find_icon_paths(&[dirs[0].clone(), PathBuf::from("C:/a/photo.jpg")], &dirs), [PathBuf::from("C:/a/photo.jpg")], "a folder keeps its glyph");
        assert_eq!(
            (find_completed(&dirs[0], true), find_completed(Path::new(r"C:\a\photo.jpg"), false), find_completed(Path::new(r"C:\"), true)),
            (r"C:\a\Проекты\".to_string(), r"C:\a\photo.jpg".to_string(), r"C:\".to_string())
        );
        assert_eq!((find_view(&data(files.clone(), 0)).more, find_view(&data(files, 2)).more), (None, None), "not before the first or after the last");
        let note = |state: &str, query: &str| find_view(&json!({"state": state, "query": query, "error": "disk gone", "files": []})).note;
        assert_eq!(note("off", ""), ["File search is off", "", "Open Settings"]);
        assert_eq!(note("empty", "x")[1], "Try again in a moment");
        assert_eq!(note("error", "x")[..2], ["Couldn't search", "disk gone"]);
        assert_eq!(note("ok", "tax 1999")[0], "No files match");
        assert_eq!(note("ok", "tax 1999")[1], "", "meaning unknown: no line");
        let unmeant = |meaning: bool| find_view(&json!({"state": "ok", "query": "tax 1999", "files": [], "meaning": meaning})).note;
        assert_eq!(unmeant(false), ["No files match", "Search by meaning isn't installed", "Open Settings"]);
        assert_eq!(unmeant(true), ["No files match", "", ""]);
        let fetching = find_view(&json!({"state": "ok", "query": "tax 1999", "files": [], "meaning": false, "fetching": true})).note;
        assert_eq!(fetching, ["No files match", "Search by meaning is downloading", "Open Settings"]);
        assert_eq!(note("ok", " ")[0], "", "nothing typed: nothing to say");
        assert_eq!((find_list_h(0, false, false), find_list_h(0, false, true)), (0.0, FIND_NOTE));
        assert_eq!(
            (find_list_h(3, true, false), find_list_h(40, true, false)),
            (3.0 * FIND_ROW + FIND_MORE + FIND_PAD, FIND_SHOWN * FIND_ROW + FIND_PAD),
            "a long list scrolls"
        );
        assert!(!r.has_icon && !v.rows[1].has_icon, "the kind's glyph until the file's icon is made");
        // Apps and settings pages go above the files; "More matches" moves down with them; they stand in for a note
        let mut d = data(
            json!([{"name": "a.pdf", "path": "C:/a/a.pdf", "kind": "document", "meta": "", "snippet": ""}, {"name": "b.pdf", "path": "C:/a/b.pdf", "kind": "document", "meta": "", "snippet": ""}]),
            1,
        );
        d["apps"] = json!([{"id": "shell:AppsFolder\\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", "name": "Calculator", "kind": "app", "line": "App"},
                           {"id": "ms-settings:display", "name": "Display", "kind": "setting", "line": "Settings · System"}]);
        d["query"] = "calc".into();
        let v = find_view(&d);
        assert_eq!((v.rows.len(), v.apps, v.more), (4, 2, Some(3)));
        assert_eq!(v.paths[1], PathBuf::from("ms-settings:display"));
        assert!(v.rows[0].app && v.rows[1].app && !v.rows[2].app, "no Open or Copy on an app's row");
        assert_eq!(v.rows[1].line.as_str(), "Settings · System");
        assert_eq!(v.rows[0].name_marks.iter().map(|b| b.part.to_string()).collect::<Vec<_>>(), ["Calculator"], "marked by what's typed");
        assert!(!v.rows[0].glyph.is_empty() && !v.rows[1].glyph.is_empty() && v.rows[0].glyph != v.rows[1].glyph);
        let off = json!({"state": "off", "query": "calc", "files": [], "apps": d["apps"]});
        let v = find_view(&off);
        assert_eq!((v.rows.len(), v.note[0].as_str()), (2, ""), "file search off: the apps still show");
        // The reranker's order is the files': the apps keep their place
        assert_eq!(find_files_order(2, &[1, 0]), [0, 1, 3, 2]);
        assert_eq!(find_files_order(0, &[1, 0]), [1, 0]);
    }

    // While the meaning model loads the list is searched by words alone: no "No files match" yet; what the search by
    // meaning finds later is added under the rows (the files the list lacks, apps left out, 30 files at most)
    #[test]
    fn find_meaning_adds_below() {
        let f = |name: &str| json!({"name": name, "path": format!("C:/a/{name}"), "kind": "document", "meta": "", "snippet": ""});
        let mut d = data(json!([]), -1);
        d["later"] = true.into();
        assert_eq!(find_view(&d).note[0], "", "its search by meaning may still find some");
        d["later"] = false.into();
        assert_eq!(find_view(&d).note[0], "No files match");
        let mut d = data(json!([f("b.pdf"), f("a.pdf"), f("c.pdf")]), -1);
        d["apps"] = json!([{"id": "ms-settings:display", "name": "Display", "kind": "setting", "line": "Settings"}]);
        let view = find_view(&d);
        let shown = [PathBuf::from("ms-settings:display"), PathBuf::from("C:/a/a.pdf")];
        assert_eq!(find_added(&shown, 1, &view), [1, 3], "b and c (the new list's rows), never its app row");
        let full: Vec<PathBuf> = (0..core::files::SHOWN).map(|i| PathBuf::from(format!("C:/x/{i}"))).collect();
        assert!(find_added(&full, 0, &view).is_empty(), "a full list takes no more");
        let mut f = Find { later: true, ..Default::default() };
        assert!(!f.stale() && f.later, "the runner runs while it waits");
        f.asked = 1;
        assert!(f.stale(), "typed since: that list's search by meaning is dropped (find_meaning)");
    }

    // A theme's pillColor is read from its root (settings theme.pillColor); none or not a hex: the theme's own
    #[test]
    fn theme_reads_pill_color() {
        let t = |v: Value| theme_of(&v).unwrap().pill_color;
        assert_eq!(t(json!({"name": "acrylic", "pillColor": "#3a5f8a"})), Some([0x3a, 0x5f, 0x8a]));
        assert_eq!(t(json!({"name": "flat"})), None);
        assert_eq!(t(json!({"name": "clear", "pillColor": "red"})), None);
    }

    // Five and a half rows show (the half row says there's more), then the list scrolls; a key moving past the fifth
    // scrolls the picked row whole into view (find_move)
    #[test]
    fn find_list_shows_five_and_a_half() {
        assert_eq!((find_list_h(5, false, false), find_list_h(6, false, false)), (5.0 * FIND_ROW + FIND_PAD, 5.5 * FIND_ROW + FIND_PAD));
        assert_eq!(find_list_h(40, false, false), 5.5 * FIND_ROW + FIND_PAD);
        assert_eq!(find_list_h(4, true, false), 4.0 * FIND_ROW + FIND_MORE + FIND_PAD);
        let view = find_list_h(30, false, false) - FIND_PAD;
        assert_eq!((view / FIND_ROW) as usize, 5, "a page is the whole rows in view");
        assert_eq!(pure::scroll_into(5.0 * FIND_ROW, FIND_ROW, view, 0.0), FIND_ROW / 2.0, "the sixth row: down by its hidden half");
        assert_eq!(pure::scroll_into(2.0 * FIND_ROW, FIND_ROW, view, 0.0), 0.0, "in view: no scroll");
    }

    // Enter shows the file in its folder, Ctrl+Enter opens it, Ctrl+C copies its path; on an app Enter (and a click)
    // starts it, Ctrl+Enter shows its file, Ctrl+C does nothing
    #[test]
    fn find_keys() {
        assert_eq!((find_pick("enter"), find_pick("ctrl+enter"), find_pick("copy"), find_pick("tab")), (Pick::Reveal, Pick::Open, Pick::Copy, Pick::Complete));
        assert_eq!(["enter", "ctrl+enter", "copy"].map(|k| find_app_reveal(find_pick(k))), [Some(false), Some(true), None]);
    }

    // Keys typed as the bar opens, before its text fades in, land in it (any script): they replace a query it opened on,
    // the fade-in keeps them, and a closed bar takes none
    #[test]
    fn bar_takes_keys_while_it_opens() {
        use slint::platform::{
            software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
            Platform, WindowAdapter, WindowEvent,
        };
        struct One(Rc<MinimalSoftwareWindow>);
        impl Platform for One {
            fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
                Ok(self.0.clone())
            }
        }
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        slint::platform::set_platform(Box::new(One(window.clone()))).expect("Slint's platform is set once per thread, and this test's thread is its own");
        let ui = Overlay::new().unwrap();
        window.set_size(slint::PhysicalSize::new(BAR_W as u32, BAR_H as u32));
        ui.set_prompt_w(BAR_W);
        ui.set_prompt_h(BAR_H);
        ui.set_find_shown(true);
        ui.show().unwrap();
        let typed = |s: &str| {
            for c in s.chars() {
                let text = SharedString::from(c.to_string());
                window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
                window.dispatch_event(WindowEvent::KeyReleased { text });
            }
        };
        let shown = || {
            ui.set_prompt_shown(true);
            ui.set_prompt_typing(false);
        };
        ui.set_prompt_text("taxes 2025".into());
        bar_takes_keys(&ui, true);
        typed("bud");
        shown();
        typed("get");
        assert_eq!(ui.get_prompt_text(), "budget");
        ui.set_prompt_shown(false);
        typed("x");
        assert_eq!(ui.get_prompt_text(), "budget", "closed");
        ui.set_prompt_text("".into());
        bar_takes_keys(&ui, false);
        typed("счёт ");
        shown();
        typed("会议");
        assert_eq!(ui.get_prompt_text(), "счёт 会议");
        // Enter and Tab before the fade-in are the bar's (open the pick, complete), never a line break or a focus move
        let keys = Rc::new(RefCell::new(Vec::new()));
        let k = keys.clone();
        ui.on_find_key(move |key| k.borrow_mut().push(key.to_string()));
        ui.set_prompt_shown(false);
        ui.set_prompt_text("taxes".into());
        bar_takes_keys(&ui, true);
        typed("\n\t");
        typed("x");
        assert_eq!((ui.get_prompt_text().as_str(), keys.borrow().clone()), ("x", vec!["enter".to_string(), "tab".to_string()]));
    }

    // A click on a row shows its file in its folder; the picked row's Open button opens it (overlay.slint's callbacks,
    // the built bar clicked offscreen).
    #[test]
    fn find_row_clicks() {
        use slint::platform::{
            software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
            Platform, PointerEventButton, WindowAdapter, WindowEvent,
        };
        struct One(Rc<MinimalSoftwareWindow>);
        impl Platform for One {
            fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
                Ok(self.0.clone())
            }
        }
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        slint::platform::set_platform(Box::new(One(window.clone()))).expect("Slint's platform is set once per thread, and this test's thread is its own");
        let ui = Overlay::new().unwrap();
        let f = |name: &str| json!({"name": name, "path": format!("C:/a/{name}"), "kind": "document", "meta": "Documents", "snippet": ""});
        let view = find_view(&data(json!([f("a.pdf"), f("b.pdf")]), 0));
        let list = find_list_h(view.rows.len(), false, false);
        window.set_size(slint::PhysicalSize::new(BAR_W as u32, (BAR_H + list) as u32));
        ui.set_prompt_w(BAR_W);
        ui.set_prompt_h(BAR_H + list);
        ui.set_find_shown(true);
        ui.set_find_h(list);
        ui.set_find_rows(ModelRc::new(VecModel::from(view.rows)));
        ui.set_find_gen(7);
        ui.set_find_picked(0);
        ui.set_prompt_shown(true);
        ui.show().unwrap();
        let got = Rc::new(RefCell::new(Vec::new()));
        let g = got.clone();
        ui.on_find_open(move |i, gen, reveal| g.borrow_mut().push((i, gen, reveal)));
        let click = |x: f32, y: f32| {
            let position = slint::LogicalPosition::new(x, y);
            window.dispatch_event(WindowEvent::PointerMoved { position });
            window.dispatch_event(WindowEvent::PointerPressed { position, button: PointerEventButton::Left });
            window.dispatch_event(WindowEvent::PointerReleased { position, button: PointerEventButton::Left });
        };
        click(200.0, BAR_H + FIND_ROW * 1.5); // the second row's name
        click(8.0 + (BAR_W - 16.0) - 76.0 + 15.0, BAR_H + FIND_ROW * 0.5); // the first row's Open button
        assert_eq!(*got.borrow(), [(1, 7, true), (0, 7, false)]);
        ui.hide().unwrap();
    }

    // A busy status pill's × stays in the overlay where it was after the pill hid (a folder pill's run: the busy
    // pill goes as its row opens there); faded out, it takes no click, so the row's pill under it gets it. Shown, it does.
    #[test]
    fn a_hidden_status_pill_takes_no_click() {
        use slint::platform::{
            software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
            Platform, PointerEventButton, WindowAdapter, WindowEvent,
        };
        struct One(Rc<MinimalSoftwareWindow>);
        impl Platform for One {
            fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
                Ok(self.0.clone())
            }
        }
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        slint::platform::set_platform(Box::new(One(window.clone()))).expect("Slint's platform is set once per thread, and this test's thread is its own");
        let ui = Overlay::new().unwrap();
        window.set_size(slint::PhysicalSize::new(400, 200));
        // a row pill at 100-250 x 80-120, and the busy pill (no text: dots and ×, 86 px) centred on 120,100: its × at
        // 129-157 x 86-114, over the row pill
        ui.set_pills(ModelRc::new(VecModel::from(vec![Pill {
            x: 100.0,
            y: 80.0,
            w: 150.0,
            h: 40.0,
            label: "Notepad".into(),
            fade: 1.0,
            scale: 1.0,
            ..Default::default()
        }])));
        ui.set_pills_shown(true);
        ui.set_status_busy(true);
        ui.set_status_stop(true);
        ui.set_status_x(77.0);
        ui.set_status_y(80.0);
        ui.set_status_w(86.0);
        ui.set_status_h(40.0);
        ui.show().unwrap();
        let got = Rc::new(RefCell::new(Vec::new()));
        let g = got.clone();
        ui.on_pill_clicked(move |i| g.borrow_mut().push(format!("pill {i}")));
        let g = got.clone();
        ui.on_stop_runs(move || g.borrow_mut().push("stop".into()));
        let click = |x: f32, y: f32| {
            let position = slint::LogicalPosition::new(x, y);
            window.dispatch_event(WindowEvent::PointerMoved { position });
            window.dispatch_event(WindowEvent::PointerPressed { position, button: PointerEventButton::Left });
            window.dispatch_event(WindowEvent::PointerReleased { position, button: PointerEventButton::Left });
        };
        ui.set_status_shown(true);
        click(143.0, 100.0);
        ui.set_status_shown(false);
        click(143.0, 100.0);
        assert_eq!(*got.borrow(), ["stop", "pill 0"]);
        ui.hide().unwrap();
    }

    // One late run's end never takes the busy pill (and its ×) from a run still going, chosen in a ring or late
    #[test]
    fn a_late_end_leaves_the_pill_to_runs_still_going() {
        assert_eq!(late_end(false, false, true), (true, true), "the last run: it goes");
        assert_eq!(late_end(false, true, true), (true, false), "a ring's run still goes: its busy pill stays");
        assert_eq!(late_end(true, true, true), (false, false), "another late run: its pill and label stay");
        assert_eq!(late_end(false, false, false), (true, false), "its end's message stays");
        assert!(late_pill_may_show(0, false), "nothing in its way: it shows");
        assert!(!late_pill_may_show(1, false), "a step copies the screen: it would be in the copy");
        assert!(!late_pill_may_show(2, false), "a Screenshot's own hold and its picker's");
        assert!(!late_pill_may_show(0, true), "a ring, a bar or a question has the overlay");
    }

    // The overlay tells Slint where a resting pointer is only as it begins taking clicks there
    #[test]
    fn pointer_news_only_where_clicks_begin() {
        let pill = [R::new(100.0, 80.0, 150.0, 40.0)];
        assert!(pointer_news(true, (120.0, 100.0), &pill, &pill), "click-through just went off under it");
        assert!(pointer_news(false, (120.0, 100.0), &[], &pill), "a ring opened under it");
        assert!(!pointer_news(false, (120.0, 100.0), &pill, &pill), "it was over the overlay already: Slint got its moves");
        assert!(!pointer_news(true, (20.0, 20.0), &[], &pill), "not over anything that clicks");
    }

    // A tick the hook's move woke may read the cursor before Windows moved it: it never rests on that read
    #[test]
    fn a_woken_tick_never_rests() {
        assert!(cursor_rests(false, (600, 400), (600, 400)), "an ordinary tick under a still cursor rests");
        assert!(!cursor_rests(false, (687, 372), (600, 400)), "the cursor moved");
        assert!(!cursor_rests(true, (600, 400), (600, 400)), "woken by a move, the old spot read: looks again");
    }

    // A list of an app, a settings page, a document and a program, as list 7
    fn acts_find() -> Find {
        let paths =
            ["shell:AppsFolder\\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", "ms-settings:display", "C:/a/Отчёт.docx", "C:/a/setup.exe", "C:/a/請求書.pdf"];
        Find { paths: paths.map(PathBuf::from).to_vec(), apps: 2, gen: 7, more: Some(4), ..Default::default() }
    }

    fn app_kind(p: &std::path::Path) -> Option<RowKind> {
        Some(if p.to_string_lossy().starts_with("ms-settings:") { RowKind::Setting } else { RowKind::App })
    }

    // A row's list by its kind: a file's all, a program's without Open, Open with… and More options (N54), an app's
    // Open and Show in folder, a settings page's Open; none for another list's row, past the end, or an app gone
    #[test]
    fn find_row_acts_lists() {
        let f = acts_find();
        let labels = |i: usize| f.acts_for(i, 7, app_kind).map(|l| l.iter().map(|a| a.label()).collect::<Vec<_>>());
        let file = ["Open", "Open with…", "Show in folder", "Copy path", "Copy file", "Rename", "Delete", "More options"];
        assert_eq!(labels(2).as_deref(), Some(&file[..]));
        assert_eq!(labels(3).as_deref(), Some(&["Show in folder", "Copy path", "Copy file", "Rename", "Delete"][..]), "a program");
        assert_eq!(labels(0).as_deref(), Some(&["Open", "Show in folder"][..]), "an app");
        assert_eq!(labels(1).as_deref(), Some(&["Open"][..]), "a settings page");
        assert_eq!(f.acts_for(2, 6, app_kind), None, "another list's row");
        assert_eq!(f.acts_for(5, 7, app_kind), None, "past the end");
        assert_eq!(f.acts_for(0, 7, |_| None), None, "an app the launcher no longer has");
        // A folder row (any script; a typed path's too): Enter opens it, so no Show in folder; no Open with…, no Delete
        // (N98: its size isn't known to the bin check); a folder named like a program has no Windows menu either (N54)
        let mut f = acts_find();
        f.paths.extend(["C:/a/Налоги 税金", "C:/a/tools.exe"].map(PathBuf::from));
        f.dirs = f.paths[5..].to_vec();
        let labels = |i: usize| f.acts_for(i, 7, app_kind).map(|l| l.iter().map(|a| a.label()).collect::<Vec<_>>());
        assert_eq!(labels(5).as_deref(), Some(&["Open", "Copy path", "Copy file", "Rename", "More options"][..]), "a folder");
        assert_eq!(labels(6).as_deref(), Some(&["Open", "Copy path", "Copy file", "Rename"][..]), "a folder named like a program");
        // A renamed folder stays a folder; a late meaning reply (which would bring the old path back) is dropped
        f.later = true;
        assert_eq!(f.renamed(&PathBuf::from("C:/a/Налоги 税金"), PathBuf::from("C:/a/Taxes")), Some(5));
        assert!(f.dirs.contains(&PathBuf::from("C:/a/Taxes")) && !f.later);
        f.later = true;
        assert_eq!(f.removed(&PathBuf::from("C:/a/Taxes"), 8), Some(5));
        assert!(!f.later, "nor after a delete");
        // Under the row, or over it when the window has no room below
        let row = R::new(100.0, 300.0, 640.0, 50.0);
        assert_eq!(acts_rect(row, 146.0, 180.0, 284.0, 4.0, 1000.0), R::new(146.0, 354.0, 180.0, 284.0));
        assert_eq!(acts_rect(row, 146.0, 180.0, 284.0, 4.0, 600.0), R::new(146.0, 12.0, 180.0, 284.0), "flipped up");
        // Rename selects the name without its extension (bytes)
        assert_eq!([name_stem("Report.final.pdf"), name_stem(".gitignore"), name_stem("README"), name_stem("Отчёт.docx")], [12, 10, 6, 10]);
    }

    // The keys move in the open list; an entry runs on the path of its row in its list (find_path's, N55): Open, Show in
    // folder and Copy path as Ctrl+Enter, Enter and Ctrl+C do (an app's Open is Enter: it starts), the rest as events
    // naming that path; More options at the list's point. A list replaced since (another gen) gives no path: nothing.
    #[test]
    fn find_row_acts_run() {
        let mut f = acts_find();
        let items = f.acts_for(2, 7, app_kind).unwrap();
        let n = items.len();
        f.acts = Some(Acts { row: 2, gen: 7, items, picked: 0, rect: R::default(), at: (500, 400) });
        assert_eq!(
            [f.acts_move("up"), f.acts_move("down"), f.acts_move("down"), f.acts_move("end"), f.acts_move("down"), f.acts_move("home")],
            [0, 1, 2, n - 1, n - 1, 0].map(Some)
        );
        f.acts_move("down");
        assert_eq!(f.acts_take(None).map(|t| t.0), Some(Act::OpenWith), "Enter: the one the keys are on");
        assert!(f.acts.is_none() && f.acts_move("down").is_none(), "closed");
        let doc = PathBuf::from("C:/a/Отчёт.docx");
        for i in 0..n {
            let items = f.acts_for(2, 7, app_kind).unwrap();
            f.acts = Some(Acts { row: 2, gen: 7, items, picked: 0, rect: R::default(), at: (500, 400) });
            let (act, row, gen, at) = f.acts_take(Some(i)).unwrap();
            let path = f.path(row as i32, gen).unwrap();
            assert_eq!(path, doc);
            let ok = match (act, act_do(act, path, row < f.apps, at)) {
                (Act::Open, ActDo::Pick(Pick::Open)) | (Act::Reveal, ActDo::Pick(Pick::Reveal)) | (Act::CopyPath, ActDo::Pick(Pick::Copy)) => true,
                (Act::Rename, ActDo::Rename) => true,
                (Act::OpenWith, ActDo::Event(UiEvent::OpenWith { path })) | (Act::CopyFile, ActDo::Event(UiEvent::CopyFile { path })) => path == doc,
                (Act::Delete, ActDo::Event(UiEvent::DeleteFile { path })) => path == doc,
                (Act::Menu, ActDo::Event(UiEvent::FileMenu { path, at })) => path == doc && at == (500, 400),
                _ => false,
            };
            assert!(ok, "{act:?}");
        }
        assert!(matches!(act_do(Act::Open, PathBuf::new(), true, (0, 0)), ActDo::Pick(Pick::Reveal)), "an app's Open starts it (Enter)");
        assert!(matches!(act_do(Act::Reveal, PathBuf::new(), true, (0, 0)), ActDo::Pick(Pick::Open)), "and Show in folder shows its file (Ctrl+Enter)");
        f.acts = Some(Acts { row: 2, gen: 6, items: vec![Act::Delete], picked: 0, rect: R::default(), at: (0, 0) });
        let (_, row, gen, _) = f.acts_take(None).unwrap();
        assert_eq!(f.path(row as i32, gen), None, "an older list's list does nothing");
        assert!(row_act_failed(&json!({"act": "delete", "ok": true})).is_none());
        assert_eq!(
            row_act_failed(&json!({"act": "rename", "ok": false, "why": "A file with that name exists"})).as_deref(),
            Some("Rename: A file with that name exists")
        );
    }

    // A delete that's done takes its row out of a list that's a new one (gen), "More matches" staying between the same
    // files, and makes Ctrl+Z restore; a rename that's done gives its row the new path; neither touches apps, and a
    // failure changes nothing (row_act shows its line only)
    #[test]
    fn find_row_acts_delete_and_rename() {
        let mut f = acts_find();
        assert!(!f.undo, "nothing to restore before a delete");
        f.picked = 4;
        assert_eq!(f.renamed(std::path::Path::new("C:/a/Отчёт.docx"), PathBuf::from("C:/a/Report.docx")), Some(2));
        assert_eq!(f.path(2, 7), Some(PathBuf::from("C:/a/Report.docx")), "same row, same list, the new path");
        assert_eq!(f.renamed(std::path::Path::new("C:/a/gone.txt"), PathBuf::from("C:/a/x.txt")), None);
        assert_eq!(f.removed(std::path::Path::new("ms-settings:display"), 8), None, "never an app's row");
        assert_eq!((f.gen, f.undo), (7, false));
        f.renaming = Some((3, 7));
        assert_eq!(f.removed(std::path::Path::new("C:/a/Report.docx"), 8), Some(2));
        assert_eq!((f.gen, f.paths.len(), f.more, f.picked, f.undo), (8, 4, Some(3), 3, true), "the rest move up, the pick stays on its file");
        assert_eq!(f.path(2, 8), Some(PathBuf::from("C:/a/setup.exe")));
        assert_eq!((f.path(2, 7), f.renaming.is_none()), (None, true), "the old list's places are gone, and so is a rename on it");
        assert_eq!(f.list_h, find_list_h(4, true, false));
        assert_eq!(f.removed(std::path::Path::new("C:/a/setup.exe"), 9), Some(2));
        assert_eq!(f.more, None, "no file before it now");
        f.removed(std::path::Path::new("C:/a/請求書.pdf"), 10);
        assert_eq!((f.paths.len(), f.picked, f.list_h), (2, 1, find_list_h(2, false, false)));
    }

    // A row's list opens only on a list that answers the text, for Ctrl+K and a right click alike; a row whose Delete
    // hasn't answered takes no other act; typing ends what Ctrl+Z restores
    #[test]
    fn find_row_acts_guards() {
        let mut f = acts_find();
        f.picked = 3;
        assert_eq!((f.acts_row(-1, 0), f.acts_row(2, 7)), (Some((3, 7)), Some((2, 7))));
        f.due = Some(Instant::now());
        assert_eq!((f.acts_row(-1, 7), f.acts_row(2, 7)), (None, None), "typed, not searched yet");
        (f.due, f.asked) = (None, 1);
        assert_eq!(f.acts_row(2, 7), None, "its search is out");
        f.shown = 1;
        let doc = PathBuf::from("C:/a/Отчёт.docx");
        assert_eq!(f.act_on(2, 7, Act::Delete), Some(doc.clone()));
        assert_eq!([Act::Delete, Act::Rename, Act::CopyFile].map(|a| f.act_on(2, 7, a)), [None, None, None], "its Delete is out");
        assert_eq!(f.act_on(4, 7, Act::Delete), Some(PathBuf::from("C:/a/請求書.pdf")), "another row's");
        f.deleting.retain(|p| *p != doc); // its answer (row_act)
        assert_eq!(f.act_on(2, 7, Act::Rename), Some(doc));
        assert_eq!(f.act_on(2, 6, Act::Delete), None, "another list's row");
        f.undo = true;
        assert!(f.edited(Instant::now()) && !f.undo && f.due.is_some(), "typed: Ctrl+Z is the text's again");
        assert!(!f.edited(Instant::now()));
    }

    // The bar's keys and clicks for a row's actions (overlay.slint on the built bar, offscreen): Ctrl+K (the picked row)
    // and a right click on a row open it; in it the keys move and Enter runs the active entry, a click one, Escape
    // cancels (App closes only the list); F2 renames, the name without its extension selected, Enter renames, Escape
    // gives it up; Ctrl+Z is the bar's only after a delete
    #[test]
    fn find_row_acts_keys() {
        use slint::platform::{
            software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
            Key, Platform, PointerEventButton, WindowAdapter, WindowEvent,
        };
        struct One(Rc<MinimalSoftwareWindow>);
        impl Platform for One {
            fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
                Ok(self.0.clone())
            }
        }
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        slint::platform::set_platform(Box::new(One(window.clone()))).expect("Slint's platform is set once per thread, and this test's thread is its own");
        let ui = Overlay::new().unwrap();
        let f = |name: &str| json!({"name": name, "path": format!("C:/a/{name}"), "kind": "document", "meta": "Documents", "snippet": ""});
        let view = find_view(&data(json!([f("Report.pdf"), f("b.pdf")]), 0));
        let list = find_list_h(view.rows.len(), false, false);
        window.set_size(slint::PhysicalSize::new(BAR_W as u32, (BAR_H + list + 300.0) as u32));
        ui.set_prompt_w(BAR_W);
        ui.set_prompt_h(BAR_H + list);
        ui.set_find_shown(true);
        ui.set_find_h(list);
        ui.set_find_rows(ModelRc::new(VecModel::from(view.rows)));
        ui.set_find_gen(7);
        ui.set_find_picked(0);
        ui.set_prompt_shown(true);
        ui.show().unwrap();
        ui.invoke_focus_prompt();
        let got = Rc::new(RefCell::new(Vec::<String>::new()));
        let g = got.clone();
        ui.on_find_acts(move |i, gen| g.borrow_mut().push(format!("acts {i} {gen}")));
        let g = got.clone();
        ui.on_acts_move(move |k| g.borrow_mut().push(format!("move {k}")));
        let g = got.clone();
        ui.on_acts_run(move |i| g.borrow_mut().push(format!("run {i}")));
        let g = got.clone();
        ui.on_cancel(move || g.borrow_mut().push("cancel".into()));
        let g = got.clone();
        ui.on_find_key(move |k| g.borrow_mut().push(format!("key {k}")));
        let g = got.clone();
        ui.on_find_rename(move || g.borrow_mut().push("rename".into()));
        let g = got.clone();
        ui.on_rename_done(move |name| g.borrow_mut().push(format!("renamed {name}")));
        let g = got.clone();
        ui.on_rename_cancel(move || g.borrow_mut().push("rename off".into()));
        let g = got.clone();
        ui.on_find_restore(move || g.borrow_mut().push("restore".into()));
        let g = got.clone();
        ui.on_find_move(move |k| g.borrow_mut().push(format!("find {k}")));
        let g = got.clone();
        ui.on_find_away(move || g.borrow_mut().push("away".into()));
        let press = |text: SharedString| {
            window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
            window.dispatch_event(WindowEvent::KeyReleased { text });
        };
        let ctrl = |c: &str| {
            window.dispatch_event(WindowEvent::KeyPressed { text: Key::Control.into() });
            press(c.into());
            window.dispatch_event(WindowEvent::KeyReleased { text: Key::Control.into() });
        };
        let take = || std::mem::take(&mut *got.borrow_mut());
        ctrl("k");
        press(Key::F2.into());
        ctrl("z");
        assert_eq!(take(), ["acts -1 7", "rename"], "Ctrl+K and F2 on the picked row; Ctrl+Z is the text's before a delete");
        ui.set_find_undo(true);
        ctrl("z");
        assert_eq!(take(), ["restore"], "after a delete it restores");
        // A right click on the second row, on the release
        let position = slint::LogicalPosition::new(200.0, BAR_H + FIND_ROW * 1.5);
        window.dispatch_event(WindowEvent::PointerMoved { position });
        window.dispatch_event(WindowEvent::PointerPressed { position, button: PointerEventButton::Right });
        window.dispatch_event(WindowEvent::PointerReleased { position, button: PointerEventButton::Right });
        assert_eq!(take(), ["acts 1 7"]);
        // The list open: keys in it, Enter runs, a click on an entry runs it, Escape cancels
        ui.set_acts_rows(ModelRc::new(VecModel::from(["Open", "Open with…", "Show in folder"].map(SharedString::from).to_vec())));
        ui.set_acts_x(46.0);
        ui.set_acts_y(BAR_H + list + 4.0);
        ui.set_acts_shown(true);
        for k in [Key::DownArrow, Key::UpArrow, Key::End, Key::Home, Key::PageDown, Key::PageUp, Key::Return, Key::Escape] {
            press(k.into());
        }
        let position = slint::LogicalPosition::new(100.0, BAR_H + list + 4.0 + 6.0 + 34.0 * 1.5);
        window.dispatch_event(WindowEvent::PointerMoved { position });
        window.dispatch_event(WindowEvent::PointerPressed { position, button: PointerEventButton::Left });
        window.dispatch_event(WindowEvent::PointerReleased { position, button: PointerEventButton::Left });
        assert_eq!(
            take(),
            ["move down", "move up", "move end", "move home", "move pgdn", "move pgup", "run -1", "cancel", "run 1"],
            "Page Up/Down too, never the rows'"
        );
        ui.set_acts_shown(false);
        // Rename: the name without its extension is selected, so typing replaces only it
        ui.set_find_rename_text("Report.pdf".into());
        ui.set_find_renaming(0);
        ui.invoke_rename_start(name_stem("Report.pdf") as i32);
        press("Q".into());
        press(Key::Return.into());
        assert_eq!(take(), ["renamed Q.pdf"], "Enter is the field's, not the list's");
        press(Key::Escape.into());
        assert_eq!(take(), ["rename off"]);
        ui.set_find_renaming(-1);
        ui.invoke_focus_prompt();
        press(Key::Return.into());
        assert_eq!(take(), ["key enter"], "renamed: Enter is the list's again");
        // The wheel on rows that scroll closes an open list (it stays bound to its row), and only then
        let rows: Vec<Value> = (0..10).map(|i| f(&format!("{i}.pdf"))).collect();
        ui.set_find_rows(ModelRc::new(VecModel::from(find_view(&data(Value::Array(rows), 0)).rows)));
        let position = slint::LogicalPosition::new(200.0, BAR_H + FIND_ROW);
        window.dispatch_event(WindowEvent::PointerMoved { position });
        window.dispatch_event(WindowEvent::PointerScrolled { position, delta_x: 0.0, delta_y: -60.0 });
        assert!(take().is_empty() && ui.get_find_scroll() < 0.0, "scrolled, no list open");
        ui.set_acts_shown(true);
        window.dispatch_event(WindowEvent::PointerScrolled { position, delta_x: 0.0, delta_y: 60.0 });
        assert_eq!(take(), ["away"]);
        ui.hide().unwrap();
    }

    // Replies show only when newer than what's shown; Enter / Ctrl+C on a list that doesn't answer the text yet waits
    // for the reply to the latest search, and typing drops it
    #[test]
    fn find_replies_in_order() {
        // The text a bar opened with isn't typed (a share in it is never listed: files::results), even searched again
        // after a restore; an edit makes it typed
        let mut f = Find::default();
        assert!(!f.typed);
        f.edited(Instant::now());
        assert!(f.typed);
        let mut f = Find::default();
        (f.asked, f.due) = (2, None);
        assert!(f.stale(), "two searches out");
        assert!(f.take_reply(2) && !f.take_reply(1) && !f.take_reply(2), "an older or the same reply is ignored");
        assert!(!f.stale());
        f.due = Some(Instant::now());
        assert!(f.stale(), "typed, not searched yet");
        f.then = Some(Pick::Open);
        (f.due, f.asked) = (None, 3);
        assert_eq!(f.waiting_key(), None, "its search is still out");
        assert!(f.take_reply(3));
        assert_eq!(f.waiting_key(), Some(Pick::Open), "now, on the new list");
        assert_eq!(f.waiting_key(), None, "once");
    }

    // A bar that may continue a conversation: Enter acts on a check's answer only for the latest check of the text as it
    // is; typed since, or a check still out, is no answer yet (Enter waits for it)
    #[test]
    fn cont_answers_the_text_as_it_is() {
        let mut c = Cont { asked: 2, ..Default::default() };
        assert_eq!(c.found(""), Some(false), "nothing typed: Enter doesn't wait");
        assert_eq!(c.found("and in German?"), None, "the check is still out");
        c.answer = Some((1, "and in".into(), None));
        assert_eq!(c.found("and in German?"), None, "an older check's");
        c.answer = Some((2, "and in German?".into(), Some(("a.html".into(), "Thank you, formally".into(), "Claude Opus 5.5".into()))));
        assert_eq!(c.found("and in German?"), Some(true));
        assert_eq!(c.page().as_deref(), Some("a.html"));
        assert_eq!(pure::cont_enter(c.shown, c.dismissed, c.found("and in German?")), pure::ContEnter::Show);
        assert_eq!(c.found("and in German? Or Dutch"), None, "another text");
        c.due = Some(Instant::now());
        assert_eq!(c.found("and in German?"), None, "typed since: checked again after the pause");
        c.due = None;
        c.answer = Some((2, "and in German?".into(), None));
        assert_eq!(pure::cont_enter(false, false, c.found("and in German?")), pure::ContEnter::Send, "no match: sent as usual");
    }

    // The reranker's order applies to the list it was made for, once, and only while nobody has moved in it, pointed
    // at it or typed since, the pointer isn't on it and it's still new; an older list's (a stale reply) never applies
    #[test]
    fn find_reranks_untouched_lists() {
        let t0 = Instant::now();
        let soon = t0 + Duration::from_millis(200);
        let mut f = Find { shown_at: Some(t0), ..Default::default() };
        (f.asked, f.shown) = (3, 3);
        assert!(!f.take_rank(2, soon, false), "an older list's order");
        assert!(!f.take_rank(3, soon, true), "the pointer is on the list (even if it never moved there)");
        assert!(!f.take_rank(3, t0 + core::files::RERANK_WINDOW + Duration::from_millis(1), false), "too late: someone may be reading it");
        assert!(f.take_rank(3, soon, false), "the list on screen, untouched, the pointer elsewhere, soon after it came");
        assert!(!f.take_rank(3, soon, false), "once");
        f.settled = false; // a new list (find_show)
        f.due = Some(Instant::now());
        assert!(!f.take_rank(3, soon, false), "typed since: its own list is coming");
        f.due = None;
        f.asked = 4;
        assert!(!f.take_rank(3, soon, false), "searched since");
        f.shown = 4;
        f.settled = true; // a key moved the pick, the pointer came onto a row or a row was used
        assert!(!f.take_rank(4, soon, false), "moved in: it keeps its order");
        assert!(!Find::default().take_rank(0, soon, false), "no list shown yet");
        // A Find files step's bar keeps the number its list's rerank names; any other bar gets a new one
        let step = core::new_bar();
        assert_eq!(bar_number(step), step);
        let (a, b) = (bar_number(0), bar_number(0));
        assert!(a > step && b > a);
        let mut s = Find { shown_at: Some(t0), ..Default::default() };
        assert!(s.take_rank(0, soon, false), "the step's list 0, untouched");
        // The list is the bar's bottom part: the bar's text above it doesn't count as on it
        let list = find_list_rect(R::new(100.0, 50.0, 600.0, 400.0), 340.0);
        assert!(list.contains(300.0, 120.0) && list.contains(300.0, 449.0), "on a row");
        assert!(!list.contains(300.0, 100.0) && !list.contains(300.0, 460.0) && !list.contains(90.0, 200.0), "on the text, below, beside");
        // A list that replaces it (the query's translation found other files) may be longer: the pointer where it would
        // reach is on it; a shorter one keeps the list's place
        let bar = R::new(100.0, 50.0, 600.0, 400.0);
        assert!(find_reach(bar, 340.0, 500.0).contains(300.0, 600.0) && !list.contains(300.0, 600.0), "below today's list, where the new one reaches");
        assert_eq!(find_reach(bar, 340.0, 100.0), list, "shorter: the list's own place");
    }

    // The preview panel goes right of the bar, its top level with the bar's; left of it when the screen has no room
    // there, and up to stay on a short screen
    #[test]
    fn preview_panel_beside_the_bar() {
        let bar = R::new(400.0, 300.0, 640.0, 520.0);
        assert_eq!(peek_rect(bar, (1920.0, 1080.0), 440.0, 460.0, 12.0, 8.0), R::new(1052.0, 300.0, 440.0, 460.0));
        let right = R::new(1200.0, 300.0, 640.0, 520.0);
        assert_eq!(peek_rect(right, (1920.0, 1080.0), 440.0, 460.0, 12.0, 8.0), R::new(748.0, 300.0, 440.0, 460.0));
        let low = R::new(400.0, 800.0, 640.0, 200.0);
        assert_eq!(peek_rect(low, (1920.0, 1080.0), 440.0, 460.0, 12.0, 8.0).y, 1080.0 - 8.0 - 460.0);
        // No room on either side: kept on the screen at its left
        assert_eq!(peek_rect(R::new(100.0, 0.0, 900.0, 400.0), (1280.0, 720.0), 440.0, 460.0, 12.0, 8.0).x, 8.0);
        // A picture gives it its shape: a landscape one a short panel, a tall one stops at PEEK_MAX_H
        assert_eq!(peek_fit(4032, 3024, true), ((PEEK_W - 28.0) * 0.75 + 56.0).round());
        assert_eq!(peek_fit(400, 1200, false), PEEK_MAX_H);
        assert_eq!(peek_fit(2000, 100, false), PEEK_MIN_H);
        // A text's lines theirs: one line the least, a long text stops at PEEK_MAX_H
        assert_eq!((peek_text_h(1), peek_text_h(10), peek_text_h(40)), (PEEK_MIN_H, 232.0, PEEK_MAX_H));
    }

    // A text's preview marks the query's words in any script, as a row's text does
    #[test]
    fn preview_lines_mark_the_words() {
        let terms = vec!["договор".to_string(), "会议".to_string(), "fuse".to_string()];
        let lines = peek_lines(&["Договор аренды".into(), "会议记录".into(), "new fuse box".into(), "nothing".into()], &terms);
        let marks: Vec<Vec<(String, String)>> = lines.iter().map(|l| l.marks.iter().map(|b| (b.pre.to_string(), b.part.to_string())).collect()).collect();
        assert_eq!(marks[0], [("".to_string(), "Договор".to_string())]);
        assert_eq!(marks[1], [("".to_string(), "会议记录".to_string())]);
        assert_eq!(marks[2], [("new ".to_string(), "fuse".to_string())]);
        assert!(marks[3].is_empty());
        assert_eq!(lines[1].text, "会议记录");
    }

    // The built bar, rendered offscreen by Slint's software renderer over a stand-in for the acrylic (the glass is a
    // composition visual, not Slint's: here the default theme's panel tint and border over a gradient, no blur). Synthetic files. Run
    //   RONDELL_SHOTS=<dir> cargo test find_bar_shots -- --ignored
    // for <dir>/prompt-files-results.png and -states.png
    #[test]
    #[ignore]
    fn find_bar_shots() {
        use slint::platform::{
            software_renderer::{MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType},
            Platform, WindowAdapter, WindowEvent,
        };
        use std::sync::atomic::{AtomicU64, Ordering};
        static MS: AtomicU64 = AtomicU64::new(0);
        struct Shots(Rc<MinimalSoftwareWindow>);
        impl Platform for Shots {
            fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
                Ok(self.0.clone())
            }
            fn duration_since_start(&self) -> Duration {
                Duration::from_millis(MS.load(Ordering::Relaxed))
            }
        }
        let out = PathBuf::from(std::env::var("RONDELL_SHOTS").expect("RONDELL_SHOTS: where the PNGs go"));
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        slint::platform::set_platform(Box::new(Shots(window.clone()))).unwrap();
        crate::fonts::han_fallback(&mut slint::fontique_011::shared_collection());
        let ui = Overlay::new().unwrap();
        let icon = |name: &str| SharedString::from(icons::library(name).unwrap());
        ui.set_icon_open(icon("open-new-window"));
        ui.set_icon_copy(icon("copy"));
        ui.set_icon_check(icon("check"));
        ui.set_icon_eye(icon("eye"));
        const M: f32 = 24.0; // around the bar
                             // The preview panel beside the bar (its look set before the shot), on its own glass
        let side = std::cell::Cell::new(0.0f32);
        // One bar with its text (or hint) and what it found, the pointer at `hover`, `below` more room under it and
        // `setup` done once it shows (given the list's height): (RGBA, w, h)
        let shot = |text: &str, data: Value, hover: Option<(f32, f32)>, below: f32, setup: &dyn Fn(f32)| -> (Vec<u8>, usize, usize) {
            let view = find_view(&data);
            let list = find_list_h(view.rows.len(), view.more.is_some(), !view.note[0].is_empty());
            let peek = (side.get() > 0.0).then(|| R::new(M + BAR_W + PEEK_GAP, M, PEEK_W, side.get()));
            let (w, h) = (BAR_W + 2.0 * M + peek.map_or(0.0, |p| PEEK_GAP + p.w), (BAR_H + list + below).max(peek.map_or(0.0, |p| p.h)) + 2.0 * M);
            ui.set_peek_on(true);
            ui.set_peek_shown(peek.is_some());
            if let Some(p) = peek {
                ui.set_peek_x(p.x);
                ui.set_peek_y(p.y);
                ui.set_peek_w(p.w);
                ui.set_peek_h(p.h);
            }
            ui.set_acts_shown(false);
            ui.set_find_renaming(-1);
            window.set_size(slint::PhysicalSize::new(w as u32, h as u32));
            ui.set_prompt_x(M);
            ui.set_prompt_y(M);
            ui.set_prompt_w(BAR_W);
            ui.set_prompt_h(BAR_H + list);
            ui.set_hint(FIND_HINT.into());
            ui.set_prompt_text(text.into());
            ui.set_find_shown(true);
            ui.set_find_h(list);
            ui.set_find_more(view.more.map_or(-1, |m| m as i32));
            let [note, sub, action] = view.note;
            ui.set_find_rows(ModelRc::new(VecModel::from(view.rows)));
            ui.set_find_picked(0);
            ui.set_find_note(note.into());
            ui.set_find_sub(sub.into());
            ui.set_find_action(action.into());
            ui.set_prompt_shown(true);
            ui.show().unwrap();
            if let Some((x, y)) = hover {
                window.dispatch_event(WindowEvent::PointerMoved { position: slint::LogicalPosition::new(x, y) });
            }
            setup(list);
            // Past every fade
            MS.fetch_add(2000, Ordering::Relaxed);
            slint::platform::update_timers_and_animations();
            let (w, h) = (w as usize, h as usize);
            let mut buf = vec![PremultipliedRgbaColor::default(); w * h];
            window.request_redraw();
            window.draw_if_needed(|r| {
                r.render(&mut buf, w);
            });
            // A desktop, the glass, then Slint's pixels over them
            let mut rgba = Vec::with_capacity(w * h * 4);
            for (i, px) in buf.iter().enumerate() {
                let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
                let t = (x / w as f32 + y / h as f32) / 2.0;
                let mut c = [58.0 * (1.0 - t) + 22.0 * t, 47.0 * (1.0 - t) + 36.0 * t, 74.0 * (1.0 - t) + 48.0 * t];
                // Coverage of the bar's rounded rect (and the panel's), shrunk by `inset`
                let cover = |inset: f32| {
                    let one = |g: R| {
                        let (l, t, r, b) = (g.x + inset, g.y + inset, g.x + g.w - inset, g.y + g.h - inset);
                        let rad = PANEL_RADIUS - inset;
                        let (cx, cy) = (x.clamp(l + rad, r - rad), y.clamp(t + rad, b - rad));
                        (0.5 - ((x - cx).hypot(y - cy) - rad)).clamp(0.0, 1.0)
                    };
                    peek.map_or(0.0, one).max(one(R::new(M, M, BAR_W, BAR_H + list)))
                };
                let (outer, inner) = (cover(0.0), cover(1.0));
                let mix = |c: &mut [f32; 3], k: f32, a: f32, ks: [f32; 3]| {
                    for (c, v) in c.iter_mut().zip(ks) {
                        *c = *c * (1.0 - a * k) + v * a * k;
                    }
                };
                let g = pure::Theme::default().glass(Surface::Panel, 1.0);
                let rgb = |c: [u8; 4]| [c[1] as f32, c[2] as f32, c[3] as f32];
                mix(&mut c, outer, g.tint[0] as f32 / 255.0, rgb(g.tint));
                mix(&mut c, (outer - inner).max(0.0), g.border[0] as f32 / 255.0, rgb(g.border));
                let a = px.alpha as f32 / 255.0;
                for (k, s) in [px.red, px.green, px.blue].into_iter().enumerate() {
                    c[k] = s as f32 + c[k] * (1.0 - a);
                }
                rgba.extend(c.iter().map(|v| v.round().clamp(0.0, 255.0) as u8));
                rgba.push(255);
            }
            ui.hide().unwrap();
            (rgba, w, h)
        };
        let f = |name: &str, folder: &str, kind: &str, when: &str, snippet: &str| json!({"name": name, "path": format!("C:/Users/anna/{name}"), "kind": kind, "meta": format!("{folder} · {when}"), "snippet": snippet});
        let files = json!([
            f(
                "Invoice electrician 2026-09.pdf",
                "Documents › Finance › Invoices",
                "document",
                "3 Oct · 184 KB",
                "Northwind Electric · Invoice 2291 · New fuse box, 6 h labour, electrician on site …"
            ),
            f(
                "Quote fuse box Northwind.pdf",
                "Downloads",
                "document",
                "15 Sep · 96 KB",
                "Quote for a new fuse box and earth-leakage breaker, electrician Northwind …"
            ),
            f("Invoice plumber 2026-08.pdf", "Documents › Finance › Invoices", "document", "28 Aug · 77 KB", "Plumbing & Co · Invoice 1187 · Bathroom pipes …"),
            f("Warranty Northwind.pdf", "Documents › House", "document", "13 Aug · 51 KB", "Warranty on the electrical work, 5 years …"),
            f(
                "Renovation budget.xlsx",
                "Documents › House",
                "spreadsheet",
                "12 Sep · 38 KB",
                "Kitchen 6,400 · Bathroom 4,100 · Electrician 1,850 · Paint 1,200 …"
            ),
            f("IMG_4471 fuse box.jpg", "Pictures › 2026 › House", "image", "30 Aug · 3.1 MB", ""),
            f("Call with the electrician.m4a", "Music › Recordings", "audio", "17 Jul · 2.3 MB", ""),
            f("House 2026.pptx", "Documents › House", "presentation", "17 Jun · 5.5 MB", "Renovation 2026: kitchen, bathroom, electrics …"),
            f("wiring plan kitchen.dwg", "Documents › House › Drawings", "other", "27 Jul · 402 KB", ""),
            f("house_circuits.py", "Documents › code", "code", "29 Mar · 2 KB", "# Counts fuses per circuit for the electrician …"),
            f("Invoices 2025.xlsx", "Documents › Finance", "spreadsheet", "2 Jan 2025 · 41 KB", "Electrician 2,200 · Plumber 900 …"),
            f("Notes electrician visit.txt", "Desktop", "text", "Today 09:12 · 1 KB", "Ask about the outdoor socket and the invoice …"),
            f("electrics.zip", "Downloads", "archive", "2 Feb · 23.8 MB", ""),
        ]);
        let mut found = data(files, 4);
        found["terms"] = json!(["invoice", "electrician", "electric"]);
        // The fourth row hovered: its buttons show
        let hover = (M + BAR_W - 240.0, M + BAR_H + 3.5 * FIND_ROW);
        let (img, w, h) = shot("invoice from the electrician pdf", found, Some(hover), 0.0, &|_| {});
        write_png(&out.join("prompt-files-results.png"), &img, w, h);
        // The first row's name starts with a marked word: its first letters are t1, brighter than the rest's t2 can draw
        let (x0, y0) = ((M + 8.0 + 54.0) as usize, (M + BAR_H + 6.0) as usize);
        let bright = (y0..y0 + 20).flat_map(|y| (x0..x0 + 10).map(move |x| (x, y))).filter(|&(x, y)| img[(y * w + x) * 4] > 0xC8);
        assert!(bright.count() > 0, "a mark at the start of a name covers its first letter");
        // Apps and a settings page above the files, the first app hovered (no buttons: the row starts it)
        let mut apps = data(json!([f("display calibration notes.txt", "Documents", "text", "2 Oct · 3 KB", "Colour profile for the new display …")]), 0);
        apps["query"] = "display".into();
        apps["terms"] = json!(["display"]);
        apps["apps"] = json!([
            {"id": "shell:AppsFolder\\a", "name": "DisplayCAL", "kind": "app", "line": "App"},
            {"id": "ms-settings:display", "name": "Display", "kind": "setting", "line": "Settings · System"},
            {"id": "ms-settings:display-advanced", "name": "Advanced display settings", "kind": "setting", "line": "Settings · System"},
        ]);
        let (img, w, h) = shot("display", apps, Some((M + BAR_W - 60.0, M + BAR_H + 0.5 * FIND_ROW)), 0.0, &|_| {});
        write_png(&out.join("prompt-files-apps.png"), &img, w, h);
        // The notes, one above the other
        let frames: Vec<_> = [
            ("", json!({"state": "off", "query": "", "files": []})),
            ("invoice electrician", json!({"state": "empty", "query": "invoice electrician", "files": []})),
            ("tax return 1999", json!({"state": "ok", "query": "tax return 1999", "files": []})),
        ]
        .into_iter()
        .map(|(text, d)| shot(text, d, None, 0.0, &|_| {}))
        .collect();
        let (w, h) = (frames[0].1, frames.iter().map(|f| f.2).sum());
        let img: Vec<u8> = frames.into_iter().flat_map(|f| f.0).collect();
        write_png(&out.join("prompt-files-states.png"), &img, w, h);
        // Folders among the files (their glyph, no size), a typed path's folder, and the list before anything is typed
        let at = |text: &str, terms: Value, files: Value| json!({"query": text, "state": "ok", "error": "", "more": -1, "terms": terms, "files": files});
        let folders = json!([
            f("Taxes", "Documents", "folder", "12 Oct", ""),
            f("Taxes 2025", "Documents › Taxes", "folder", "2 Apr", ""),
            f("Taxes 2025 return.pdf", "Documents › Taxes › Taxes 2025", "document", "2 Apr · 412 KB", "Income tax return 2025 · Deductions: home office …"),
            f("taxes-summary.xlsx", "Documents › Finance", "spreadsheet", "14 Mar · 22 KB", "Year · Paid · Refund …"),
            f("Old taxes", "Documents › Archive", "folder", "3 Jan 2024", ""),
        ]);
        let (img, w, h) = shot("taxes", at("taxes", json!(["taxes"]), folders), None, 0.0, &|_| {});
        write_png(&out.join("prompt-files-folders.png"), &img, w, h);
        let p = |name: &str, kind: &str, meta: &str| json!({"name": name, "path": format!("C:/Users/anna/{name}"), "kind": kind, "meta": meta, "snippet": ""});
        let listed = json!([
            p("Documents", "folder", "Today 09:12"),
            p("Docker", "folder", "2 Sep"),
            p("doc-scan-0042.pdf", "document", "1 Oct · 2.1 MB"),
            p("Docs проекта.docx", "document", "28 Sep · 64 KB"),
            p("会议记录 docs.txt", "text", "27 Oct · 3 KB"),
        ]);
        let (img, w, h) = shot(r"C:\Users\anna\Doc", at(r"C:\Users\anna\Doc", json!(["Doc"]), listed), None, 0.0, &|_| {});
        write_png(&out.join("prompt-files-path.png"), &img, w, h);
        let recent = json!([
            f("Notes electrician visit.txt", "Desktop", "text", "Today 09:12 · 1 KB", "Ask about the outdoor socket and the invoice …"),
            f("Taxes", "Documents", "folder", "Yesterday", ""),
            f("Отчёт за квартал.docx", "Documents › Work", "document", "Yesterday · 88 KB", "Выручка за третий квартал выросла …"),
            f("会议记录 2026-10.pdf", "Documents › Work", "document", "27 Oct · 1.2 MB", "项目进度 · 下一步 …"),
            f("Renovation budget.xlsx", "Documents › House", "spreadsheet", "12 Sep · 38 KB", "Kitchen 6,400 · Bathroom 4,100 …"),
        ]);
        let (img, w, h) = shot("", at("", json!([]), recent), None, 0.0, &|_| {});
        write_png(&out.join("prompt-files-recent.png"), &img, w, h);
        // The preview panel beside the bar, a shot per look: a picture, a PDF's first page, a text's lines, a folder's
        // entries, a cloud file's icon (find-preview-*.png)
        let pixels = |w: u32, h: u32, at: &dyn Fn(f32, f32) -> [u8; 3]| {
            let mut b = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(w, h);
            for (i, p) in b.make_mut_slice().iter_mut().enumerate() {
                let [r, g, bl] = at((i as u32 % w) as f32 / w as f32, (i as u32 / w) as f32 / h as f32);
                *p = slint::Rgba8Pixel { r, g, b: bl, a: 255 };
            }
            slint::Image::from_rgba8_premultiplied(b)
        };
        let lerp = |a: [f32; 3], b: [f32; 3], t: f32| [0, 1, 2].map(|k| (a[k] + (b[k] - a[k]) * t.clamp(0.0, 1.0)) as u8);
        side.set(PEEK_H);
        let look = |name: &str, kind: &str, text: &str, terms: Value, files: Value| {
            ui.set_peek_kind(kind.into());
            let (img, w, h) = shot(text, at(text, terms, files), None, 0.0, &|_| {});
            write_png(&out.join(format!("find-preview-{name}.png")), &img, w, h);
            (img, w, h)
        };
        // A photo: sky, a sun, the ground
        ui.set_peek_image(pixels(400, 300, &|x, y| {
            if (x - 0.7).hypot((y - 0.3) * 0.75) < 0.08 {
                [250, 226, 170]
            } else if y < 0.62 + 0.05 * (x * 9.0).sin() {
                lerp([96.0, 128.0, 176.0], [230.0, 170.0, 130.0], y / 0.62)
            } else {
                lerp([70.0, 82.0, 52.0], [30.0, 36.0, 26.0], (y - 0.62) / 0.38)
            }
        }));
        ui.set_peek_line("4032 × 3024 · 14 Aug 2026, 20:41".into());
        let pictures = json!([
            f("IMG_4471 fuse box.jpg", "Pictures › 2026 › House", "image", "30 Aug · 3.1 MB", ""),
            f("IMG_4472 fuse box.jpg", "Pictures › 2026 › House", "image", "30 Aug · 2.9 MB", ""),
            f("fuse box manual.pdf", "Downloads", "document", "15 Sep · 1.4 MB", "Installation of the fuse box …"),
        ]);
        side.set(peek_fit(400, 300, true));
        look("picture", "picture", "fuse box", json!(["fuse", "box"]), pictures);
        // A PDF's first page: a heading, lines of text
        ui.set_peek_image(pixels(400, 566, &|x, y| {
            let ink = |l: f32, r: f32| x > l && x < r;
            let row = ((y - 0.14) * 34.0).rem_euclid(1.0) < 0.3 && y > 0.14 && y < 0.7;
            if (y > 0.06 && y < 0.09 && ink(0.09, 0.6)) || (row && ink(0.09, 0.91 - 0.3 * ((y * 53.0).sin() * 0.5 + 0.5).powi(8))) {
                [70, 70, 76]
            } else {
                [250, 250, 248]
            }
        }));
        ui.set_peek_line("1 / 3".into());
        let pdfs = json!([
            f(
                "Invoice electrician 2026-09.pdf",
                "Documents › Finance › Invoices",
                "document",
                "3 Oct · 184 KB",
                "Northwind Electric · Invoice 2291 · New fuse box, 6 h labour …"
            ),
            f("Quote fuse box Northwind.pdf", "Downloads", "document", "15 Sep · 96 KB", "Quote for a new fuse box and earth-leakage breaker …"),
            f("Invoice plumber 2026-08.pdf", "Documents › Finance › Invoices", "document", "28 Aug · 77 KB", "Plumbing & Co · Invoice 1187 …"),
        ]);
        side.set(peek_fit(400, 566, true));
        look("page", "page", "invoice electrician pdf", json!(["invoice", "electrician"]), pdfs);
        side.set(PEEK_H);
        // A text's lines from just before the first one with a query's word, any script
        let notes = "Visit, 29 Oct\n\nAsk about the outdoor socket.\nThe invoice for the fuse box came on 3 Oct.\nДоговор: счёт до 15 ноября.\n会议记录：电工下周二再来。\n\n- earth-leakage breaker\n- outdoor socket, 2 × 16 A\n- kitchen circuit 3";
        let terms = ["invoice".to_string(), "счёт".into(), "电工".into()];
        let lines = core::files::preview::lines_around(notes, &terms);
        side.set(peek_text_h(lines.len()));
        ui.set_peek_lines(ModelRc::new(VecModel::from(peek_lines(&lines, &terms))));
        let texts = json!([
            f("Notes electrician visit.txt", "Desktop", "text", "Today 09:12 · 1 KB", "Ask about the outdoor socket and the invoice …"),
            f("Invoice electrician 2026-09.pdf", "Documents › Finance › Invoices", "document", "3 Oct · 184 KB", "Northwind Electric · Invoice 2291 …"),
        ]);
        let (img, w, _) = look("text", "lines", "invoice счёт 电工", json!(terms), texts);
        // The panel's first line is its third marked word's line: something bright there, t1 over t2
        let (x0, y0) = ((M + BAR_W + PEEK_GAP + 20.0) as usize, (M + 16.0 + 2.0 * 20.0) as usize);
        assert!(
            (y0..y0 + 20).flat_map(|y| (x0..x0 + 300).map(move |x| (x, y))).any(|(x, y)| img[(y * w + x) * 4] > 0xC8),
            "the marked line has bright letters"
        );
        // A folder's first entries
        side.set(PEEK_H);
        let entries = [
            ("2025", "folder"),
            ("Invoices", "folder"),
            ("Taxes 2025 return.pdf", "document"),
            ("Квитанции.xlsx", "spreadsheet"),
            ("収支 2026.xlsx", "spreadsheet"),
            ("receipt-scan.jpg", "image"),
        ];
        ui.set_peek_entries(ModelRc::new(VecModel::from(
            entries.iter().map(|(n, k)| PeekEntry { name: (*n).into(), glyph: kind_glyph(k).into() }).collect::<Vec<_>>(),
        )));
        look(
            "folder",
            "entries",
            "taxes",
            json!(["taxes"]),
            json!([f("Taxes", "Documents", "folder", "12 Oct", ""), f("Old taxes", "Documents › Archive", "folder", "3 Jan 2024", "")]),
        );
        // A cloud placeholder: never read, only its icon and name
        ui.set_peek_has_icon(false);
        ui.set_peek_glyph(kind_glyph("document").into());
        ui.set_peek_name("Lease agreement 2026.docx".into());
        look("cloud", "icon", "lease", json!(["lease"]), json!([f("Lease agreement 2026.docx", "OneDrive › Documents", "document", "4 Oct · 220 KB", "")]));
        side.set(0.0);
        // A row's actions (Latin, Cyrillic and CJK names), placed as find_acts places them: Ctrl+K's on a file, under
        // it; a right click's on a program (no Open, Open with… or More options) from the pointer; on the last row with
        // no room below, over it; then a rename in the row, the name without its extension selected
        let files = json!([
            f("Отчёт за сентябрь.docx", "Documents › Работа", "document", "3 Oct · 184 KB", "Итоги квартала, счёт электрика …"),
            f("setup_northwind.exe", "Downloads", "program", "15 Sep · 4.2 MB", ""),
            f("請求書 2026-09.pdf", "Documents › 経理", "document", "28 Aug · 77 KB", "電気工事の請求書 …"),
            f("Invoice electrician 2026-09.pdf", "Documents › Finance", "document", "13 Aug · 51 KB", "Northwind Electric · Invoice 2291 …"),
            f("会議メモ.txt", "Desktop", "text", "Today 09:12 · 1 KB", ""),
        ]);
        let gate = |name: &str| core::engine::rowacts::row_acts(std::path::Path::new(name));
        let open = |list: f32, row: usize, x: Option<f32>, items: Vec<Act>, below: f32| {
            let bottom = BAR_H + list + 2.0 * M + below - MARGIN;
            let row_r = R::new(M, M + BAR_H + row as f32 * FIND_ROW, BAR_W, FIND_ROW);
            let (w, h) = (ACTS_W, 2.0 * MENU_PAD + MENU_ROW * items.len() as f32);
            let x = x.unwrap_or(M + ACTS_X).min(M + BAR_W - 8.0 - w).max(M + 8.0);
            let r = acts_rect(row_r, x, w, h, ACTS_GAP, bottom);
            ui.set_find_picked(row as i32);
            ui.set_acts_x(r.x);
            ui.set_acts_y(r.y.max(MARGIN));
            ui.set_acts_rows(ModelRc::new(VecModel::from(items.iter().map(|a| SharedString::from(a.label())).collect::<Vec<_>>())));
            ui.set_acts_picked(0);
            ui.set_acts_shown(true);
        };
        let doc = row_menu(RowKind::File, gate("Отчёт за сентябрь.docx"));
        let exe = row_menu(RowKind::File, gate("setup_northwind.exe"));
        let (n_doc, n_exe) = (doc.len(), exe.len());
        let room = ACTS_GAP + 2.0 * MENU_PAD + MENU_ROW * n_doc as f32;
        let (img, w, h) = shot("отчёт", data(files.clone(), 0), None, room, &|list| open(list, 0, None, doc.clone(), room));
        write_png(&out.join("prompt-files-actions-file.png"), &img, w, h);
        let pointer = M + 300.0;
        let (img, w, h) =
            shot("setup", data(files.clone(), 0), Some((pointer, M + BAR_H + 1.5 * FIND_ROW)), room, &|list| open(list, 1, Some(pointer), exe.clone(), room));
        write_png(&out.join("prompt-files-actions-program.png"), &img, w, h);
        let mut last = files.clone();
        last.as_array_mut().unwrap().rotate_left(2); // the program last
        let (img, w, h) = shot("setup", data(last, 0), None, 0.0, &|list| open(list, 4, None, exe.clone(), 0.0));
        write_png(&out.join("prompt-files-actions-flipped.png"), &img, w, h);
        let name = "Отчёт за сентябрь.docx";
        let (img, w, h) = shot("отчёт", data(files, 0), None, 0.0, &|_| {
            ui.set_find_rename_text(name.into());
            ui.set_find_renaming(0);
            ui.invoke_rename_start(name_stem(name) as i32);
        });
        write_png(&out.join("prompt-files-actions-rename.png"), &img, w, h);
        assert_eq!((n_doc, n_exe), (8, 5));
        // A folder row's list (no Open with…, Show in folder or Delete), then Ctrl+K's list with the preview open (the
        // text look's lines still set)
        let folder = row_menu(RowKind::Folder, gate("Налоги 税金"));
        let n_folder = folder.len();
        let room = ACTS_GAP + 2.0 * MENU_PAD + MENU_ROW * n_folder as f32;
        let taxes = json!([
            f("Налоги 税金", "Documents", "folder", "12 Oct", ""),
            f("Taxes 2025 return.pdf", "Documents › Taxes", "document", "2 Apr · 412 KB", "Income tax return 2025 …"),
        ]);
        let (img, w, h) =
            shot("налоги", at("налоги", json!(["налоги"]), taxes), None, room, &|list| open(list, 0, None, folder.clone(), room));
        write_png(&out.join("prompt-files-actions-folder.png"), &img, w, h);
        assert_eq!(n_folder, 5);
        side.set(peek_text_h(ui.get_peek_lines().row_count()));
        ui.set_peek_kind("lines".into());
        let notes = json!([f("Notes electrician visit.txt", "Desktop", "text", "Today 09:12 · 1 KB", "Ask about the outdoor socket and the invoice …")]);
        let room = ACTS_GAP + 2.0 * MENU_PAD + MENU_ROW * n_doc as f32;
        let (img, w, h) = shot("invoice", at("invoice", json!(["invoice"]), notes), None, room, &|list| open(list, 0, None, doc.clone(), room));
        write_png(&out.join("find-preview-actions.png"), &img, w, h);
        side.set(0.0);
    }

    // The option to continue a recent conversation under the bar, rendered offscreen like find_bar_shots (the glass a
    // stand-in, the default theme's panel tint over a gradient). Run
    //   RONDELL_SHOTS=<dir> cargo test continue_shots -- --ignored
    // for <dir>/prompt-continue.png: the option with its conversation's model, then a long title elided before it
    #[test]
    #[ignore]
    fn continue_shots() {
        use slint::platform::{
            software_renderer::{MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType},
            Platform, WindowAdapter,
        };
        use std::sync::atomic::{AtomicU64, Ordering};
        static MS: AtomicU64 = AtomicU64::new(0);
        struct Shots(Rc<MinimalSoftwareWindow>);
        impl Platform for Shots {
            fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
                Ok(self.0.clone())
            }
            fn duration_since_start(&self) -> Duration {
                Duration::from_millis(MS.load(Ordering::Relaxed))
            }
        }
        let out = PathBuf::from(std::env::var("RONDELL_SHOTS").expect("RONDELL_SHOTS: where the PNGs go"));
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        slint::platform::set_platform(Box::new(Shots(window.clone()))).unwrap();
        let ui = Overlay::new().unwrap();
        ui.set_icon_corner(SharedString::from(icons::library("long-arrow-down-right").unwrap()));
        const M: f32 = 24.0;
        let (w, h) = ((BAR_W + 2.0 * M) as usize, (BAR_H + CONT_H + 2.0 * M) as usize);
        let shot = |text: &str, title: &str, model: &str| -> Vec<u8> {
            window.set_size(slint::PhysicalSize::new(w as u32, h as u32));
            ui.set_prompt_x(M);
            ui.set_prompt_y(M);
            ui.set_prompt_w(BAR_W);
            ui.set_prompt_h(BAR_H + CONT_H);
            ui.set_hint("Ask anything".into());
            ui.set_prompt_text(text.into());
            ui.set_find_h(CONT_H);
            ui.set_cont_title(title.into());
            ui.set_cont_model(model.into());
            ui.set_cont_shown(true);
            ui.set_prompt_shown(true);
            ui.show().unwrap();
            MS.fetch_add(2000, Ordering::Relaxed);
            slint::platform::update_timers_and_animations();
            let mut buf = vec![PremultipliedRgbaColor::default(); w * h];
            window.request_redraw();
            window.draw_if_needed(|r| {
                r.render(&mut buf, w);
            });
            let g = pure::Theme::default().glass(Surface::Panel, 1.0);
            let mut rgba = Vec::with_capacity(w * h * 4);
            for (i, px) in buf.iter().enumerate() {
                let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
                let t = (x / w as f32 + y / h as f32) / 2.0;
                let mut c = [58.0 * (1.0 - t) + 22.0 * t, 47.0 * (1.0 - t) + 36.0 * t, 74.0 * (1.0 - t) + 48.0 * t];
                let (l, tp, r, b) = (M, M, M + BAR_W, M + BAR_H + CONT_H);
                let (cx, cy) = (x.clamp(l + PANEL_RADIUS, r - PANEL_RADIUS), y.clamp(tp + PANEL_RADIUS, b - PANEL_RADIUS));
                let a = (0.5 - ((x - cx).hypot(y - cy) - PANEL_RADIUS)).clamp(0.0, 1.0) * g.tint[0] as f32 / 255.0;
                for (k, v) in [g.tint[1], g.tint[2], g.tint[3]].into_iter().enumerate() {
                    c[k] = c[k] * (1.0 - a) + v as f32 * a;
                }
                let a = px.alpha as f32 / 255.0;
                for (k, s) in [px.red, px.green, px.blue].into_iter().enumerate() {
                    c[k] = s as f32 + c[k] * (1.0 - a);
                }
                rgba.extend(c.iter().map(|v| v.round().clamp(0.0, 255.0) as u8));
                rgba.push(255);
            }
            ui.hide().unwrap();
            rgba
        };
        let first = shot("and in German?", "Formal thank-you notes", "Claude Opus 5.5");
        // The row is a picked row: lighter than the glass beside it, under the text row
        let px = |img: &[u8], x: f32, y: f32| img[((y as usize) * w + x as usize) * 4..][..3].to_vec();
        let (row, glass) = (px(&first, M + 250.0, M + BAR_H + 4.0), px(&first, M + 250.0, M + BAR_H - 4.0));
        assert!(
            row.iter().map(|&c| c as i32).sum::<i32>() > glass.iter().map(|&c| c as i32).sum::<i32>() + 20,
            "the option's row is filled: {row:?} against {glass:?}"
        );
        let second = shot(
            "wo finde ich diesen Betrag in der Steuererklärung?",
            "Zinsabzug für Hypotheken: wo er in der Steuererklärung steht, wie viel abgezogen wird und wann das Geld kommt",
            "Qwen3.5 4B",
        );
        let img: Vec<u8> = first.into_iter().chain(second).collect();
        write_png(&out.join("prompt-continue.png"), &img, w, 2 * h);
    }

    // Dial pills as overlay.slint draws them, at 2x over stand-in glass: a ring at rest
    // (the levels read as it opened) and one hovered while the wheel turns it, then a sphere's disc with its caption and
    // icon-only dials at 15, 50, 85 and 100 % (round ones fill from the bottom). Run
    //   RONDELL_SHOTS=<dir> cargo test dial_shots -- --ignored
    // for <dir>/dial-ring.png
    #[test]
    #[ignore]
    fn dial_shots() {
        use slint::platform::{
            software_renderer::{MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType},
            Platform, WindowAdapter, WindowEvent,
        };
        use std::sync::atomic::{AtomicU64, Ordering};
        static MS: AtomicU64 = AtomicU64::new(0);
        struct Shots(Rc<MinimalSoftwareWindow>);
        impl Platform for Shots {
            fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
                Ok(self.0.clone())
            }
            fn duration_since_start(&self) -> Duration {
                Duration::from_millis(MS.load(Ordering::Relaxed))
            }
        }
        let out = PathBuf::from(std::env::var("RONDELL_SHOTS").expect("RONDELL_SHOTS: where the PNGs go"));
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        slint::platform::set_platform(Box::new(Shots(window.clone()))).unwrap();
        const S: f32 = 2.0;
        window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: S });
        let ui = Overlay::new().unwrap();
        let (lw, lh) = (1000.0f32, 400.0f32);
        let (w, h) = ((lw * S) as usize, (lh * S) as usize);
        window.set_size(slint::PhysicalSize::new(w as u32, h as u32));
        let icon = |name: &str| SharedString::from(icons::library(name).unwrap_or(""));
        let pill = |x: f32, y: f32, w: f32, label: &str, ic: &str| Pill {
            x,
            y,
            w,
            h: if w < 60.0 { w } else { 40.0 },
            label: label.into(),
            icon: icon(ic),
            icon_box: 24.0,
            icon_stroke: true,
            icon_only: w < 60.0 && !label.is_empty(),
            fade: 1.0,
            scale: 1.0,
            ..Default::default()
        };
        let dial = |p: Pill, level: f32, hot: bool| Pill { dial: true, level, level_text: format!("{}", (level * 100.0).round()).into(), hot, ..p };
        // two rings of six: the dials at the right, Spotify hovered and turned up in the second
        let slots = [(0.0, -112.0), (150.0, -56.0), (150.0, 56.0), (0.0, 112.0), (-150.0, 56.0), (-150.0, -56.0)];
        let plain = [("Summarize", "type"), ("", ""), ("", ""), ("Translate", "globe"), ("Copy", "copy"), ("Ask", "chat-bubble")];
        let mut pills = Vec::new();
        for (ring, (cx, cy)) in [(250.0f32, 150.0f32), (750.0, 150.0)].into_iter().enumerate() {
            for (i, &(dx, dy)) in slots.iter().enumerate() {
                let (x, y) = (cx + dx - 75.0, cy + dy - 20.0);
                pills.push(match i {
                    1 => dial(pill(x, y, 150.0, "Spotify", "sound-high"), if ring == 0 { 0.62 } else { 0.72 }, ring == 1),
                    2 => dial(pill(x, y, 150.0, "Brightness", "sun-light"), 0.40, false),
                    _ => pill(x, y, 150.0, plain[i].0, plain[i].1),
                });
            }
        }
        // a sphere's disc shows the fill only, its caption the name and the number; an icon-only dial the fill only
        pills.push(dial(Pill { label: SharedString::new(), ..pill(240.0, 330.0, 46.0, "", "sun-light") }, 0.40, true));
        pills.push(dial(Pill { elide: true, ..pill(300.0, 333.0, 150.0, "Brightness", "sun-light") }, 0.40, true));
        for (i, level) in [0.15, 0.5, 0.85, 1.0].into_iter().enumerate() {
            pills.push(dial(pill(520.0 + i as f32 * 70.0, 330.0, 46.0, "Spotify", "sound-high"), level, i == 1));
        }
        let shapes: Vec<(f32, f32, f32, f32)> = pills.iter().map(|p| (p.x, p.y, p.w, p.h)).collect();
        ui.set_pills(slint::ModelRc::new(slint::VecModel::from(pills)));
        ui.set_pills_shown(true);
        ui.show().unwrap();
        MS.fetch_add(2000, Ordering::Relaxed);
        slint::platform::update_timers_and_animations();
        let mut buf = vec![PremultipliedRgbaColor::default(); w * h];
        window.request_redraw();
        window.draw_if_needed(|r| {
            r.render(&mut buf, w);
        });
        // Stand-in glass: each pill a rounded tint of the default theme over a gradient
        let g = pure::Theme::default().glass(Surface::Panel, 1.0);
        let mut rgba = Vec::with_capacity(w * h * 4);
        for (i, px) in buf.iter().enumerate() {
            let (x, y) = (((i % w) as f32 + 0.5) / S, ((i / w) as f32 + 0.5) / S);
            let t = (x / lw + y / lh) / 2.0;
            let mut c = [58.0 * (1.0 - t) + 22.0 * t, 47.0 * (1.0 - t) + 36.0 * t, 74.0 * (1.0 - t) + 48.0 * t];
            for &(l, tp, sw, sh) in &shapes {
                let rad = sh.min(sw) / 2.0;
                let (cx, cy) = (x.clamp(l + rad, l + sw - rad), y.clamp(tp + rad, tp + sh - rad));
                let a = (0.5 - ((x - cx).hypot(y - cy) - rad) * S).clamp(0.0, 1.0) * g.tint[0] as f32 / 255.0;
                for (k, v) in [g.tint[1], g.tint[2], g.tint[3]].into_iter().enumerate() {
                    c[k] = c[k] * (1.0 - a) + v as f32 * a;
                }
            }
            let a = px.alpha as f32 / 255.0;
            for (k, s) in [px.red, px.green, px.blue].into_iter().enumerate() {
                c[k] = s as f32 + c[k] * (1.0 - a);
            }
            rgba.extend(c.iter().map(|v| v.round().clamp(0.0, 255.0) as u8));
            rgba.push(255);
        }
        // The fill is the accent where the level reaches (a dial's left end), the glass alone past it (its right end)
        let at = |x: f32, y: f32| {
            let i = ((y * S) as usize * w + (x * S) as usize) * 4;
            (rgba[i] as i32, rgba[i + 1] as i32, rgba[i + 2] as i32)
        };
        let (fill, past) = (at(250.0 + 150.0 - 75.0 + 6.0, 150.0 - 56.0 - 14.0), at(250.0 + 150.0 + 75.0 - 6.0, 150.0 - 56.0 - 14.0));
        // the round one at 50 %: filled at the bottom, glass at the top
        let (low, high) = (at(520.0 + 70.0 + 23.0, 330.0 + 40.0), at(520.0 + 70.0 + 23.0, 330.0 + 6.0));
        // the edge line stops short of the name: none in the text's row where Spotify's (62 %) level is
        let edge_x = 250.0 + 150.0 - 75.0 + 150.0 * 0.62 - 0.5;
        let crossed = (90..=98).all(|y| at(edge_x, y as f32).0 > 200);
        ui.hide().unwrap();
        write_png(&out.join("dial-ring.png"), &rgba, w, h);
        assert!(fill.0 > past.0 + 30, "the fill on the left {fill:?}, glass on the right {past:?}");
        assert!(low.0 > high.0 + 30, "a round dial fills from the bottom: {low:?} under {high:?}");
        assert!(!crossed, "the edge line never crosses the label's row");
    }

    // Ring pills' library icons as overlay.slint draws them, at 2x over stand-in glass: a ring of six labelled pills and
    // the same six with Icons only (the stock look, pure::ring_layout), the last a bookmark's initial. Run
    //   RONDELL_SHOTS=<dir> cargo test ring_icon_shots -- --ignored
    // for <dir>/ring-icons.png
    #[test]
    #[ignore]
    fn ring_icon_shots() {
        use slint::platform::{
            software_renderer::{MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType},
            Platform, WindowAdapter, WindowEvent,
        };
        use std::sync::atomic::{AtomicU64, Ordering};
        static MS: AtomicU64 = AtomicU64::new(0);
        struct Shots(Rc<MinimalSoftwareWindow>);
        impl Platform for Shots {
            fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
                Ok(self.0.clone())
            }
            fn duration_since_start(&self) -> Duration {
                Duration::from_millis(MS.load(Ordering::Relaxed))
            }
        }
        let out = PathBuf::from(std::env::var("RONDELL_SHOTS").expect("RONDELL_SHOTS: where the PNGs go"));
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        slint::platform::set_platform(Box::new(Shots(window.clone()))).unwrap();
        const S: f32 = 2.0;
        window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: S });
        let ui = Overlay::new().unwrap();
        let (lw, lh) = (1000.0f32, 340.0f32);
        let (w, h) = ((lw * S) as usize, (lh * S) as usize);
        window.set_size(slint::PhysicalSize::new(w as u32, h as u32));
        let look = pure::RingLook::default();
        let names =
            [("Summarize", "type"), ("Translate", "globe"), ("Reply", "chat-bubble"), ("Copy", "copy"), ("Explain", "light-bulb"), ("Search", "search")];
        let mut pills = Vec::new();
        for (cx, pw) in [(280.0f32, look.w), (760.0, look.icon_d())] {
            let ph = if pw < look.w { pw } else { look.h };
            for (&(dx, dy), (label, ic)) in pure::ring_layout(&[pw; 6], &look).iter().zip(names) {
                pills.push(Pill {
                    x: cx + dx - pw / 2.0,
                    y: lh / 2.0 + dy - ph / 2.0,
                    w: pw,
                    h: ph,
                    label: label.into(),
                    icon: icons::library(ic).unwrap_or("").into(),
                    icon_box: 24.0,
                    icon_stroke: true,
                    icon_only: pw < look.w,
                    elide: true, // as show_ring: on unless a spec says false
                    fade: 1.0,
                    scale: 1.0,
                    ..Default::default()
                });
            }
        }
        // Icons only: Reply a filled logo, Copy a picture (a disc, as a program's or site's image is drawn)
        let logo = Look::of(&json!({"icon": "claude", "iconOnly": true}), S, &look, None);
        (pills[8].icon, pills[8].icon_color, pills[8].icon_stroke) = (logo.path.into(), logo.color, false);
        let px = (only_icon_px(&look) * S) as u32;
        let mut disc = SharedPixelBuffer::<Rgba8Pixel>::new(px, px);
        for (i, c) in disc.make_mut_slice().iter_mut().enumerate() {
            let r = px as f32 / 2.0;
            if ((i as u32 % px) as f32 + 0.5 - r).hypot((i as u32 / px) as f32 + 0.5 - r) <= r {
                *c = Rgba8Pixel { r: 90, g: 170, b: 180, a: 255 };
            }
        }
        (pills[9].has_img, pills[9].img) = (true, slint::Image::from_rgba8(disc));
        // each ring's first pill in its own icon colour (iconColor through Look::of), the second as it is, the last a
        // bookmark without its site's icon: the initial on an icon tile
        for i in [0, 6] {
            let own = Look::of(&json!({"icon": names[0].1, "iconColor": "#ff8a3d"}), S, &look, None);
            (pills[i].icon_color, pills[i].icon_own) = (own.color, own.own);
        }
        let first = Look::of(&json!({"icon": "", "initial": "Search", "iconOnly": true}), S, &look, None);
        assert_eq!((first.initial.as_str(), first.icon_only), ("S", true), "a letter is an icon for Icons only");
        for i in [5, 11] {
            (pills[i].icon, pills[i].initial) = (SharedString::new(), first.initial.as_str().into());
        }
        // bookmarks' long titles beside their tiles: cut with …, inside the pill's own room (Pill.elide)
        for (i, title) in [(5, "Miso glazed salmon"), (2, "Fresh pasta dough"), (3, "A very long bookmark title for the tests")] {
            (pills[i].icon, pills[i].initial, pills[i].label, pills[i].elide) = (SharedString::new(), title[..1].into(), title.into(), true);
        }
        let shapes: Vec<(f32, f32, f32, f32)> = pills.iter().map(|p| (p.x, p.y, p.w, p.h)).collect();
        ui.set_pills(slint::ModelRc::new(slint::VecModel::from(pills)));
        ui.set_pills_shown(true);
        ui.show().unwrap();
        MS.fetch_add(2000, Ordering::Relaxed);
        slint::platform::update_timers_and_animations();
        let mut buf = vec![PremultipliedRgbaColor::default(); w * h];
        window.request_redraw();
        window.draw_if_needed(|r| {
            r.render(&mut buf, w);
        });
        // a pill's opaque orange pixels
        let orange = |n: usize| {
            let (l, t, pw, ph) = shapes[n];
            let xs = (l * S) as usize..((l + pw) * S) as usize;
            let ys = (t * S) as usize..((t + ph) * S) as usize;
            let buf = &buf;
            ys.flat_map(|y| xs.clone().map(move |x| buf[y * w + x])).filter(|c| c.alpha > 200 && c.red > 200 && c.blue < 120).count()
        };
        assert!(
            orange(0) > 20 && orange(6) > 20 && orange(1) == 0 && orange(7) == 0,
            "the tinted icons are orange, the others not: {} {} {} {}",
            orange(0),
            orange(6),
            orange(1),
            orange(7)
        );
        // the initials' letters (opaque ink) and tiles (faint) are drawn
        let drawn = |n: usize, min: u8| {
            let (l, t, pw, ph) = shapes[n];
            ((t * S) as usize..((t + ph) * S) as usize)
                .flat_map(|y| ((l * S) as usize..((l + pw) * S) as usize).map(move |x| (x, y)))
                .filter(|&(x, y)| buf[y * w + x].alpha >= min)
                .count()
        };
        assert!(drawn(11, 200) > 20 && drawn(5, 200) > 20, "the letters: {} {}", drawn(11, 200), drawn(5, 200));
        assert!(drawn(11, 1) > drawn(11, 200) + 100, "its tile round it");
        // nothing of the long title or its tile in the pill's outer 12 px either side
        let rim = |n: usize, from: f32| {
            let (l, t, _, ph) = shapes[n];
            ((t * S) as usize..((t + ph) * S) as usize)
                .flat_map(|y| (((l + from) * S) as usize..((l + from + 12.0) * S) as usize).map(move |x| (x, y)))
                .filter(|&(x, y)| buf[y * w + x].alpha >= 100)
                .count()
        };
        for i in [2, 3, 5] {
            assert!(rim(i, 0.0) == 0 && rim(i, shapes[i].2 - 12.0) == 0, "pill {i}'s cut title stays inside: {} {}", rim(i, 0.0), rim(i, shapes[i].2 - 12.0));
        }
        // An icon alone sits in the middle of its circle: the box of everything drawn in and round it (a symmetric glyph,
        // a logo, a picture, an initial's tile) centred within 1 px (an eliding row's room once pushed it right)
        let off = |n: usize| {
            let (l, t, pw, ph) = shapes[n];
            let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
            for y in ((t - 6.0) * S) as usize..((t + ph + 6.0) * S) as usize {
                for x in ((l - 6.0) * S) as usize..((l + pw + 6.0) * S) as usize {
                    if buf[y * w + x].alpha > 0 {
                        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
                    }
                }
            }
            ((x0 + x1 + 1) as f32 / 2.0 / S - (l + pw / 2.0), (y0 + y1 + 1) as f32 / 2.0 / S - (t + ph / 2.0))
        };
        let offs: Vec<_> = [(7, "a stroked glyph"), (8, "a filled logo"), (9, "a picture"), (11, "an initial")].map(|(n, what)| (what, off(n))).into();
        let g = pure::Theme::default().glass(Surface::Pill, 1.0);
        let mut rgba = Vec::with_capacity(w * h * 4);
        for (i, px) in buf.iter().enumerate() {
            let (x, y) = (((i % w) as f32 + 0.5) / S, ((i / w) as f32 + 0.5) / S);
            let t = (x / lw + y / lh) / 2.0;
            let mut c = [58.0 * (1.0 - t) + 22.0 * t, 47.0 * (1.0 - t) + 36.0 * t, 74.0 * (1.0 - t) + 48.0 * t];
            for &(l, tp, sw, sh) in &shapes {
                let rad = sh.min(sw) / 2.0;
                let (cx, cy) = (x.clamp(l + rad, l + sw - rad), y.clamp(tp + rad, tp + sh - rad));
                let a = (0.5 - ((x - cx).hypot(y - cy) - rad) * S).clamp(0.0, 1.0) * g.tint[0] as f32 / 255.0;
                for (k, v) in [g.tint[1], g.tint[2], g.tint[3]].into_iter().enumerate() {
                    c[k] = c[k] * (1.0 - a) + v as f32 * a;
                }
            }
            let a = px.alpha as f32 / 255.0;
            for (k, s) in [px.red, px.green, px.blue].into_iter().enumerate() {
                c[k] = s as f32 + c[k] * (1.0 - a);
            }
            rgba.extend(c.iter().map(|v| v.round().clamp(0.0, 255.0) as u8));
            rgba.push(255);
        }
        ui.hide().unwrap();
        write_png(&out.join("ring-icons.png"), &rgba, w, h);
        // (checked after the render is written, so a failure leaves it to look at)
        assert!(offs.iter().all(|(_, (dx, dy))| dx.abs() <= 1.0 && dy.abs() <= 1.0), "an icon alone is centred in its circle (x, y px off): {offs:?}");
    }

    // Clipboard history's ring as core clipboard::ring builds it and overlay.slint draws it, at 2x over stand-in glass:
    // eight copies (texts, a picture's thumbnail, files; two pinned, first, with the pin badge), labelled and Icons only;
    // then the first page of 30 (Search, 8, Next). Run
    //   RONDELL_SHOTS=<dir> cargo test clipboard_ring_shots -- --ignored
    // for <dir>/clipboard-ring.png and clipboard-ring-paged.png
    #[test]
    #[ignore]
    fn clipboard_ring_shots() {
        use crate::core::clipboard::{ring, Entry, Kind};
        use slint::platform::{
            software_renderer::{MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType},
            Platform, WindowAdapter, WindowEvent,
        };
        use std::sync::atomic::{AtomicU64, Ordering};
        static MS: AtomicU64 = AtomicU64::new(0);
        struct Shots(Rc<MinimalSoftwareWindow>);
        impl Platform for Shots {
            fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
                Ok(self.0.clone())
            }
            fn duration_since_start(&self) -> Duration {
                Duration::from_millis(MS.load(Ordering::Relaxed))
            }
        }
        let out = PathBuf::from(std::env::var("RONDELL_SHOTS").expect("RONDELL_SHOTS: where the PNGs go"));
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        slint::platform::set_platform(Box::new(Shots(window.clone()))).unwrap();
        const S: f32 = 2.0;
        window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: S });
        let ui = Overlay::new().unwrap();
        ui.set_icon_pin(icons::library("pin").unwrap().into());
        let settings = json!({"panel": {"theme": "dark"}, "rings": [{"id": "main", "look": {"formation": "circle"}, "pills": [{"id": "clip", "slot": "top", "steps": [{"type": "clipboard", "show": "ring"}]}]}]});
        let look = pure::RingLook::default();
        // a picture: an orange to blue sky with a white sun, 320 x 200
        let png = unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
            let px: Vec<u8> = (0..320 * 200)
                .flat_map(|i| {
                    let (x, y) = ((i % 320) as f32, (i / 320) as f32);
                    let t = y / 200.0;
                    if (x - 200.0).hypot(y - 80.0) < 34.0 {
                        [255, 255, 255, 255]
                    } else {
                        [(250.0 * (1.0 - t) + 40.0 * t) as u8, (140.0 * (1.0 - t) + 90.0 * t) as u8, (60.0 * (1.0 - t) + 220.0 * t) as u8, 255]
                    }
                })
                .collect();
            crate::core::files::thumbs::png(&crate::notes_files::wic().unwrap(), &px, 320, 200).unwrap()
        };
        let entry = |id: u64, pinned: bool, kind: Kind| Entry { id, kind, pinned };
        let text = |t: &str| Kind::Text(t.into());
        let eight = vec![
            entry(8, true, text("Meeting at 10:30 in room 4B")),
            entry(7, true, Kind::Image { png: png.clone().into(), w: 320, h: 200 }),
            entry(6, false, text("https://example.com/orders/48213")),
            entry(5, false, Kind::Files(vec![PathBuf::from(r"C:\Docs\Quarterly report.pdf"), PathBuf::from(r"C:\Docs\Notes.txt")])),
            entry(4, false, text("Привет! Как дела?")),
            entry(3, false, Kind::Files(vec![PathBuf::from(r"D:\Photos\Holiday 2026")])),
            entry(2, false, text("\n  Dear team,\nthanks for the update")),
            entry(1, false, text("東京駅 八重洲口")),
        ];
        let rows = |cmd: &Value, cx: f32, cy: f32, only: bool| -> Vec<Pill> {
            let items = cmd["items"].as_array().unwrap();
            let (pw, ph) = if only { (look.icon_d(), look.icon_d()) } else { (look.w, look.h) };
            pure::ring_layout(&vec![pw; items.len()], &look)
                .iter()
                .zip(items)
                .map(|(&(dx, dy), spec)| {
                    let mut spec = spec.clone();
                    spec["iconOnly"] = only.into();
                    let l = Look::of(&spec, S, &look, None);
                    Pill {
                        x: cx + dx - pw / 2.0,
                        y: cy + dy - ph / 2.0,
                        w: pw,
                        h: ph,
                        label: spec["label"].as_str().unwrap_or("").into(),
                        icon: l.path.into(),
                        icon_box: 24.0,
                        icon_color: l.color,
                        icon_stroke: l.stroke,
                        has_img: l.img.is_some(),
                        img: l.img.unwrap_or_default(),
                        initial: l.initial.into(),
                        icon_only: l.icon_only,
                        elide: true,
                        fade: 1.0,
                        scale: 1.0,
                        pinned: spec["pinned"] == true,
                        ..Default::default()
                    }
                })
                .collect()
        };
        let g = pure::Theme::default().glass(Surface::Pill, 1.0);
        let shot = |pills: Vec<Pill>, (lw, lh): (f32, f32), name: &str| -> (Vec<PremultipliedRgbaColor>, usize) {
            let (w, h) = ((lw * S) as usize, (lh * S) as usize);
            window.set_size(slint::PhysicalSize::new(w as u32, h as u32));
            let shapes: Vec<(f32, f32, f32, f32)> = pills.iter().map(|p| (p.x, p.y, p.w, p.h)).collect();
            assert!(shapes.iter().all(|&(x, y, sw, sh)| x >= 0.0 && y >= 0.0 && x + sw <= lw && y + sh <= lh), "{name}: every pill in the shot");
            ui.set_pills(slint::ModelRc::new(slint::VecModel::from(pills)));
            ui.set_pills_shown(true);
            ui.show().unwrap();
            MS.fetch_add(2000, Ordering::Relaxed);
            slint::platform::update_timers_and_animations();
            let mut buf = vec![PremultipliedRgbaColor::default(); w * h];
            window.request_redraw();
            window.draw_if_needed(|r| {
                r.render(&mut buf, w);
            });
            let mut rgba = Vec::with_capacity(w * h * 4);
            for (i, px) in buf.iter().enumerate() {
                let (x, y) = (((i % w) as f32 + 0.5) / S, ((i / w) as f32 + 0.5) / S);
                let t = (x / lw + y / lh) / 2.0;
                let mut c = [58.0 * (1.0 - t) + 22.0 * t, 47.0 * (1.0 - t) + 36.0 * t, 74.0 * (1.0 - t) + 48.0 * t];
                for &(l, tp, sw, sh) in &shapes {
                    let rad = sh.min(sw) / 2.0;
                    let (cx, cy) = (x.clamp(l + rad, l + sw - rad), y.clamp(tp + rad, tp + sh - rad));
                    let a = (0.5 - ((x - cx).hypot(y - cy) - rad) * S).clamp(0.0, 1.0) * g.tint[0] as f32 / 255.0;
                    for (k, v) in [g.tint[1], g.tint[2], g.tint[3]].into_iter().enumerate() {
                        c[k] = c[k] * (1.0 - a) + v as f32 * a;
                    }
                }
                let a = px.alpha as f32 / 255.0;
                for (k, s) in [px.red, px.green, px.blue].into_iter().enumerate() {
                    c[k] = s as f32 + c[k] * (1.0 - a);
                }
                rgba.extend(c.iter().map(|v| v.round().clamp(0.0, 255.0) as u8));
                rgba.push(255);
            }
            ui.hide().unwrap();
            write_png(&out.join(name), &rgba, w, h);
            (buf, w)
        };
        // drawn pixels (alpha at least `min`) in a box of the shot (logical px)
        let count = |buf: &[PremultipliedRgbaColor], w: usize, (x, y, bw, bh): (f32, f32, f32, f32), f: &dyn Fn(&PremultipliedRgbaColor) -> bool| {
            ((y * S) as usize..((y + bh) * S) as usize)
                .flat_map(|py| ((x * S) as usize..((x + bw) * S) as usize).map(move |px| py * w + px))
                .filter(|&i| f(&buf[i]))
                .count()
        };
        let mut live = ring::Live::default();
        let cmd = live.build(&settings, &ring::pill_ring("clip"), ring::read_of(eight));
        let labels: Vec<&str> = cmd["items"].as_array().unwrap().iter().map(|i| i["label"].as_str().unwrap()).collect();
        assert_eq!(
            labels,
            ["Meeting at 10:30…", "Image", "https://example.c…", "Quarterly repo… +1", "Привет! Как дела?", "Holiday 2026", "Dear team,", "東京駅 八重洲口"]
        );
        let (lw, lh) = (1000.0f32, 400.0f32);
        let mut pills = rows(&cmd, 280.0, lh / 2.0, false);
        pills.extend(rows(&cmd, 760.0, lh / 2.0, true));
        let boxes: Vec<(f32, f32, f32, f32)> = pills.iter().map(|p| (p.x, p.y, p.w, p.h)).collect();
        assert!(pills[1].has_img && pills[9].has_img, "the picture's thumbnail, labelled and alone");
        let (buf, w) = shot(pills, (lw, lh), "clipboard-ring.png");
        // the pin badge: ink in the top right corner of the pinned only (labelled: right of the label's end)
        let corner = |n: usize| {
            let (x, y, bw, bh) = boxes[n];
            let r = bw.min(bh) / 2.0;
            let d = (r - 6.0) * std::f32::consts::FRAC_1_SQRT_2;
            (x + bw - r + d - 6.0, y + r - d - 6.0, 12.0, 12.0)
        };
        let inked = |c: &PremultipliedRgbaColor| c.alpha > 60;
        for n in [0, 1, 8, 9] {
            assert!(count(&buf, w, corner(n), &inked) > 6, "pill {n}'s badge: {}", count(&buf, w, corner(n), &inked));
        }
        for n in [5, 6] {
            assert_eq!(count(&buf, w, corner(n), &inked), 0, "pill {n} isn't pinned");
        }
        // (an icon alone may reach its corner: the pinned "T" against an unpinned one)
        assert!(
            count(&buf, w, corner(8), &inked) > count(&buf, w, corner(14), &inked) + 6,
            "{} {}",
            count(&buf, w, corner(8), &inked),
            count(&buf, w, corner(14), &inked)
        );
        // the thumbnail's sky: orange and blue pixels on the picture's pills
        let sky = |c: &PremultipliedRgbaColor| c.alpha > 200 && ((c.red > 180 && c.blue < 120) || (c.blue > 150 && c.red < 120));
        assert!(
            count(&buf, w, boxes[1], &sky) > 40 && count(&buf, w, boxes[9], &sky) > 40,
            "{} {}",
            count(&buf, w, boxes[1], &sky),
            count(&buf, w, boxes[9], &sky)
        );
        assert_eq!(count(&buf, w, boxes[0], &sky), 0);
        // 30: the first page, pinned first
        live.clear();
        let thirty: Vec<Entry> = (0..30u64).map(|i| entry(100 - i, i < 2, text(&format!("Copied text number {}", i + 1)))).collect();
        let first = live.build(&settings, &ring::pill_ring("clip"), ring::read_of(thirty));
        let labels: Vec<&str> = first["items"].as_array().unwrap().iter().map(|i| i["label"].as_str().unwrap()).collect();
        assert_eq!((labels[0], labels[1], labels[9]), ("Search", "Copied text numbe…", "Next"));
        let (lw, lh) = (560.0f32, 460.0f32);
        shot(rows(&first, lw / 2.0, lh / 2.0, false), (lw, lh), "clipboard-ring-paged.png");
    }

    // A full Hexagon (36) and a full Square (48) as show_ring lays them out (pure::ring_layout, three rings of cells) and
    // overlay.slint draws them, at 2x over stand-in glass, the cursor a dot in the empty middle cell. Run
    //   RONDELL_SHOTS=<dir> cargo test grid_shots -- --ignored
    // for <dir>/ring-hexagon-36.png and ring-square-48.png
    #[test]
    #[ignore]
    fn grid_shots() {
        use slint::platform::{
            software_renderer::{MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType},
            Platform, WindowAdapter, WindowEvent,
        };
        use std::sync::atomic::{AtomicU64, Ordering};
        static MS: AtomicU64 = AtomicU64::new(0);
        struct Shots(Rc<MinimalSoftwareWindow>);
        impl Platform for Shots {
            fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
                Ok(self.0.clone())
            }
            fn duration_since_start(&self) -> Duration {
                Duration::from_millis(MS.load(Ordering::Relaxed))
            }
        }
        let out = PathBuf::from(std::env::var("RONDELL_SHOTS").expect("RONDELL_SHOTS: where the PNGs go"));
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        slint::platform::set_platform(Box::new(Shots(window.clone()))).unwrap();
        const S: f32 = 2.0;
        window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: S });
        let ui = Overlay::new().unwrap();
        let glyphs = [
            "type",
            "globe",
            "chat-bubble",
            "copy",
            "light-bulb",
            "search",
            "bell",
            "key-command",
            "page",
            "notes",
            "bookmark",
            "app-window",
            "frame-simple",
            "code-brackets",
            "help-circle",
            "color-wheel",
        ];
        let g = pure::Theme::default().glass(Surface::Pill, 1.0);
        for (formation, name) in [(pure::Formation::Hexagon, "hexagon-36"), (pure::Formation::Square, "square-48")] {
            let look = pure::RingLook { formation, ..pure::RingLook::default() };
            let d = look.icon_d();
            let pos = pure::ring_layout(&vec![d; pure::ring_max(formation)], &look);
            let (lw, lh) = (440.0f32, 440.0f32);
            let (w, h) = ((lw * S) as usize, (lh * S) as usize);
            window.set_size(slint::PhysicalSize::new(w as u32, h as u32));
            let (cx, cy) = (lw / 2.0, lh / 2.0);
            let pills: Vec<Pill> = pos
                .iter()
                .zip(glyphs.iter().cycle())
                .map(|(&(dx, dy), ic)| Pill {
                    x: cx + dx - d / 2.0,
                    y: cy + dy - d / 2.0,
                    w: d,
                    h: d,
                    icon: icons::library(ic).unwrap_or("").into(),
                    icon_box: 24.0,
                    icon_stroke: true,
                    icon_only: true,
                    fade: 1.0,
                    scale: 1.0,
                    ..Default::default()
                })
                .collect();
            let shapes: Vec<(f32, f32, f32, f32)> = pills.iter().map(|p| (p.x, p.y, p.w, p.h)).collect();
            // every pill inside the shot, clear of the others by the gap and of the middle cell
            for (i, a) in pos.iter().enumerate() {
                assert!(a.0.hypot(a.1) >= d + look.gap - 0.01, "{name}: {i} in the middle");
                assert!(pos[i + 1..].iter().all(|b| (a.0 - b.0).hypot(a.1 - b.1) >= d + look.gap - 0.01), "{name}: {i} overlaps");
                assert!(shapes[i].0 >= 0.0 && shapes[i].1 >= 0.0 && shapes[i].0 + d <= lw && shapes[i].1 + d <= lh, "{name}: {i} in the shot");
            }
            ui.set_pills(slint::ModelRc::new(slint::VecModel::from(pills)));
            ui.set_pills_shown(true);
            ui.show().unwrap();
            MS.fetch_add(2000, Ordering::Relaxed);
            slint::platform::update_timers_and_animations();
            let mut buf = vec![PremultipliedRgbaColor::default(); w * h];
            window.request_redraw();
            window.draw_if_needed(|r| {
                r.render(&mut buf, w);
            });
            let mut rgba = Vec::with_capacity(w * h * 4);
            for (i, px) in buf.iter().enumerate() {
                let (x, y) = (((i % w) as f32 + 0.5) / S, ((i / w) as f32 + 0.5) / S);
                let t = (x / lw + y / lh) / 2.0;
                let mut c = [58.0 * (1.0 - t) + 22.0 * t, 47.0 * (1.0 - t) + 36.0 * t, 74.0 * (1.0 - t) + 48.0 * t];
                if (x - cx).hypot(y - cy) < 3.0 {
                    c = c.map(|v| v * 0.3 + 255.0 * 0.7);
                }
                // (every pill a circle: its glass round its centre)
                for &(l, tp, sw, _) in &shapes {
                    let rad = sw / 2.0;
                    let a = (0.5 - ((x - l - rad).hypot(y - tp - rad) - rad) * S).clamp(0.0, 1.0) * g.tint[0] as f32 / 255.0;
                    for (k, v) in [g.tint[1], g.tint[2], g.tint[3]].into_iter().enumerate() {
                        c[k] = c[k] * (1.0 - a) + v as f32 * a;
                    }
                }
                let a = px.alpha as f32 / 255.0;
                for (k, s) in [px.red, px.green, px.blue].into_iter().enumerate() {
                    c[k] = s as f32 + c[k] * (1.0 - a);
                }
                rgba.extend(c.iter().map(|v| v.round().clamp(0.0, 255.0) as u8));
                rgba.push(255);
            }
            ui.hide().unwrap();
            write_png(&out.join(format!("ring-{name}.png")), &rgba, w, h);
        }
    }

    // Long ring names in six scripts as overlay.slint draws them, at 2x over stand-in glass: the left ring without
    // Pill.rtl (the Arabic and Hebrew names run out to the left over the icon), the right ring as
    // show_ring sets it. Every name of the right ring stays inside its pill's room. Run
    //   RONDELL_SHOTS=<dir> cargo test label_shots -- --ignored
    // for <dir>/ring-labels.png
    #[test]
    #[ignore]
    fn label_shots() {
        use slint::platform::{
            software_renderer::{MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType},
            Platform, WindowAdapter, WindowEvent,
        };
        use std::sync::atomic::{AtomicU64, Ordering};
        static MS: AtomicU64 = AtomicU64::new(0);
        struct Shots(Rc<MinimalSoftwareWindow>);
        impl Platform for Shots {
            fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
                Ok(self.0.clone())
            }
            fn duration_since_start(&self) -> Duration {
                Duration::from_millis(MS.load(Ordering::Relaxed))
            }
        }
        let out = PathBuf::from(std::env::var("RONDELL_SHOTS").expect("RONDELL_SHOTS: where the PNGs go"));
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        slint::platform::set_platform(Box::new(Shots(window.clone()))).unwrap();
        const S: f32 = 2.0;
        window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: S });
        let ui = Overlay::new().unwrap();
        let (lw, lh) = (1120.0f32, 400.0f32);
        let (w, h) = ((lw * S) as usize, (lh * S) as usize);
        window.set_size(slint::PhysicalSize::new(w as u32, h as u32));
        let look = pure::RingLook::default();
        let names = [
            ("Summarize this paragraph into short points", "type"),
            ("لخص هذه الفقرة في ثلاث نقاط قصيرة وواضحة", "globe"),
            ("この段落を三つの短い箇条書きに要約してください", "chat-bubble"),
            ("Кратко перескажите этот абзац в трёх пунктах", "copy"),
            ("סכם את הפסקה הזו בשלוש נקודות קצרות וברורות", "light-bulb"),
            ("इस अनुच्छेद को तीन छोटे बिंदुओं में सारांशित करें", "search"),
        ];
        let base = |x: f32, y: f32, pw: f32, label: &str| Pill {
            x,
            y,
            w: pw,
            h: look.h,
            label: label.into(),
            icon_box: 24.0,
            icon_stroke: true,
            elide: true,
            fade: 1.0,
            scale: 1.0,
            ..Default::default()
        };
        let mut pills = Vec::new();
        for (cx, fixed) in [(280.0f32, false), (840.0, true)] {
            for (&(dx, dy), (label, ic)) in pure::ring_layout(&[look.w; 6], &look).iter().zip(names) {
                let p = base(cx + dx - look.w / 2.0, 30.0 + (lh - 30.0) / 2.0 + dy - look.h / 2.0, look.w, label);
                pills.push(Pill { icon: icons::library(ic).unwrap_or("").into(), rtl: fixed && pure::rtl(label), ..p });
            }
        }
        // each half's own label in the image (the right one names what it shows)
        pills.push(base(200.0, 8.0, 160.0, "without rtl"));
        pills.push(base(760.0, 8.0, 160.0, "with rtl"));
        let shapes: Vec<(f32, f32, f32, f32)> = pills.iter().map(|p| (p.x, p.y, p.w, p.h)).collect();
        ui.set_pills(slint::ModelRc::new(slint::VecModel::from(pills)));
        ui.set_pills_shown(true);
        ui.show().unwrap();
        MS.fetch_add(2000, Ordering::Relaxed);
        slint::platform::update_timers_and_animations();
        let mut buf = vec![PremultipliedRgbaColor::default(); w * h];
        window.request_redraw();
        window.draw_if_needed(|r| {
            r.render(&mut buf, w);
        });
        // ink in a pill's outer 12 px on one side (row-in keeps 16 px either side for the icon and the name)
        let rim = |n: usize, from: f32| {
            let (l, t, _, ph) = shapes[n];
            ((t * S) as usize..((t + ph) * S) as usize)
                .flat_map(|y| (((l + from) * S) as usize..((l + from + 12.0) * S) as usize).map(move |x| (x, y)))
                .filter(|&(x, y)| buf[y * w + x].alpha >= 100)
                .count()
        };
        for i in 6..12 {
            assert!(rim(i, 0.0) == 0 && rim(i, look.w - 12.0) == 0, "{}: the cut name stays inside: {} {}", names[i - 6].0, rim(i, 0.0), rim(i, look.w - 12.0));
        }
        assert!(rim(1, 0.0) > 0 && rim(4, 0.0) > 0, "without rtl the Arabic and Hebrew names run out to the left: {} {}", rim(1, 0.0), rim(4, 0.0));
        let g = pure::Theme::default().glass(Surface::Pill, 1.0);
        let mut rgba = Vec::with_capacity(w * h * 4);
        for (i, px) in buf.iter().enumerate() {
            let (x, y) = (((i % w) as f32 + 0.5) / S, ((i / w) as f32 + 0.5) / S);
            let t = (x / lw + y / lh) / 2.0;
            let mut c = [58.0 * (1.0 - t) + 22.0 * t, 47.0 * (1.0 - t) + 36.0 * t, 74.0 * (1.0 - t) + 48.0 * t];
            for &(l, tp, sw, sh) in &shapes {
                let rad = sh.min(sw) / 2.0;
                // (a round end's centre: max() as l + sw - rad can round a hair below l + rad)
                let (cx, cy) = (x.clamp(l + rad, (l + sw - rad).max(l + rad)), y.clamp(tp + rad, (tp + sh - rad).max(tp + rad)));
                let a = (0.5 - ((x - cx).hypot(y - cy) - rad) * S).clamp(0.0, 1.0) * g.tint[0] as f32 / 255.0;
                for (k, v) in [g.tint[1], g.tint[2], g.tint[3]].into_iter().enumerate() {
                    c[k] = c[k] * (1.0 - a) + v as f32 * a;
                }
            }
            let a = px.alpha as f32 / 255.0;
            for (k, s) in [px.red, px.green, px.blue].into_iter().enumerate() {
                c[k] = s as f32 + c[k] * (1.0 - a);
            }
            rgba.extend(c.iter().map(|v| v.round().clamp(0.0, 255.0) as u8));
            rgba.push(255);
        }
        ui.hide().unwrap();
        write_png(&out.join("ring-labels.png"), &rgba, w, h);
    }

    // A held sub ring's ways back as show_ring lays them out and overlay.slint draws them, at 2x over stand-in glass, the
    // cursor a dot and the way back a dashed line: five pills opened from a parent down-left with swipe back (laid out as
    // in Settings, the way through the gap nearest it: pure::swipe_way), then from above with the back arrow there
    // (back_slot), hovered; a
    // row of three icon-only pills (w 140, gap 4, distance 30) from a parent on its left with the arrow, and from above
    // with swipe back. Run
    //   RONDELL_SHOTS=<dir> cargo test back_shots -- --ignored
    // for <dir>/sub-ring-back-ring.png and -row.png
    #[test]
    #[ignore]
    fn back_shots() {
        use slint::platform::{
            software_renderer::{MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType},
            Platform, WindowAdapter, WindowEvent,
        };
        use std::sync::atomic::{AtomicU64, Ordering};
        static MS: AtomicU64 = AtomicU64::new(0);
        struct Shots(Rc<MinimalSoftwareWindow>);
        impl Platform for Shots {
            fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
                Ok(self.0.clone())
            }
            fn duration_since_start(&self) -> Duration {
                Duration::from_millis(MS.load(Ordering::Relaxed))
            }
        }
        let out = PathBuf::from(std::env::var("RONDELL_SHOTS").expect("RONDELL_SHOTS: where the PNGs go"));
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        slint::platform::set_platform(Box::new(Shots(window.clone()))).unwrap();
        const S: f32 = 2.0;
        window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: S });
        let ui = Overlay::new().unwrap();
        let names = [("Summarize", "type"), ("Translate", "globe"), ("Reply", "chat-bubble"), ("Copy", "copy"), ("Explain", "light-bulb")];
        let undo = icons::library("undo").unwrap();
        let g = pure::Theme::default().glass(Surface::Pill, 1.0);
        let rest = Color { A: g.tint[0], R: g.tint[1], G: g.tint[2], B: g.tint[3] };
        // (RGBA, lw × lh logical px) one ring centred in it: its pills' centres and widths (icon-only when narrower than
        // the look's), the back arrow's centre and whether it's hovered, the way to its parent
        let shot = |(lw, lh): (f32, f32), look: &pure::RingLook, pos: &[(f32, f32)], widths: &[f32], arrow: Option<((f32, f32), bool)>, toward: (f32, f32)| {
            let (w, h) = ((lw * S) as usize, (lh * S) as usize);
            window.set_size(slint::PhysicalSize::new(w as u32, h as u32));
            let (cx, cy) = (lw / 2.0, lh / 2.0);
            let mut pills: Vec<Pill> = pos
                .iter()
                .zip(widths)
                .zip(names)
                .map(|((&(dx, dy), &pw), (label, ic))| {
                    let ph = if pw < look.w { pw } else { look.h };
                    Pill {
                        x: cx + dx - pw / 2.0,
                        y: cy + dy - ph / 2.0,
                        w: pw,
                        h: ph,
                        label: label.into(),
                        icon: icons::library(ic).unwrap_or("").into(),
                        icon_box: 24.0,
                        icon_stroke: true,
                        icon_only: pw < look.w,
                        fade: 1.0,
                        scale: 1.0,
                        ..Default::default()
                    }
                })
                .collect();
            // (the arrow the pills' size: a circle when they all are)
            let (bw, bh) = if widths.iter().all(|w| *w < look.w) { (look.icon_d(), look.icon_d()) } else { (look.w, look.h) };
            let hot = arrow.is_some_and(|a| a.1);
            if let Some(((bx, by), _)) = arrow {
                let (x, y) = (cx + bx - bw / 2.0, cy + by - bh / 2.0);
                let icon_only = bw <= bh;
                pills.push(Pill {
                    x,
                    y,
                    w: bw,
                    h: bh,
                    icon: undo.into(),
                    icon_box: 24.0,
                    icon_stroke: true,
                    icon_only,
                    hot,
                    fade: 1.0,
                    scale: 1.0,
                    ..Default::default()
                });
            }
            // each glass and its tint (the hovered arrow's as hover_tick tints it)
            let (r, g, b) = look::accent();
            let lit = hot_tint(rest, r, g, b, HOT_TINT);
            let shapes: Vec<((f32, f32, f32, f32), Color)> =
                pills.iter().enumerate().map(|(i, p)| ((p.x, p.y, p.w, p.h), if hot && i == pos.len() { lit } else { rest })).collect();
            ui.set_pills(slint::ModelRc::new(slint::VecModel::from(pills)));
            ui.set_pills_shown(true);
            ui.show().unwrap();
            MS.fetch_add(2000, Ordering::Relaxed);
            slint::platform::update_timers_and_animations();
            let mut buf = vec![PremultipliedRgbaColor::default(); w * h];
            window.request_redraw();
            window.draw_if_needed(|r| {
                r.render(&mut buf, w);
            });
            let (ux, uy) = (toward.0 / toward.0.hypot(toward.1), toward.1 / toward.0.hypot(toward.1));
            let mut rgba = Vec::with_capacity(w * h * 4);
            for (i, px) in buf.iter().enumerate() {
                let (x, y) = (((i % w) as f32 + 0.5) / S, ((i / w) as f32 + 0.5) / S);
                let t = (x / lw + y / lh) / 2.0;
                let mut c = [58.0 * (1.0 - t) + 22.0 * t, 47.0 * (1.0 - t) + 36.0 * t, 74.0 * (1.0 - t) + 48.0 * t];
                // the parent's way, dashed from past the dead zone, and the cursor
                let (along, across) = ((x - cx) * ux + (y - cy) * uy, ((x - cx) * uy - (y - cy) * ux).abs());
                let marks = [(across < 0.6 && along > 30.0 && along < 200.0 && along % 10.0 < 5.0, 0.3), ((x - cx).hypot(y - cy) < 3.0, 0.7)];
                for (on, a) in marks {
                    if on {
                        c = c.map(|v| v * (1.0 - a) + 255.0 * a);
                    }
                }
                for &((l, tp, sw, sh), tint) in &shapes {
                    let rad = sh.min(sw) / 2.0;
                    let (qx, qy) = (x.clamp(l + rad, l + sw - rad), y.clamp(tp + rad, tp + sh - rad));
                    let a = (0.5 - ((x - qx).hypot(y - qy) - rad) * S).clamp(0.0, 1.0) * tint.A as f32 / 255.0;
                    for (k, v) in [tint.R, tint.G, tint.B].into_iter().enumerate() {
                        c[k] = c[k] * (1.0 - a) + v as f32 * a;
                    }
                }
                let a = px.alpha as f32 / 255.0;
                for (k, s) in [px.red, px.green, px.blue].into_iter().enumerate() {
                    c[k] = s as f32 + c[k] * (1.0 - a);
                }
                rgba.extend(c.iter().map(|v| v.round().clamp(0.0, 255.0) as u8));
                rgba.push(255);
            }
            ui.hide().unwrap();
            let inside = |(l, tp, sw, sh): (f32, f32, f32, f32), (x, y): (f32, f32)| x > l && x < l + sw && y > tp && y < tp + sh;
            match arrow {
                // the arrow's glyph is drawn on its glass, and no pill is there
                Some(((bx, by), _)) => {
                    let ink = (-6..=6).flat_map(|d| (-6..=6).map(move |e| (d, e))).any(|(d, e)| {
                        let i = (((cy + by + e as f32) * S) as usize * w + ((cx + bx + d as f32) * S) as usize) * 4;
                        rgba[i] > 160
                    });
                    assert!(ink, "the back icon on the arrow's glass");
                    assert!(shapes[..pos.len()].iter().all(|&(r, _)| !inside(r, (cx + bx, cy + by))), "no pill in the arrow's slot");
                }
                // swipe back: no pill on the parent's way out from the dead zone
                None => {
                    assert!((26..300).all(|r| shapes.iter().all(|&(s, _)| !inside(s, (cx + ux * r as f32, cy + uy * r as f32)))), "nothing toward the parent")
                }
            }
            rgba
        };
        // Five pills: swipe back from down-left, the arrow from above (hovered)
        let wide = pure::RingLook::default();
        let five = [wide.w; 5];
        let from = [(-160.0, 120.0), (20.0, -200.0)];
        let circle = pure::ring_layout(&five, &wide);
        // (swipe back's way, the dashed line: toward the parent or the gap nearest it)
        let way = |pos: &[(f32, f32)], ws: &[f32], look: &pure::RingLook, t: (f32, f32)| {
            let pills: Vec<_> = pos.iter().zip(ws).map(|(&c, &w)| (c, w, if w < look.w { w } else { look.h })).collect();
            let a = pure::swipe_way(&pills, t.1.atan2(t.0)).0;
            (200.0 * a.cos(), 200.0 * a.sin())
        };
        let (k, _, mut slots) = pure::back_slot(&five, &wide, from[1]);
        let at = slots.remove(k);
        let ring: Vec<u8> = shot((560.0, 360.0), &wide, &circle, &five, None, way(&circle, &five, &wide, from[0]))
            .into_iter()
            .chain(shot((560.0, 360.0), &wide, &slots, &five, Some((at, true)), from[1]))
            .collect();
        write_png(&out.join("sub-ring-back-ring.png"), &ring, (560.0 * S) as usize, (720.0 * S) as usize);
        // A row of three icon-only pills (w 140, gap 4, distance 30): the arrow from the left (evenly
        // after the row's end) and swipe back from above (centred on the cursor, as from any side)
        let row = pure::RingLook { formation: pure::Formation::Row, w: 140.0, gap: 4.0, distance: 30.0, ..wide };
        let three = [row.icon_d(); 3];
        let left = (-220.0, -40.0);
        let (k, _, mut slots) = pure::back_slot(&three, &row, left);
        let at = slots.remove(k);
        let size = (560.0, 120.0);
        let rows: Vec<u8> = shot(size, &row, &slots, &three, Some((at, false)), left)
            .into_iter()
            .chain(shot(size, &row, &pure::ring_layout(&three, &row), &three, None, (30.0, -200.0)))
            .collect();
        write_png(&out.join("sub-ring-back-row.png"), &rows, (560.0 * S) as usize, (240.0 * S) as usize);
    }

    // Where the desktop can't be blurred (win::blur_off) the glass wears Flat in the theme's Flat values (Comp::worn_as):
    // each stock glass theme's text ring, a pill hovered in Claude's colour, and the Find files bar, rendered offscreen
    // like find_bar_shots over a dark stand-in desktop, blurred under the theme's glass ("Blur", left) and in stock Flat
    // ("No blur", right). The same in RustyFiles' looks (look.rs), with a status pill. Run
    //   RONDELL_SHOTS=<dir> cargo test noblur_shots -- --ignored
    // for <dir>/noblur-clear.png, -acrylic.png, -liquid.png, -dark.png, -light.png and -black.png
    #[test]
    #[ignore]
    fn noblur_shots() {
        use slint::platform::{
            software_renderer::{MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType},
            Platform, WindowAdapter,
        };
        use std::sync::atomic::{AtomicU64, Ordering};
        static MS: AtomicU64 = AtomicU64::new(0);
        struct Shots(Rc<MinimalSoftwareWindow>);
        impl Platform for Shots {
            fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
                Ok(self.0.clone())
            }
            fn duration_since_start(&self) -> Duration {
                Duration::from_millis(MS.load(Ordering::Relaxed))
            }
        }
        let out = PathBuf::from(std::env::var("RONDELL_SHOTS").expect("RONDELL_SHOTS: where the PNGs go"));
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        slint::platform::set_platform(Box::new(Shots(window.clone()))).unwrap();
        crate::fonts::han_fallback(&mut slint::fontique_011::shared_collection());
        let ui = Overlay::new().unwrap();
        let icon = |name: &str| SharedString::from(icons::library(name).unwrap());
        ui.set_icon_open(icon("open-new-window"));
        ui.set_icon_copy(icon("copy"));
        ui.set_icon_check(icon("check"));
        ui.set_icon_eye(icon("eye"));
        const M: f32 = 24.0;
        const TOP: f32 = 56.0; // the label's and the status pill's strip
        const HOVERED: usize = 2;
        let names = [("Summarize", "type"), ("Translate", "globe"), ("Ask Claude", ""), ("Reply", "chat-bubble"), ("Copy", "copy"), ("Explain", "light-bulb")];
        let look = pure::RingLook::default();
        let centres = pure::ring_layout(&[look.w; 6], &look);
        let reach = centres.iter().fold(0.0f32, |m, &(_, dy)| m.max(dy.abs()));
        let ring_h = 2.0 * (reach + look.h / 2.0 + M);
        let f = |name: &str, folder: &str, kind: &str, when: &str, snippet: &str| json!({"name": name, "path": format!("C:/Users/anna/{name}"), "kind": kind, "meta": format!("{folder} · {when}"), "snippet": snippet});
        let files = data(
            json!([
                f(
                    "Invoice electrician 2026-09.pdf",
                    "Documents › Finance › Invoices",
                    "document",
                    "3 Oct · 184 KB",
                    "Northwind Electric · Invoice 2291 · New fuse box …"
                ),
                f("Quote fuse box Northwind.pdf", "Downloads", "document", "15 Sep · 96 KB", "Quote for a new fuse box and earth-leakage breaker …"),
                f("Отчёт электрика.docx", "Documents › Дом", "document", "28 Aug · 77 KB", "Счёт за работу электрика …"),
                f("電気工事の請求書.pdf", "Documents › 経理", "document", "13 Aug · 51 KB", "電気工事 · 請求書 …"),
            ]),
            0,
        );
        let view = find_view(&files);
        let list = find_list_h(view.rows.len(), view.more.is_some(), !view.note[0].is_empty());
        let (w, h) = (BAR_W + 2.0 * M, TOP + ring_h + BAR_H + list + M);
        let bar = R::new(M, TOP + ring_h, BAR_W, BAR_H + list);
        let status = R::new(w - M - 180.0, 8.0, 180.0, PILL_H);
        let pills: Vec<R> = centres.iter().map(|&(dx, dy)| R::centered(w / 2.0 + dx, TOP + ring_h / 2.0 + dy, look.w, look.h)).collect();
        // A dark desktop: a gradient with soft glows (what the blur leaves under the glass), and sharp lights and lines
        // that show only beside it
        let smooth = |x: f32, y: f32| -> [f32; 3] {
            let t = y / h;
            let mut c = [18.0 + 14.0 * t, 22.0 + 6.0 * t, 36.0 - 6.0 * t];
            for (gx, gy, r, glow) in [
                (0.15, 0.2, 200.0, [30.0, 96.0, 110.0]),
                (0.88, 0.25, 170.0, [170.0, 90.0, 40.0]),
                (0.55, 0.78, 260.0, [90.0, 40.0, 120.0]),
                (0.08, 0.92, 150.0, [110.0, 118.0, 135.0]),
            ] {
                let k = 0.85 * (-((x - gx * w).powi(2) + (y - gy * h).powi(2)) / (r * r)).exp();
                for (c, v) in c.iter_mut().zip(glow) {
                    *c += (v - *c) * k;
                }
            }
            c
        };
        let sharp = |x: f32, y: f32| -> f32 {
            if ((x * 0.21).sin() * (y * 0.17).cos()).powi(2) > 0.985 {
                0.6
            } else if (x + 2.0 * y) % 60.0 < 1.2 {
                0.15
            } else {
                0.0
            }
        };
        // Signed distance to a rounded rect, and a piecewise-linear ramp
        let sd = |x: f32, y: f32, r: &R, rad: f32| {
            let (qx, qy) = ((x - r.cx()).abs() - (r.w / 2.0 - rad), (y - r.cy()).abs() - (r.h / 2.0 - rad));
            qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rad
        };
        let ramp = |u: f32, stops: &[(f32, f32)]| {
            let u = u.clamp(0.0, 1.0);
            stops.windows(2).find(|s| u <= s[1].0).map_or(stops[stops.len() - 1].1, |s| s[0].1 + (s[1].1 - s[0].1) * (u - s[0].0) / (s[1].0 - s[0].0).max(1e-6))
        };
        let argb = |c: Color| [c.A, c.R, c.G, c.B];
        // One half: (RGBA, w, h) as wide as the bar and its margins
        let half = |theme: pure::Theme, label: &str, hue: (u8, u8, u8)| -> Vec<u8> {
            let (pg, bg) = (theme.glass(Surface::Pill, 1.0), theme.glass(Surface::Panel, 1.0));
            // As show_ring and hover_tick tint it (Comp::tint_of, hot_tint, Comp::tint)
            let rest = pg.tint;
            let hot = argb(hot_tint(Color { A: rest[0], R: rest[1], G: rest[2], B: rest[3] }, hue.0, hue.1, hue.2, HOT_TINT));
            let mut glass: Vec<(R, f32, [u8; 4], [u8; 4], pure::Glass)> = pills
                .iter()
                .enumerate()
                .map(|(i, r)| (*r, r.h / 2.0, if i == HOVERED { hot } else { rest }, if i == HOVERED { [0x73, hue.0, hue.1, hue.2] } else { pg.border }, pg))
                .collect();
            glass.push((bar, PANEL_RADIUS, bg.tint, bg.border, bg));
            glass.push((status, status.h / 2.0, rest, pg.border, pg));
            let (iw, ih) = (w as usize, h as usize);
            window.set_size(slint::PhysicalSize::new(iw as u32, ih as u32));
            let mut shown: Vec<Pill> = pills
                .iter()
                .zip(names)
                .enumerate()
                .map(|(i, (r, (text, ic)))| Pill {
                    x: r.x,
                    y: r.y,
                    w: r.w,
                    h: r.h,
                    label: text.into(),
                    icon: icons::library(ic).unwrap_or("").into(),
                    icon_box: 24.0,
                    icon_stroke: true,
                    hot: i == HOVERED,
                    fade: 1.0,
                    scale: 1.0,
                    ..Default::default()
                })
                .collect();
            shown.push(Pill { x: M, y: 6.0, w: 260.0, h: 28.0, label: label.into(), fade: 1.0, scale: 1.0, ..Default::default() });
            ui.set_pills(ModelRc::new(VecModel::from(shown)));
            ui.set_pills_shown(true);
            ui.set_status_x(status.x);
            ui.set_status_y(status.y);
            ui.set_status_w(status.w);
            ui.set_status_h(status.h);
            ui.set_status_text("Improving…".into());
            ui.set_status_busy(true);
            ui.set_status_shown(true);
            let view = find_view(&files);
            ui.set_peek_on(true);
            ui.set_peek_shown(false);
            ui.set_acts_shown(false);
            ui.set_find_renaming(-1);
            ui.set_prompt_x(bar.x);
            ui.set_prompt_y(bar.y);
            ui.set_prompt_w(bar.w);
            ui.set_prompt_h(bar.h);
            ui.set_hint(FIND_HINT.into());
            ui.set_prompt_text("invoice electrician".into());
            ui.set_find_shown(true);
            ui.set_find_h(list);
            ui.set_find_more(view.more.map_or(-1, |m| m as i32));
            let [note, sub, action] = view.note;
            ui.set_find_rows(ModelRc::new(VecModel::from(view.rows)));
            ui.set_find_picked(0);
            ui.set_find_note(note.into());
            ui.set_find_sub(sub.into());
            ui.set_find_action(action.into());
            ui.set_prompt_shown(true);
            ui.show().unwrap();
            MS.fetch_add(2000, Ordering::Relaxed);
            slint::platform::update_timers_and_animations();
            let mut buf = vec![PremultipliedRgbaColor::default(); iw * ih];
            window.request_redraw();
            window.draw_if_needed(|r| {
                r.render(&mut buf, iw);
            });
            let mut rgba = Vec::with_capacity(iw * ih * 4);
            for (i, px) in buf.iter().enumerate() {
                let (x, y) = ((i % iw) as f32 + 0.5, (i / iw) as f32 + 0.5);
                let cover = |r: &R, rad: f32, inset: f32| (0.5 - sd(x, y, r, rad) - inset).clamp(0.0, 1.0);
                let under = glass.iter().fold(0.0f32, |m, g| m.max(cover(&g.0, g.1, 0.0)));
                let s = sharp(x, y) * (1.0 - under);
                let mut c = smooth(x, y).map(|v| v + (255.0 - v) * s);
                let over = |c: &mut [f32; 3], a: f32, v: [f32; 3]| {
                    for (c, v) in c.iter_mut().zip(v) {
                        *c = *c * (1.0 - a) + v * a;
                    }
                };
                for (r, rad, tint, border, g) in &glass {
                    let (outer, inner) = (cover(r, *rad, 0.0), cover(r, *rad, 1.0));
                    // The shadow: the shape blurred (σ 15) round it, cut out under it (comp.rs draws it unmoved)
                    if g.shadow > 0.0 {
                        let d = sd(x, y, r, *rad);
                        over(&mut c, g.shadow / (1.0 + (1.702 * d / 15.0).exp()) * (1.0 - outer), [0.0; 3]);
                    }
                    if outer <= 0.0 {
                        continue;
                    }
                    let mut inside = c;
                    over(&mut inside, tint[0] as f32 / 255.0, [tint[1], tint[2], tint[3]].map(f32::from));
                    if g.highlight > 0.0 {
                        let len = 0.1736 * r.w + 0.9848 * r.h;
                        let u = ((x - r.cx()) * 0.1736 + (y - r.cy()) * 0.9848) / len + 0.5;
                        over(&mut inside, g.highlight * ramp(u, &[(0.0, 1.0), (0.3, 0.0), (0.8, 0.0), (1.0, 0.4)]), [255.0; 3]);
                    }
                    let edge = (outer - inner).max(0.0) / outer;
                    over(&mut inside, edge * border[0] as f32 / 255.0, [border[1], border[2], border[3]].map(f32::from));
                    if g.rim > 0.0 {
                        let u = ((x - r.x) / r.w + (y - r.y) / r.h) / 2.0;
                        over(&mut inside, edge * g.rim * ramp(u, &[(0.0, 1.0), (0.35, 1.0), (0.65, 1.0 / 3.0), (1.0, 1.0 / 3.0)]), [255.0; 3]);
                    }
                    over(&mut c, outer, inside);
                }
                let a = px.alpha as f32 / 255.0;
                for (k, s) in [px.red, px.green, px.blue].into_iter().enumerate() {
                    c[k] = s as f32 + c[k] * (1.0 - a);
                }
                rgba.extend(c.iter().map(|v| v.round().clamp(0.0, 255.0) as u8));
                rgba.push(255);
            }
            ui.hide().unwrap();
            rgba
        };
        let (iw, ih) = (w as usize, h as usize);
        // A pill's left end, clear of its label: the same pixel on two pills far apart
        let at = |img: &[u8], r: &R| {
            let i = (r.cy() as usize * iw + (r.x + 6.0) as usize) * 4;
            [img[i], img[i + 1], img[i + 2]]
        };
        for (name, title) in [("clear", "Clear"), ("acrylic", "Acrylic"), ("liquid", "Liquid"), ("dark", "Dark"), ("light", "Light"), ("black", "Black")] {
            let own = ["clear", "acrylic", "liquid"].contains(&name);
            let (theme, hue) = if own {
                (pure::Theme::parse(name, |_| None), (0xD9, 0x77, 0x57))
            } else {
                let theme = crate::look::tests::wear(name);
                crate::look::paint(&ui);
                (theme, crate::look::accent())
            };
            let (blur, solid) = (half(theme, &format!("{title} · Blur"), hue), half(theme.as_flat(), &format!("{title} · No blur"), hue));
            let (a, b) = (at(&solid, &pills[0]), at(&solid, &pills[3]));
            assert!(a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 1), "{name}: no blur shows nothing through: {a:?} {b:?}");
            assert!(!own || a.iter().all(|c| *c > 0x20), "{name}: no blur isn't black: {a:?}");
            let (a, b) = (at(&blur, &pills[0]), at(&blur, &pills[3]));
            assert!(name == "black" || a.iter().zip(b).any(|(a, b)| a.abs_diff(b) > 4), "{name}: blur shows the desktop through: {a:?} {b:?}");
            // Side by side, 2 px apart
            let gap = 2;
            let mut img = Vec::with_capacity((2 * iw + gap) * ih * 4);
            for y in 0..ih {
                img.extend_from_slice(&blur[y * iw * 4..(y + 1) * iw * 4]);
                img.extend(std::iter::repeat_n([0, 0, 0, 255], gap).flatten());
                img.extend_from_slice(&solid[y * iw * 4..(y + 1) * iw * 4]);
            }
            write_png(&out.join(format!("noblur-{name}.png")), &img, 2 * iw + gap, ih);
        }
    }

    // A held sub ring beside its parent (pure::beside), at 2x, the parent dimmed (PARENT_DIM) but its lit folder pill:
    // a half circle beside a circle and beside a hexagon (out past its outer cells), a row below a row, a column right of
    // a column; the cursor where the folder opened it. Run
    //   RONDELL_SHOTS=<dir> cargo test beside_shots -- --ignored
    // for <dir>/subring-beside-circle.png, -row.png, -column.png and -hexagon.png
    #[test]
    #[ignore]
    fn beside_shots() {
        use slint::platform::{
            software_renderer::{MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType},
            Platform, WindowAdapter, WindowEvent,
        };
        use std::sync::atomic::{AtomicU64, Ordering};
        static MS: AtomicU64 = AtomicU64::new(0);
        struct Shots(Rc<MinimalSoftwareWindow>);
        impl Platform for Shots {
            fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
                Ok(self.0.clone())
            }
            fn duration_since_start(&self) -> Duration {
                Duration::from_millis(MS.load(Ordering::Relaxed))
            }
        }
        let out = PathBuf::from(std::env::var("RONDELL_SHOTS").expect("RONDELL_SHOTS: where the PNGs go"));
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        slint::platform::set_platform(Box::new(Shots(window.clone()))).unwrap();
        const S: f32 = 2.0;
        window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: S });
        let ui = Overlay::new().unwrap();
        let names = [
            ("Summarize", "type"),
            ("Translate", "globe"),
            ("More", "folder"),
            ("Reply", "chat-bubble"),
            ("Copy", "copy"),
            ("Explain", "light-bulb"),
            ("Search", "search"),
            ("Share", "share-android"),
            ("Note", "page"),
            ("Print", "printer"),
        ];
        let subs = [("Mail", "mail"), ("Calendar", "calendar"), ("Music", "music-double-note"), ("Camera", "camera"), ("Map", "map")];
        let g = pure::Theme::default().glass(Surface::Pill, 1.0);
        let rest = Color { A: g.tint[0], R: g.tint[1], G: g.tint[2], B: g.tint[3] };
        let (r, g, b) = look::accent();
        let lit = hot_tint(rest, r, g, b, HOT_TINT);
        // (lw × lh logical px) a parent laid out by `look` round (cx, cy), its pill `folder` opening `sub` sub pills of
        // `sub_w` beside it, the pointer `at` px out from the folder's centre the way from the parent's centre
        let shot = |(lw, lh): (f32, f32), look: &pure::RingLook, (cx, cy): (f32, f32), widths: &[f32], folder: usize, sub: usize, sub_w: f32| {
            let (w, h) = ((lw * S) as usize, (lh * S) as usize);
            window.set_size(slint::PhysicalSize::new(w as u32, h as u32));
            let size = |pw: f32| (pw, if pw < look.w { pw } else { look.h });
            let parent: Vec<(f32, f32, f32, f32)> = pure::ring_layout(widths, look)
                .iter()
                .zip(widths)
                .map(|(&(dx, dy), &pw)| {
                    let (pw, ph) = size(pw);
                    (cx + dx - pw / 2.0, cy + dy - ph / 2.0, pw, ph)
                })
                .collect();
            let sizes: Vec<(f32, f32)> = (0..sub).map(|_| size(sub_w)).collect();
            let sub_look = pure::RingLook { formation: pure::Formation::Circle, ..*look };
            let area = (MARGIN, MARGIN, lw - MARGIN, lh - MARGIN);
            let b =
                pure::beside(&parent, (pure::placed_of(widths, look).unwrap(), (cx, cy)), parent[folder], None, &sizes, &sub_look, area).expect("room beside");
            let sub_rects: Vec<(f32, f32, f32, f32)> =
                b.centres.iter().zip(&sizes).map(|(&(dx, dy), &(sw, sh))| (b.origin.0 + dx - sw / 2.0, b.origin.1 + dy - sh / 2.0, sw, sh)).collect();
            let pill = |r: (f32, f32, f32, f32), (label, ic): (&str, &str), fade: f32, hot: bool| Pill {
                x: r.0,
                y: r.1,
                w: r.2,
                h: r.3,
                label: label.into(),
                icon: icons::library(ic).unwrap_or("").into(),
                icon_box: 24.0,
                icon_stroke: true,
                icon_only: r.2 < look.w,
                fade,
                hot,
                scale: 1.0,
                ..Default::default()
            };
            // the sub ring's rows, then the parent's (dimmed, the folder lit), as show_ring orders them
            let mut pills: Vec<Pill> = sub_rects.iter().zip(subs).map(|(&r, n)| pill(r, n, 1.0, false)).collect();
            pills.extend(
                parent.iter().zip(names).enumerate().map(|(i, (&r, n))| if i == folder { pill(r, n, 1.0, true) } else { pill(r, n, PARENT_DIM, false) }),
            );
            let shapes: Vec<((f32, f32, f32, f32), Color, f32)> = sub_rects
                .iter()
                .map(|&r| (r, rest, 1.0))
                .chain(parent.iter().enumerate().map(|(i, &r)| if i == folder { (r, lit, 1.0) } else { (r, rest, PARENT_DIM) }))
                .collect();
            ui.set_pills(slint::ModelRc::new(slint::VecModel::from(pills)));
            ui.set_pills_shown(true);
            ui.show().unwrap();
            MS.fetch_add(2000, Ordering::Relaxed);
            slint::platform::update_timers_and_animations();
            let mut buf = vec![PremultipliedRgbaColor::default(); w * h];
            window.request_redraw();
            window.draw_if_needed(|r| {
                r.render(&mut buf, w);
            });
            // the pointer: on the folder, 10 px out from its centre
            let f = parent[folder];
            let (fx, fy) = (f.0 + f.2 / 2.0, f.1 + f.3 / 2.0);
            let pointer = (fx + 10.0 * b.away.0, fy + 10.0 * b.away.1);
            let mut rgba = Vec::with_capacity(w * h * 4);
            for (i, px) in buf.iter().enumerate() {
                let (x, y) = (((i % w) as f32 + 0.5) / S, ((i / w) as f32 + 0.5) / S);
                let t = (x / lw + y / lh) / 2.0;
                let mut c = [58.0 * (1.0 - t) + 22.0 * t, 47.0 * (1.0 - t) + 36.0 * t, 74.0 * (1.0 - t) + 48.0 * t];
                for &((l, tp, sw, sh), tint, dim) in &shapes {
                    let rad = sh.min(sw) / 2.0;
                    let (qx, qy) = (x.clamp(l + rad, (l + sw - rad).max(l + rad)), y.clamp(tp + rad, (tp + sh - rad).max(tp + rad)));
                    let a = (0.5 - ((x - qx).hypot(y - qy) - rad) * S).clamp(0.0, 1.0) * tint.A as f32 / 255.0 * dim;
                    for (k, v) in [tint.R, tint.G, tint.B].into_iter().enumerate() {
                        c[k] = c[k] * (1.0 - a) + v as f32 * a;
                    }
                }
                let a = px.alpha as f32 / 255.0;
                for (k, s) in [px.red, px.green, px.blue].into_iter().enumerate() {
                    c[k] = s as f32 + c[k] * (1.0 - a);
                }
                if (x - pointer.0).hypot(y - pointer.1) < 3.0 {
                    c = c.map(|v| v * 0.3 + 255.0 * 0.7);
                }
                rgba.extend(c.iter().map(|v| v.round().clamp(0.0, 255.0) as u8));
                rgba.push(255);
            }
            ui.hide().unwrap();
            // every sub pill clear of every parent pill by the gap, inside the shot
            for s in &sub_rects {
                for p in &parent {
                    let (dx, dy) = ((p.0 - s.0 - s.2).max(s.0 - p.0 - p.2).max(0.0), (p.1 - s.1 - s.3).max(s.1 - p.1 - p.3).max(0.0));
                    assert!(dx.hypot(dy) >= look.gap - 1e-3, "{s:?} by {p:?}");
                }
                assert!(s.0 >= 0.0 && s.1 >= 0.0 && s.0 + s.2 <= lw && s.1 + s.3 <= lh, "{s:?} in the shot");
            }
            (rgba, w, h)
        };
        let wide = pure::RingLook::default();
        let d = wide.icon_d();
        let shots = [
            ("circle", (900.0, 620.0), wide, (330.0, 310.0), vec![wide.w; 6], 2, 4, wide.w),
            ("hexagon", (620.0, 520.0), pure::RingLook { formation: pure::Formation::Hexagon, ..wide }, (240.0, 260.0), vec![d; 10], 2, 5, d),
            ("row", (520.0, 260.0), pure::RingLook { formation: pure::Formation::Row, ..wide }, (260.0, 90.0), vec![d; 5], 3, 4, d),
            ("column", (620.0, 360.0), pure::RingLook { formation: pure::Formation::Column, ..wide }, (180.0, 180.0), vec![wide.w; 4], 2, 3, wide.w),
        ];
        for (name, size, look, centre, widths, folder, sub, sub_w) in shots {
            let (rgba, w, h) = shot(size, &look, centre, &widths, folder, sub, sub_w);
            write_png(&out.join(format!("subring-beside-{name}.png")), &rgba, w, h);
        }
    }

    // The UI font: ring pills in Latin, Cyrillic, Greek, CJK and Korean over the bar with typed text, at 2x like
    // find_bar_shots (CJK, which Geist lacks, comes from DirectWrite's fallback: Windows' CJK fonts). Run
    //   RONDELL_SHOTS=<dir> cargo test font_shots -- --ignored
    // for <dir>/font-ring.png and font-header.png (the chat panel header)
    #[test]
    #[ignore]
    fn font_shots() {
        use slint::platform::{
            software_renderer::{MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType},
            Platform, WindowAdapter, WindowEvent,
        };
        use std::sync::atomic::{AtomicU64, Ordering};
        static MS: AtomicU64 = AtomicU64::new(0);
        struct Shots(Rc<MinimalSoftwareWindow>);
        impl Platform for Shots {
            fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
                Ok(self.0.clone())
            }
            fn duration_since_start(&self) -> Duration {
                Duration::from_millis(MS.load(Ordering::Relaxed))
            }
        }
        let out = PathBuf::from(std::env::var("RONDELL_SHOTS").expect("RONDELL_SHOTS: where the PNGs go"));
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        slint::platform::set_platform(Box::new(Shots(window.clone()))).unwrap();
        const S: f32 = 2.0;
        window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: S });
        let ui = Overlay::new().unwrap();
        let (lw, lh) = (560.0f32, 300.0f32);
        let (w, h) = ((lw * S) as usize, (lh * S) as usize);
        window.set_size(slint::PhysicalSize::new(w as u32, h as u32));
        let labels = ["Last answer", "Improve", "Translate", "Spelling", "Объяснить", "日本語に翻訳", "Ελληνικά", "번역하기", "翻译成中文"];
        let rects: Vec<(f32, f32)> = (0..9).map(|i| (24.0 + (i % 3) as f32 * 174.0, 20.0 + (i / 3) as f32 * 56.0)).collect();
        let pills: Vec<Pill> = labels
            .iter()
            .zip(&rects)
            .map(|(l, &(x, y))| Pill { x, y, w: 150.0, h: 40.0, label: (*l).into(), fade: 1.0, scale: 1.0, hot: *l == "Improve", ..Default::default() })
            .collect();
        ui.set_pills(slint::ModelRc::new(slint::VecModel::from(pills)));
        ui.set_pills_shown(true);
        let (bx, by) = (24.0, 212.0);
        ui.set_prompt_x(bx);
        ui.set_prompt_y(by);
        ui.set_prompt_w(lw - 48.0);
        ui.set_prompt_h(BAR_H);
        ui.set_hint("Ask anything".into());
        ui.set_prompt_text("Make this friendlier — и короче, 3 bullets".into());
        ui.set_prompt_shown(true);
        ui.show().unwrap();
        MS.fetch_add(2000, Ordering::Relaxed);
        slint::platform::update_timers_and_animations();
        let mut buf = vec![PremultipliedRgbaColor::default(); w * h];
        window.request_redraw();
        window.draw_if_needed(|r| {
            r.render(&mut buf, w);
        });
        // Stand-in glass: each pill and the bar a rounded tint of the default theme over a gradient
        let g = pure::Theme::default().glass(Surface::Panel, 1.0);
        let shapes: Vec<(f32, f32, f32, f32)> = rects.iter().map(|&(x, y)| (x, y, 150.0, 40.0)).chain([(bx, by, lw - 48.0, BAR_H)]).collect();
        let mut rgba = Vec::with_capacity(w * h * 4);
        for (i, px) in buf.iter().enumerate() {
            let (x, y) = (((i % w) as f32 + 0.5) / S, ((i / w) as f32 + 0.5) / S);
            let t = (x / lw + y / lh) / 2.0;
            let mut c = [58.0 * (1.0 - t) + 22.0 * t, 47.0 * (1.0 - t) + 36.0 * t, 74.0 * (1.0 - t) + 48.0 * t];
            for &(l, tp, sw, sh) in &shapes {
                let rad = sh / 2.0;
                let (cx, cy) = (x.clamp(l + rad, l + sw - rad), y.clamp(tp + rad, tp + sh - rad));
                let a = (0.5 - ((x - cx).hypot(y - cy) - rad) * S).clamp(0.0, 1.0) * g.tint[0] as f32 / 255.0;
                for (k, v) in [g.tint[1], g.tint[2], g.tint[3]].into_iter().enumerate() {
                    c[k] = c[k] * (1.0 - a) + v as f32 * a;
                }
            }
            let a = px.alpha as f32 / 255.0;
            for (k, s) in [px.red, px.green, px.blue].into_iter().enumerate() {
                c[k] = s as f32 + c[k] * (1.0 - a);
            }
            rgba.extend(c.iter().map(|v| v.round().clamp(0.0, 255.0) as u8));
            rgba.push(255);
        }
        ui.hide().unwrap();
        write_png(&out.join("font-ring.png"), &rgba, w, h);

        // The chat panel's header, over the panel's glass tint
        let header = crate::PanelHeader::new().unwrap();
        let (hw, hh) = ((420.0 * S) as usize, (56.0 * S) as usize);
        window.set_size(slint::PhysicalSize::new(hw as u32, hh as u32));
        header.set_text("Quick Search · Объяснить".into());
        header.set_shown(true);
        header.show().unwrap();
        MS.fetch_add(2000, Ordering::Relaxed);
        slint::platform::update_timers_and_animations();
        let mut buf = vec![PremultipliedRgbaColor::default(); hw * hh];
        window.request_redraw();
        window.draw_if_needed(|r| {
            r.render(&mut buf, hw);
        });
        let mut rgba = Vec::with_capacity(hw * hh * 4);
        for px in &buf {
            let a = px.alpha as f32 / 255.0;
            for (s, v) in [px.red, px.green, px.blue].into_iter().zip([g.tint[1], g.tint[2], g.tint[3]]) {
                rgba.push((s as f32 + v as f32 * (1.0 - a)).round().clamp(0.0, 255.0) as u8);
            }
            rgba.push(255);
        }
        header.hide().unwrap();
        write_png(&out.join("font-header.png"), &rgba, hw, hh);
    }

    // The volume overlay, rendered offscreen at 2x like find_bar_shots over a stand-in for the glass (the default theme's
    // pill tint over a gradient, no blur), with Rondell's own icon for each player. Run
    //   RONDELL_SHOTS=<dir> cargo test volume_shots -- --ignored
    // for <dir>/volume-round.png and volume-bar.png: 62, 30, muted, the Windows volume, 100 and
    // 0 % (bar: 3 %)
    #[test]
    #[ignore]
    fn volume_shots() {
        use slint::platform::{
            software_renderer::{MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType},
            Platform, WindowAdapter, WindowEvent,
        };
        use std::sync::atomic::{AtomicU64, Ordering};
        static MS: AtomicU64 = AtomicU64::new(0);
        struct Shots(Rc<MinimalSoftwareWindow>);
        impl Platform for Shots {
            fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
                Ok(self.0.clone())
            }
            fn duration_since_start(&self) -> Duration {
                Duration::from_millis(MS.load(Ordering::Relaxed))
            }
        }
        let out = PathBuf::from(std::env::var("RONDELL_SHOTS").expect("RONDELL_SHOTS: where the PNGs go"));
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        slint::platform::set_platform(Box::new(Shots(window.clone()))).unwrap();
        const S: f32 = 2.0; // device px per logical px
        window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: S });
        let ui = Overlay::new().unwrap();
        let icon = |name: &str| SharedString::from(icons::library(name).unwrap());
        ui.set_icon_volume_x(icon("sound-off"));
        ui.set_icon_volume_1(icon("sound-low"));
        ui.set_icon_volume_2(icon("sound-high"));
        let pngs = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
        const M: f32 = 20.0; // around the glass
                             // One look in a cell as wide as the widest (the round one with its player): (RGBA, w, h)
        let shot = |bar: bool, level: i32, muted: bool, player: Option<&str>| -> (Vec<u8>, usize, usize) {
            let img = player.and_then(|n| attach::icon(&pngs.join(format!("{n}.png")), ((if bar { 20.0 } else { 22.0 }) * S) as u32));
            let chip = !bar && img.is_some();
            let (gw, gh) = if bar { VOL_BAR } else { (VOL_KNOB + if chip { VOL_CHIP + VOL_CHIP_GAP } else { 0.0 }, VOL_KNOB) };
            let cell = if bar { VOL_BAR.0 } else { VOL_KNOB + VOL_CHIP + VOL_CHIP_GAP };
            let (x0, y0) = (M + cell - gw, M); // the circle (or the bar) in the same place in every cell
            let (w, h) = (((cell + 2.0 * M) * S) as usize, ((gh + 2.0 * M) * S) as usize);
            window.set_size(slint::PhysicalSize::new(w as u32, h as u32));
            ui.set_volume_x(x0);
            ui.set_volume_y(y0);
            ui.set_volume_bar(bar);
            ui.set_volume_fresh(true);
            ui.set_volume_level(level);
            ui.set_volume_muted(muted);
            ui.set_volume_has_icon(img.is_some());
            ui.set_volume_icon(img.unwrap_or_default());
            ui.set_volume_shown(true);
            ui.show().unwrap();
            MS.fetch_add(2000, Ordering::Relaxed);
            slint::platform::update_timers_and_animations();
            let mut buf = vec![PremultipliedRgbaColor::default(); w * h];
            window.request_redraw();
            window.draw_if_needed(|r| {
                r.render(&mut buf, w);
            });
            // The glass's rounded rects (logical px): left, top, right, bottom, radius
            let glass: Vec<[f32; 5]> = if bar {
                vec![[x0, y0, x0 + gw, y0 + gh, gw / 2.0]]
            } else {
                let mut g = vec![[x0 + gw - VOL_KNOB, y0, x0 + gw, y0 + VOL_KNOB, VOL_KNOB / 2.0]];
                if chip {
                    let top = y0 + (VOL_KNOB - VOL_CHIP) / 2.0;
                    g.push([x0, top, x0 + VOL_CHIP, top + VOL_CHIP, VOL_CHIP / 2.0]);
                }
                g
            };
            let tint = pure::Theme::default().glass(Surface::Pill, S).tint;
            let mut rgba = Vec::with_capacity(w * h * 4);
            for (i, px) in buf.iter().enumerate() {
                let (x, y) = (((i % w) as f32 + 0.5) / S, ((i / w) as f32 + 0.5) / S);
                let t = (x * S / w as f32 + y * S / h as f32) / 2.0;
                let mut c = [58.0 * (1.0 - t) + 22.0 * t, 47.0 * (1.0 - t) + 36.0 * t, 74.0 * (1.0 - t) + 48.0 * t];
                let cover = glass
                    .iter()
                    .map(|[l, t, r, b, rad]| {
                        let (cx, cy) = (x.clamp(l + rad, r - rad), y.clamp(t + rad, b - rad));
                        (0.5 - ((x - cx).hypot(y - cy) - rad) * S).clamp(0.0, 1.0)
                    })
                    .fold(0.0, f32::max);
                let a = cover * tint[0] as f32 / 255.0;
                for (k, v) in [tint[1], tint[2], tint[3]].into_iter().enumerate() {
                    c[k] = c[k] * (1.0 - a) + v as f32 * a;
                }
                let a = px.alpha as f32 / 255.0;
                for (k, s) in [px.red, px.green, px.blue].into_iter().enumerate() {
                    c[k] = s as f32 + c[k] * (1.0 - a);
                }
                rgba.extend(c.iter().map(|v| v.round().clamp(0.0, 255.0) as u8));
                rgba.push(255);
            }
            ui.hide().unwrap();
            (rgba, w, h)
        };
        // Frames side by side
        let strip = |frames: Vec<(Vec<u8>, usize, usize)>| -> (Vec<u8>, usize, usize) {
            let (w, h) = (frames.iter().map(|f| f.1).sum::<usize>(), frames[0].2);
            let img = (0..h).flat_map(|y| frames.iter().flat_map(move |f| f.0[y * f.1 * 4..(y + 1) * f.1 * 4].iter().copied())).collect();
            (img, w, h)
        };
        let (ar, ag, ab) = pure::palette::ACCENT;
        let accent = |f: &(Vec<u8>, usize, usize), x: f32, y: f32| {
            let p = &f.0[(((y * S) as usize) * f.1 + (x * S) as usize) * 4..][..3];
            p[0].abs_diff(ar) < 12 && p[1].abs_diff(ag) < 12 && p[2].abs_diff(ab) < 12
        };

        let round = [
            (62, false, Some("rondell")),
            (30, false, Some("rondell")),
            (40, true, Some("rondell")),
            (50, false, None),
            (100, false, Some("rondell")),
            (0, false, None),
        ];
        let frames: Vec<_> = round.iter().map(|&(level, muted, player)| shot(false, level, muted, player)).collect();
        // The ring starts at 12 o'clock and runs clockwise: 62 % reaches 3 and 6 o'clock, not 9
        let (cx, cy) = (M + VOL_CHIP + VOL_CHIP_GAP + VOL_KNOB / 2.0, M + VOL_KNOB / 2.0);
        assert!(
            accent(&frames[0], cx + 1.0, cy - 37.0) && accent(&frames[0], cx + 37.0, cy) && accent(&frames[0], cx, cy + 37.0),
            "62 %: the ring from the top round to the bottom"
        );
        assert!(!accent(&frames[0], cx - 37.0, cy), "62 %: not on the left");
        assert!(!accent(&frames[2], cx + 37.0, cy), "muted: the ring isn't the accent");
        assert!(accent(&frames[4], cx - 37.0, cy), "100 %: all the way round");
        let (img, w, h) = strip(frames);
        write_png(&out.join("volume-round.png"), &img, w, h);

        let bars = [
            (62, false, Some("rondell")),
            (30, false, Some("rondell")),
            (40, true, Some("rondell")),
            (50, false, None),
            (100, false, Some("rondell")),
            (3, false, None),
        ];
        let frames: Vec<_> = bars.iter().map(|&(level, muted, player)| shot(true, level, muted, player)).collect();
        let (bx, by) = (M + VOL_BAR.0 / 2.0, M);
        assert!(accent(&frames[0], bx, by + VOL_BAR.1 * 0.40) && !accent(&frames[0], bx, by + VOL_BAR.1 * 0.36), "62 %: filled from the bottom to 62 %");
        assert!(!accent(&frames[2], bx, by + VOL_BAR.1 - 50.0), "muted: no fill");
        let (img, w, h) = strip(frames);
        write_png(&out.join("volume-bar.png"), &img, w, h);

        // The brightness wheel's: the same looks with the sun (App::brightness), no player
        ui.set_icon_volume_x(icon("sun-light"));
        ui.set_icon_volume_1(icon("sun-light"));
        ui.set_icon_volume_2(icon("sun-light"));
        let frames: Vec<_> = [70, 25, 0].iter().map(|&level| shot(false, level, false, None)).collect();
        let (img, w, h) = strip(frames);
        write_png(&out.join("brightness-round.png"), &img, w, h);
        let frames: Vec<_> = [70, 25].iter().map(|&level| shot(true, level, false, None)).collect();
        let (img, w, h) = strip(frames);
        write_png(&out.join("brightness-bar.png"), &img, w, h);
    }

    // The song with the volume overlay, rendered offscreen as volume_shots (run it on its own: one Slint platform per
    // process). Run
    //   RONDELL_SHOTS=<dir> cargo test song_shots -- --ignored
    // for <dir>/song-<pill|card|tray>-<round|bar>.png, each a 3 x 2 grid: playing, muted, a long Cyrillic title,
    // no art (a CJK artist), nothing playing, and playing on the cursor's left; and the card volume look's states,
    // <dir>/media-level-<volume|track|track-noline|noart|muted|nothing>.png. The art is drawn here (stand-ins for
    // album covers) and cut by pure::song_art as core/media.rs cuts a session's.
    #[test]
    #[ignore]
    fn song_shots() {
        use slint::platform::{
            software_renderer::{MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType},
            Platform, WindowAdapter, WindowEvent,
        };
        use std::sync::atomic::{AtomicU64, Ordering};
        static MS: AtomicU64 = AtomicU64::new(0);
        struct Shots(Rc<MinimalSoftwareWindow>);
        impl Platform for Shots {
            fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
                Ok(self.0.clone())
            }
            fn duration_since_start(&self) -> Duration {
                Duration::from_millis(MS.load(Ordering::Relaxed))
            }
        }
        use pure::SongLook;
        let out = PathBuf::from(std::env::var("RONDELL_SHOTS").expect("RONDELL_SHOTS: where the PNGs go"));
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        slint::platform::set_platform(Box::new(Shots(window.clone()))).unwrap();
        const S: f32 = 2.0;
        window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: S });
        let ui = Overlay::new().unwrap();
        let icon = |name: &str| SharedString::from(icons::library(name).unwrap());
        ui.set_icon_volume_x(icon("sound-off"));
        ui.set_icon_volume_1(icon("sound-low"));
        ui.set_icon_volume_2(icon("sound-high"));
        let pngs = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets");
        const M: f32 = 20.0;
        // Stand-in covers, premultiplied RGBA, n px square: a sun on orange, a red disc on night blue, stripes on dusk
        let cover = |kind: u8, n: u32| -> Vec<u8> {
            let mut px = Vec::with_capacity((n * n * 4) as usize);
            for i in 0..n * n {
                let (x, y) = ((i % n) as f32 / n as f32, (i / n) as f32 / n as f32);
                let mix = |a: [f32; 3], b: [f32; 3], t: f32| [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t.clamp(0.0, 1.0));
                let c = match kind {
                    0 if (x - 0.32).hypot(y - 0.3) < 0.14 => [246.0, 207.0, 152.0],
                    0 => mix([242.0, 176.0, 122.0], [59.0, 29.0, 46.0], (x - 0.3).hypot(y - 0.3) * 1.4),
                    1 if (x - 0.62).hypot(y - 0.44) < 0.24 => [200.0, 55.0, 45.0],
                    1 => mix([38.0, 54.0, 74.0], [13.0, 15.0, 20.0], (x + y) / 2.0),
                    _ => {
                        let c = mix([43.0, 42.0, 61.0], [107.0, 90.0, 58.0], y);
                        if ((x * n as f32) as u32).is_multiple_of(9) {
                            c.map(|v| v + 20.0)
                        } else {
                            c
                        }
                    }
                };
                px.extend(c.map(|v| v.round() as u8));
                px.push(255);
            }
            px
        };
        struct State {
            level: i32,
            muted: bool,
            player: Option<&'static str>,
            song: Option<(&'static str, &'static str, f32, Option<u8>)>, // title, artist, progress (below 0: none), cover
            left: bool,
            track: bool, // play / pause or a track change
        }
        let states = [
            State { level: 62, muted: false, player: Some("rondell"), song: Some(("Instant Crush", "Daft Punk", 0.38, Some(0))), left: false, track: false },
            State {
                level: 40, muted: true, player: Some("rondell"), song: Some(("Группа крови", "Кино", 0.64, Some(1))), left: false, track: false
            },
            State {
                level: 48,
                muted: false,
                player: Some("rondell"),
                song: Some((
                    "Концерт для фортепиано с оркестром № 2 до минор, соч. 18: II. Adagio sostenuto",
                    "Сергей Рахманинов, Лондонский симфонический оркестр",
                    0.12,
                    Some(2),
                )),
                left: false,
                track: false,
            },
            State { level: 30, muted: false, player: Some("rondell"), song: Some(("First Love", "宇多田ヒカル", 0.71, None)), left: false, track: false },
            State { level: 50, muted: false, player: None, song: None, left: false, track: false },
            State { level: 62, muted: false, player: Some("rondell"), song: Some(("Instant Crush", "Daft Punk", 0.38, Some(0))), left: true, track: false },
        ];
        // The card volume look (media.volumeLook "card"): a volume change, a track change with and without the song's
        // position, no art, muted, nothing playing (the round)
        let level = [
            (
                "volume",
                State {
                    level: 62,
                    muted: false,
                    player: Some("rondell"),
                    song: Some(("Instant Crush", "Daft Punk", 0.38, Some(0))),
                    left: false,
                    track: false,
                },
            ),
            (
                "track",
                State {
                    level: 62, muted: false, player: Some("rondell"), song: Some(("Группа крови", "Кино", 0.19, Some(1))), left: false, track: true
                },
            ),
            (
                "track-noline",
                State {
                    level: 62, muted: false, player: Some("rondell"), song: Some(("Группа крови", "Кино", -1.0, Some(1))), left: false, track: true
                },
            ),
            (
                "noart",
                State {
                    level: 30, muted: false, player: Some("rondell"), song: Some(("First Love", "宇多田ヒカル", 0.71, None)), left: false, track: false
                },
            ),
            (
                "muted",
                State {
                    level: 40,
                    muted: true,
                    player: Some("rondell"),
                    song: Some(("Концерт для фортепиано с оркестром № 2", "Сергей Рахманинов", 0.12, Some(2))),
                    left: false,
                    track: false,
                },
            ),
            ("nothing", State { level: 50, muted: false, player: None, song: None, left: false, track: false }),
            (
                "track-pause",
                State { level: 62, muted: false, player: Some("rondell"), song: Some(("Instant Crush", "Daft Punk", 0.38, Some(0))), left: false, track: true },
            ),
            (
                "track-play",
                State {
                    level: 62, muted: false, player: Some("rondell"), song: Some(("Группа крови", "Кино", 0.19, Some(1))), left: false, track: true
                },
            ),
        ];
        let level_states: Vec<State> = level.into_iter().map(|(_, st)| st).collect();
        let level_names = ["volume", "track", "track-noline", "noart", "muted", "nothing", "track-pause", "track-play"];
        // play / pause took effect (Volume.played): the last two cards' glyphs
        let played = [None, None, None, None, None, None, Some(false), Some(true)];
        let tint = pure::Theme::default().glass(Surface::Pill, S).tint;
        for (look, look_name) in [(SongLook::Pill, "pill"), (SongLook::Card, "card"), (SongLook::Tray, "tray"), (SongLook::Card, "level")] {
            let card_look = look_name == "level";
            let states: &[State] = if card_look { &level_states } else { &states };
            for bar in if card_look { vec![false] } else { vec![false, true] } {
                // As App::volume lays it out, with the icon at the size core/media.rs makes it
                let lay = |st: &State| {
                    let song = st.song.map(|s| (look, s.3.is_some()));
                    let pill = look == SongLook::Pill && song.is_some();
                    let chip = !bar && st.player.is_some() && !pill;
                    let vol = if bar { VOL_BAR } else { (VOL_KNOB + if chip { VOL_CHIP + VOL_CHIP_GAP } else { 0.0 }, VOL_KNOB) };
                    (song, pill, chip, vol, pure::volume_parts(vol, bar, song, st.left))
                };
                let cell = states.iter().map(|st| lay(st).4.size).fold((0.0f32, 0.0f32), |a, b| (a.0.max(b.0), a.1.max(b.1)));
                let (w, h) = (((cell.0 + 2.0 * M) * S) as usize, ((cell.1 + 2.0 * M) * S) as usize);
                let mut frames = Vec::new();
                for (i, st) in states.iter().enumerate() {
                    let glyph = if card_look { played[i] } else { None };
                    ui.set_song_glyph(icon(if glyph == Some(true) { "play" } else { "pause" }));
                    ui.set_song_glyph_shown(glyph.is_some());
                    let (song, pill, chip, vol, parts) = lay(st);
                    let size = if look == SongLook::Card && song.is_some() {
                        32.0
                    } else if bar {
                        20.0
                    } else {
                        22.0
                    };
                    let img = st.player.and_then(|n| attach::icon(&pngs.join(format!("{n}.png")), (size * S) as u32));
                    let (x0, y0) = (M, M);
                    window.set_size(slint::PhysicalSize::new(w as u32, h as u32));
                    let mut glass: Vec<[f32; 5]> = Vec::new();
                    if let Some((vx, vy)) = parts.volume {
                        let (x, y) = (x0 + vx, y0 + vy);
                        ui.set_volume_x(x);
                        ui.set_volume_y(y);
                        if bar {
                            glass.push([x, y, x + vol.0, y + vol.1, vol.0 / 2.0]);
                        } else {
                            glass.push([x + vol.0 - VOL_KNOB, y, x + vol.0, y + VOL_KNOB, VOL_KNOB / 2.0]);
                            if chip {
                                let top = y + (VOL_KNOB - VOL_CHIP) / 2.0;
                                glass.push([x, top, x + VOL_CHIP, top + VOL_CHIP, VOL_CHIP / 2.0]);
                            }
                        }
                    }
                    ui.set_volume_bar(bar);
                    ui.set_volume_fresh(true);
                    ui.set_volume_level(st.level);
                    ui.set_volume_muted(st.muted);
                    ui.set_volume_has_icon(img.is_some());
                    ui.set_volume_icon(img.unwrap_or_default());
                    ui.set_volume_hidden(parts.volume.is_none());
                    ui.set_volume_no_chip(pill && !bar);
                    ui.set_song_shown(false); // made anew for each frame
                    if let (Some([sx, sy, sw, sh]), Some((title, artist, progress, art))) = (parts.song, st.song) {
                        glass.push([x0 + sx, y0 + sy, x0 + sx + sw, y0 + sy + sh, look.glass(art.is_some()).2]);
                        ui.set_song_x(x0 + sx);
                        ui.set_song_y(y0 + sy);
                        ui.set_song_look(if card_look { "card" } else { look_name }.into());
                        ui.set_song_left(st.left);
                        ui.set_song_title(title.into());
                        ui.set_song_artist(artist.into());
                        ui.set_song_progress(progress);
                        ui.set_song_track(st.track);
                        let (side, radius) = look.art();
                        let n = (side * S) as u32;
                        if let Some(kind) = art {
                            let (px, aw, ah) = pure::song_art(&cover(kind, n + 40), n + 40, n + 40, n, radius * S);
                            ui.set_song_art(slint::Image::from_rgba8_premultiplied(SharedPixelBuffer::clone_from_slice(&px, aw, ah)));
                        }
                        ui.set_song_has_art(art.is_some());
                        ui.set_song_open(true);
                        ui.set_song_shown(true);
                    }
                    ui.set_volume_shown(true);
                    ui.show().unwrap();
                    MS.fetch_add(2000, Ordering::Relaxed);
                    slint::platform::update_timers_and_animations();
                    let mut buf = vec![PremultipliedRgbaColor::default(); w * h];
                    window.request_redraw();
                    window.draw_if_needed(|r| {
                        r.render(&mut buf, w);
                    });
                    let mut rgba = Vec::with_capacity(w * h * 4);
                    for (i, px) in buf.iter().enumerate() {
                        let (x, y) = (((i % w) as f32 + 0.5) / S, ((i / w) as f32 + 0.5) / S);
                        let t = (x * S / w as f32 + y * S / h as f32) / 2.0;
                        let mut c = [58.0 * (1.0 - t) + 22.0 * t, 47.0 * (1.0 - t) + 36.0 * t, 74.0 * (1.0 - t) + 48.0 * t];
                        let cover = glass
                            .iter()
                            .map(|[l, t, r, b, rad]| {
                                let rad = rad.min((r - l) / 2.0).min((b - t) / 2.0);
                                let (cx, cy) = (x.clamp(l + rad, r - rad), y.clamp(t + rad, b - rad));
                                (0.5 - ((x - cx).hypot(y - cy) - rad) * S).clamp(0.0, 1.0)
                            })
                            .fold(0.0, f32::max);
                        let a = cover * tint[0] as f32 / 255.0;
                        for (k, v) in [tint[1], tint[2], tint[3]].into_iter().enumerate() {
                            c[k] = c[k] * (1.0 - a) + v as f32 * a;
                        }
                        let a = px.alpha as f32 / 255.0;
                        for (k, s) in [px.red, px.green, px.blue].into_iter().enumerate() {
                            c[k] = s as f32 + c[k] * (1.0 - a);
                        }
                        rgba.extend(c.iter().map(|v| v.round().clamp(0.0, 255.0) as u8));
                        rgba.push(255);
                    }
                    ui.hide().unwrap();
                    frames.push((rgba, parts));
                }
                let px = |f: &Vec<u8>, x: f32, y: f32| -> [u8; 3] {
                    let i = (((y * S) as usize) * w + (x * S) as usize) * 4;
                    [f[i], f[i + 1], f[i + 2]]
                };
                let (ar, ag, ab) = pure::palette::ACCENT;
                let accent = |p: [u8; 3]| p[0].abs_diff(ar) < 14 && p[1].abs_diff(ag) < 14 && p[2].abs_diff(ab) < 14;
                if card_look {
                    // The level's line on a volume change, the played share across the text column on a track change
                    let [sx, sy, _, _] = frames[0].1.song.unwrap();
                    for ((rgba, _), name) in frames.iter().zip(level_names) {
                        write_png(&out.join(format!("media-level-{name}.png")), rgba, w, h);
                    }
                    let (lx, px_, y) = (M + sx + 112.0 + 144.0 * 0.31, M + sx + 88.0 + 200.0 * 0.1, M + sy + 68.0);
                    assert!(accent(px(&frames[0].0, lx, y)), "level: the level line");
                    assert!(
                        accent(px(&frames[1].0, px_, y)) && !accent(px(&frames[1].0, lx + 144.0 * 0.4, y)),
                        "level: a track change's line is the played share"
                    );
                    // the glyph in the art's middle (its 16 px box from 36 in): play's triangle there, pause's left bar
                    let (gx, gy) = (M + sx + 44.0, M + sy + 44.0);
                    let bright = |p: [u8; 3]| p.iter().all(|&c| c > 200);
                    assert!(
                        bright(px(&frames[7].0, gx, gy)) && bright(px(&frames[6].0, gx - 2.7, gy)) && !bright(px(&frames[6].0, gx, gy)),
                        "level: play and pause glyphs over the art"
                    );
                    assert!(!bright(px(&frames[1].0, gx - 2.7, gy)), "level: no glyph after a track change");
                    assert!(!accent(px(&frames[2].0, px_, y)), "level: no position, no line");
                    assert!(!accent(px(&frames[4].0, lx, y)), "level: muted, not the accent");
                    assert!(frames[5].1.song.is_none() && frames[5].1.volume.is_some(), "level: nothing playing, the round");
                    continue;
                }
                // The played part of the line is the accent, muted it isn't; a card has the level's line instead
                let [sx, sy, _, sh] = frames[0].1.song.unwrap();
                let (x, y) = match look {
                    SongLook::Pill => (M + sx + 60.0 + 188.0 * 0.19, M + sy + 47.0),
                    SongLook::Card => (M + sx + 112.0 + 144.0 * 0.31, M + sy + 68.0),
                    SongLook::Tray => (M + sx + 12.0 + 160.0 * 0.19, M + sy + sh - 13.0),
                };
                assert!(accent(px(&frames[0].0, x, y)), "{look_name}/{bar}: the line is the accent where it has played");
                assert!(!accent(px(&frames[1].0, x, y)), "{look_name}/{bar}: muted, it isn't");
                assert!(frames[4].1.song.is_none(), "nothing playing: the volume alone");
                if look != SongLook::Card {
                    assert!(frames[5].1.song.unwrap()[0] < frames[5].1.volume.unwrap().0, "on the cursor's left the song is on the volume's left");
                }
                // Three across, two down
                let grid: Vec<u8> = (0..2)
                    .flat_map(|row| {
                        let frames = &frames;
                        (0..h).flat_map(move |y| (0..3).flat_map(move |col| frames[row * 3 + col].0[y * w * 4..(y + 1) * w * 4].iter().copied()))
                    })
                    .collect();
                write_png(&out.join(format!("song-{look_name}-{}.png", if bar { "bar" } else { "round" })), &grid, w * 3, h * 2);
            }
        }
    }

    // The status pill and the chat panel's header, rendered offscreen at 2x like font_shots over stand-in glass (the
    // default theme's pill / panel tint, the light panel's for the light header). Run
    //   RONDELL_SHOTS=<dir> cargo test status_shots -- --ignored
    // for <dir>/status.png (busy, busy with its ×, a message, a verdict, the ask, a 600-character message) and
    // header.png (dark, loading, light)
    #[test]
    #[ignore]
    fn status_shots() {
        use slint::platform::{
            software_renderer::{MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType},
            Platform, WindowAdapter, WindowEvent,
        };
        use std::sync::atomic::{AtomicU64, Ordering};
        static MS: AtomicU64 = AtomicU64::new(0);
        struct Shots(Rc<MinimalSoftwareWindow>);
        impl Platform for Shots {
            fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
                Ok(self.0.clone())
            }
            fn duration_since_start(&self) -> Duration {
                Duration::from_millis(MS.load(Ordering::Relaxed))
            }
        }
        let out = PathBuf::from(std::env::var("RONDELL_SHOTS").expect("RONDELL_SHOTS: where the PNGs go"));
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        slint::platform::set_platform(Box::new(Shots(window.clone()))).unwrap();
        const S: f32 = 2.0;
        window.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: S });
        // Slint's pixels over a gradient with rounded glass rects (logical px: left, top, width, height; corners at most
        // `radius`) in `tint`
        let compose = |buf: &[PremultipliedRgbaColor], w: usize, h: usize, shapes: &[(f32, f32, f32, f32)], radius: f32, tint: [u8; 4]| {
            let mut rgba = Vec::with_capacity(w * h * 4);
            for (i, px) in buf.iter().enumerate() {
                let (x, y) = (((i % w) as f32 + 0.5) / S, ((i / w) as f32 + 0.5) / S);
                let t = (x * S / w as f32 + y * S / h as f32) / 2.0;
                let mut c = [58.0 * (1.0 - t) + 22.0 * t, 47.0 * (1.0 - t) + 36.0 * t, 74.0 * (1.0 - t) + 48.0 * t];
                for &(l, tp, sw, sh) in shapes {
                    let rad = (sh / 2.0).min(radius);
                    let (cx, cy) = (x.clamp(l + rad, l + sw - rad), y.clamp(tp + rad, tp + sh - rad));
                    let a = (0.5 - ((x - cx).hypot(y - cy) - rad) * S).clamp(0.0, 1.0) * tint[0] as f32 / 255.0;
                    for (k, v) in [tint[1], tint[2], tint[3]].into_iter().enumerate() {
                        c[k] = c[k] * (1.0 - a) + v as f32 * a;
                    }
                }
                let a = px.alpha as f32 / 255.0;
                for (k, s) in [px.red, px.green, px.blue].into_iter().enumerate() {
                    c[k] = s as f32 + c[k] * (1.0 - a);
                }
                rgba.extend(c.iter().map(|v| v.round().clamp(0.0, 255.0) as u8));
                rgba.push(255);
            }
            rgba
        };
        let draw = |w: usize, h: usize| {
            MS.fetch_add(2000, Ordering::Relaxed);
            slint::platform::update_timers_and_animations();
            let mut buf = vec![PremultipliedRgbaColor::default(); w * h];
            window.request_redraw();
            window.draw_if_needed(|r| {
                r.render(&mut buf, w);
            });
            buf
        };

        let ui = Overlay::new().unwrap();
        let (lw, lh) = (BAR_W + 40.0, 400.0f32);
        let (w, h) = ((lw * S) as usize, (lh * S) as usize);
        window.set_size(slint::PhysicalSize::new(w as u32, h as u32));
        ui.show().unwrap();
        // (text, busy, verdict, pct, tone, ask, stop), one under the other, sized as show_status_text sizes them (the
        // work area wider than the bar)
        let long = "Every word of this message should stay on the screen. ".repeat(11);
        let states = [
            ("Translating…", true, "", "", "", false, false),
            ("Translating…", true, "", "", "", false, true),
            ("Copied", false, "", "", "", false, false),
            ("", false, "Yes", "92 %", "yes", false, false),
            ("Send 2 files?", false, "", "", "", true, false),
            (long.trim_end(), false, "", "", "", false, false),
        ];
        let mut shapes = Vec::new();
        let mut bufs = Vec::new();
        let mut y = 16.0;
        for (i, &(text, busy, verdict, pct, tone, ask, stop)) in states.iter().enumerate() {
            ui.set_status_text(text.into());
            ui.set_status_busy(busy);
            ui.set_status_verdict(verdict.into());
            ui.set_status_pct(pct.into());
            ui.set_status_tone(tone.into());
            ui.set_status_ask(ask);
            ui.set_status_stop(stop);
            draw(w, h); // the measures follow the text
            let text_w = if text.is_empty() { 0.0 } else { ui.get_status_text_width() };
            let verdict_w = if verdict.is_empty() { 0.0 } else { ui.get_status_verdict_width() + 36.0 };
            let rest = 32.0
                + verdict_w
                + if ask {
                    ASK_W
                } else if stop {
                    STOP_W
                } else {
                    0.0
                }
                + if busy { 36.0 } else { 0.0 };
            ui.set_status_wrap_w(BAR_W - rest);
            let line_h = ui.get_status_line_h();
            let (sw, lines) = pure::status_box(text_w, rest, BAR_W, line_h, ui.get_status_wrap_h());
            ui.set_status_lines(lines as i32);
            let sh = PILL_H + line_h * lines.saturating_sub(1) as f32;
            let x = 20.0;
            ui.set_status_x(x);
            ui.set_status_y(y);
            ui.set_status_w(sw);
            ui.set_status_h(sh);
            ui.set_status_shown(true);
            shapes.push((x, y, sw, sh));
            bufs.push((draw(w, h), y, sh));
            let frame = &bufs[i].0;
            let ink = |x: f32, y: f32| frame[(y * S) as usize * w + (x * S) as usize].alpha > 100;
            // the × in its 28 px box 6 px from the right edge: its glyph's crossing at the box's centre
            assert!(!stop || ink(x + sw - 20.0, y + 20.0), "{text:?}: the ×");
            // 600 characters: the bar's width, 4 lines, nothing drawn under the 4th (the rest elided)
            if text.len() > 500 {
                assert_eq!((sw, lines), (BAR_W, pure::STATUS_LINES), "the long message wraps at the bar's width");
                assert!((0..(sw as usize)).any(|dx| ink(x + dx as f32, y + sh / 2.0 + line_h * 1.5)), "its 4th line");
                assert!(!(0..(sw as usize)).any(|dx| ink(x + dx as f32, y + sh - 3.0)), "no 5th line");
            }
            y += sh + 12.0;
        }
        ui.hide().unwrap();
        // Each state's band from its own frame
        let mut buf = vec![PremultipliedRgbaColor::default(); w * h];
        for (frame, y, sh) in &bufs {
            let (top, bottom) = (((y - 6.0) * S) as usize, ((y + sh + 6.0) * S) as usize);
            buf[top * w..bottom.min(h) * w].copy_from_slice(&frame[top * w..bottom.min(h) * w]);
        }
        let tint = pure::Theme::default().glass(Surface::Pill, S).tint;
        write_png(&out.join("status.png"), &compose(&buf, w, h, &shapes, PILL_H / 2.0, tint), w, h);

        // The header: dark at rest, dark while the page loads, light (each over its panel tint)
        let header = crate::PanelHeader::new().unwrap();
        let (hw, hh) = ((420.0 * S) as usize, (56.0 * S) as usize);
        window.set_size(slint::PhysicalSize::new(hw as u32, hh as u32));
        header.set_text("Quick Search · Объяснить".into());
        header.set_shown(true);
        header.show().unwrap();
        let mut rgba = Vec::new();
        for (loading, light) in [(false, false), (true, false), (false, true)] {
            header.set_loading(loading);
            header.set_secs(if loading { "3 s" } else { "" }.into());
            header.set_light(light);
            let tint = pure::Theme::default().glass(if light { Surface::LightPanel } else { Surface::Panel }, S).tint;
            let tint = [255, tint[1], tint[2], tint[3]];
            rgba.extend(compose(&draw(hw, hh), hw, hh, &[(0.0, 0.0, 420.0, 56.0)], PANEL_RADIUS, tint));
        }
        header.hide().unwrap();
        write_png(&out.join("header.png"), &rgba, hw, hh * 3);
    }

    // The bar's mic in each state, driven through BarMic and paint_mic as
    // voice input's ops would, rendered offscreen at 2x like status_shots over stand-in glass, each row labelled; then
    // its right-click menu. Run
    //   RONDELL_SHOTS=<dir> cargo test voice_bar_shots -- --ignored
    // for <dir>/voice-bar-states.png and voice-bar-menu.png
    #[test]
    #[ignore]
    fn voice_bar_shots() {
        use slint::platform::{
            software_renderer::{MinimalSoftwareWindow, PremultipliedRgbaColor, RepaintBufferType},
            Platform, WindowAdapter, WindowEvent,
        };
        use std::sync::atomic::{AtomicU64, Ordering};
        use voice::{BarMic, MicIn};
        slint::slint! {
            export component ShotLabel inherits Window {
                in property <string> text;
                in property <color> ink;
                in property <length> top; // the bar's first line
                background: transparent;
                default-font-family: "Geist";
                Text {
                    x: 48px;
                    y: root.top;
                    width: 196px;
                    height: 40px;
                    text: root.text;
                    color: root.ink;
                    font-size: 13px;
                    font-weight: 600;
                    horizontal-alignment: right;
                    vertical-alignment: center;
                }
            }
        }
        static MS: AtomicU64 = AtomicU64::new(0);
        // A window each: the bar's and the labels'
        struct Shots(RefCell<VecDeque<Rc<MinimalSoftwareWindow>>>);
        impl Platform for Shots {
            fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
                Ok(self.0.borrow_mut().pop_front().expect("a window for each component"))
            }
            fn duration_since_start(&self) -> Duration {
                Duration::from_millis(MS.load(Ordering::Relaxed))
            }
        }
        let out = PathBuf::from(std::env::var("RONDELL_SHOTS").expect("RONDELL_SHOTS: where the PNGs go"));
        let (bar_win, label_win) = (MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer), MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer));
        slint::platform::set_platform(Box::new(Shots(RefCell::new(VecDeque::from([bar_win.clone(), label_win.clone()]))))).unwrap();
        const S: f32 = 2.0;
        for win in [&bar_win, &label_win] {
            win.dispatch_event(WindowEvent::ScaleFactorChanged { scale_factor: S });
        }
        let draw = |window: &MinimalSoftwareWindow, w: usize, h: usize| {
            window.set_size(slint::PhysicalSize::new(w as u32, h as u32));
            // Past every fade; the caret's blink toggles once a step, so two keep it shown
            for ms in [2000, 1000] {
                MS.fetch_add(ms, Ordering::Relaxed);
                slint::platform::update_timers_and_animations();
            }
            let mut buf = vec![PremultipliedRgbaColor::default(); w * h];
            window.request_redraw();
            window.draw_if_needed(|r| {
                r.render(&mut buf, w);
            });
            buf
        };
        // Slint's pixels (each layer in turn) over a gradient with the bar's glass (logical: left, top, width, height)
        let tint = pure::Theme::default().glass(Surface::Panel, S).tint;
        let compose = |layers: &[&[PremultipliedRgbaColor]], w: usize, h: usize, shapes: &[(f32, f32, f32, f32)]| {
            let mut rgba = Vec::with_capacity(w * h * 4);
            for i in 0..w * h {
                let (x, y) = (((i % w) as f32 + 0.5) / S, ((i / w) as f32 + 0.5) / S);
                let t = (x * S / w as f32 + y * S / h as f32) / 2.0;
                let mut c = [58.0 * (1.0 - t) + 22.0 * t, 47.0 * (1.0 - t) + 36.0 * t, 74.0 * (1.0 - t) + 48.0 * t];
                for &(l, tp, sw, sh) in shapes {
                    let rad = (sh / 2.0).min(BAR_H / 2.0);
                    let (cx, cy) = (x.clamp(l + rad, l + sw - rad), y.clamp(tp + rad, tp + sh - rad));
                    let a = (0.5 - ((x - cx).hypot(y - cy) - rad) * S).clamp(0.0, 1.0) * tint[0] as f32 / 255.0;
                    for (k, v) in [tint[1], tint[2], tint[3]].into_iter().enumerate() {
                        c[k] = c[k] * (1.0 - a) + v as f32 * a;
                    }
                }
                for layer in layers {
                    let px = layer[i];
                    let a = px.alpha as f32 / 255.0;
                    for (k, s) in [px.red, px.green, px.blue].into_iter().enumerate() {
                        c[k] = s as f32 + c[k] * (1.0 - a);
                    }
                }
                rgba.extend(c.iter().map(|v| v.round().clamp(0.0, 255.0) as u8));
                rgba.push(255);
            }
            rgba
        };
        let ui = Overlay::new().unwrap();
        let icon = |name: &str| SharedString::from(icons::library(name).unwrap());
        ui.set_icon_mic(icon("microphone"));
        ui.set_icon_mic_off(icon("microphone-mute"));
        ui.set_icon_mic_warn(icon("microphone-warning"));
        ui.set_icon_check(icon("check"));
        let label = ShotLabel::new().unwrap();
        label.set_ink(look::t2());
        // A row: the label in a 196 px column, 24 px, the bar
        const LABEL_W: f32 = 196.0;
        const BAR_X: f32 = 48.0 + LABEL_W + 24.0;
        const PAD: f32 = 22.0;
        let lw = BAR_X + BAR_W + 48.0;
        let w = (lw * S) as usize;
        // A speaking wave: deterministic levels (RMS), loud and soft
        let speak = |m: &mut BarMic, seed: u32| {
            let mut s = seed;
            for i in 0..voice::WAVE_BARS {
                s = (s * 9301 + 49297) % 233280;
                let env = 0.35 + 0.65 * ((i as f32 / 3.1 + seed as f32).sin()).abs();
                m.heard(&json!({"op": "voiceLevel", "v": 0.02 + 0.5 * env * (s as f32 / 233280.0)}));
            }
        };
        let say = |m: &mut BarMic, op: &str, text: &str| m.heard(&json!({"op": op, "text": text}));
        // (label, text, the mic as the ops left it)
        let mut states: Vec<(&str, String, BarMic)> = Vec::new();
        // The main button and the quiet mic each row must show
        let expect = [
            ("mic", ""),
            ("stop", ""),
            ("stop", ""),
            ("stop", ""),
            ("stop", ""),
            ("stop", ""),
            ("stop", ""),
            ("send", "mic"),
            ("warn", ""),
            ("blocked", ""),
            ("mic", ""),
            ("stop", ""),
        ];
        let listening = |ready: bool| {
            let mut m = BarMic::default();
            m.act(MicIn::Click, false);
            if ready {
                m.heard(&json!({"op": "voiceReady"}));
            }
            m
        };
        states.push(("Idle", String::new(), BarMic::default()));
        let mut m = listening(true);
        speak(&mut m, 3);
        states.push(("Listening, speaking", String::new(), m));
        let mut m = listening(true);
        for _ in 0..voice::WAVE_BARS {
            m.heard(&json!({"op": "voiceLevel", "v": 0.002}));
        }
        states.push(("Listening, silent", String::new(), m));
        let mut m = listening(true);
        speak(&mut m, 5);
        say(&mut m, "voicePartial", "в Казани в субботу");
        states.push(("Partial words", "Какая погода будет".into(), m));
        let mut m = listening(true);
        speak(&mut m, 5);
        say(&mut m, "voicePartial", "Какая погода будет в Казани");
        let words = say(&mut m, "voiceFinal", "Какая погода будет в Казани в субботу?").unwrap();
        states.push(("Committed", voice::insert_at("", 0, &words).0, m));
        let mut m = listening(false);
        speak(&mut m, 7);
        states.push(("Loading, recording", String::new(), m));
        let mut m = listening(true);
        speak(&mut m, 5);
        say(&mut m, "voicePartial", "金曜日までに");
        m.heard(&json!({"op": "voiceBehind", "v": true}));
        say(&mut m, "voicePartial", "金曜日までに送ってください");
        states.push(("Catching up", "来週の会議の資料を".into(), m));
        let mut m = listening(true);
        m.act(MicIn::Click, false);
        states.push(("Stopped", "Summarize the notes from Friday’s call".into(), m));
        for (name, code) in [("Not enough memory", "no-memory"), ("Mic blocked", "mic-blocked"), ("No microphone", "no-mic")] {
            let mut m = listening(false);
            m.heard(&json!({"op": "voiceError", "code": code}));
            states.push((name, String::new(), m));
        }
        let mut m = listening(true);
        speak(&mut m, 9);
        say(&mut m, "voicePartial", "and send the summary to everyone who joined before Monday morning");
        states.push(("Long words, wrapped", "Summarize the notes from Friday’s call with the design team, list the open questions".into(), m));

        ui.set_prompt_x(BAR_X);
        ui.set_hint("Ask anything".into());
        ui.set_attach_shown(true);
        ui.set_prompt_shown(true);
        ui.show().unwrap();
        label.show().unwrap();
        bar_win.dispatch_event(WindowEvent::WindowActiveChanged(true));
        let mut sheet = Vec::new();
        let mut sheet_h = 0;
        let mut waves = Vec::new();
        assert_eq!(states.len(), expect.len());
        for ((name, text, mic), (main, quiet)) in states.iter().zip(expect) {
            ui.set_prompt_text(text.as_str().into());
            ui.invoke_focus_prompt();
            ui.invoke_set_prompt_caret(text.len() as i32);
            paint_mic(&ui, mic, true, true);
            // The bar's height as fit_bar sets it, then drawn
            ui.set_prompt_w(BAR_W);
            ui.set_prompt_h(BAR_H);
            ui.set_prompt_y(PAD / 2.0);
            let bar_h = (ui.get_prompt_text_height() + 20.0).max(BAR_H);
            ui.set_prompt_h(bar_h);
            paint_mic(&ui, mic, true, true);
            let h = ((bar_h + PAD) * S) as usize;
            let bar = draw(&bar_win, w, h);
            label.set_text((*name).into());
            label.set_top(PAD / 2.0);
            let words = draw(&label_win, w, h);
            let img = compose(&[&bar, &words], w, h, &[(BAR_X, PAD / 2.0, BAR_W, bar_h)]);
            assert_eq!((ui.get_mic_main().as_str(), ui.get_mic_quiet().as_str()), (main, quiet), "{name}");
            // The wave runs left of the paperclip (118 px, 82 px from the bar's right end): bars reach 6 px over its
            // middle line while speaking, never in silence
            let bright = (0..118)
                .map(|i| BAR_X + BAR_W - 200.0 + i as f32 + 0.5)
                .filter(|&x| img[(((PAD / 2.0 + BAR_H / 2.0 - 6.0) * S) as usize * w + (x * S) as usize) * 4] > 0x70)
                .count();
            waves.push((*name, bright));
            sheet.extend(img);
            sheet_h += h;
        }
        write_png(&out.join("voice-bar-states.png"), &sheet, w, sheet_h);
        for (name, bright) in waves {
            match name {
                "Listening, speaking" => assert!(bright > 10, "the wave shows the speech: {bright}"),
                "Listening, silent" | "Idle" => assert_eq!(bright, 0, "{name}: flat"),
                _ => {}
            }
        }

        // The menu under an idle bar: Default picked, the microphones, Hold to record off
        let devices = json!({"device": "default", "devices": [
            {"id": "a", "name": "Microphone (Realtek(R) Audio)"}, {"id": "b", "name": "Headset (USB Audio)"}, {"id": "c", "name": "マイク (USB Camera)"}]});
        let rows = voice::mic_rows(&devices);
        let menu_h = 2.0 * MENU_PAD + MENU_ROW * (rows.len() + 1) as f32 + MENU_LINE;
        ui.set_menu_rows(ModelRc::new(VecModel::from(rows.into_iter().map(|(_, name, picked)| MicRow { name: name.into(), picked }).collect::<Vec<_>>())));
        ui.set_menu_hold(false);
        ui.set_prompt_text("".into());
        paint_mic(&ui, &BarMic::default(), true, true);
        ui.set_prompt_y(PAD);
        ui.set_prompt_h(BAR_H);
        ui.set_menu_x(BAR_X + BAR_W - MENU_W);
        ui.set_menu_y(PAD + BAR_H + MENU_GAP);
        ui.set_menu_shown(true);
        let h = ((PAD + BAR_H + MENU_GAP + menu_h + PAD) * S) as usize;
        let bar = draw(&bar_win, w, h);
        label.set_text("Mic menu".into());
        label.set_top(PAD);
        let words = draw(&label_win, w, h);
        // The popup is opaque: its fill is the pop token, not the desktop
        let img = compose(&[&bar, &words], w, h, &[(BAR_X, PAD, BAR_W, BAR_H)]);
        let at = |x: f32, y: f32| img[(((y * S) as usize) * w + (x * S) as usize) * 4..][..3].to_vec();
        assert_eq!(at(BAR_X + BAR_W - 20.0, PAD + BAR_H + MENU_GAP + menu_h - 3.0), [0x23, 0x23, 0x23], "the menu's fill");
        write_png(&out.join("voice-bar-menu.png"), &img, w, h);
    }

    // RGBA8 as a PNG (zlib from miniz_oxide, the CRC by hand)
    fn write_png(path: &std::path::Path, rgba: &[u8], w: usize, h: usize) {
        let crc = |bytes: &[u8]| {
            let mut c = 0xFFFF_FFFFu32;
            for &b in bytes {
                c ^= b as u32;
                for _ in 0..8 {
                    c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
                }
            }
            !c
        };
        let mut raw = Vec::with_capacity((w * 4 + 1) * h);
        for row in rgba.chunks(w * 4) {
            raw.push(0);
            raw.extend_from_slice(row);
        }
        let mut png = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        let mut chunk = |kind: &[u8], data: &[u8]| {
            let body: Vec<u8> = kind.iter().chain(data).copied().collect();
            png.extend((data.len() as u32).to_be_bytes());
            png.extend(&body);
            png.extend(crc(&body).to_be_bytes());
        };
        let mut ihdr = Vec::new();
        ihdr.extend((w as u32).to_be_bytes());
        ihdr.extend((h as u32).to_be_bytes());
        ihdr.extend([8, 6, 0, 0, 0]);
        chunk(b"IHDR", &ihdr);
        chunk(b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&raw, 8));
        chunk(b"IEND", &[]);
        std::fs::write(path, png).unwrap();
    }
}
