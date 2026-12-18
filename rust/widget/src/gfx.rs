//! Drawing: Direct2D's software target and DirectWrite into a bitmap the size of a window. COM
//! objects are released by the `windows` crate on drop; the GDI objects are owned by [`Surface`].
//! Everything a [`Canvas`] offers takes device-independent pixels.

use std::cell::OnceCell;

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::core::{Result, w};
use windows_numerics::Vector2;

use status_core::ui::BRAND;

pub const ICON: f32 = 18.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Icon {
    Spark(usize),
    Crab(usize),
    Logo,
    Dot(u32),
}

macro_rules! png {
    ($($name:literal),*) => { &[$(include_bytes!(concat!("../assets/", $name, ".png"))),*] };
}
const SPARK: &[&[u8]] = png!(
    "spark0", "spark1", "spark2", "spark3", "spark4", "spark5", "spark6", "spark7"
);
const CRAB: &[&[u8]] = png!(
    "crab00", "crab01", "crab02", "crab03", "crab04", "crab05", "crab06", "crab07", "crab08",
    "crab09", "crab10", "crab11", "crab12", "crab13", "crab14", "crab15", "crab16", "crab17",
    "crab18", "crab19"
);
const LOGO: &[&[u8]] = png!("logo");

pub const SPARK_FRAMES: usize = SPARK.len();
pub const CRAB_FRAMES: usize = CRAB.len();

/// A 32-bit top-down bitmap selected into its own memory DC.
pub struct Surface {
    pub dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    pub width: i32,
    pub height: i32,
}

impl Surface {
    pub fn new(width: i32, height: i32) -> Result<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        // SAFETY: `info` and `bits` outlive the calls; every object made here is released on
        // failure or by Drop.
        unsafe {
            let dc = CreateCompatibleDC(None);
            match CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(bitmap) => {
                    let previous = SelectObject(dc, bitmap.into());
                    Ok(Self {
                        dc,
                        bitmap,
                        previous,
                        width,
                        height,
                    })
                }
                Err(e) => {
                    let _ = DeleteDC(dc);
                    Err(e)
                }
            }
        }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: this value owns the three handles, and the bitmap is deselected before deletion.
        unsafe {
            SelectObject(self.dc, self.previous);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

/// Resources for one scale factor. Each set of images is decoded when first drawn.
struct Scaled {
    scale: f32,
    target: ID2D1DCRenderTarget,
    brush: ID2D1SolidColorBrush,
    spark: OnceCell<Vec<ID2D1Bitmap>>,
    crab: OnceCell<Vec<ID2D1Bitmap>>,
    logo: OnceCell<Vec<ID2D1Bitmap>>,
}

#[derive(Clone, Copy)]
pub enum Font {
    Ui10,
    Ui11,
    Ui12,
    Ui15,
    /// Right-aligned.
    Mono12,
}

pub struct Painter {
    factory: ID2D1Factory,
    write: IDWriteFactory,
    fonts: [IDWriteTextFormat; 5], // in Font's order
    scaled: Vec<Scaled>,
}

impl Painter {
    pub fn new() -> Result<Self> {
        // SAFETY: factory and format creation with valid, static arguments.
        unsafe {
            let factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let format = |font, size| -> Result<IDWriteTextFormat> {
                let f = write.CreateTextFormat(
                    font,
                    None,
                    DWRITE_FONT_WEIGHT_NORMAL,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!("en-us"),
                )?;
                f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                let trimming = DWRITE_TRIMMING {
                    granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                    ..Default::default()
                };
                f.SetTrimming(&trimming, &write.CreateEllipsisTrimmingSign(&f)?)?;
                Ok(f)
            };
            let ui = w!("Segoe UI");
            let mono = format(w!("Consolas"), 12.0)?;
            mono.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING)?;
            let fonts = [
                format(ui, 10.0)?,
                format(ui, 11.0)?,
                format(ui, 12.0)?,
                format(ui, 15.0)?,
                mono,
            ];
            Ok(Self {
                factory,
                write,
                fonts,
                scaled: Vec::new(),
            })
        }
    }

    /// Width of a line of text.
    pub fn measure(&self, text: &str, font: Font) -> f32 {
        let utf16: Vec<u16> = text.encode_utf16().collect();
        let mut metrics = DWRITE_TEXT_METRICS::default();
        // SAFETY: `metrics` is a live value of the right type.
        let measured = unsafe {
            self.write
                .CreateTextLayout(&utf16, &self.fonts[font as usize], f32::MAX, 100.0)
                .and_then(|layout| layout.GetMetrics(&mut metrics))
        };
        measured.map_or(0.0, |()| metrics.widthIncludingTrailingWhitespace)
    }

    /// Draw a whole surface.
    pub fn paint(
        &mut self,
        surface: &Surface,
        scale: f32,
        draw: impl FnOnce(&Canvas),
    ) -> Result<()> {
        let at = match self.scaled.iter().position(|s| s.scale == scale) {
            Some(at) => at,
            None => {
                // shortcut: at most 4 scales are kept, raise it for more differently scaled monitors
                self.scaled.truncate(3);
                self.scaled.insert(0, Scaled::new(&self.factory, scale)?);
                0
            }
        };
        let canvas = Canvas {
            painter: self,
            scaled: &self.scaled[at],
            width: surface.width as f32 / scale,
            height: surface.height as f32 / scale,
        };
        let bounds = RECT {
            left: 0,
            top: 0,
            right: surface.width,
            bottom: surface.height,
        };
        let target = &canvas.scaled.target;
        // SAFETY: BeginDraw and EndDraw are paired, as nothing between them returns early. If
        // `draw` panics, the next EndDraw fails and the target is replaced.
        let drawn = unsafe {
            target.BindDC(surface.dc, &bounds).and_then(|()| {
                target.BeginDraw();
                target.Clear(None);
                draw(&canvas);
                target.EndDraw(None, None)
            })
        };
        if drawn.is_err() {
            self.scaled.remove(at); // made again on the next change
        }
        drawn
    }
}

/// A surface being drawn, between BeginDraw and EndDraw.
pub struct Canvas<'a> {
    painter: &'a Painter,
    scaled: &'a Scaled,
    pub width: f32,
    pub height: f32,
}

impl Canvas<'_> {
    /// To the nearest whole pixel.
    pub fn snap(&self, v: f32) -> f32 {
        (v * self.scaled.scale).round() / self.scaled.scale
    }

    pub fn measure(&self, text: &str, font: Font) -> f32 {
        self.painter.measure(text, font)
    }

    fn brush(&self, argb: u32) -> &ID2D1SolidColorBrush {
        // SAFETY: plain property setter.
        unsafe { self.scaled.brush.SetColor(&color(argb)) };
        &self.scaled.brush
    }

    /// A filled box with corners of radius 7 and a thin border, as WPF's Border draws it.
    pub fn frame(&self, area: D2D_RECT_F, fill: u32, border: u32) {
        let line = self.snap(1.0).max(1.0 / self.scaled.scale);
        self.round(inset(area, line), 7.0 - line / 2.0, fill);
        let (r, half) = (7.0, line / 2.0);
        let shape = rounded(inset(area, half), r);
        // SAFETY: see `paint`: drawing has begun, and the brush is the target's own.
        unsafe {
            let brush = self.brush(border);
            let target = &self.scaled.target;
            target.DrawRoundedRectangle(&shape, brush, line, None);
        }
    }

    pub fn round(&self, area: D2D_RECT_F, radius: f32, argb: u32) {
        // SAFETY: as in `frame`.
        unsafe {
            let brush = self.brush(argb);
            let target = &self.scaled.target;
            if radius > 0.0 {
                target.FillRoundedRectangle(&rounded(area, radius), brush);
            } else {
                target.FillRectangle(&area, brush);
            }
        }
    }

    /// A dot `size` wide from `left`; a ring lies inside its edge. `opacity` is the fill's only.
    pub fn dot(&self, left: f32, middle: f32, size: f32, argb: u32, opacity: f32, ring: u32) {
        let radius = size / 2.0 - if ring == 0 { 0.0 } else { 0.5 };
        let shape = D2D1_ELLIPSE {
            point: Vector2 {
                x: left + size / 2.0,
                y: middle,
            },
            radiusX: radius,
            radiusY: radius,
        };
        let alpha = ((argb >> 24) as f32 * opacity).round() as u32;
        // SAFETY: as in `frame`.
        unsafe {
            let target = &self.scaled.target;
            let fill = self.brush(alpha << 24 | argb & 0xFF_FFFF);
            target.FillEllipse(&shape, fill);
            if ring != 0 {
                target.DrawEllipse(&shape, self.brush(ring), 1.0, None);
            }
        }
    }

    pub fn line(&self, from: (f32, f32), to: (f32, f32), argb: u32) {
        let point = |(x, y)| Vector2 { x, y };
        // SAFETY: as in `frame`.
        unsafe {
            let brush = self.brush(argb);
            let target = &self.scaled.target;
            target.DrawLine(point(from), point(to), brush, 1.0, None);
        }
    }

    /// One line, centred vertically in the area and cut with "…" at its right edge.
    pub fn text(&self, text: &str, font: Font, area: D2D_RECT_F, argb: u32) {
        let utf16: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: as in `frame`.
        unsafe {
            self.scaled.target.DrawText(
                &utf16,
                &self.painter.fonts[font as usize],
                &area,
                self.brush(argb),
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }

    /// Draw only inside the area.
    pub fn clipped(&self, area: D2D_RECT_F, draw: impl FnOnce()) {
        // SAFETY: as in `frame`; push and pop are paired.
        unsafe {
            let target = &self.scaled.target;
            target.PushAxisAlignedClip(&area, D2D1_ANTIALIAS_MODE_ALIASED);
            draw();
            target.PopAxisAlignedClip();
        }
    }

    /// An icon in an 18x18 box.
    pub fn icon(&self, icon: Icon, left: f32, middle: f32) {
        let (set, files, tint, frame) = match icon {
            Icon::Dot(argb) => return self.dot(left + 4.5, middle, 9.0, argb, 1.0, 0),
            Icon::Spark(i) => (&self.scaled.spark, SPARK, Some(BRAND), i),
            Icon::Crab(i) => (&self.scaled.crab, CRAB, None, i),
            Icon::Logo => (&self.scaled.logo, LOGO, Some(BRAND), 0),
        };
        if set.get().is_none()
            && let Ok(images) = self.scaled.load(files, tint)
        {
            let _ = set.set(images);
        }
        let Some(bitmap) = set.get().and_then(|images| images.get(frame)) else {
            return;
        };
        // SAFETY: as in `frame`; the bitmap is the target's own.
        unsafe {
            let size = bitmap.GetSize();
            let l = self.snap(left + (ICON - size.width) / 2.0);
            let t = self.snap(middle - size.height / 2.0);
            self.scaled.target.DrawBitmap(
                bitmap,
                Some(&rect(l, t, l + size.width, t + size.height)),
                1.0,
                D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR, // already at its final size
                None,
            );
        }
    }
}

impl Scaled {
    fn new(factory: &ID2D1Factory, scale: f32) -> Result<Self> {
        let properties = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: PIXELS,
            dpiX: 96.0 * scale,
            dpiY: 96.0 * scale,
            ..Default::default()
        };
        // SAFETY: plain creation calls with live arguments.
        unsafe {
            let target = factory.CreateDCRenderTarget(&properties)?;
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let brush = target.CreateSolidColorBrush(&color(0), None)?;
            Ok(Self {
                scale,
                target,
                brush,
                spark: OnceCell::new(),
                crab: OnceCell::new(),
                logo: OnceCell::new(),
            })
        }
    }

    fn load(&self, files: &[&'static [u8]], tint: Option<u32>) -> Result<Vec<ID2D1Bitmap>> {
        // SAFETY: COM is initialised on this thread at startup.
        let wic: IWICImagingFactory =
            unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)? };
        let decode = |png: &&'static [u8]| decode(&wic, &self.target, png, self.scale, tint);
        files.iter().map(decode).collect()
    }
}

const PIXELS: D2D1_PIXEL_FORMAT = D2D1_PIXEL_FORMAT {
    format: DXGI_FORMAT_B8G8R8A8_UNORM,
    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
};

/// Decode a PNG, fitted into the icon's box at its final pixel size. A tint is filled through the
/// image's alpha, as the WPF version does with an opacity mask.
fn decode(
    wic: &IWICImagingFactory,
    target: &ID2D1DCRenderTarget,
    png: &'static [u8],
    scale: f32,
    tint: Option<u32>,
) -> Result<ID2D1Bitmap> {
    // SAFETY: the stream reads static memory, and the pixel buffer matches the stride and size
    // passed with it.
    unsafe {
        let stream = wic.CreateStream()?;
        stream.InitializeFromMemory(png)?;
        let decoder =
            wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        let converter = wic.CreateFormatConverter()?;
        converter.Initialize(
            &decoder.GetFrame(0)?,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let (mut w, mut h) = (0, 0);
        converter.GetSize(&mut w, &mut h)?;
        let fit = ICON * scale / w.max(h).max(1) as f32;
        let size = |v: u32| ((v as f32 * fit).round() as u32).max(1);
        let (w, h) = (size(w), size(h));
        let scaler = wic.CreateBitmapScaler()?;
        scaler.Initialize(&converter, w, h, WICBitmapInterpolationModeFant)?;
        let mut pixels = vec![0u8; (w * h * 4) as usize];
        scaler.CopyPixels(std::ptr::null(), w * 4, &mut pixels)?;
        if let Some(argb) = tint {
            let bgr = argb.to_le_bytes();
            for p in pixels.as_chunks_mut::<4>().0 {
                for c in 0..3 {
                    p[c] = (u16::from(bgr[c]) * u16::from(p[3]) / 255) as u8;
                }
            }
        }
        let properties = D2D1_BITMAP_PROPERTIES {
            pixelFormat: PIXELS,
            dpiX: 96.0 * scale,
            dpiY: 96.0 * scale,
        };
        target.CreateBitmap(
            D2D_SIZE_U {
                width: w,
                height: h,
            },
            Some(pixels.as_ptr().cast()),
            w * 4,
            &properties,
        )
    }
}

fn color(argb: u32) -> D2D1_COLOR_F {
    let [b, g, r, a] = argb.to_le_bytes().map(|c| f32::from(c) / 255.0);
    D2D1_COLOR_F { r, g, b, a }
}

pub fn rect(left: f32, top: f32, right: f32, bottom: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left,
        top,
        right,
        bottom,
    }
}

fn inset(r: D2D_RECT_F, by: f32) -> D2D_RECT_F {
    rect(r.left + by, r.top + by, r.right - by, r.bottom - by)
}

fn rounded(rect: D2D_RECT_F, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect,
        radiusX: radius,
        radiusY: radius,
    }
}
