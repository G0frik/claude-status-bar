//! The usage bars' tooltip, in the colours of a plain Windows tooltip.

use crate::gfx::{Canvas, Font, Painter, rect};
use crate::layer::{Area, Layer};
use crate::logic::Rect;

const LINE: f32 = 16.0;
const SIDE: f32 = 7.0; // border and padding
const ABOVE: f32 = 5.0;

pub struct Tip {
    pub layer: Layer,
    pub open: bool,
}

impl Tip {
    pub fn new() -> windows::core::Result<Self> {
        Ok(Self {
            layer: Layer::new("")?,
            open: false,
        })
    }

    /// Show the lines 10 above a corner, inside the monitor.
    pub fn show(
        &mut self,
        painter: &mut Painter,
        text: &str,
        corner: (i32, i32),
        monitor: Rect,
        scale: f32,
    ) -> windows::core::Result<()> {
        let widest = text.lines().map(|l| painter.measure(l, Font::Ui12).ceil());
        let width = widest.fold(0.0, f32::max) + 2.0 * SIDE;
        let height = text.lines().count() as f32 * LINE + 2.0 * ABOVE;
        let px = |dip: f32| (dip * scale).round() as i32;
        let (width, height) = (px(width), px(height));
        let area = Area {
            x: corner.0.min(monitor.right - width).max(monitor.left),
            y: (corner.1 - px(10.0) - height).max(monitor.top),
            width,
            height,
        };
        self.layer.draw(painter, area, scale, |c| draw(c, text))?;
        self.layer.show(true);
        self.open = true;
        Ok(())
    }

    pub fn hide(&mut self) {
        self.open = false;
        self.layer.hide(true);
    }
}

fn draw(c: &Canvas, text: &str) {
    let line = c.snap(1.0);
    c.round(rect(0.0, 0.0, c.width, c.height), 0.0, 0xFF76_7676);
    let inner = rect(line, line, c.width - line, c.height - line);
    c.round(inner, 0.0, 0xFFF1_F2F7);
    for (i, text) in text.lines().enumerate() {
        let top = ABOVE + i as f32 * LINE;
        let area = rect(SIDE, top, c.width, top + LINE);
        c.text(text, Font::Ui12, area, 0xFF57_5757);
    }
}
