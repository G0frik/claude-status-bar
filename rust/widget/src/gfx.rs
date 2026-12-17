//! Drawing: Direct2D's software target and DirectWrite into a bitmap, shown with
//! UpdateLayeredWindow. COM objects are released by the `windows` crate on drop; the GDI
//! objects are owned by [`Surface`].

use windows::Win32::Foundation::{COLORREF, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::WindowsAndMessaging::{ULW_ALPHA, UpdateLayeredWindow};
use windows::core::{Result, w};
use windows_numerics::Vector2;

pub const WINDOW_WIDTH: f32 = 320.0;
const PILL_WIDTH: f32 = 230.0; // border, padding, icon, label and timer columns
const ICON: f32 = 18.0;

const BRAND: u32 = 0xFFD9_7757;
pub const AMBER: u32 = 0xFFF2_BA2E;
pub const BLUE: u32 = 0xFF5B_A4E6;

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Spark(usize),
    Crab(usize),
    Logo,
    Dot(u32),
}

/// Everything the pill shows; it is redrawn only when this changes.
#[derive(Clone, PartialEq)]
pub struct Scene {
    pub x: i32,
    pub y: i32,
    pub height: i32,
    pub scale: f32,
    pub label: String,
    pub timer: String,
    pub icon: Icon,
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
struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    width: i32,
    height: i32,
}

impl Surface {
    fn new(width: i32, height: i32) -> Result<Self> {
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

/// Resources for one scale factor.
struct Scaled {
    scale: f32,
    target: ID2D1DCRenderTarget,
    spark: Vec<ID2D1Bitmap>,
    crab: Vec<ID2D1Bitmap>,
    logo: Vec<ID2D1Bitmap>,
}

pub struct Painter {
    factory: ID2D1Factory,
    label: IDWriteTextFormat,
    timer: IDWriteTextFormat,
    scaled: Option<Scaled>,
    surface: Option<Surface>,
    crab_style: bool,
}

impl Painter {
    pub fn new(crab_style: bool) -> Result<Self> {
        // SAFETY: factory and format creation with valid, static arguments.
        unsafe {
            let factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let format = |font| -> Result<IDWriteTextFormat> {
                let f = write.CreateTextFormat(
                    font,
                    None,
                    DWRITE_FONT_WEIGHT_NORMAL,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    12.0,
                    w!("en-us"),
                )?;
                f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                f.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                Ok(f)
            };
            let label = format(w!("Segoe UI"))?;
            let trimming = DWRITE_TRIMMING {
                granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                ..Default::default()
            };
            label.SetTrimming(&trimming, &write.CreateEllipsisTrimmingSign(&label)?)?;
            let timer = format(w!("Consolas"))?;
            timer.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING)?;
            Ok(Self {
                factory,
                label,
                timer,
                scaled: None,
                surface: None,
                crab_style,
            })
        }
    }

    pub fn show(&mut self, hwnd: HWND, scene: &Scene) -> Result<()> {
        let width = (WINDOW_WIDTH * scene.scale).round() as i32;
        if self.scaled.as_ref().is_none_or(|s| s.scale != scene.scale) {
            self.scaled = Some(Scaled::new(&self.factory, scene.scale, self.crab_style)?);
        }
        if self
            .surface
            .as_ref()
            .is_none_or(|s| (s.width, s.height) != (width, scene.height))
        {
            self.surface = Some(Surface::new(width, scene.height)?);
        }
        let (Some(scaled), Some(surface)) = (&self.scaled, &self.surface) else {
            return Ok(());
        };
        if let Err(e) = self.draw(scaled, surface, scene) {
            self.scaled = None; // made again on the next change
            return Err(e);
        }
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
            ..Default::default()
        };
        // SAFETY: the DC holds a bitmap of exactly the size passed, and the pointers are to locals.
        unsafe {
            UpdateLayeredWindow(
                hwnd,
                None,
                Some(&POINT {
                    x: scene.x,
                    y: scene.y,
                }),
                Some(&SIZE {
                    cx: width,
                    cy: scene.height,
                }),
                Some(surface.dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
        }
    }

    fn draw(&self, scaled: &Scaled, surface: &Surface, scene: &Scene) -> Result<()> {
        let t = &scaled.target;
        let height = scene.height as f32 / scene.scale;
        let (left, right) = (WINDOW_WIDTH - PILL_WIDTH, WINDOW_WIDTH);
        let middle = height / 2.0;
        let bounds = RECT {
            left: 0,
            top: 0,
            right: surface.width,
            bottom: surface.height,
        };
        // SAFETY: all COM objects belong to `scaled.target`; BeginDraw and EndDraw are paired
        // because nothing between them returns early once drawing has begun.
        unsafe {
            let brush = t.CreateSolidColorBrush(&color(0x5926_2626), None)?;
            t.BindDC(surface.dc, &bounds)?;
            t.BeginDraw();
            t.Clear(None);
            t.FillRoundedRectangle(
                &rounded(left + 1.0, 4.0, right - 1.0, height - 4.0, 6.5),
                &brush,
            );
            brush.SetColor(&color(0x22FF_FFFF));
            t.DrawRoundedRectangle(
                &rounded(left + 0.5, 3.5, right - 0.5, height - 3.5, 7.0),
                &brush,
                1.0,
                None,
            );

            let x = left + 10.0;
            let frame = match scene.icon {
                Icon::Spark(i) => scaled.spark.get(i),
                Icon::Crab(i) => scaled.crab.get(i),
                Icon::Logo => scaled.logo.first(),
                Icon::Dot(argb) => {
                    brush.SetColor(&color(argb));
                    let center = Vector2 {
                        x: x + ICON / 2.0,
                        y: middle,
                    };
                    t.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: center,
                            radiusX: 4.5,
                            radiusY: 4.5,
                        },
                        &brush,
                    );
                    None
                }
            };
            if let Some(bitmap) = frame {
                let size = bitmap.GetSize();
                let snap = |v: f32| (v * scene.scale).round() / scene.scale;
                let (l, u) = (
                    snap(x + (ICON - size.width) / 2.0),
                    snap(middle - size.height / 2.0),
                );
                t.DrawBitmap(
                    bitmap,
                    Some(&rect(l, u, l + size.width, u + size.height)),
                    1.0,
                    D2D1_BITMAP_INTERPOLATION_MODE_NEAREST_NEIGHBOR, // already at its final size
                    None,
                );
            }

            let x = x + ICON + 8.0;
            brush.SetColor(&color(0xFFF0_F0F0));
            self.text(
                t,
                &scene.label,
                &self.label,
                rect(x, 0.0, x + 135.0, height),
                &brush,
            );
            brush.SetColor(&color(0xFFC0_C0C0));
            self.text(
                t,
                &scene.timer,
                &self.timer,
                rect(x + 135.0, 0.0, x + 181.0, height),
                &brush,
            );
            t.EndDraw(None, None)
        }
    }

    fn text(
        &self,
        target: &ID2D1DCRenderTarget,
        text: &str,
        format: &IDWriteTextFormat,
        area: D2D_RECT_F,
        brush: &ID2D1SolidColorBrush,
    ) {
        let utf16: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: called between BeginDraw and EndDraw with resources of the same target.
        unsafe {
            target.DrawText(
                &utf16,
                format,
                &area,
                brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }
}

impl Scaled {
    fn new(factory: &ID2D1Factory, scale: f32, crab_style: bool) -> Result<Self> {
        let properties = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: PIXELS,
            dpiX: 96.0 * scale,
            dpiY: 96.0 * scale,
            ..Default::default()
        };
        // SAFETY: plain creation calls; main.rs initialised COM on this thread.
        unsafe {
            let target = factory.CreateDCRenderTarget(&properties)?;
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let wic: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let load = |files: &[&'static [u8]], tint| -> Result<Vec<ID2D1Bitmap>> {
                files
                    .iter()
                    .map(|png| decode(&wic, &target, png, scale, tint))
                    .collect()
            };
            let spark = if crab_style {
                vec![]
            } else {
                load(SPARK, Some(BRAND))?
            };
            let crab = if crab_style {
                load(CRAB, None)?
            } else {
                vec![]
            };
            let logo = load(LOGO, Some(BRAND))?;
            Ok(Self {
                scale,
                target,
                spark,
                crab,
                logo,
            })
        }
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

fn rect(left: f32, top: f32, right: f32, bottom: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left,
        top,
        right,
        bottom,
    }
}

fn rounded(left: f32, top: f32, right: f32, bottom: f32, radius: f32) -> D2D1_ROUNDED_RECT {
    D2D1_ROUNDED_RECT {
        rect: rect(left, top, right, bottom),
        radiusX: radius,
        radiusY: radius,
    }
}
