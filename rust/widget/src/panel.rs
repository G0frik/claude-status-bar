//! The list of every session above the pill: one row each, grouped by project with a line between
//! projects. The order is set when it opens, so rows don't move under the mouse.

use status_core::sessions;
use status_core::state::Session;
use status_core::text::fold;
use status_core::ui::{BRAND, GREY, dot_color};

use crate::gfx::{Canvas, Font, Painter, rect};
use crate::layer::{Area, Layer};
use crate::logic::Rect;

const WIDTH: f32 = 440.0;
const EDGE: f32 = 5.0; // border and padding
const ROW: f32 = 24.0;
const DIVIDER: f32 = 9.0; // a line with 4 above and below
const MAX_HEIGHT: f32 = 12.0 * ROW;
const GAP: f32 = 6.0; // to the pill
const BAR: f32 = 17.0; // the scroll bar and its arrows
const WHEEL: f32 = 48.0; // per notch, as WPF scrolls
const ARROW: f32 = 16.0;

const BACKGROUND: u32 = 0xF026_2626;
const BORDER: u32 = 0x22FF_FFFF;
const NAME: u32 = 0xFFF0_F0F0;
const PROJECT: u32 = 0xFF9A_9A9A;
const LINE: u32 = 0x2EFF_FFFF;
const HIGHLIGHT: u32 = 0x1AFF_FFFF;

#[derive(Debug, Clone, PartialEq)]
struct Row {
    id: String,
    color: u32,
    focused: bool,
    name: String,
    status: String,
    project: String,
    /// Another project starts here.
    divider: bool,
    /// Top edge in the list.
    top: f32,
}

#[derive(Debug, Clone, Default, PartialEq)]
struct Scene {
    rows: Vec<Row>,
    hover: Option<String>,
    pulse: f32,
    scroll: f32,
    area: Area,
}

pub struct Panel {
    pub layer: Layer,
    pub open: bool,
    shown: Scene,
    order: Vec<String>,
    scroll: f32,
    scale: f32,
    /// Where the scroll bar's thumb is held, from its top.
    held: Option<f32>,
}

/// What the panel needs from the widget to draw itself.
pub struct View<'a> {
    pub sessions: &'a [Session],
    pub focus: Option<&'a str>,
    pub hover: Option<&'a str>,
    pub pulse: f32,
    pub now: f64,
    /// Right edge and top of the pill, in pixels.
    pub corner: (i32, i32),
    pub monitor: Rect,
    pub scale: f32,
}

impl Panel {
    pub fn new() -> windows::core::Result<Self> {
        Ok(Self {
            layer: Layer::new("")?,
            open: false,
            shown: Scene::default(),
            order: Vec::new(),
            scroll: 0.0,
            scale: 1.0,
            held: None,
        })
    }

    /// Show the sessions as they are now; draws only what changed since the last time.
    pub fn refresh(&mut self, painter: &mut Painter, view: &View) -> windows::core::Result<()> {
        let rows = rows(view, &mut self.order);
        let height = content(&rows);
        self.scroll = self.scroll.clamp(0.0, (height - MAX_HEIGHT).max(0.0));
        self.scale = view.scale;
        let px = |dip: f32| (dip * view.scale).round() as i32;
        let size = (px(WIDTH), px(height.min(MAX_HEIGHT) + 2.0 * EDGE));
        let (left, top) = (view.corner.0 - size.0, view.corner.1 - px(GAP) - size.1);
        let scene = Scene {
            rows,
            hover: view.hover.map(str::to_owned),
            pulse: view.pulse,
            scroll: self.scroll,
            area: Area {
                x: left.min(view.monitor.right - size.0).max(view.monitor.left),
                y: top.max(view.monitor.top),
                width: size.0,
                height: size.1,
            },
        };
        if self.open && scene == self.shown {
            return Ok(());
        }
        self.layer
            .draw(painter, scene.area, view.scale, |c| draw(c, &scene))?;
        self.shown = scene;
        if !self.open {
            self.open = true;
            self.layer.show(true);
        }
        Ok(())
    }

    pub fn close(&mut self) {
        self.open = false;
        self.order.clear();
        self.scroll = 0.0;
        self.held = None;
        self.layer.hide(true);
    }

    /// The session whose row is at this place, in pixels from the window's corner.
    pub fn session_at(&self, x: i32, y: i32) -> Option<&str> {
        let (x, y) = (x as f32 / self.scale, y as f32 / self.scale);
        let height = content(&self.shown.rows).min(MAX_HEIGHT);
        if !(EDGE..self.list_right()).contains(&x) || !(EDGE..EDGE + height).contains(&y) {
            return None;
        }
        let y = y - EDGE + self.scroll;
        let row = self
            .shown
            .rows
            .iter()
            .find(|r| (r.top..r.top + ROW).contains(&y));
        row.map(|r| r.id.as_str())
    }

    fn list_right(&self) -> f32 {
        WIDTH - EDGE - scroll_bar(&self.shown.rows)
    }

    // ----- scrolling: the caller refreshes -----

    pub fn wheel(&mut self, notches: f32) {
        self.scroll -= notches * WHEEL;
    }

    /// A press on the scroll bar: take the thumb, or step by an arrow or a page. Whether the
    /// thumb is held, and the mouse has to be followed outside the window.
    pub fn press(&mut self, x: i32, y: i32) -> bool {
        let (x, y) = (x as f32 / self.scale, y as f32 / self.scale - EDGE);
        let height = content(&self.shown.rows);
        if height <= MAX_HEIGHT || !(self.list_right()..WIDTH - EDGE).contains(&x) {
            return false;
        }
        let (top, length) = thumb(height, self.scroll);
        match y {
            y if y < BAR => self.scroll -= ARROW,
            y if y >= MAX_HEIGHT - BAR => self.scroll += ARROW,
            y if y < top => self.scroll -= MAX_HEIGHT,
            y if y >= top + length => self.scroll += MAX_HEIGHT,
            _ => self.held = Some(y - top),
        }
        self.held.is_some()
    }

    /// The mouse moved with the thumb held. False when it isn't.
    pub fn drag(&mut self, y: i32) -> bool {
        let Some(held) = self.held else {
            return false;
        };
        let height = content(&self.shown.rows);
        let (_, length) = thumb(height, 0.0);
        let top = y as f32 / self.scale - EDGE - held - BAR;
        let room = MAX_HEIGHT - 2.0 * BAR - length;
        self.scroll = top / room.max(1.0) * (height - MAX_HEIGHT);
        true
    }

    /// Let go of the thumb. False when it wasn't held.
    pub fn release(&mut self) -> bool {
        self.held.take().is_some()
    }
}

fn rows(view: &View, order: &mut Vec<String>) -> Vec<Row> {
    let names = sessions::names(view.sessions);
    for s in sessions::by_project(view.sessions) {
        if !order.contains(&s.id) {
            order.push(s.id.clone());
        }
    }
    let mut sorted: Vec<&Session> = view.sessions.iter().collect();
    sorted.sort_by_key(|s| order.iter().position(|id| *id == s.id));
    let mut rows: Vec<Row> = Vec::new();
    let (mut top, mut project) = (0.0, None);
    for s in sorted {
        let this = Some(fold(&s.project));
        let divider = project.is_some() && project != this;
        project = this;
        if divider {
            top += DIVIDER;
        }
        let time = sessions::time(s, view.now);
        let mut status = sessions::status(s);
        if !time.is_empty() {
            status = format!("{status} · {time}");
        }
        rows.push(Row {
            id: s.id.clone(),
            color: dot_color(&s.state),
            focused: view.focus == Some(s.id.as_str()),
            name: names.get(&s.id).cloned().unwrap_or_default(),
            status,
            project: sessions::project(s).to_owned(),
            divider,
            top,
        });
        top += ROW;
    }
    rows
}

/// Height of the whole list.
fn content(rows: &[Row]) -> f32 {
    rows.last().map_or(0.0, |last| last.top + ROW)
}

/// Width of the scroll bar: none when every row fits.
fn scroll_bar(rows: &[Row]) -> f32 {
    if content(rows) > MAX_HEIGHT { BAR } else { 0.0 }
}

/// Top and length of the thumb, from the bar's top.
fn thumb(height: f32, scroll: f32) -> (f32, f32) {
    let track = MAX_HEIGHT - 2.0 * BAR;
    let length = track * MAX_HEIGHT / height;
    let part = scroll / (height - MAX_HEIGHT);
    (BAR + (track - length) * part, length)
}

fn draw(c: &Canvas, scene: &Scene) {
    c.frame(rect(0.0, 0.0, c.width, c.height), BACKGROUND, BORDER);
    let bar = scroll_bar(&scene.rows);
    let right = WIDTH - EDGE - bar;
    let bottom = c.height - EDGE;
    c.clipped(rect(EDGE, EDGE, right, bottom), || {
        for row in &scene.rows {
            let top = c.snap(EDGE + row.top - scene.scroll);
            if top - DIVIDER < bottom && top + ROW > EDGE {
                draw_row(c, scene, row, top, right);
            }
        }
    });
    if bar > 0.0 {
        draw_scroll_bar(c, right, thumb(content(&scene.rows), scene.scroll));
    }
}

fn draw_row(c: &Canvas, scene: &Scene, row: &Row, top: f32, right: f32) {
    if row.divider {
        let y = top - DIVIDER + 4.0;
        c.round(rect(EDGE + 8.0, y, right - 8.0, y + 1.0), 0.0, LINE);
    }
    if scene.hover.as_deref() == Some(row.id.as_str()) {
        c.round(rect(EDGE, top, right, top + ROW), 4.0, HIGHLIGHT);
    }
    let opacity = if row.color == BRAND { scene.pulse } else { 1.0 };
    let ring = if row.focused { 0xFFFF_FFFF } else { 0 };
    let x = EDGE + 8.0;
    c.dot(x, top + ROW / 2.0, 6.0, row.color, opacity, ring);

    // Left to right, each takes what the ones before it left: the project is cut first.
    let x = x + 14.0;
    let right = right - 8.0;
    let line = |left: f32, right: f32| rect(left, top, right, top + ROW);
    let name = c.measure(&row.name, Font::Ui12).ceil().min(240.0);
    c.text(&row.name, Font::Ui12, line(x, (x + name).min(right)), NAME);
    let x = x + name + 8.0;
    let status = c.measure(&row.status, Font::Ui12).ceil();
    if x < right {
        let area = line(x, (x + status).min(right));
        c.text(&row.status, Font::Ui12, area, GREY);
    }
    let x = x + status + 12.0;
    if right - x >= 12.0 {
        let left = right - c.measure(&row.project, Font::Ui11).ceil();
        c.text(&row.project, Font::Ui11, line(left.max(x), right), PROJECT);
    }
}

fn draw_scroll_bar(c: &Canvas, left: f32, (top, length): (f32, f32)) {
    let bar = |top: f32, length: f32, argb| {
        let top = EDGE + top;
        c.round(rect(left, top, left + BAR, top + length), 0.0, argb);
    };
    bar(0.0, MAX_HEIGHT, 0xFFF0_F0F0);
    bar(top, length, 0xFFCD_CDCD);
    let x = left + BAR / 2.0;
    for (y, tip) in [(EDGE + 10.0, -3.0), (EDGE + MAX_HEIGHT - 10.0, 3.0)] {
        c.line((x - 3.5, y), (x, y + tip), 0xFF60_6060);
        c.line((x, y + tip), (x + 3.5, y), 0xFF60_6060);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(id: &str, project: &str, ts: f64) -> Session {
        Session {
            id: id.into(),
            project: project.into(),
            ts,
            ..Session::default()
        }
    }

    fn view(sessions: &[Session]) -> View<'_> {
        View {
            sessions,
            focus: None,
            hover: None,
            pulse: 1.0,
            now: 100.0,
            corner: (0, 0),
            monitor: Rect::default(),
            scale: 1.0,
        }
    }

    #[test]
    fn rows_keep_their_order_while_the_panel_is_open() {
        let mut all = vec![session("a", "x", 1.0), session("b", "Y", 3.0)];
        let mut order = Vec::new();
        let ids = |rows: &[Row]| rows.iter().map(|r| r.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&rows(&view(&all), &mut order)), ["b", "a"]);
        all[0].ts = 9.0; // now the latest, but stays in place
        all.insert(0, session("c", "y", 10.0)); // new ones go last
        let now = rows(&view(&all), &mut order);
        assert_eq!(ids(&now), ["b", "a", "c"]);
        assert_eq!(
            now.iter().map(|r| r.top).collect::<Vec<_>>(),
            [0.0, 33.0, 66.0]
        );
        order.clear();
        let reopened = rows(&view(&all), &mut order);
        assert_eq!(ids(&reopened), ["c", "b", "a"]);
        assert!(!reopened[1].divider && reopened[2].divider); // "y" and "Y" are one project
        assert_eq!(content(&reopened), 3.0 * ROW + DIVIDER);
    }

    #[test]
    fn the_thumb_spans_the_track() {
        let height = 2.0 * MAX_HEIGHT;
        let (top, length) = thumb(height, 0.0);
        assert_eq!((top, length), (BAR, 127.0));
        let (top, length) = thumb(height, MAX_HEIGHT);
        assert_eq!(top + length, MAX_HEIGHT - BAR);
    }
}
