//! Antialiased shapes, native Windows type and one premultiplied BGRA frame.
//! Positions are in logical pixels relative to the inside of the shadow.
use crate::i18n;
use std::{f32::consts::FRAC_PI_2, ptr::null_mut};
use tiny_skia::{
    Color, FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Paint, Path, PathBuilder,
    Pixmap, Point, SpreadMode, Stroke, Transform,
};
use windows_sys::{
    Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*},
    core::w,
};

pub const SHADOW: i32 = 16;
pub type Box2 = [f32; 4];
pub fn tint(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0., 1.);
    let part = |shift: u32| {
        let p = ((a >> shift) & 255) as f32;
        let q = ((b >> shift) & 255) as f32;
        ((p + (q - p) * t).round() as u32) << shift
    };
    part(0) | part(8) | part(16)
}
pub fn rgba(rgb: u32, opacity: f32) -> Color {
    Color::from_rgba8(
        (rgb >> 16) as u8,
        (rgb >> 8) as u8,
        rgb as u8,
        (opacity * 255.).round() as u8,
    )
}
pub fn rounded([x, y, w, h]: Box2, radius: f32) -> Path {
    let r = radius.min(w * 0.5).min(h * 0.5);
    let b = r * 0.447715;
    let (u, v) = (x + w, y + h);
    let mut p = PathBuilder::new();
    p.move_to(x + r, y);
    p.line_to(u - r, y);
    p.cubic_to(u - b, y, u, y + b, u, y + r);
    p.line_to(u, v - r);
    p.cubic_to(u, v - b, u - b, v, u - r, v);
    p.line_to(x + r, v);
    p.cubic_to(x + b, v, x, v - b, x, v - r);
    p.line_to(x, y + r);
    p.cubic_to(x, y + b, x + b, y, x + r, y);
    p.close();
    p.finish().unwrap()
}

pub fn arc(x: f32, y: f32, r: f32, start: f32, angle: f32) -> Path {
    let n = (angle.abs() / FRAC_PI_2).ceil().max(1.) as usize;
    let d = angle / n as f32;
    let k = 4. / 3. * (d / 4.).tan();
    let mut p = PathBuilder::new();
    p.move_to(x + r * start.cos(), y + r * start.sin());
    for i in 0..n {
        let a = start + i as f32 * d;
        let (s, c) = a.sin_cos();
        let (v, u) = (a + d).sin_cos();
        p.cubic_to(
            x + r * (c - k * s),
            y + r * (s + k * c),
            x + r * (u + k * v),
            y + r * (v - k * u),
            x + r * u,
            y + r * v,
        );
    }
    p.finish().unwrap()
}

pub fn solid(rgb: u32, opacity: f32) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color(rgba(rgb, opacity));
    paint
}

pub fn gradient([x, y, w, h]: Box2, from: u32, to: u32) -> Paint<'static> {
    Paint {
        shader: LinearGradient::new(
            Point::from_xy(x, y),
            Point::from_xy(x + w, y + h),
            vec![
                GradientStop::new(0., rgba(from, 1.)),
                GradientStop::new(1., rgba(to, 1.)),
            ],
            SpreadMode::Pad,
            Transform::identity(),
        )
        .unwrap(),
        ..Default::default()
    }
}

struct Label {
    area: Box2,
    value: String,
    size: f32,
    color: u32,
    center: bool,
}

// Choose per string so the picker can display all native language names at once.
fn face(text: &str) -> *const u16 {
    let has = |lo, hi| text.chars().any(|c| (lo..=hi).contains(&(c as u32)));
    if has(0x900, 0x9ff) {
        w!("Nirmala UI")
    } else if has(0xe00, 0xe7f) {
        w!("Leelawadee UI")
    } else if has(0xac00, 0xd7af) {
        w!("Malgun Gothic")
    } else if has(0x3040, 0x30ff) {
        w!("Yu Gothic UI")
    } else if has(0x3400, 0x9fff) {
        match i18n::t().tag {
            "ja" => w!("Yu Gothic UI"),
            "zh-Hant" => w!("Microsoft JhengHei UI"),
            _ => w!("Microsoft YaHei UI"),
        }
    } else {
        w!("Segoe UI")
    }
}

pub struct Canvas {
    pub pix: Pixmap,
    pub scale: f32,
    transform: Transform,
    labels: Vec<Label>,
}

impl Canvas {
    pub fn new(width: i32, height: i32, dpi: u32) -> Self {
        let scale = dpi as f32 / 96.;
        let units = |v: i32| ((v + 2 * SHADOW) as f32 * scale).round() as u32;
        let offset = SHADOW as f32 * scale;
        Self {
            pix: Pixmap::new(units(width), units(height)).unwrap(),
            scale,
            transform: Transform::from_row(scale, 0., 0., scale, offset, offset),
            labels: Vec::new(),
        }
    }
    pub fn px(&self, n: f32) -> f32 {
        (n + SHADOW as f32) * self.scale
    }
    pub fn fill(&mut self, path: &Path, paint: &Paint<'_>) {
        self.pix
            .fill_path(path, paint, FillRule::Winding, self.transform, None);
    }
    pub fn stroke(&mut self, path: &Path, paint: &Paint<'_>, width: f32) {
        let s = Stroke {
            width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Default::default()
        };
        self.pix.stroke_path(path, paint, &s, self.transform, None);
    }
    pub fn line(&mut self, pts: &[(f32, f32)], width: f32, color: u32) {
        let mut p = PathBuilder::new();
        p.move_to(pts[0].0, pts[0].1);
        for &(x, y) in &pts[1..] {
            p.line_to(x, y);
        }
        if let Some(path) = p.finish() {
            self.stroke(&path, &solid(color, 1.), width);
        }
    }
    pub fn circle(&mut self, x: f32, y: f32, r: f32, color: u32, alpha: f32) {
        if let Some(path) = PathBuilder::from_circle(x, y, r) {
            self.fill(&path, &solid(color, alpha));
        }
    }
    pub fn pill(&mut self, area: Box2, r: f32, color: u32, alpha: f32) {
        self.fill(&rounded(area, r), &solid(color, alpha));
    }
    /// Negative type sizes select the semibold cut.
    pub fn label(
        &mut self,
        area: Box2,
        text: impl Into<String>,
        size: f32,
        color: u32,
        center: bool,
    ) {
        self.labels.push(Label {
            area,
            value: text.into(),
            size,
            color,
            center,
        });
    }

    pub fn finish(mut self) -> Result<Frame, String> {
        // Mirror the control geometry before GDI shapes the text.
        let rtl = i18n::rtl();
        if rtl {
            let width = self.pix.width() as usize;
            for row in self.pix.pixels_mut().chunks_exact_mut(width) {
                row.reverse();
            }
        }
        let mut frame = Frame::new(self.pix.width() as i32, self.pix.height() as i32)?;
        // GDI ignores alpha. Restore it from the original surface after text.
        for (src, dst) in self
            .pix
            .data()
            .as_chunks::<4>()
            .0
            .iter()
            .zip(frame.bytes().as_chunks_mut::<4>().0)
        {
            dst.copy_from_slice(&[src[2], src[1], src[0], src[3]]);
        }
        let dc = frame.dc;
        unsafe {
            SetBkMode(dc, TRANSPARENT as i32);
            let mut fonts = Vec::new();
            for label in &self.labels {
                let mut size = (label.size.abs() * self.scale).round() as i32;
                let family = face(&label.value);
                let rtl_text = label
                    .value
                    .chars()
                    .any(|c| (0x590..=0x8ff).contains(&(c as u32)));
                let [x, y, w, h] = label.area;
                let p = |v| self.px(v).round() as i32;
                let width = frame.size.cx;
                let mut rect = RECT {
                    left: if rtl { width - p(x + w) } else { p(x) },
                    top: p(y),
                    right: if rtl { width - p(x) } else { p(x + w) },
                    bottom: p(y + h),
                };
                let mut value: Vec<_> = label.value.encode_utf16().collect();
                let flags = DT_SINGLELINE | DT_NOPREFIX | if rtl_text { DT_RTLREADING } else { 0 };
                let weight = if label.size < 0. {
                    FW_SEMIBOLD
                } else {
                    FW_NORMAL
                };
                let min_size = (11.5 * self.scale).round() as i32;
                let prev = loop {
                    let font = if let Some(&(_, _, _, font)) = fonts
                        .iter()
                        .find(|&&(v, w, f, _)| v == size && w == weight && f == family)
                    {
                        font
                    } else {
                        let f = CreateFontW(
                            -size,
                            0,
                            0,
                            0,
                            weight as i32,
                            0,
                            0,
                            0,
                            DEFAULT_CHARSET as u32,
                            0,
                            0,
                            CLEARTYPE_QUALITY as u32,
                            0,
                            family,
                        );
                        fonts.push((size, weight, family, f));
                        f
                    };
                    let prev = SelectObject(dc, font);
                    let mut measured = RECT::default();
                    DrawTextW(
                        dc,
                        value.as_mut_ptr(),
                        value.len() as i32,
                        &mut measured,
                        flags | DT_CALCRECT,
                    );
                    if size <= min_size || measured.right <= rect.right - rect.left {
                        break prev;
                    }
                    SelectObject(dc, prev);
                    size -= 1;
                };
                SetTextColor(dc, label.color.swap_bytes() >> 8);
                DrawTextW(
                    dc,
                    value.as_mut_ptr(),
                    value.len() as i32,
                    &mut rect,
                    flags
                        | DT_END_ELLIPSIS
                        | DT_VCENTER
                        | if label.center {
                            DT_CENTER
                        } else if rtl {
                            DT_RIGHT
                        } else {
                            DT_LEFT
                        },
                );
                SelectObject(dc, prev);
            }
            for (_, _, _, font) in fonts {
                DeleteObject(font);
            }
            GdiFlush();
        }
        for (dst, src) in frame
            .bytes()
            .iter_mut()
            .skip(3)
            .step_by(4)
            .zip(self.pix.data().iter().skip(3).step_by(4))
        {
            *dst = *src;
        }
        Ok(frame)
    }
}

/// A top-down DIB selected into exactly one memory DC. It lives only for the
/// duration of presenting a frame; no presentation resources are held at rest.
pub struct Frame {
    dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    pub size: SIZE,
}

impl Frame {
    fn new(w: i32, h: i32) -> Result<Self, String> {
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return Err(std::io::Error::last_os_error().to_string());
            }
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bitmap.is_null() || bits.is_null() {
                DeleteDC(dc);
                return Err(std::io::Error::last_os_error().to_string());
            }
            let old = SelectObject(dc, bitmap);
            Ok(Self {
                dc,
                bitmap,
                old,
                bits: bits.cast(),
                size: SIZE { cx: w, cy: h },
            })
        }
    }

    pub fn bytes(&mut self) -> &mut [u8] {
        // DIB rows contain four bytes per pixel, with no trailing padding.
        unsafe {
            std::slice::from_raw_parts_mut(
                self.bits,
                self.size.cx as usize * self.size.cy as usize * 4,
            )
        }
    }

    pub fn present(&self, hwnd: HWND, at: POINT, opacity: f32) -> Result<(), String> {
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: (255. * opacity).round() as u8,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let result = unsafe {
            UpdateLayeredWindow(
                hwnd,
                null_mut(),
                &at,
                &self.size,
                self.dc,
                &POINT::default(),
                0,
                &blend,
                ULW_ALPHA,
            )
        };
        if result == 0 {
            Err(std::io::Error::last_os_error().to_string())
        } else {
            Ok(())
        }
    }
}
impl Drop for Frame {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}
