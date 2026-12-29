//! The mini touchpad at the bottom left of the screen, and the short message at the bottom centre.
use crate::actions::glyph;
use crate::core::{Point, Stroke, StrokeExt, p};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::GetDpiForMonitor;
use windows::Win32::UI::HiDpi::MDT_EFFECTIVE_DPI;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};
use windows_numerics::Vector2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tone {
    Plain,
    Understood,
    Problem,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub text: String,
    pub detail: String,
    pub glyph: char,
    pub tone: Tone,
    /// Volume, 0...1.
    pub level: Option<f64>,
    /// How well the drawing fits so far, 0...1.
    pub fit: Option<f64>,
}

impl Message {
    pub fn new(text: impl Into<String>, glyph: char, tone: Tone) -> Message {
        Message { text: text.into(), detail: String::new(), glyph, tone, level: None, fit: None }
    }
    fn waiting() -> Message {
        Message::new("Draw a shape", glyph::TOUCH, Tone::Plain)
    }
    fn drawing() -> Message {
        Message::new("Drawing…", glyph::PEN, Tone::Plain)
    }
}

/// Everything there is to draw.
#[derive(Clone, Debug)]
pub struct Scene {
    pub message: Message,
    pub stroke: Stroke,
    /// Where the line would go next, shown as dots.
    pub rest: Stroke,
    pub pad_size: Point,
    /// The volume strip's share of the width, if it is on.
    pub strip: Option<f64>,
    pub dark: bool,
}

const PAD_WIDTH: f32 = 210.0;
const MARGIN: f32 = 12.0;
const TEXT_HEIGHT: f32 = 50.0;
/// Room around the panel for its shadow.
const SHADOW: f32 = 12.0;

struct Palette {
    panel: D2D1_COLOR_F,
    border: D2D1_COLOR_F,
    pad: D2D1_COLOR_F,
    text: D2D1_COLOR_F,
    faint: D2D1_COLOR_F,
    track: D2D1_COLOR_F,
    accent: D2D1_COLOR_F,
    good: D2D1_COLOR_F,
    bad: D2D1_COLOR_F,
}

fn rgb(hex: u32, a: f32) -> D2D1_COLOR_F {
    let part = |shift: u32| ((hex >> shift) & 0xFF) as f32 / 255.0;
    D2D1_COLOR_F { r: part(16), g: part(8), b: part(0), a }
}

impl Palette {
    fn new(dark: bool) -> Palette {
        if dark {
            Palette { panel: rgb(0x2B2B2B, 0.97), border: rgb(0xFFFFFF, 0.10), pad: rgb(0x1C1C1C, 1.0), text: rgb(0xFFFFFF, 1.0), faint: rgb(0xFFFFFF, 0.62), track: rgb(0xFFFFFF, 0.14), accent: rgb(0x4CA0FF, 1.0), good: rgb(0x3DD268, 1.0), bad: rgb(0xFF9F2E, 1.0) }
        } else {
            Palette { panel: rgb(0xF3F3F3, 0.98), border: rgb(0x000000, 0.10), pad: rgb(0xFFFFFF, 1.0), text: rgb(0x1A1A1A, 1.0), faint: rgb(0x000000, 0.60), track: rgb(0x000000, 0.12), accent: rgb(0x0067C0, 1.0), good: rgb(0x17803D, 1.0), bad: rgb(0xB85400, 1.0) }
        }
    }
    fn tone(&self, tone: Tone) -> D2D1_COLOR_F {
        match tone {
            Tone::Plain => self.accent,
            Tone::Understood => self.good,
            Tone::Problem => self.bad,
        }
    }
}

/// Turns scenes into pictures.
pub struct Painter {
    factory: ID2D1Factory,
    target: ID2D1DCRenderTarget,
    round: ID2D1StrokeStyle,
    dots: ID2D1StrokeStyle,
    body: IDWriteTextFormat,
    small: IDWriteTextFormat,
    number: IDWriteTextFormat,
    icon: IDWriteTextFormat,
    write: IDWriteFactory,
}

fn rect(x: f32, y: f32, width: f32, height: f32) -> D2D_RECT_F {
    D2D_RECT_F { left: x, top: y, right: x + width, bottom: y + height }
}

fn at(x: f32, y: f32) -> Vector2 {
    Vector2 { x, y }
}

impl Painter {
    pub fn new() -> Result<Painter> {
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let target = factory.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
                pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
                ..Default::default()
            })?;
            let style = |dash| D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, dashCap: D2D1_CAP_STYLE_ROUND, lineJoin: D2D1_LINE_JOIN_ROUND, miterLimit: 1.0, dashStyle: dash, dashOffset: 0.0 };
            let round = factory.CreateStrokeStyle(&style(D2D1_DASH_STYLE_SOLID), None)?;
            let dots = factory.CreateStrokeStyle(&style(D2D1_DASH_STYLE_CUSTOM), Some(&[0.0, 2.4]))?;
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let format = |font, weight, size| write.CreateTextFormat(font, None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!(""));
            let body = format(w!("Segoe UI Variable Text"), DWRITE_FONT_WEIGHT_SEMI_BOLD, 12.5)?;
            let small = format(w!("Segoe UI Variable Text"), DWRITE_FONT_WEIGHT_NORMAL, 11.5)?;
            let number = format(w!("Segoe UI Variable Text"), DWRITE_FONT_WEIGHT_SEMI_BOLD, 12.5)?;
            number.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_TRAILING)?;
            let icon = format(w!("Segoe Fluent Icons"), DWRITE_FONT_WEIGHT_NORMAL, 13.0)?;
            // Anything too long ends in "…" instead of being cut off.
            let sign = write.CreateEllipsisTrimmingSign(&small)?;
            let trimming = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() };
            body.SetTrimming(&trimming, &sign)?;
            small.SetTrimming(&trimming, &sign)?;
            small.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            number.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            Ok(Painter { factory, target, round, dots, body, small, number, icon, write })
        }
    }

    /// Size of the mini touchpad, without its shadow.
    pub fn pad_panel(pad: Point) -> (f32, f32) {
        (PAD_WIDTH + MARGIN * 2.0, PAD_WIDTH * (pad.y / pad.x) as f32 + TEXT_HEIGHT + MARGIN * 2.0 + 8.0)
    }

    /// Size of the short message, which fits its text.
    pub fn note_panel(&self, message: &Message) -> (f32, f32) {
        let text: Vec<u16> = message.text.encode_utf16().collect();
        let width = unsafe {
            self.write.CreateTextLayout(&text, &self.body, 300.0, 100.0).and_then(|layout| {
                let mut size = DWRITE_TEXT_METRICS::default();
                layout.GetMetrics(&mut size).map(|_| (size.width, size.height))
            })
        };
        let (w, h) = width.unwrap_or((200.0, 18.0));
        let bar = if message.level.is_some() { 13.0 } else { 0.0 };
        (w.max(if bar > 0.0 { 150.0 } else { 0.0 }) + 62.0, h + bar + 26.0)
    }

    unsafe fn text(&self, text: &str, format: &IDWriteTextFormat, area: D2D_RECT_F, colour: &D2D1_COLOR_F) -> Result<()> {
        unsafe {
            let brush = self.target.CreateSolidColorBrush(colour, None)?;
            let text: Vec<u16> = text.encode_utf16().collect();
            self.target.DrawText(&text, format, &area, &brush, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL);
            Ok(())
        }
    }

    unsafe fn bar(&self, x: f32, y: f32, width: f32, share: f64, colours: (&D2D1_COLOR_F, &D2D1_COLOR_F)) -> Result<()> {
        unsafe {
            let (track, fill) = (self.target.CreateSolidColorBrush(colours.0, None)?, self.target.CreateSolidColorBrush(colours.1, None)?);
            let shape = |w| D2D1_ROUNDED_RECT { rect: rect(x, y, w, 5.0), radiusX: 2.5, radiusY: 2.5 };
            self.target.FillRoundedRectangle(&shape(width), &track);
            if share > 0.0 {
                self.target.FillRoundedRectangle(&shape((width * share.min(1.0) as f32).max(5.0)), &fill);
            }
            Ok(())
        }
    }

    /// Draws a scene at the top left of `dc`, which is `width` by `height` at `scale` times 96 dpi.
    pub fn paint(&self, dc: HDC, pixels: SIZE, scale: f32, scene: &Scene, with_pad: bool) -> Result<()> {
        let colours = Palette::new(scene.dark);
        let message = &scene.message;
        let tone = colours.tone(message.tone);
        unsafe {
            self.target.BindDC(dc, &RECT { left: 0, top: 0, right: pixels.cx, bottom: pixels.cy })?;
            self.target.SetDpi(96.0 * scale, 96.0 * scale);
            self.target.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            self.target.BeginDraw();
            self.target.Clear(Some(&D2D1_COLOR_F::default()));
            let (width, height) = (pixels.cx as f32 / scale - SHADOW * 2.0, pixels.cy as f32 / scale - SHADOW * 2.0);
            let radius = if with_pad { 14.0 } else { 12.0 };
            for i in (1..=5).rev() {
                let grow = i as f32 * 2.0;
                let brush = self.target.CreateSolidColorBrush(&rgb(0, 0.035), None)?;
                let area = rect(SHADOW - grow, SHADOW - grow + 2.0, width + grow * 2.0, height + grow * 2.0 - 2.0);
                self.target.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: area, radiusX: radius + grow, radiusY: radius + grow }, &brush);
            }
            let panel = D2D1_ROUNDED_RECT { rect: rect(SHADOW, SHADOW, width, height), radiusX: radius, radiusY: radius };
            self.target.FillRoundedRectangle(&panel, &self.target.CreateSolidColorBrush(&colours.panel, None)?);
            self.target.DrawRoundedRectangle(&panel, &self.target.CreateSolidColorBrush(&colours.border, None)?, 1.0, None);

            let mut y = SHADOW + 13.0;
            let mut x = SHADOW + 16.0;
            let mut room = width - 32.0;
            if with_pad {
                let area = rect(SHADOW + MARGIN, SHADOW + MARGIN, PAD_WIDTH, PAD_WIDTH * (scene.pad_size.y / scene.pad_size.x) as f32);
                self.pad(area, scene, &colours, &tone)?;
                (x, y, room) = (area.left, area.bottom + 8.0, PAD_WIDTH);
            }
            let icon = if message.tone == Tone::Plain { &colours.faint } else { &tone };
            self.text(&message.glyph.to_string(), &self.icon, rect(x, y + 2.0, 20.0, 20.0), icon)?;
            let (left, room) = (x + 22.0, room - 22.0);
            if let Some(fit) = message.fit {
                self.text(&message.text, &self.body, rect(left, y, room - 42.0, 18.0), &colours.text)?;
                self.text(&format!("{}%", (fit * 100.0).round()), &self.number, rect(left + room - 40.0, y, 40.0, 18.0), &colours.text)?;
                self.bar(left, y + 22.0, room, fit, (&colours.track, &tone))?;
                // The mark shows how close is close enough.
                let mark = left + room * crate::core::Recognizer::THRESHOLD as f32;
                self.target.FillRectangle(&rect(mark, y + 20.0, 1.5, 9.0), &self.target.CreateSolidColorBrush(&colours.text, None)?);
                self.text(&message.detail, &self.small, rect(left, y + 32.0, room, 17.0), &colours.faint)?;
            } else {
                let quiet = message.tone == Tone::Plain && with_pad;
                let height = if message.level.is_some() { 18.0 } else { 36.0 };
                self.text(&message.text, &self.body, rect(left, y, room, height), if quiet { &colours.faint } else { &colours.text })?;
                if let Some(level) = message.level {
                    self.bar(left, y + 22.0, room, level, (&colours.track, &colours.text))?;
                }
            }
            self.target.EndDraw(None, None)
        }
    }

    unsafe fn pad(&self, area: D2D_RECT_F, scene: &Scene, colours: &Palette, tone: &D2D1_COLOR_F) -> Result<()> {
        unsafe {
            let surface = D2D1_ROUNDED_RECT { rect: area, radiusX: 7.0, radiusY: 7.0 };
            self.target.FillRoundedRectangle(&surface, &self.target.CreateSolidColorBrush(&colours.pad, None)?);

            self.target.PushAxisAlignedClip(&area, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            if let Some(strip) = scene.strip {
                let wide = (PAD_WIDTH * strip as f32).max(3.0);
                let colour = if scene.message.level.is_some() { colours.accent } else { colours.track };
                self.target.FillRectangle(&rect(area.right - wide, area.top + 5.0, wide, area.bottom - area.top - 10.0), &self.target.CreateSolidColorBrush(&colour, None)?);
            }
            let scale = PAD_WIDTH as f64 / scene.pad_size.x;
            let place = |q: &Point| at(area.left + (q.x * scale) as f32, area.bottom - (q.y * scale) as f32);
            if scene.rest.len() > 1 {
                let path = self.factory.CreatePathGeometry()?;
                let sink = path.Open()?;
                let points: Vec<Vector2> = scene.rest.iter().map(place).collect();
                sink.BeginFigure(points[0], D2D1_FIGURE_BEGIN_HOLLOW);
                sink.AddLines(&points[1..]);
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                sink.Close()?;
                let faded = D2D1_COLOR_F { a: 0.6, ..*tone };
                self.target.DrawGeometry(&path, &self.target.CreateSolidColorBrush(&faded, None)?, 3.0, &self.dots);
            }
            if let Some(start) = scene.stroke.first() {
                let brush = self.target.CreateSolidColorBrush(tone, None)?;
                self.target.FillEllipse(&D2D1_ELLIPSE { point: place(start), radiusX: 4.6, radiusY: 4.6 }, &brush);
                let points: Vec<Vector2> = smoothed(&scene.stroke).iter().map(place).collect();
                let last = points.len().max(2) - 1;
                for (i, pair) in points.windows(2).enumerate() {
                    let t = i as f32 / last as f32;
                    let ease = t * t * (3.0 - 2.0 * t);
                    self.target.DrawLine(pair[0], pair[1], &brush, 5.0 * (1.0 - 0.5 * ease), &self.round);
                }
            }
            self.target.PopAxisAlignedClip();
            self.target.DrawRoundedRectangle(&surface, &self.target.CreateSolidColorBrush(&colours.border, None)?, 1.0, None);
            Ok(())
        }
    }
}

/// Evens out sensor jitter and softens corners slightly, keeping both ends where they were.
pub fn smoothed(stroke: &Stroke) -> Stroke {
    if stroke.len() < 2 {
        return stroke.clone();
    }
    let mut points = stroke.resampled((stroke.path_length() as usize).clamp(32, 160));
    for _ in 0..4 {
        let old = points.clone();
        for i in 1..old.len() - 1 {
            points[i] = p((old[i - 1].x + 2.0 * old[i].x + old[i + 1].x) / 4.0, (old[i - 1].y + 2.0 * old[i].y + old[i + 1].y) / 4.0);
        }
    }
    points
}

/// A picture in memory that Windows can put on screen.
pub struct Canvas {
    pub dc: HDC,
    bitmap: HBITMAP,
    pub size: SIZE,
    pub pixels: *mut u8,
}

impl Canvas {
    pub fn new(size: SIZE) -> Result<Canvas> {
        unsafe {
            let header = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: size.cx, biHeight: -size.cy, biPlanes: 1, biBitCount: 32, ..Default::default() };
            let mut pixels = std::ptr::null_mut();
            let bitmap = CreateDIBSection(None, &BITMAPINFO { bmiHeader: header, ..Default::default() }, DIB_RGB_COLORS, &mut pixels, None, 0)?;
            let dc = CreateCompatibleDC(None);
            SelectObject(dc, bitmap.into());
            Ok(Canvas { dc, bitmap, size, pixels: pixels.cast() })
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap.into());
        }
    }
}

/// How big the picture is, including the shadow.
pub fn pixels(panel: (f32, f32), scale: f32) -> SIZE {
    SIZE { cx: ((panel.0 + SHADOW * 2.0) * scale).ceil() as i32, cy: ((panel.1 + SHADOW * 2.0) * scale).ceil() as i32 }
}

#[derive(Clone, Copy, PartialEq)]
enum Showing {
    Nothing,
    Pad,
    Note,
}

pub struct Overlay {
    window: HWND,
    painter: Painter,
    canvas: Option<Canvas>,
    showing: Showing,
    scene: Scene,
    read_until: Instant,
    painted: Instant,
    stale: bool,
    place: (RECT, f32),
}

impl Overlay {
    /// `window` has to be layered. The overlay moves, paints and hides it.
    pub fn new(window: HWND) -> Result<Overlay> {
        let now = Instant::now();
        let scene = Scene { message: Message::waiting(), stroke: vec![], rest: vec![], pad_size: p(120.0, 80.0), strip: None, dark: false };
        Ok(Overlay { window, painter: Painter::new()?, canvas: None, showing: Showing::Nothing, scene, read_until: now, painted: now, stale: false, place: (RECT::default(), 1.0) })
    }

    pub fn is_pad_visible(&self) -> bool {
        self.showing == Showing::Pad
    }
    pub fn is_visible(&self) -> bool {
        self.showing != Showing::Nothing
    }

    /// The screen with the pointer: its free area and scale.
    fn screen() -> (RECT, f32) {
        unsafe {
            let mut pointer = POINT::default();
            let _ = GetCursorPos(&mut pointer);
            let monitor = MonitorFromPoint(pointer, MONITOR_DEFAULTTOPRIMARY);
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(monitor, &mut info);
            let (mut x, mut y) = (96, 96);
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y);
            (info.rcWork, x as f32 / 96.0)
        }
    }

    /// Appears empty, ready for a drawing.
    pub fn show_pad(&mut self, pad_size: Point, strip: Option<f64>) {
        if self.is_pad_visible() {
            return;
        }
        self.scene = Scene { message: Message::waiting(), stroke: vec![], rest: vec![], pad_size, strip, dark: crate::system::is_dark() };
        self.showing = Showing::Pad;
        if let Some(r) = crate::rehearsal::on() {
            r.note("pad shown");
        }
        self.read_until = Instant::now();
        self.place = Self::screen();
        self.paint();
    }

    /// The finger is moving.
    pub fn draw(&mut self, stroke: &Stroke) {
        if !self.is_pad_visible() {
            return;
        }
        self.scene.stroke.clone_from(stroke);
        if stroke.len() < 3 || self.scene.message == Message::waiting() {
            self.scene.message = Message::drawing();
            self.scene.rest.clear();
        }
        self.paint_soon();
    }

    /// What the line looks like so far, or None when it's too early to say.
    pub fn guess(&mut self, message: Option<Message>, rest: Stroke) {
        if self.is_pad_visible() {
            self.scene.message = message.unwrap_or_else(Message::drawing);
            self.scene.rest = rest;
            self.paint_soon();
        }
    }

    /// Says what happened, long enough to be read: in the mini touchpad if it is showing, and at the bottom of the screen if not.
    pub fn tell(&mut self, message: Message, stroke: Option<&Stroke>) {
        if let Some(r) = crate::rehearsal::on() {
            r.note(format!("says {}{}", message.text, message.level.map_or(String::new(), |l| format!(" {:.0}%", l * 100.0))));
        }
        let time = (message.text.chars().count() as u64 * 55).max(1100);
        self.read_until = Instant::now() + Duration::from_millis(time);
        if let Some(stroke) = stroke {
            self.scene.stroke.clone_from(stroke);
        }
        self.scene.rest.clear();
        if self.showing == Showing::Nothing {
            self.showing = Showing::Note;
            if let Some(r) = crate::rehearsal::on() {
                r.note("note shown");
            }
            self.scene.dark = crate::system::is_dark();
            self.place = Self::screen();
        }
        let changed = self.scene.message.level.is_none() || message.level.is_none();
        self.scene.message = message;
        if changed { self.paint() } else { self.paint_soon() }
    }

    /// Back to an empty pad.
    pub fn clear(&mut self) {
        if self.is_pad_visible() {
            self.scene.message = Message::waiting();
            self.scene.stroke.clear();
            self.scene.rest.clear();
            self.read_until = Instant::now();
            self.paint();
        }
    }

    /// Call now and then: catches up on painting, and hides whatever has been read. `holding` keeps the pad up.
    pub fn tick(&mut self, holding: bool) {
        if self.stale {
            self.paint();
        }
        if self.is_visible() && Instant::now() >= self.read_until && !(holding && self.is_pad_visible()) {
            self.hide();
        }
    }

    pub fn hide(&mut self) {
        self.showing = Showing::Nothing;
        self.stale = false;
        unsafe {
            let _ = ShowWindow(self.window, SW_HIDE);
        }
    }

    /// Touchpads report faster than screens refresh.
    fn paint_soon(&mut self) {
        if self.painted.elapsed() >= Duration::from_millis(12) { self.paint() } else { self.stale = true }
    }

    fn paint(&mut self) {
        self.painted = Instant::now();
        self.stale = false;
        let with_pad = self.is_pad_visible();
        let panel = if with_pad { Painter::pad_panel(self.scene.pad_size) } else { self.painter.note_panel(&self.scene.message) };
        let (area, scale) = self.place;
        let size = pixels(panel, scale);
        if self.canvas.as_ref().is_none_or(|c| c.size != size) {
            self.canvas = Canvas::new(size).ok();
        }
        let Some(canvas) = &self.canvas else { return };
        if self.painter.paint(canvas.dc, size, scale, &self.scene, with_pad).is_err() {
            // The graphics driver was reset. The next picture starts afresh.
            if let Ok(painter) = Painter::new() {
                self.painter = painter;
                self.stale = true;
            }
            return;
        }
        let gap = ((20.0 - SHADOW) * scale) as i32;
        let x = if with_pad { area.left + gap } else { (area.left + area.right - size.cx) / 2 };
        let y = area.bottom - size.cy - if with_pad { gap } else { (44.0 * scale) as i32 };
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        unsafe {
            let _ = UpdateLayeredWindow(self.window, None, Some(&POINT { x, y }), Some(&size), Some(canvas.dc), Some(&POINT::default()), COLORREF(0), Some(&blend), ULW_ALPHA);
            let _ = SetWindowPos(self.window, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
    }
}
