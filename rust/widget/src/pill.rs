//! The pill in the taskbar: what it shows, where its parts are, and how it is drawn.

use status_core::ui::{Dots, GREY};

use crate::gfx::{Canvas, Font, ICON, Icon, Painter, rect};
use crate::layer::{Area, Layer};
use crate::panel::Panel;
use crate::tip::Tip;

/// The window is wide enough for everything and never resizes; the pill is at its right edge.
pub const WINDOW_WIDTH: f32 = 320.0;
/// Above and below the pill, inside the taskbar.
pub const MARGIN: f32 = 3.0;
const BACKGROUND: u32 = 0x5926_2626;
const BORDER: u32 = 0x22FF_FFFF;
const LABEL: u32 = 0xFFF0_F0F0;
const TRACK: u32 = 0x33FF_FFFF;
const RING: u32 = 0xE0FF_FFFF;

const BEFORE: f32 = 10.0; // left border and padding
const AFTER: f32 = 13.0; // right padding and border
const LABEL_WIDTH: f32 = 135.0;
const TIMER_WIDTH: f32 = 46.0;
const COLUMNS: f32 = ICON + 8.0 + LABEL_WIDTH + TIMER_WIDTH;
const GAP: f32 = 6.0;
const DOT_WIDTH: f32 = 10.0; // the hit box
const BAR_HEIGHT: f32 = 18.0; // also the dots' hit box
const BARS_WIDTH: f32 = 11.0;

/// Everything the pill shows; it is redrawn only when this changes.
#[derive(Debug, Clone, PartialEq)]
pub struct Scene {
    pub label: String,
    pub timer: String,
    pub icon: Icon,
    pub dots: Dots,
    /// Opacity of the working dots.
    pub pulse: f32,
    /// Height and colour of the two usage bars.
    pub usage: Option<[(f64, u32); 2]>,
}

/// Left edges and widths of the parts that come and go, from the window's left edge.
#[derive(Clone, Copy, Default)]
struct Layout {
    left: f32,
    dots: Option<(f32, f32)>,
    bars: Option<f32>,
}

impl Layout {
    fn new(scene: &Scene, painter: &Painter) -> Self {
        let mut right = WINDOW_WIDTH - AFTER;
        let bars = scene.usage.map(|_| {
            right -= BARS_WIDTH;
            let left = right;
            right -= GAP;
            left
        });
        let dots = (!scene.dots.dots.is_empty()).then(|| {
            let more = match scene.dots.hidden {
                0 => 0.0,
                n => painter.measure(&format!("+{n}"), Font::Ui10).round(),
            };
            let width = scene.dots.dots.len() as f32 * DOT_WIDTH + more;
            right -= width;
            let left = right;
            right -= GAP;
            (left, width)
        });
        Self {
            left: right - COLUMNS - BEFORE,
            dots,
            bars,
        }
    }
}

/// What the mouse is on.
#[derive(Debug, Clone, PartialEq)]
pub enum Zone {
    /// The session dots, and which one.
    Dots(Option<String>),
    Usage,
    Rest,
}

/// One widget window, on one monitor, with its panel and tooltip.
pub struct Pill {
    pub layer: Layer,
    pub device: String,
    pub scale: f32,
    shown: Option<Scene>,
    layout: Layout,
    pub zone: Zone,
    /// The session whose dot is enlarged and whose row is highlighted.
    pub hover: Option<String>,
    pub panel: Option<Panel>, // created on first hover
    pub tip: Option<Tip>,     // likewise
    /// The mouse is on the dots or the panel.
    pub inside: bool,
}

impl Pill {
    pub fn new(device: String) -> windows::core::Result<Self> {
        Ok(Self {
            layer: Layer::new("Claude Status Bar")?,
            device,
            scale: 1.0,
            shown: None,
            layout: Layout::default(),
            zone: Zone::Rest,
            hover: None,
            panel: None,
            tip: None,
            inside: false,
        })
    }

    /// Show the scene at this place: right edge, top and height in pixels.
    pub fn update(
        &mut self,
        painter: &mut Painter,
        (right, top, height): (i32, i32, i32),
        scale: f32,
        scene: Scene,
    ) -> windows::core::Result<()> {
        let width = (WINDOW_WIDTH * scale).round() as i32;
        let area = Area {
            x: right - width,
            y: top,
            width,
            height,
        };
        let same = self.shown.as_ref() == Some(&scene) && self.scale == scale;
        if same && self.layer.area() == area {
            return Ok(());
        }
        let layout = Layout::new(&scene, painter);
        self.shown = None;
        self.scale = scale;
        self.layout = layout;
        self.layer
            .draw(painter, area, scale, |canvas| draw(canvas, &scene, layout))?;
        self.shown = Some(scene);
        self.layer.show(false);
        Ok(())
    }

    /// The monitor has no horizontal taskbar.
    pub fn hide(&mut self) {
        self.shown = None;
        self.layer.hide(false);
    }

    /// Left edge, width and top of the pill, in device-independent pixels on the screen.
    pub fn bounds(&self) -> (f32, f32, f32) {
        let area = self.layer.area();
        (
            area.x as f32 / self.scale + self.layout.left,
            WINDOW_WIDTH - self.layout.left,
            area.y as f32 / self.scale + MARGIN,
        )
    }

    /// The pill's top left corner in pixels, where the menu opens.
    pub fn corner(&self) -> (i32, i32) {
        let area = self.layer.area();
        (
            area.x + (self.layout.left * self.scale).round() as i32,
            area.y + (MARGIN * self.scale).round() as i32,
        )
    }

    /// Left edge and top of the usage bars in pixels.
    pub fn bars_corner(&self) -> Option<(i32, i32)> {
        let area = self.layer.area();
        let top = area.height as f32 / 2.0 - BAR_HEIGHT / 2.0 * self.scale;
        let left = (self.layout.bars? * self.scale).round() as i32;
        Some((area.x + left, area.y + top.round() as i32))
    }

    /// What is at this place, in pixels from the window's corner.
    pub fn zone_at(&self, x: i32, y: i32) -> Zone {
        let x = x as f32 / self.scale;
        let middle = self.layer.area().height as f32 / 2.0;
        if (y as f32 - middle).abs() > BAR_HEIGHT / 2.0 * self.scale {
            return Zone::Rest;
        }
        let on = |left: f32, width: f32| (left..left + width).contains(&x);
        if self.layout.bars.is_some_and(|left| on(left, BARS_WIDTH)) {
            return Zone::Usage;
        }
        match self.layout.dots {
            Some((left, width)) if on(left, width) => {
                let at = ((x - left) / DOT_WIDTH) as usize;
                let dots = self.shown.as_ref().map(|s| &s.dots.dots);
                Zone::Dots(dots.and_then(|d| d.get(at)).map(|d| d.id.clone()))
            }
            _ => Zone::Rest,
        }
    }

    pub fn panel_open(&self) -> bool {
        self.panel.as_ref().is_some_and(|p| p.open)
    }

    /// Whether something that must stay above the widget is open.
    pub fn popup_open(&self) -> bool {
        self.panel_open() || self.tip.as_ref().is_some_and(|t| t.open)
    }
}

fn draw(c: &Canvas, scene: &Scene, at: Layout) {
    let (height, middle) = (c.height, c.height / 2.0);
    let outline = rect(at.left, MARGIN, WINDOW_WIDTH, height - MARGIN);
    c.frame(outline, BACKGROUND, BORDER);

    let x = c.snap(at.left + BEFORE);
    c.icon(scene.icon, x, middle);
    let x = x + ICON + 8.0;
    let label = rect(x, 0.0, x + LABEL_WIDTH, height);
    c.text(&scene.label, Font::Ui12, label, LABEL);
    let x = x + LABEL_WIDTH;
    let timer = rect(x, 0.0, x + TIMER_WIDTH, height);
    c.text(&scene.timer, Font::Mono12, timer, GREY);

    if let Some((left, width)) = at.dots {
        for (i, dot) in scene.dots.dots.iter().enumerate() {
            let x = left + i as f32 * DOT_WIDTH;
            let opacity = if dot.color == status_core::ui::BRAND {
                scene.pulse
            } else {
                1.0
            };
            let ring = if dot.ring { RING } else { 0 };
            c.dot(x, middle, dot.size as f32, dot.color, opacity, ring);
        }
        if scene.dots.hidden > 0 {
            let x = left + scene.dots.dots.len() as f32 * DOT_WIDTH;
            let more = format!("+{}", scene.dots.hidden);
            c.text(
                &more,
                Font::Ui10,
                rect(x, 0.0, left + width + 2.0, height),
                GREY,
            );
        }
    }
    if let (Some(left), Some(bars)) = (at.bars, scene.usage) {
        for (i, (fill, color)) in bars.into_iter().enumerate() {
            let x = c.snap(left + i as f32 * 7.0);
            let (top, bottom) = (middle - BAR_HEIGHT / 2.0, middle + BAR_HEIGHT / 2.0);
            c.round(rect(x, top, x + 4.0, bottom), 2.0, TRACK);
            if fill > 0.0 {
                c.round(rect(x, bottom - fill as f32, x + 4.0, bottom), 2.0, color);
            }
        }
    }
}
