//! DirectWrite reference path for the loose-plan preview (LLP 1197 D3).
use display::{
    frame::Grid,
    paint::{Label, Native, View},
    Frame, Rect,
};
use exact_scene::{
    text::{AxisOffer, Measurement, StyledPlatform, WhiteSpace},
    Metrics, TextStyle,
};
use std::{cell::Cell, rc::Rc};
use windows::{
    core::{w, Result, HRESULT},
    Win32::{
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Imaging::*,
        },
        System::Com::*,
    },
};
use windows_numerics::{Matrix3x2, Vector2};

#[derive(Clone)]
struct Measurer {
    factory: IDWriteFactory,
    failure: Rc<Cell<Option<HRESULT>>>,
}

struct Style {
    size: f32,
    weight: u16,
    italic: bool,
    rtl: bool,
    space: WhiteSpace,
}

fn content(text: &str, space: WhiteSpace) -> Vec<u16> {
    if matches!(space, WhiteSpace::Pre | WhiteSpace::PreWrap) {
        return text.encode_utf16().collect();
    }
    let mut chars = Vec::new();
    let mut pending = false;
    for unit in text.encode_utf16() {
        match unit {
            10 if space == WhiteSpace::PreLine => {
                pending = false;
                chars.push(10);
            }
            9 | 10 | 12 | 13 | 32 => pending = !chars.is_empty() && chars.last() != Some(&10),
            _ => {
                if pending {
                    chars.push(32);
                    pending = false;
                }
                chars.push(unit);
            }
        }
    }
    chars
}

impl Measurer {
    fn layout(
        &self,
        text: &str,
        style: &Style,
        width: f32,
        height: f32,
    ) -> Result<IDWriteTextLayout> {
        let chars = content(text, style.space);
        unsafe {
            let format = self.factory.CreateTextFormat(
                w!("Segoe UI"),
                None,
                DWRITE_FONT_WEIGHT(i32::from(style.weight)),
                if style.italic {
                    DWRITE_FONT_STYLE_ITALIC
                } else {
                    DWRITE_FONT_STYLE_NORMAL
                },
                DWRITE_FONT_STRETCH_NORMAL,
                style.size.max(0.01),
                w!(""),
            )?;
            if style.rtl {
                format.SetReadingDirection(DWRITE_READING_DIRECTION_RIGHT_TO_LEFT)?;
            }
            format.SetWordWrapping(
                if matches!(style.space, WhiteSpace::Pre | WhiteSpace::Nowrap) {
                    DWRITE_WORD_WRAPPING_NO_WRAP
                } else {
                    DWRITE_WORD_WRAPPING_WHOLE_WORD
                },
            )?;
            self.factory
                .CreateTextLayout(&chars, &format, width.max(1.), height.max(1.))
        }
    }

    fn metrics(&self, request: &Measurement<'_>) -> Result<Metrics> {
        let joined: String;
        let text = if let [run] = request.runs {
            run.text.as_ref()
        } else {
            joined = request.runs.iter().map(|run| run.text.as_ref()).collect();
            &joined
        };
        let face = request
            .runs
            .first()
            .map_or(request.paragraph.strut, |run| run.style);
        let style = Style {
            size: face.font_size,
            weight: face.font_weight,
            italic: face.font_style as u8 != 0,
            rtl: request.paragraph.direction as u8 != 0,
            space: request.paragraph.white_space,
        };
        let width = match request.width {
            AxisOffer::MinContent => 1.,
            AxisOffer::MaxContent => 16_777_216.,
            AxisOffer::Definite(width) => width.round(),
        };
        let layout = self.layout(text, &style, width, 16_777_216.)?;
        unsafe {
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m)?;
            let mut lines = vec![DWRITE_LINE_METRICS::default(); m.lineCount as usize];
            layout.GetLineMetrics(Some(&mut lines), &mut m.lineCount)?;
            Ok(Metrics::new(
                m.width.ceil(),
                m.height.ceil(),
                lines.first().map_or(0., |l| l.baseline),
            ))
        }
    }
}

impl StyledPlatform for Measurer {
    fn measure(&self, request: &Measurement<'_>) -> Metrics {
        self.metrics(request).unwrap_or_else(|e| {
            // Measurement is infallible. Refuse the entire frame before publication.
            self.failure.set(Some(e.code()));
            Metrics::new(0., 0., 0.)
        })
    }
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

// Bound scratch space even for a paragraph much larger than the viewport.
const TILE: i32 = 256;
pub(super) struct Labels {
    pub(super) grid: Grid,
    pub(super) shown: Grid,
    measure: Measurer,
    target: ID2D1RenderTarget,
    bitmap: IWICBitmap,
    pixels: Vec<u8>,
    _apartment: Apartment,
}

impl Labels {
    pub(super) fn new() -> Result<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
            let apartment = Apartment;
            let wic: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let bitmap = wic.CreateBitmap(
                TILE as u32,
                TILE as u32,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapCacheOnLoad,
            )?;
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let target = d2d.CreateWicBitmapRenderTarget(
                &bitmap,
                &D2D1_RENDER_TARGET_PROPERTIES {
                    r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: 96.,
                    dpiY: 96.,
                    ..Default::default()
                },
            )?;
            target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            Ok(Self {
                grid: Grid::ONE,
                shown: Grid::ONE,
                measure: Measurer {
                    factory: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
                    failure: Rc::default(),
                },
                target,
                bitmap,
                pixels: vec![0; (TILE * TILE * 4) as usize],
                _apartment: apartment,
            })
        }
    }

    pub(super) fn platform(&self) -> Box<dyn StyledPlatform> {
        Box::new(self.measure.clone())
    }

    pub(super) fn check(&self) -> std::result::Result<(), String> {
        match self.measure.failure.get() {
            Some(code) => Err(format!("Windows label failed: {code:?}")),
            None => Ok(()),
        }
    }

    fn draw(&mut self, view: &View<'_>, frame: &mut Frame, label: Label<'_>) -> Result<()> {
        let clip = self.grid.clip(label.clip).within(frame.bounds());
        if clip.rect.is_empty() || label.text.is_empty() || label.ink & 255 == 0 {
            return Ok(());
        }
        let id = match view
            .snapshot
            .item(label.id)
            .map(|item| item.children.as_slice())
        {
            Some([child]) if label.button => *child,
            _ => label.id,
        };
        let meta = view.companion.nodes.get(&id);
        let paragraph = meta.and_then(|m| m.paragraph).unwrap_or_default();
        let style = Style {
            size: if paragraph.size > 0. {
                paragraph.size
            } else {
                16.
            },
            weight: match paragraph.weight {
                0 => 400,
                weight => weight,
            },
            italic: meta.is_some_and(|m| m.font_slant != 0),
            rtl: paragraph.rtl.unwrap_or(false),
            space: label.white_space,
        };
        let rect = label.rect;
        let layout = self
            .measure
            .layout(label.text, &style, rect.w as f32, rect.h as f32)?;
        unsafe {
            let alignment = view
                .snapshot
                .row::<TextStyle>(id)
                .map_or(0, |(s, _)| s.alignment);
            if label.button || alignment == 2 {
                layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            } else if matches!(alignment, 1 | 3) && (alignment == 3) != style.rtl {
                layout.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING)?;
            }
            if label.button {
                layout.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            }
            let edges = layout.GetOverhangMetrics()?;
            let (sx, sy) = self.grid.scale();
            let rect = self.grid.rect(rect);
            let left = rect.x - (edges.left * sx).ceil() as i32 - 2;
            let top = rect.y - (edges.top * sy).ceil() as i32 - 2;
            let ink = Rect {
                x: left,
                y: top,
                w: rect.x + rect.w + (edges.right * sx).ceil() as i32 + 2 - left,
                h: rect.y + rect.h + (edges.bottom * sy).ceil() as i32 + 2 - top,
            }
            .intersect(clip.rect);
            if ink.is_empty() {
                return Ok(());
            }
            let [r, g, b, _] = label.ink.to_be_bytes().map(|v| f32::from(v) / 255.);
            let brush = self
                .target
                .CreateSolidColorBrush(&D2D1_COLOR_F { r, g, b, a: 1. }, None)?;
            for y in (ink.y..ink.y + ink.h).step_by(TILE as usize) {
                for x in (ink.x..ink.x + ink.w).step_by(TILE as usize) {
                    let w = (ink.x + ink.w - x).min(TILE);
                    let h = (ink.y + ink.h - y).min(TILE);
                    self.target.BeginDraw();
                    self.target.Clear(None);
                    // Keep the logical line breaks. Only the tile origin
                    // changes between draws of the same paragraph.
                    self.target.SetTransform(&Matrix3x2 {
                        M11: sx,
                        M22: sy,
                        M31: (rect.x - x) as f32,
                        M32: (rect.y - y) as f32,
                        ..Default::default()
                    });
                    self.target.DrawTextLayout(
                        Vector2::default(),
                        &layout,
                        &brush,
                        D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                    );
                    self.target.EndDraw(None, None)?;
                    self.bitmap.CopyPixels(
                        &WICRect {
                            X: 0,
                            Y: 0,
                            Width: w,
                            Height: h,
                        },
                        w as u32 * 4,
                        &mut self.pixels,
                    )?;
                    for dy in 0..h {
                        let (a, b) = clip.columns(y + dy, x, x + w);
                        for col in a..b {
                            let pixel = &mut frame.pixels
                                [(y + dy) as usize * frame.width as usize + col as usize];
                            let start = ((dy * w + col - x) * 4) as usize;
                            blend(pixel, &self.pixels[start..start + 4], label.ink & 255);
                        }
                    }
                }
            }
        }
        Ok(())
    }
}

fn blend(pixel: &mut u32, bgra: &[u8], opacity: u32) {
    let alpha = u32::from(bgra[3]) * opacity;
    if alpha == 0 {
        return;
    }
    let channel = |i: usize| {
        let shift = i * 8;
        let sum = u32::from(bgra[i]) * opacity * 255 + (*pixel >> shift & 255) * (65025 - alpha);
        ((sum + 32512) / 65025).min(255) << shift
    };
    *pixel = 0xff000000 | channel(0) | channel(1) | channel(2);
}

impl Native for Labels {
    fn grid(&self) -> Grid {
        self.grid
    }

    fn label(&mut self, view: &View<'_>, frame: &mut Frame, label: Label<'_>) -> bool {
        if let Err(e) = self.draw(view, frame, label) {
            self.measure.failure.set(Some(e.code()));
        }
        true
    }
}
