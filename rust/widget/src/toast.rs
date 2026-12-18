//! Notifications stacked above the pill, the newest nearest to it.

use status_core::transitions::{Event, EventKind};
use status_core::ui::{self, AMBER, GREY, MAX_TOASTS};

use crate::gfx::{Canvas, Font, ICON, Icon, Painter, rect};
use crate::layer::{Area, Layer};

const HEIGHT: f32 = 52.0;
const AUTO_CLOSE_MS: u32 = 6000;
/// Timer that closes a "finished" notification.
pub const CLOSE: usize = 2;

const CLOSE_MARK: &str = "×";
const RIGHT: f32 = 9.0; // padding and border

pub struct Toast {
    pub layer: Layer,
    pub session: String,
    face: Face,
    scale: f32,
    drawn: bool,
}

/// What a notification looks like.
struct Face {
    name: String,
    detail: String,
    permission: bool,
    /// The mouse is on it: it shows its close mark and doesn't close by itself.
    hot: bool,
    /// Left edge of the close mark's box.
    mark: f32,
}

impl Toast {
    pub fn enter(&mut self) {
        if !self.face.hot {
            self.face.hot = true;
            self.drawn = false;
            self.layer.stop_timer(CLOSE);
        }
    }

    pub fn leave(&mut self) {
        self.face.hot = false;
        self.drawn = false;
        self.start();
    }

    /// A permission notification stays until the session moves on.
    fn start(&self) {
        if !self.face.permission {
            self.layer.set_timer(CLOSE, AUTO_CLOSE_MS);
        }
    }

    /// Whether a place, in pixels from the window's corner, is on the close mark.
    pub fn on_mark(&self, x: i32, y: i32) -> bool {
        let (x, y) = (x as f32 / self.scale, y as f32 / self.scale);
        let right = self.layer.area().width as f32 / self.scale - RIGHT;
        (self.face.mark..right).contains(&x) && (y - HEIGHT / 2.0).abs() <= 11.0
    }
}

impl Face {
    fn draw(&self, c: &Canvas) {
        let outline = rect(0.0, 0.0, c.width, c.height);
        c.frame(outline, 0xF026_2626, 0x22FF_FFFF);
        let icon = if self.permission {
            Icon::Dot(AMBER)
        } else {
            Icon::Logo
        };
        c.icon(icon, 13.0, c.height / 2.0);
        let x = 13.0 + ICON + 10.0;
        // Two lines of 16 and 14.6, centred together.
        let middle = c.height / 2.0 + 0.7;
        let name = rect(x, middle - 16.0, self.mark, middle);
        c.text(&self.name, Font::Ui12, name, 0xFFF0_F0F0);
        let detail = rect(x, middle, self.mark, middle + 14.6);
        c.text(&self.detail, Font::Ui11, detail, GREY);
        if self.hot {
            let mark = rect(self.mark + 8.0, 0.0, c.width, c.height - 2.0);
            c.text(CLOSE_MARK, Font::Ui15, mark, GREY);
        }
    }
}

/// Newest first, one per session.
#[derive(Default)]
pub struct Toasts {
    pub list: Vec<Toast>,
}

impl Toasts {
    pub fn add(&mut self, event: &Event, name: &str) -> windows::core::Result<()> {
        self.dismiss(&event.session.id);
        let detail = ui::toast_detail(event);
        let toast = Toast {
            layer: Layer::new(&format!("{name}: {detail}"))?,
            session: event.session.id.clone(),
            face: Face {
                name: name.to_owned(),
                detail,
                permission: event.kind == EventKind::PermissionRequested,
                hot: false,
                mark: 0.0,
            },
            scale: 1.0,
            drawn: false,
        };
        toast.start();
        self.list.insert(0, toast);
        self.list.truncate(MAX_TOASTS);
        Ok(())
    }

    pub fn dismiss(&mut self, session: &str) {
        self.list.retain(|t| t.session != session);
    }

    /// Place them above the pill, given its left edge, width and top in device-independent
    /// pixels, and draw the ones that changed.
    pub fn layout(
        &mut self,
        painter: &mut Painter,
        (left, width, top): (f32, f32, f32),
        scale: f32,
    ) -> windows::core::Result<()> {
        if self.list.is_empty() {
            return Ok(());
        }
        let px = |dip: f64| (dip * f64::from(scale)).round() as i32;
        let count = self.list.len();
        let (left, width, top) = (f64::from(left), f64::from(width), f64::from(top));
        let places = ui::place_toasts(left, width, top, count, f64::from(HEIGHT));
        for (toast, (left, top, width)) in self.list.iter_mut().zip(places) {
            let area = Area {
                x: px(left + width) - px(width), // right edges line up with the pill's
                y: px(top),
                width: px(width),
                height: px(f64::from(HEIGHT)),
            };
            let same_size = toast.layer.area().width == area.width && toast.scale == scale;
            if toast.drawn && same_size {
                toast.layer.move_to(area.x, area.y)?;
                continue;
            }
            toast.scale = scale;
            let mark = painter.measure(CLOSE_MARK, Font::Ui15).ceil() + 10.0;
            toast.face.mark = width as f32 - RIGHT - mark;
            let face = &toast.face;
            toast.layer.draw(painter, area, scale, |c| face.draw(c))?;
            toast.drawn = true;
            toast.layer.show(true);
        }
        Ok(())
    }
}
