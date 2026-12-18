//! The widget as a whole: polls what the hooks wrote, decides what every window shows, and acts on
//! the mouse. The order of work in a tick is the original's (src/OverlayWindow.xaml.cs).

use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use status_core::sessions::{self, SessionStore};
use status_core::settings::{Settings, Style};
use status_core::state::{Session, StateStore};
use status_core::transitions::{self, Event, EventKind, Transitions};
use status_core::ui::{self, AMBER, BLUE};
use status_core::usage::{Limits, Updater, UsageFile, UsageStore};
use status_locale::Locale;
use windows::Win32::Foundation::HWND;
use windows::core::Result;

use crate::gfx::{CRAB_FRAMES, Icon, Painter, SPARK_FRAMES};
use crate::layer::{self, Input};
use crate::logic::{self, Lifecycle, Monitor, Verb};
use crate::menu::{self, Command, Item};
use crate::opener::Opener;
use crate::panel::{Panel, View};
use crate::pill::{Pill, Scene, Zone};
use crate::tip::Tip;
use crate::toast::{self, Toasts};
use crate::{log, os, sound};

// Timers of the first pill's window.
const POLL: usize = 2;
const ANIMATE: usize = 3;
const USAGE: usize = 4;
// Timers of each pill's window.
const PANEL: usize = 5;
const TIP: usize = 6;

const NOTICE: Duration = Duration::from_millis(2500);

/// A corner to open the menu at, and its items.
type MenuRequest = ((i32, i32), Vec<Item>);

pub struct App {
    data: PathBuf,
    painter: Painter,
    settings: Settings,
    locale: Locale,
    started: Instant,
    sessions: SessionStore,
    state: StateStore,
    usage: UsageStore,
    updater: Updater,
    /// Claude Code's credentials file, read only for an online fetch.
    #[cfg(feature = "online")]
    credentials: PathBuf,
    /// The reply of the online fetch under way.
    #[cfg(feature = "online")]
    fetching: Option<std::sync::mpsc::Receiver<status_core::usage::Reply>>,
    transitions: Transitions,
    lifecycle: Lifecycle,
    opener: Opener,
    verb: Verb,

    /// As of the last tick.
    now: Vec<Session>,
    focus: Option<String>,
    monitors: Vec<Monitor>,
    shown: Shown,
    /// The limits on the bars; None while they are hidden.
    limits: Option<Limits>,
    tip: String,
    /// A brief message in place of the label.
    notice: Option<(&'static str, Instant)>,
    frame: usize,
    /// The animation timer's interval while it runs.
    interval: Option<u32>,

    pills: Vec<Pill>,
    toasts: Toasts,
    menu_open: bool,
}

/// What the focused session puts on the pill.
#[derive(Default)]
struct Shown {
    label: String,
    /// A dot instead of the style's own icon.
    dot: Option<u32>,
    working: bool,
    /// Start of the turn, or 0 when no timer shows.
    started_at: f64,
    pulsing: bool,
}

impl App {
    pub fn new(home: PathBuf, data: PathBuf) -> Result<Self> {
        let locale = Locale::user();
        let usage_file = UsageFile::new(&data, locale.decimal_point());
        Ok(Self {
            painter: Painter::new()?,
            settings: Settings::load(&data),
            started: Instant::now(),
            sessions: SessionStore::new(&data),
            state: StateStore::new(&data),
            usage: UsageStore::new(&data),
            updater: Updater::new(&home, usage_file),
            #[cfg(feature = "online")]
            credentials: home.join(".claude").join(".credentials.json"),
            #[cfg(feature = "online")]
            fetching: None,
            transitions: Transitions::default(),
            lifecycle: Lifecycle::default(),
            opener: Opener::new(),
            verb: Verb::default(),
            now: Vec::new(),
            focus: None,
            monitors: Vec::new(),
            shown: Shown::default(),
            limits: None,
            tip: String::new(),
            notice: None,
            frame: 0,
            interval: None,
            pills: Vec::new(),
            toasts: Toasts::default(),
            menu_open: false,
            locale,
            data,
        })
    }

    pub fn start(&mut self) {
        self.rebuild();
        self.update_usage_file();
    }

    /// Make a window for every chosen monitor.
    fn rebuild(&mut self) {
        self.monitors = os::monitors();
        let mut devices = logic::chosen(&self.settings.monitors, &self.monitors);
        if devices.is_empty() {
            devices.push(String::new()); // no monitor now: it goes to the first one that appears
        }
        self.toasts.list.clear();
        self.pills.clear();
        self.interval = None;
        for device in devices {
            self.pills.extend(logged(Pill::new(device)));
        }
        if let Some(first) = self.pills.first() {
            first.layer.set_timer(POLL, 400);
            first.layer.set_timer(USAGE, 15_000);
        }
        self.tick();
    }

    fn update_usage_file(&mut self) {
        #[cfg(not(feature = "online"))]
        let lines = self.updater.tick();
        #[cfg(feature = "online")]
        let lines = {
            let (s, now) = (&self.settings, unix_now());
            let state = self.state.poll(now);
            let (opt_in, minutes) = (s.usage_api_opt_in, s.usage_refresh_minutes);
            let (lines, due) = self.updater.tick_online(opt_in, minutes, &state, now);
            if due && self.fetching.is_none() {
                let (send, receive) = std::sync::mpsc::channel();
                let credentials = self.credentials.clone();
                let now_ms = since_1970().as_millis() as f64;
                std::thread::spawn(move || send.send(crate::net::fetch(&credentials, now_ms)));
                self.fetching = Some(receive);
            }
            lines
        };
        for line in lines {
            log::usage(&line);
        }
    }

    /// Take the online fetch's reply once it is in; checked on every poll.
    #[cfg(feature = "online")]
    fn collect_fetch(&mut self) {
        use status_core::usage::Reply;
        use std::sync::mpsc::TryRecvError;
        let Some(receive) = &self.fetching else {
            return;
        };
        let reply = match receive.try_recv() {
            Ok(reply) => reply,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Reply::Failed("the request stopped".into()),
        };
        self.fetching = None;
        let minutes = self.settings.usage_refresh_minutes;
        for line in self.updater.fetched(reply, minutes, unix_now()) {
            log::usage(&line);
        }
    }

    // ----- polling -----

    fn tick(&mut self) {
        let alive = self.started.elapsed().as_secs_f64();
        if self.lifecycle.is_over(alive, || self.state.session_count()) {
            return layer::quit();
        }
        let now = unix_now();
        #[cfg(feature = "online")]
        self.collect_fetch();
        self.update_usage(now);
        self.monitors = os::monitors();
        for pill in &self.pills {
            // Not under its own popup, which would then be partly hidden.
            if !self.menu_open && !pill.popup_open() {
                pill.layer.raise();
            }
        }

        let mut sessions = self.sessions.poll(now, os::is_gone);
        if sessions.is_empty() {
            // All sessions are hidden, or the hooks write no status per session.
            sessions.push(if self.sessions.any_tracked() {
                Session::default()
            } else {
                self.state.poll(now)
            });
        }
        let focus = sessions::focus(&sessions, self.focus.as_deref()).cloned();
        let focus = focus.unwrap_or_default();
        if self.focus.as_ref() != Some(&focus.id) {
            self.focus = Some(focus.id.clone());
            self.verb.reset();
        }
        let events = self.transitions.update(&sessions);
        self.now = sessions;
        self.show_focus(&focus, now);
        self.handle(&events);
        self.view();
    }

    fn show_focus(&mut self, s: &Session, now: f64) {
        if s.state != "thinking" {
            self.verb.reset();
        }
        let status = sessions::status(s);
        let (label, dot, working, timed) = match s.state.as_str() {
            "thinking" => (self.verb.label(now, ticks()), None, true, true),
            "tool" => (status, None, true, true),
            "permission" => ("Awaiting permission".into(), Some(AMBER), false, false),
            "background" => (status, Some(BLUE), false, true),
            _ => ("Claude".into(), None, false, false),
        };
        self.shown = Shown {
            label,
            dot,
            working,
            started_at: if timed { s.started_at } else { 0.0 },
            pulsing: ui::dots(&self.now, &s.id, None).pulsing,
        };
        self.notice = self.notice.filter(|(_, since)| since.elapsed() < NOTICE);
        self.set_animation();
    }

    // One timer for the icon's frames and the dots' pulse, only while one of them moves.
    fn set_animation(&mut self) {
        if !self.shown.working {
            self.frame = 0;
        }
        let interval = match (self.shown.working, self.settings.style == Style::CRAB) {
            (true, true) => Some(80),
            (true, false) => Some(111),
            _ if self.shown.pulsing => Some(100),
            _ => None,
        };
        if interval == self.interval {
            return;
        }
        self.interval = interval;
        if let Some(first) = self.pills.first() {
            match interval {
                Some(ms) => first.layer.set_timer(ANIMATE, ms),
                None => first.layer.stop_timer(ANIMATE),
            }
        }
    }

    fn next_frame(&mut self) {
        if self.shown.working {
            let crab = self.settings.style == Style::CRAB;
            self.frame = (self.frame + 1) % if crab { CRAB_FRAMES } else { SPARK_FRAMES };
        }
        self.view();
    }

    fn pulse(&self) -> f32 {
        if self.shown.pulsing {
            pulse(self.started.elapsed())
        } else {
            1.0
        }
    }

    // ----- drawing -----

    /// Show the present state on every window; what didn't change isn't drawn.
    fn view(&mut self) {
        let now = unix_now();
        let icon = match (self.shown.dot, self.settings.style == Style::CRAB) {
            (Some(color), _) => Icon::Dot(color),
            (None, true) => Icon::Crab(self.frame),
            (None, false) if self.shown.working => Icon::Spark(self.frame),
            (None, false) => Icon::Logo,
        };
        let timed = self.settings.show_timer && self.shown.started_at > 0.0;
        let pulse = self.pulse();
        let scene = Scene {
            label: self
                .notice
                .map_or_else(|| self.shown.label.clone(), |(text, _)| text.into()),
            timer: if timed {
                sessions::duration(now - self.shown.started_at)
            } else {
                String::new()
            },
            icon,
            dots: ui::Dots::default(),
            pulse,
            usage: self
                .limits
                .as_ref()
                .map(|l| [ui::bar(l.five_hour), ui::bar(l.seven_day)]),
        };
        for pill in &mut self.pills {
            let monitor = logic::monitor_of(&self.monitors, &pill.device);
            let place = monitor.and_then(|m| Some((logic::dock(m, os::tray_left)?, m)));
            let Some((place, monitor)) = place else {
                close_panel(pill);
                pill.hide();
                continue;
            };
            let focus = self.focus.as_deref();
            let dots = ui::dots(&self.now, focus.unwrap_or_default(), pill.hover.as_deref());
            if dots.dots.is_empty() {
                close_panel(pill);
            }
            let scene = Scene {
                dots,
                ..scene.clone()
            };
            logged(pill.update(&mut self.painter, place, monitor.scale, scene));
            if pill.panel_open() {
                let painter = &mut self.painter;
                refresh_panel(pill, painter, &self.now, focus, pulse, monitor);
            }
        }
        if let Some(first) = self.pills.first() {
            let (bounds, scale) = (first.bounds(), first.scale);
            logged(self.toasts.layout(&mut self.painter, bounds, scale));
        }
    }

    // ----- usage limits -----

    fn update_usage(&mut self, now: f64) {
        let limits = self.settings.show_usage_bars.then(|| self.usage.poll(now));
        let limits = limits.filter(Limits::has_data);
        if limits == self.limits {
            return;
        }
        self.limits = limits;
        let Some(l) = &self.limits else {
            log::usage(if self.settings.show_usage_bars {
                "widget     bars hidden: no usage data (usage.json missing or empty)"
            } else {
                "widget     bars hidden: turned off in the menu"
            });
            for pill in &mut self.pills {
                close_tip(pill);
            }
            return;
        };
        let describe = |window, with_day| {
            let local = |unix| self.locale.day_and_time(unix);
            ui::describe(window, with_day, local).unwrap_or_default()
        };
        let (five, seven) = (describe(l.five_hour, false), describe(l.seven_day, true));
        let source = if l.source.is_empty() {
            "unknown"
        } else {
            &l.source
        };
        let as_of = (l.updated_at > 0.0)
            .then(|| status_locale::clock(l.updated_at as i64))
            .flatten()
            .unwrap_or_else(|| "?".into());
        log::usage(&format!(
            "widget     showing 5h {five}, 7d {seven}  (from {source}, as of {as_of})"
        ));
        self.tip = format!("5-hour limit: {five}\nWeekly limit: {seven}");
    }

    // ----- chime and notifications -----

    fn handle(&mut self, events: &[Event]) {
        for event in events {
            let id = &event.session.id;
            if transitions::dismisses(event.kind) {
                self.toasts.dismiss(id);
            } else if self.should_notify(event) {
                let names = sessions::names(&self.now);
                let name = names.get(id).unwrap_or(&event.session.project);
                logged(self.toasts.add(event, name));
            }
        }
        let finished = events.iter().any(|e| e.kind == EventKind::Finished);
        if finished && self.settings.play_completion_sound {
            sound::chime();
        }
    }

    /// Settings first; Windows is asked only about events that would otherwise notify.
    fn should_notify(&self, event: &Event) -> bool {
        let s = &event.session;
        transitions::should_show(event, &self.settings, false, false) && {
            let window = os::locate(s.pid, &s.project).map(|(window, _)| window);
            let looking = window == Some(os::foreground().0);
            transitions::should_show(event, &self.settings, os::user_busy(), looking)
        }
    }

    // ----- input -----

    /// Handle what a window got. Returns the menu to open, if any.
    pub fn input(&mut self, hwnd: HWND, input: Input) -> Option<MenuRequest> {
        let is_tip = |p: &Pill| p.tip.as_ref().is_some_and(|t| t.layer.hwnd() == hwnd);
        let is_panel = |p: &Pill| p.panel.as_ref().is_some_and(|t| t.layer.hwnd() == hwnd);
        if let Some(at) = self.pills.iter().position(|p| p.layer.hwnd() == hwnd) {
            return self.pill_input(at, input);
        }
        if let Some(at) = self.pills.iter().position(is_panel) {
            self.panel_input(at, input);
        } else if let Some(pill) = self.pills.iter_mut().find(|p| is_tip(p)) {
            if let (Some(tip), Input::Timer(id)) = (&mut pill.tip, input) {
                tip.layer.fade_tick(id);
            }
        } else if let Some(at) = self.toasts.list.iter().position(|t| t.layer.hwnd() == hwnd) {
            self.toast_input(at, input);
        }
        None
    }

    fn pill_input(&mut self, at: usize, input: Input) -> Option<MenuRequest> {
        match input {
            Input::Timer(POLL) => self.tick(),
            Input::Timer(ANIMATE) => self.next_frame(),
            Input::Timer(USAGE) => self.update_usage_file(),
            Input::Timer(PANEL) => self.panel_due(at),
            Input::Timer(TIP) => self.open_tip(at),
            Input::Move(x, y) => {
                let zone = self.pills[at].zone_at(x, y);
                layer::set_cursor(matches!(zone, Zone::Dots(_)));
                self.enter_zone(at, zone);
            }
            Input::Leave => self.enter_zone(at, Zone::Rest),
            Input::LeftUp(x, y) => {
                let id = match self.pills[at].zone_at(x, y) {
                    Zone::Dots(Some(id)) => Some(id),
                    _ => self.focus.clone(),
                };
                if let Some(id) = id {
                    self.open(&id);
                }
            }
            Input::RightUp => {
                self.menu_open = true;
                let items = menu::items(&self.settings, &self.monitors);
                return Some((self.pills[at].corner(), items));
            }
            Input::Close => layer::quit(),
            _ => {}
        }
        None
    }

    fn enter_zone(&mut self, at: usize, zone: Zone) {
        let pill = &mut self.pills[at];
        if pill.zone == zone {
            return;
        }
        let was = std::mem::replace(&mut pill.zone, zone);
        let (was_dots, was_usage) = (matches!(was, Zone::Dots(_)), was == Zone::Usage);
        match &pill.zone {
            Zone::Dots(id) => {
                pill.hover.clone_from(id);
                if !was_dots {
                    point_at_panel(pill, true);
                }
            }
            _ if was_dots => {
                pill.hover = None;
                point_at_panel(pill, false);
            }
            _ => {}
        }
        if was_usage {
            close_tip(pill);
        } else if pill.zone == Zone::Usage {
            pill.layer.set_timer(TIP, 300);
        }
        self.view();
    }

    fn open_tip(&mut self, at: usize) {
        let pill = &mut self.pills[at];
        pill.layer.stop_timer(TIP);
        let monitor = logic::monitor_of(&self.monitors, &pill.device);
        let (Some(monitor), Some(corner)) = (monitor, pill.bars_corner()) else {
            return;
        };
        if pill.tip.is_none() {
            pill.tip = logged(Tip::new());
        }
        if let Some(tip) = &mut pill.tip {
            let (text, scale) = (&self.tip, pill.scale);
            logged(tip.show(&mut self.painter, text, corner, monitor.full, scale));
        }
    }

    /// The mouse has rested on the dots, or has been away from them and the panel, long enough.
    fn panel_due(&mut self, at: usize) {
        let pulse = self.pulse();
        let pill = &mut self.pills[at];
        pill.layer.stop_timer(PANEL);
        if !pill.inside {
            close_panel(pill);
            return self.view();
        }
        if pill.panel_open() || self.now.len() < 2 {
            return;
        }
        if pill.panel.is_none() {
            pill.panel = logged(Panel::new());
        }
        let Some(monitor) = logic::monitor_of(&self.monitors, &pill.device) else {
            return;
        };
        let (focus, painter) = (self.focus.as_deref(), &mut self.painter);
        refresh_panel(pill, painter, &self.now, focus, pulse, monitor);
    }

    fn panel_input(&mut self, at: usize, input: Input) {
        let pill = &mut self.pills[at];
        let Some(panel) = &mut pill.panel else {
            return;
        };
        if let Input::Timer(id) = input {
            panel.layer.fade_tick(id);
            return;
        }
        if !panel.open {
            return; // fading out
        }
        match input {
            Input::Move(x, y) => {
                if !panel.drag(y) {
                    let over = panel.session_at(x, y).map(str::to_owned);
                    layer::set_cursor(over.is_some());
                    pill.hover = over;
                }
                if !pill.inside {
                    point_at_panel(pill, true);
                }
            }
            Input::Leave => {
                pill.hover = None;
                point_at_panel(pill, false);
            }
            Input::Wheel(notches) => panel.wheel(notches),
            Input::LeftDown(x, y) => {
                if panel.press(x, y) {
                    panel.layer.capture(true);
                }
            }
            Input::LeftUp(x, y) => {
                if panel.release() {
                    panel.layer.capture(false);
                } else if let Some(id) = panel.session_at(x, y).map(str::to_owned) {
                    self.open(&id);
                    close_panel(&mut self.pills[at]);
                }
            }
            _ => return,
        }
        self.view();
    }

    fn toast_input(&mut self, at: usize, input: Input) {
        let toast = &mut self.toasts.list[at];
        match input {
            Input::Timer(toast::CLOSE) => {
                self.toasts.list.remove(at);
            }
            Input::Timer(id) => {
                toast.layer.fade_tick(id);
                return;
            }
            Input::Move(x, y) => {
                layer::set_cursor(!toast.on_mark(x, y));
                toast.enter();
            }
            Input::Leave => toast.leave(),
            Input::LeftUp(x, y) => {
                let dismissed = toast.on_mark(x, y);
                let toast = self.toasts.list.remove(at);
                if !dismissed {
                    self.open(&toast.session);
                }
            }
            _ => return,
        }
        self.view();
    }

    /// Bring a session's window to the front, then its chat tab.
    fn open(&mut self, id: &str) {
        let Some(session) = self.now.iter().find(|s| s.id == id) else {
            return;
        };
        let Some((window, chain)) = os::locate(session.pid, &session.project) else {
            self.notice = Some(("Can't find its window", Instant::now()));
            return self.view();
        };
        let activated = os::activate(window);
        if self.settings.open_chat_tab {
            self.opener.open(session, chain, activated);
        }
    }

    // ----- menu -----

    pub fn menu_closed(&mut self, chosen: Result<Option<Command>>) {
        self.menu_open = false;
        for pill in &self.pills {
            pill.layer.raise();
        }
        let Some(command) = logged(chosen).flatten() else {
            return;
        };
        if !menu::apply(&command, &mut self.settings, &self.monitors) {
            return layer::quit();
        }
        if let Err(e) = self.settings.save(&self.data) {
            log::error(&format!("settings: {e}"));
        }
        if matches!(command, Command::Monitor(_)) {
            return self.rebuild();
        }
        #[cfg(feature = "online")]
        if matches!(command, Command::UsageOnline | Command::UsageRefresh(_)) {
            self.updater.refresh(); // switch sources now rather than at the next poll
            self.update_usage_file();
        }
        if !self.settings.show_notifications {
            self.toasts.list.clear();
        }
        self.frame = 0;
        self.interval = None; // starts again, at the new style's rate
        if let Some(first) = self.pills.first() {
            first.layer.stop_timer(ANIMATE);
        }
        self.tick();
    }
}

/// Open the pill's panel, or bring it up to date.
fn refresh_panel(
    pill: &mut Pill,
    painter: &mut Painter,
    sessions: &[Session],
    focus: Option<&str>,
    pulse: f32,
    monitor: &Monitor,
) {
    let area = pill.layer.area();
    let corner = (area.x + area.width, pill.corner().1);
    let Some(panel) = &mut pill.panel else {
        return;
    };
    let view = View {
        sessions,
        focus,
        hover: pill.hover.as_deref(),
        pulse,
        now: unix_now(),
        corner,
        monitor: monitor.full,
        scale: pill.scale,
    };
    logged(panel.refresh(painter, &view));
}

/// The mouse came to the dots or the panel, or left them: open after a short rest, close a little
/// after it left both.
fn point_at_panel(pill: &mut Pill, inside: bool) {
    pill.inside = inside;
    if inside && pill.panel_open() {
        pill.layer.stop_timer(PANEL);
    } else {
        pill.layer.set_timer(PANEL, if inside { 250 } else { 300 });
    }
}

fn close_panel(pill: &mut Pill) {
    pill.inside = false;
    pill.layer.stop_timer(PANEL);
    if let Some(panel) = pill.panel.as_mut().filter(|p| p.open) {
        panel.close();
        pill.hover = None;
        if !pill.popup_open() {
            pill.layer.raise();
        }
    }
}

fn close_tip(pill: &mut Pill) {
    pill.layer.stop_timer(TIP);
    if let Some(tip) = pill.tip.as_mut().filter(|t| t.open) {
        tip.hide();
        if !pill.popup_open() {
            pill.layer.raise();
        }
    }
}

/// Opacity of working dots: 1 to 0.55 and back in 1.8 s, in steps of a tenth of a second.
fn pulse(elapsed: Duration) -> f32 {
    let step = (elapsed.as_millis() / 100 % 18) as f32;
    let down = if step <= 9.0 { step } else { 18.0 - step };
    1.0 - 0.45 * down / 9.0
}

/// The value, or None after logging the error.
fn logged<T>(result: Result<T>) -> Option<T> {
    result.map_err(|e| log::error(&e.to_string())).ok()
}

/// Whole seconds, as the hooks write times.
fn unix_now() -> f64 {
    since_1970().as_secs() as f64
}

fn ticks() -> u64 {
    (since_1970().as_nanos() / 100) as u64
}

fn since_1970() -> Duration {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dots_pulse_between_full_and_55_percent() {
        let at = |ms| pulse(Duration::from_millis(ms));
        assert_eq!((at(0), at(1800)), (1.0, 1.0));
        assert!((at(900) - 0.55).abs() < 1e-6);
        assert!((at(400) - at(1400)).abs() < 1e-6);
        assert_eq!(at(120), at(180));
    }
}
