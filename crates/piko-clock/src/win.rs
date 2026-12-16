//! Windows backend: regional formatting through the NLS API, text through DirectWrite.

use piko_core::config::{Clock, ClockDate, ClockHours, ClockPosition, ClockStyle, parse_color};
use windows::Win32::Foundation::{RECT, SYSTEMTIME};
use windows::Win32::Globalization::{
    DATE_SHORTDATE, GetDateFormatEx, GetLocaleInfoEx, GetTimeFormatEx, LOCALE_SMONTHDAY,
    TIME_NOSECONDS,
};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_RENDER_TARGET_PROPERTIES,
    D2D1_RENDER_TARGET_TYPE_SOFTWARE, D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE,
    D2D1CreateFactory, ID2D1Factory,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_FEATURE, DWRITE_FONT_FEATURE_TAG_LINING_FIGURES,
    DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_ITALIC,
    DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_NORMAL,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_TEXT_METRICS, DWRITE_TEXT_RANGE, DWRITE_WORD_WRAPPING_NO_WRAP, DWriteCreateFactory,
    IDWriteFactory, IDWriteTextLayout, IDWriteTextLayout1,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, SelectObject,
};
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::core::{BOOL, HSTRING, Interface, PCWSTR, w};
use windows_numerics::Vector2;

use crate::shadow::add_shadow;
use crate::{ClockError, ClockFace, ClockText, Metrics};

fn os(context: &'static str) -> impl Fn(windows::core::Error) -> ClockError {
    move |err| ClockError::Os { context, message: err.message() }
}

/// The local time right now.
pub fn local_time() -> SYSTEMTIME {
    unsafe { GetLocalTime() }
}

impl ClockText {
    /// The current local time and date, formatted for the user's locale.
    pub fn now(config: &Clock) -> Self {
        Self::at(config, &local_time())
    }

    pub(crate) fn at(config: &Clock, time: &SYSTEMTIME) -> Self {
        let picture = match (config.hours, config.seconds) {
            (ClockHours::System, _) => None,
            (ClockHours::H24, false) => Some(w!("HH':'mm")),
            (ClockHours::H24, true) => Some(w!("HH':'mm':'ss")),
            (ClockHours::H12, false) => Some(w!("h':'mm tt")),
            (ClockHours::H12, true) => Some(w!("h':'mm':'ss tt")),
        };
        let flags =
            if picture.is_none() && !config.seconds { TIME_NOSECONDS } else { Default::default() };
        let mut buffer = [0u16; 80];
        let len = unsafe {
            GetTimeFormatEx(
                PCWSTR::null(),
                flags,
                Some(time),
                picture.unwrap_or(PCWSTR::null()),
                Some(&mut buffer),
            )
        };
        let time_text = match len {
            n if n > 1 => String::from_utf16_lossy(&buffer[..n as usize - 1]),
            _ => format!("{:02}:{:02}", time.wHour, time.wMinute),
        };

        let date = config.date.then(|| date_text(config, time));
        Self { time: time_text, date }
    }
}

/// Seconds and milliseconds of the current local time, for scheduling the next update.
pub fn second_and_millisecond() -> (u32, u32) {
    let now = local_time();
    (u32::from(now.wSecond), u32::from(now.wMilliseconds))
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

fn date_text(config: &Clock, time: &SYSTEMTIME) -> String {
    // The locale's own month-and-day order, e.g. "d MMMM" or "MMMM d".
    let month_day = || {
        let mut buffer = [0u16; 80];
        let len = unsafe { GetLocaleInfoEx(PCWSTR::null(), LOCALE_SMONTHDAY, Some(&mut buffer)) };
        match len {
            n if n > 1 => String::from_utf16_lossy(&buffer[..n as usize - 1]),
            _ => "d MMMM".to_owned(),
        }
    };
    let custom = config.date_pattern.trim();
    let picture = match config.date_format {
        ClockDate::Numeric => None,
        ClockDate::Custom if !custom.is_empty() => Some(custom.to_owned()),
        ClockDate::Short => Some(format!("ddd, {}", month_day().replace("MMMM", "MMM"))),
        ClockDate::Long | ClockDate::Custom => Some(format!("dddd, {}", month_day())),
    };
    let flags = if picture.is_none() { DATE_SHORTDATE } else { Default::default() };
    let picture = picture.map(HSTRING::from);
    let mut buffer = [0u16; 200];
    let len = unsafe {
        GetDateFormatEx(
            PCWSTR::null(),
            flags,
            Some(time),
            picture.as_ref().map_or(PCWSTR::null(), |p| PCWSTR(p.as_ptr())),
            Some(&mut buffer),
            PCWSTR::null(),
        )
    };
    let text = match len {
        n if n > 1 => String::from_utf16_lossy(&buffer[..n as usize - 1]),
        _ => format!("{}-{:02}-{:02}", time.wYear, time.wMonth, time.wDay),
    };
    // Day names are lowercase in many languages; a date of ours starts with one.
    let named = match config.date_format {
        ClockDate::Long | ClockDate::Short => true,
        ClockDate::Custom => custom.is_empty(),
        ClockDate::Numeric => false,
    };
    match (config.date_uppercase, named) {
        (true, _) => text.to_uppercase(),
        (false, true) => capitalize(&text),
        (false, false) => text,
    }
}

struct Typeface {
    family: HSTRING,
    time_weight: i32,
    date_weight: i32,
}

fn typeface(config: &Clock) -> Typeface {
    let (family, time_weight, date_weight) = match config.style {
        ClockStyle::Modern => ("Segoe UI Variable Display", 600, 500),
        ClockStyle::Thin => ("Segoe UI Variable Display", 300, 400),
        ClockStyle::Serif => ("Sitka Display", 500, 400),
        ClockStyle::Mono => ("Cascadia Mono", 400, 400),
    };
    // A font of the user's choice starts from its regular weight, which every font has.
    let (family, time_weight, date_weight) = if config.font.is_empty() {
        (family, time_weight, date_weight)
    } else {
        (config.font.as_str(), 400, 400)
    };
    let (time_weight, date_weight) = match i32::from(config.weight) {
        0 => (time_weight, date_weight),
        weight => (weight, weight.clamp(300, 600)),
    };
    Typeface { family: HSTRING::from(family), time_weight, date_weight }
}

fn color(text: &str, alpha: f32) -> D2D1_COLOR_F {
    let [r, g, b] = parse_color(text).unwrap_or([255; 3]);
    D2D1_COLOR_F {
        r: f32::from(r) / 255.0,
        g: f32::from(g) / 255.0,
        b: f32::from(b) / 255.0,
        a: alpha,
    }
}

/// Names of the installed font families that hold letters and digits, sorted.
pub fn font_families() -> Result<Vec<String>, ClockError> {
    unsafe {
        let factory: IDWriteFactory =
            DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).map_err(os("DWriteCreateFactory"))?;
        let mut collection = None;
        factory
            .GetSystemFontCollection(&mut collection, false)
            .map_err(os("GetSystemFontCollection"))?;
        let Some(collection) = collection else { return Ok(Vec::new()) };
        let mut names = Vec::new();
        for index in 0..collection.GetFontFamilyCount() {
            let Ok(family) = collection.GetFontFamily(index) else { continue };
            let symbols = family
                .GetFirstMatchingFont(
                    DWRITE_FONT_WEIGHT_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    DWRITE_FONT_STYLE_NORMAL,
                )
                .is_ok_and(|font| font.IsSymbolFont().as_bool());
            let Ok(strings) = family.GetFamilyNames() else { continue };
            let (mut at, mut found) = (0u32, BOOL(0));
            if strings.FindLocaleName(w!("en-us"), &mut at, &mut found).is_err() || !found.as_bool()
            {
                at = 0;
            }
            let Ok(len) = strings.GetStringLength(at) else { continue };
            let mut buffer = vec![0u16; len as usize + 1];
            if symbols || strings.GetString(at, &mut buffer).is_err() {
                continue;
            }
            names.push(String::from_utf16_lossy(&buffer[..len as usize]));
        }
        names.sort_by_key(|name| name.to_lowercase());
        names.dedup();
        Ok(names)
    }
}

/// One line of the clock: the time or the date.
struct Line<'a> {
    text: &'a str,
    weight: i32,
    /// Font size in pixels.
    size: f32,
    /// Extra space between characters, in ems.
    spacing: f32,
    /// Draw letters ("AM") smaller than the digits.
    shrink_letters: bool,
}

/// Draws clock faces. Create one and keep it; it owns the Direct2D and DirectWrite factories.
pub struct Renderer {
    d2d: ID2D1Factory,
    dwrite: IDWriteFactory,
}

impl Renderer {
    pub fn new() -> Result<Self, ClockError> {
        unsafe {
            Ok(Self {
                d2d: D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)
                    .map_err(os("D2D1CreateFactory"))?,
                dwrite: DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)
                    .map_err(os("DWriteCreateFactory"))?,
            })
        }
    }

    /// How much transparent border [`Renderer::render`] leaves around the text.
    pub fn inset(metrics: &Metrics) -> i32 {
        let (radius, offset) = shadow_shape(metrics);
        (radius * 3 + offset) as i32
    }

    fn layout(
        &self,
        line: Line<'_>,
        family: &HSTRING,
        italic: bool,
    ) -> Result<(IDWriteTextLayout, DWRITE_TEXT_METRICS), ClockError> {
        let Line { text, weight, size, spacing, shrink_letters } = line;
        unsafe {
            let format = self
                .dwrite
                .CreateTextFormat(
                    family,
                    None,
                    DWRITE_FONT_WEIGHT(weight),
                    if italic { DWRITE_FONT_STYLE_ITALIC } else { DWRITE_FONT_STYLE_NORMAL },
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!(""),
                )
                .map_err(os("CreateTextFormat"))?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP).map_err(os("SetWordWrapping"))?;
            let utf16: Vec<u16> = text.encode_utf16().collect();
            let layout = self
                .dwrite
                .CreateTextLayout(&utf16, &format, 16384.0, 16384.0)
                .map_err(os("CreateTextLayout"))?;

            let everything = DWRITE_TEXT_RANGE { startPosition: 0, length: utf16.len() as u32 };
            // Fixed-width digits, so the clock does not wobble as the time changes.
            let typography = self.dwrite.CreateTypography().map_err(os("CreateTypography"))?;
            // Lining ones too: old-style figures of serif faces dip into the date below.
            for tag in
                [DWRITE_FONT_FEATURE_TAG_TABULAR_FIGURES, DWRITE_FONT_FEATURE_TAG_LINING_FIGURES]
            {
                typography
                    .AddFontFeature(DWRITE_FONT_FEATURE { nameTag: tag, parameter: 1 })
                    .map_err(os("AddFontFeature"))?;
            }
            layout.SetTypography(&typography, everything).map_err(os("SetTypography"))?;
            if spacing != 0.0 {
                // Half on each side of every character keeps the text centred where it was.
                let half = size * spacing / 2.0;
                layout
                    .cast::<IDWriteTextLayout1>()
                    .and_then(|layout| layout.SetCharacterSpacing(half, half, 0.0, everything))
                    .map_err(os("SetCharacterSpacing"))?;
            }

            if shrink_letters {
                // "AM"/"PM" and the like sit next to the digits at a fraction of their size.
                let mut start = None;
                for (index, unit) in utf16.iter().copied().chain([u16::from(b'0')]).enumerate() {
                    let letter = char::from_u32(u32::from(unit))
                        .is_some_and(|c| c.is_alphabetic() || c.is_whitespace() || c == '.');
                    match (letter, start) {
                        (true, None) => start = Some(index),
                        (false, Some(from)) => {
                            let range = DWRITE_TEXT_RANGE {
                                startPosition: from as u32,
                                length: (index - from) as u32,
                            };
                            layout.SetFontSize(size * 0.36, range).map_err(os("SetFontSize"))?;
                            start = None;
                        }
                        _ => {}
                    }
                }
            }

            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics).map_err(os("GetMetrics"))?;
            Ok((layout, metrics))
        }
    }

    /// Renders `text` in the style `config` describes.
    pub fn render(
        &self,
        text: &ClockText,
        config: &Clock,
        metrics: &Metrics,
    ) -> Result<ClockFace, ClockError> {
        use ClockPosition::*;
        let face = typeface(config);
        let (time, time_box) = self.layout(
            Line {
                text: &text.time,
                weight: face.time_weight,
                size: metrics.time_px,
                spacing: config.spacing,
                shrink_letters: true,
            },
            &face.family,
            config.italic,
        )?;
        let date = match &text.date {
            Some(date) => Some(self.layout(
                Line {
                    text: date,
                    weight: face.date_weight,
                    size: metrics.date_px,
                    spacing: if config.date_uppercase { 0.12 } else { 0.0 },
                    shrink_letters: false,
                },
                &face.family,
                config.italic,
            )?),
            None => None,
        };

        let inset = Self::inset(metrics) as f32;
        // Room between the text and the edge of the panel behind it, when there is one.
        let (pad_x, pad_y) = if config.backdrop > 0.0 {
            (metrics.time_px * 0.24, metrics.time_px * 0.12)
        } else {
            (0.0, 0.0)
        };
        // The time's line box has generous room above and below the digits; pull the date in.
        let gap = -metrics.time_px * 0.1;
        let (date_width, date_height) = date
            .as_ref()
            .map_or((0.0, 0.0), |(_, m)| (m.widthIncludingTrailingWhitespace, m.height));
        let text_width = time_box.widthIncludingTrailingWhitespace.max(date_width);
        // Above the time there is less of that room, and the date's descenders need it.
        let gap = if config.date_above { 0.0 } else { gap };
        let below = if date.is_some() { (gap + date_height).max(0.0) } else { 0.0 };
        let text_height = time_box.height + below;
        let width = (text_width + (inset + pad_x) * 2.0).ceil() as i32;
        let height = (text_height + (inset + pad_y) * 2.0).ceil() as i32;
        let (left, top) = (inset + pad_x, inset + pad_y);
        let (time_y, date_y) = if config.date_above && date.is_some() {
            (top + below, top)
        } else {
            (top, top + time_box.height + gap)
        };

        let alignment = match config.position {
            TopLeft | Left | BottomLeft => DWRITE_TEXT_ALIGNMENT_LEADING,
            Top | Center | Bottom => DWRITE_TEXT_ALIGNMENT_CENTER,
            TopRight | Right | BottomRight => DWRITE_TEXT_ALIGNMENT_TRAILING,
        };

        unsafe {
            for layout in [Some(&time), date.as_ref().map(|(layout, _)| layout)].iter().flatten() {
                layout.SetMaxWidth(text_width).map_err(os("SetMaxWidth"))?;
                layout.SetTextAlignment(alignment).map_err(os("SetTextAlignment"))?;
            }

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
            let dc = CreateCompatibleDC(None);
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)
                .map_err(os("CreateDIBSection"));
            let result = bitmap.and_then(|bitmap| {
                let previous = SelectObject(dc, bitmap.into());
                let drawn = (|| -> Result<Vec<u8>, ClockError> {
                    // In software: a hardware target would open a GPU device of its own, which
                    // costs tens of megabytes and a pool of driver threads for a bitmap drawn
                    // once a minute.
                    let target = self
                        .d2d
                        .CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                            pixelFormat: D2D1_PIXEL_FORMAT {
                                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                            },
                            ..Default::default()
                        })
                        .map_err(os("CreateDCRenderTarget"))?;
                    target
                        .BindDC(dc, &RECT { left: 0, top: 0, right: width, bottom: height })
                        .map_err(os("BindDC"))?;
                    let brush = |color: D2D1_COLOR_F| {
                        target
                            .CreateSolidColorBrush(&color, None)
                            .map_err(os("CreateSolidColorBrush"))
                    };
                    let time_brush = brush(color(&config.color, 1.0))?;
                    let date_color = if config.date_color.is_empty() {
                        &config.color
                    } else {
                        &config.date_color
                    };
                    let date_brush = brush(color(date_color, 1.0))?;
                    target.BeginDraw();
                    target.Clear(Some(&D2D1_COLOR_F::default()));
                    target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
                    if config.backdrop > 0.0 {
                        let radius = metrics.time_px * 0.18;
                        let panel = D2D1_ROUNDED_RECT {
                            rect: D2D_RECT_F {
                                left: inset,
                                top: inset,
                                right: width as f32 - inset,
                                bottom: height as f32 - inset,
                            },
                            radiusX: radius,
                            radiusY: radius,
                        };
                        let dark = D2D1_COLOR_F { r: 0.04, g: 0.04, b: 0.06, a: config.backdrop };
                        target.FillRoundedRectangle(&panel, &brush(dark)?);
                    }
                    target.DrawTextLayout(
                        Vector2 { x: left, y: time_y },
                        &time,
                        &time_brush,
                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                    );
                    if let Some((date, _)) = &date {
                        target.DrawTextLayout(
                            Vector2 { x: left, y: date_y },
                            date,
                            &date_brush,
                            D2D1_DRAW_TEXT_OPTIONS_NONE,
                        );
                    }
                    target.EndDraw(None, None).map_err(os("EndDraw"))?;
                    let len = width as usize * height as usize * 4;
                    Ok(std::slice::from_raw_parts(bits as *const u8, len).to_vec())
                })();
                SelectObject(dc, previous);
                let _ = DeleteObject(bitmap.into());
                drawn
            });
            let _ = DeleteDC(dc);

            let mut pixels = result?;
            let (radius, offset) = shadow_shape(metrics);
            if config.shadow > 0.0 {
                let strength = config.shadow.min(1.0);
                add_shadow(&mut pixels, width as usize, height as usize, radius, offset, strength);
            }
            Ok(ClockFace { width: width as u32, height: height as u32, pixels })
        }
    }
}

/// Blur radius and downward offset of the shadow, in pixels.
fn shadow_shape(metrics: &Metrics) -> (usize, usize) {
    let radius = (metrics.time_px * 0.035).round().clamp(2.0, 12.0) as usize;
    let offset = (metrics.time_px * 0.02).round().clamp(1.0, 6.0) as usize;
    (radius, offset)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Area;

    fn afternoon() -> SYSTEMTIME {
        SYSTEMTIME {
            wYear: 2026,
            wMonth: 12,
            wDayOfWeek: 4,
            wDay: 3,
            wHour: 21,
            wMinute: 5,
            wSecond: 9,
            wMilliseconds: 0,
        }
    }

    #[test]
    fn fixed_hour_formats_do_not_depend_on_the_locale() {
        let mut config = Clock { hours: ClockHours::H24, date: false, ..Default::default() };
        assert_eq!(ClockText::at(&config, &afternoon()).time, "21:05");
        config.seconds = true;
        assert_eq!(ClockText::at(&config, &afternoon()).time, "21:05:09");
        config.hours = ClockHours::H12;
        assert!(ClockText::at(&config, &afternoon()).time.starts_with("9:05:09"));
        assert_eq!(ClockText::at(&config, &afternoon()).date, None);
    }

    #[test]
    fn date_names_the_day() {
        let text = ClockText::at(&Clock::default(), &afternoon());
        let date = text.date.unwrap();
        assert!(date.contains('3'), "{date}");
        assert!(date.chars().next().unwrap().is_uppercase(), "{date}");
    }

    #[test]
    fn renders_text_with_a_transparent_border() {
        let renderer = Renderer::new().unwrap();
        let config = Clock::default();
        let area = Area { x: 0, y: 0, width: 1920, height: 1080 };
        let metrics = Metrics::new(&config, area);
        let text = ClockText { time: "21:05".into(), date: Some("Thursday, 3 December".into()) };
        let face = renderer.render(&text, &config, &metrics).unwrap();

        assert_eq!(face.pixels.len(), (face.width * face.height * 4) as usize);
        assert!(face.width > 200 && face.height > 100, "{}x{}", face.width, face.height);
        let alphas: Vec<u8> = face.pixels.as_chunks::<4>().0.iter().map(|p| p[3]).collect();
        assert_eq!(alphas[0], 0, "corners are transparent");
        assert!(alphas.contains(&255), "the text is opaque");
        // Premultiplied: no colour channel exceeds alpha.
        assert!(face.pixels.as_chunks::<4>().0.iter().all(|p| p[0] <= p[3] && p[2] <= p[3]));
    }

    #[test]
    fn date_formats() {
        let date = |config: Clock| ClockText::at(&config, &afternoon()).date.unwrap();
        let custom = Clock {
            date_format: ClockDate::Custom,
            date_pattern: "yyyy-MM-dd".into(),
            ..Default::default()
        };
        assert_eq!(date(custom.clone()), "2026-12-03");
        // An empty pattern falls back to the long date instead of showing nothing.
        assert_eq!(date(Clock { date_pattern: " ".into(), ..custom }), date(Clock::default()));
        let numeric = date(Clock { date_format: ClockDate::Numeric, ..Default::default() });
        assert!(numeric.contains("26") && !numeric.chars().any(char::is_alphabetic), "{numeric}");
        let short = date(Clock { date_format: ClockDate::Short, ..Default::default() });
        assert!(short.len() < date(Clock::default()).len(), "{short}");
        let loud = date(Clock { date_uppercase: true, ..Default::default() });
        assert_eq!(loud, loud.to_uppercase());
    }

    #[test]
    fn colour_font_and_panel_reach_the_bitmap() {
        let renderer = Renderer::new().unwrap();
        let area = Area { x: 0, y: 0, width: 1920, height: 1080 };
        let text = ClockText { time: "21:05".into(), date: None };
        let render =
            |config: &Clock| renderer.render(&text, config, &Metrics::new(config, area)).unwrap();

        let plain = render(&Clock { shadow: 0.0, ..Default::default() });
        let red = render(&Clock { color: "#ff0000".into(), shadow: 0.0, ..Default::default() });
        // BGRA: opaque red text has no blue or green.
        let solid = red.pixels.as_chunks::<4>().0.iter().find(|p| p[3] == 255).unwrap();
        assert_eq!(solid, &[0, 0, 255, 255]);
        assert_eq!((plain.width, plain.height), (red.width, red.height));

        let spaced = render(&Clock { spacing: 0.2, ..Default::default() });
        assert!(spaced.width > plain.width);
        let other = render(&Clock { font: "Consolas".into(), ..Default::default() });
        assert_ne!(other.width, plain.width);
        // A font that is not installed still draws, in a fallback face.
        assert!(
            render(&Clock { font: "No Such Font 123".into(), ..Default::default() }).width > 100
        );

        let panel = render(&Clock { backdrop: 0.5, shadow: 0.0, ..Default::default() });
        assert!(panel.width > plain.width && panel.height > plain.height);
        let inset = Renderer::inset(&Metrics::new(&Clock::default(), area)) as u32;
        let inside = ((panel.height / 2) * panel.width + inset + 3) as usize * 4;
        assert!((120..=135).contains(&panel.pixels[inside + 3]), "{}", panel.pixels[inside + 3]);
    }

    #[test]
    fn lists_installed_fonts() {
        let fonts = font_families().unwrap();
        assert!(fonts.iter().any(|name| name == "Segoe UI"), "{fonts:?}");
        assert!(!fonts.iter().any(|name| name == "Webdings"));
    }
}
