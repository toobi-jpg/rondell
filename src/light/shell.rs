// The light build's windows: a Slint component in a Win32 window of its own, with the methods panel::Panel has for a
// WebView2 page. A `window` has a title bar and a place in the taskbar (Settings); a `panel` is see-through and lies over
// a glass shape of comp.rs (the chat panel, a note, the clipboard panel).
//
// Slint makes the window a turn of the event loop after show(), so what is asked before that is kept and done then. A
// component that is done with is dropped, never hidden for later: a closed window costs nothing (and T48).
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::{
    winit_030::{
        winit::{
            platform::windows::{IconExtWindows, WindowExtWindows},
            window::Icon,
        },
        WinitWindowAccessor,
    },
    ComponentHandle, Global, PhysicalPosition, PhysicalSize, Timer, TimerMode,
};
use windows::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Dwm::{DwmSetWindowAttribute, DWMWINDOWATTRIBUTE},
    UI::WindowsAndMessaging::{GetForegroundWindow, WS_EX_TOOLWINDOW},
};

use crate::{app::let_go_foreground, look, win, Base, Ink, Type};

// Far off every monitor: where a window lies until it's placed, so that no empty frame flashes up
const AWAY: i32 = -32000;

#[derive(Default)]
struct State {
    hwnd: Cell<isize>,
    owner: Cell<isize>,
    framed: Cell<bool>,
    rect: Cell<Option<RECT>>,
    shown: Cell<bool>,
    focus: Cell<bool>,
    placed: Cell<bool>,
    back: Cell<isize>, // the window that had the keyboard before this one took it
    ready: RefCell<Vec<Box<dyn FnOnce(HWND)>>>,
}

impl State {
    fn hwnd(&self) -> HWND {
        HWND(self.hwnd.get() as _)
    }

    // Puts the window as asked, once there is one
    fn apply(&self) {
        let h = self.hwnd();
        if h.is_invalid() {
            return;
        }
        if let Some(r) = self.rect.get() {
            if self.framed.get() {
                win::move_to(h, &r);
            } else if self.placed.replace(true) {
                win::move_to(h, &r); // shown already: a resize keeps its place under a ring opened over it
            } else {
                win::place_slint(h, &r);
            }
        }
        if self.framed.get() {
            win::show(h, self.shown.get());
        } else if self.shown.get() {
            win::set_round_region(h, (0, 0), None);
        } else {
            win::set_region(h, &[]);
            self.placed.set(false);
        }
        if self.shown.get() && self.focus.take() {
            self.back.set(unsafe { GetForegroundWindow() }.0 as isize);
            win::activate(h);
        }
    }
}

pub struct Shell<C: ComponentHandle + 'static> {
    ui: C,
    state: Rc<State>,
    _find: Rc<Timer>,
}

impl<C> Shell<C>
where
    C: ComponentHandle + 'static,
    for<'a> Ink<'a>: Global<'a, C>,
    for<'a> Type<'a>: Global<'a, C>,
    for<'a> Base<'a>: Global<'a, C>,
{
    // `size` and `min` are logical. Centred on the monitor the cursor is on, and shown at once
    pub fn window(ui: C, title: &str, size: (f32, f32), min: (f32, f32)) -> Self {
        let (work, scale) = win::cursor_monitor();
        let scale = scale * look::zoom();
        let (ww, wh) = (work.right - work.left, work.bottom - work.top);
        let (w, h) = (((size.0 * scale) as i32).min(ww - 40), ((size.1 * scale) as i32).min(wh - 40));
        let (x, y) = (work.left + (ww - w) / 2, work.top + (wh - h) / 2);
        let state = Rc::new(State { framed: Cell::new(true), shown: Cell::new(true), focus: Cell::new(true), ..Default::default() });
        let title = title.to_string();
        let min = ((min.0 * scale) as u32, (min.1 * scale) as u32);
        Self::new(ui, state, (x, y), (w, h), move |ui, h| {
            ui.window().with_winit_window(|w| {
                w.set_title(&title);
                w.set_skip_taskbar(false);
                w.set_min_inner_size(Some(slint::winit_030::winit::dpi::PhysicalSize::new(min.0, min.1)));
                if let Ok(icon) = Icon::from_resource(1, None) {
                    w.set_window_icon(Some(icon.clone()));
                    w.set_taskbar_icon(Some(icon));
                }
            });
            caption(h);
        })
    }

    // `owner`: the glass layer's window, which this one stays above
    pub fn panel(ui: C, owner: HWND) -> Self {
        let state = Rc::new(State { owner: Cell::new(owner.0 as isize), ..Default::default() });
        let own = state.clone();
        Self::new(ui, state, (AWAY, AWAY), (320, 200), move |_, h| {
            win::set_ex_style(h, WS_EX_TOOLWINDOW, Default::default());
            win::transparent_accent(h);
            win::plain_frame(h);
            win::set_owner(h, HWND(own.owner.get() as _));
        })
    }

    fn new(ui: C, state: Rc<State>, at: (i32, i32), size: (i32, i32), dress: impl FnOnce(&C, HWND) + 'static) -> Self {
        paint(&ui, state.framed.get());
        ui.window().set_position(PhysicalPosition::new(at.0, at.1));
        ui.window().set_size(PhysicalSize::new(size.0 as u32, size.1 as u32));
        if let Err(e) = ui.show() {
            crate::log(&format!("window: show: {e}"));
        }
        let find = Rc::new(Timer::default());
        let (weak, st, me) = (ui.as_weak(), state.clone(), Rc::downgrade(&find));
        let mut dress = Some(dress);
        let mut tries = 0;
        find.start(TimerMode::Repeated, Duration::from_millis(4), move || {
            tries += 1;
            let found = weak.upgrade().and_then(|ui| hwnd_of(ui.window()).map(|h| (ui, h)));
            if let Some((ui, h)) = found {
                st.hwnd.set(h.0 as isize);
                if let Some(f) = dress.take() {
                    f(&ui, h);
                }
                st.apply();
                for f in st.ready.take() {
                    f(h);
                }
            } else if tries < 500 {
                return;
            } else {
                crate::log("window: Slint made none");
            }
            if let Some(t) = me.upgrade() {
                t.stop();
            }
        });
        Self { ui, state, _find: find }
    }

    pub fn ui(&self) -> &C {
        &self.ui
    }

    pub fn hwnd(&self) -> HWND {
        self.state.hwnd()
    }

    // Now, or once the window is made
    pub fn when_ready(&self, f: impl FnOnce(HWND) + 'static) {
        if self.hwnd().is_invalid() {
            self.state.ready.borrow_mut().push(Box::new(f));
        } else {
            f(self.hwnd());
        }
    }

    // The X or Alt+F4. The window itself stays until the Shell is dropped
    pub fn on_close(&self, f: impl Fn() + 'static) {
        self.ui.window().on_close_requested(move || {
            f();
            slint::CloseRequestResponse::KeepWindowShown
        });
    }

    pub fn place(&self, r: RECT) {
        self.state.rect.set(Some(r));
        self.state.apply();
    }

    pub fn show(&self, on: bool) {
        self.state.shown.set(on);
        self.state.apply();
        if !on && !self.hwnd().is_invalid() {
            let_go_foreground(self.hwnd(), HWND(self.state.back.get() as _));
        }
    }

    pub fn focus(&self) {
        self.state.focus.set(true);
        self.state.apply();
    }

    pub fn focused(&self) -> bool {
        let h = self.hwnd();
        !h.is_invalid() && unsafe { GetForegroundWindow() } == h
    }

    // A window that was minimized or lies behind others comes to the front
    pub fn raise(&self) {
        self.ui.window().with_winit_window(|w| w.set_minimized(false));
        self.focus();
    }

    // The colours, font and text size of RustyFiles' look or of our own, again
    pub fn relook(&self) {
        paint(&self.ui, self.state.framed.get());
        if self.state.framed.get() && !self.hwnd().is_invalid() {
            caption(self.hwnd());
        }
    }
}

impl<C: ComponentHandle + 'static> Drop for Shell<C> {
    fn drop(&mut self) {
        let h = self.state.hwnd();
        if !h.is_invalid() {
            let_go_foreground(h, HWND(self.state.back.get() as _));
        }
        let _ = self.ui.hide();
    }
}

fn paint<C>(ui: &C, framed: bool)
where
    C: ComponentHandle,
    for<'a> Ink<'a>: Global<'a, C>,
    for<'a> Type<'a>: Global<'a, C>,
    for<'a> Base<'a>: Global<'a, C>,
{
    look::paint(ui);
    let base = ui.global::<Base>();
    let light = look::is_light();
    // A panel's ground is the glass under it
    base.set_window(if framed { look::window_color() } else { slint::Color::from_argb_u8(0, 0, 0, 0) });
    let shade = |on_dark: u8, on_light: u8| {
        let (a, c) = if light { (on_light, 0) } else { (on_dark, 255) };
        slint::Color::from_argb_u8(a, c, c, c)
    };
    base.set_side(slint::Color::from_argb_u8(if light { 10 } else { 38 }, 0, 0, 0));
    base.set_card(shade(10, 10));
    base.set_hair(shade(20, 20));
}

// The title bar in the window's own colour (Windows 11; 10 takes only its dark mode)
fn caption(h: HWND) {
    let dark = u32::from(!look::is_light());
    let c = look::window_color();
    let bgr = c.red() as u32 | (c.green() as u32) << 8 | (c.blue() as u32) << 16;
    unsafe {
        let _ = DwmSetWindowAttribute(h, DWMWINDOWATTRIBUTE(20), &dark as *const u32 as _, 4);
        let _ = DwmSetWindowAttribute(h, DWMWINDOWATTRIBUTE(35), &bgr as *const u32 as _, 4);
    }
}

fn hwnd_of(window: &slint::Window) -> Option<HWND> {
    let handle = window.window_handle();
    match handle.window_handle().ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(HWND(h.hwnd.get() as _)),
        _ => None,
    }
}
