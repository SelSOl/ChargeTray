//! Small, self-contained product illustrations, drawn on a 100 × 100 grid.
use std::cell::RefCell;
use tiny_skia::{
    Color, FillRule, FilterQuality, GradientStop, LineCap, LineJoin, LinearGradient, Paint, Path,
    PathBuilder, Pixmap, PixmapPaint, Point, RadialGradient, Rect, Shader, SpreadMode, Stroke,
    Transform,
};

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum Kind {
    Keys,
    Mouse,
    Headphones,
    Gamepad,
    Speaker,
}

pub(crate) fn infer_kind(name: &str) -> Kind {
    let n = name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
    if has(&[
        "keys",
        "keyboard",
        "клавиат",
        "клавіат",
        "tastatur",
        "teclado",
        "clavier",
        "tastiera",
        "toetsenbord",
        "klawiatur",
        "klavye",
        "bàn phím",
        "papan ketik",
        "لوحة مفاتيح",
        "لوحة المفاتيح",
        "مקלדת",
        "صفحه کلید",
        "کی بورڈ",
        "कीबोर्ड",
        "কীবোর্ড",
        "แป้นพิมพ์",
        "键盘",
        "鍵盤",
        "キーボード",
        "키보드",
        "keychron",
        "mx mech",
        "craft",
        "k380",
        "k780",
        "ergo k",
        "g915",
        "g815",
        "blackwidow",
    ]) {
        Kind::Keys
    } else if has(&[
        "mouse",
        "мыш",
        "миша",
        "maus",
        "ratón",
        "souris",
        "muis",
        "mysz",
        "chuột",
        "ماوس",
        "فأرة",
        "עכבר",
        "ماؤس",
        "माउस",
        "মাউস",
        "เมาส์",
        "鼠标",
        "滑鼠",
        "マウス",
        "마우스",
        "deathadder",
        "viper",
        "basilisk",
        "naga",
        "orochi",
        "cobra",
        "mx master",
        "mx anywhere",
        "ergo",
        "g502",
        "lightspeed",
        "g pro",
        "superlight",
        "trackball",
    ]) {
        Kind::Mouse
    } else if has(&[
        "head",
        "buds",
        "pods",
        "науш",
        "гарнит",
        "навуш",
        "kopfhörer",
        "auriculares",
        "audífonos",
        "casque",
        "écouteurs",
        "cuffie",
        "fone de ouvido",
        "auscultadores",
        "hoofdtelefoon",
        "słuchawki",
        "kulaklık",
        "tai nghe",
        "سماعات",
        "אוזניות",
        "هدفون",
        "ہیڈفون",
        "हेडफ़ोन",
        "হেডফোন",
        "หูฟัง",
        "耳机",
        "耳機",
        "ヘッドホン",
        "イヤホン",
        "헤드폰",
        "이어폰",
        "wh-",
        "wf-",
        "earphone",
        "beats",
        "quietcomfort",
    ]) {
        Kind::Headphones
    } else if has(&[
        "game",
        "xbox",
        "controller",
        "геймпад",
        "manette",
        "mandos de juego",
        "controle de jogo",
        "kontroler",
        "tay cầm",
        "游戏手柄",
        "遊戲手把",
        "コントローラー",
        "게임패드",
        "dualsense",
        "dualshock",
        "джойстик",
    ]) {
        Kind::Gamepad
    } else {
        Kind::Speaker
    }
}

#[derive(Default)]
struct Cache {
    size: u32,
    light: bool,
    items: Vec<(Kind, Pixmap)>,
}

thread_local! { static CACHE:RefCell<Cache> = RefCell::default(); }

pub(crate) fn draw(pix: &mut Pixmap, kind: Kind, x: f32, y: f32, size: f32, light: bool) {
    let size = size.round() as u32;
    if !(1..=1024).contains(&size) {
        return;
    }
    // Keep at most five sprites, invalidated on DPI or theme change.
    CACHE.with_borrow_mut(|cache| {
        if cache.size != size || cache.light != light {
            *cache = Cache {
                size,
                light,
                ..Cache::default()
            };
        }
        let sprite = if let Some((_, sprite)) = cache.items.iter().find(|(k, _)| *k == kind) {
            sprite
        } else {
            cache.items.push((kind, render(kind, size, light)));
            &cache.items.last().unwrap().1
        };
        // The layout is mirrored for RTL, but the physical device is not.
        let transform = if crate::i18n::rtl() {
            Transform::from_row(-1., 0., 0., 1., 2. * x.round() + size as f32, 0.)
        } else {
            Transform::identity()
        };
        pix.draw_pixmap(
            x.round() as i32,
            y.round() as i32,
            sprite.as_ref(),
            &PixmapPaint::default(),
            transform,
            None,
        );
    });
}

fn render(kind: Kind, size: u32, light: bool) -> Pixmap {
    // Supersampling preserves the key gaps and other subpixel details at 96 dpi.
    let mut buffer = Pixmap::new(2 * size, 2 * size).unwrap();
    let scale = size as f32 / 50.;
    let mut d = Drawing {
        pix: &mut buffer,
        t: Transform::from_scale(scale, scale)
            .pre_translate(2., 0.8)
            .pre_scale(0.96, 0.96),
        light,
    };
    match kind {
        Kind::Keys => d.keys(),
        Kind::Mouse => d.mouse(),
        Kind::Headphones => d.audio(),
        Kind::Gamepad => d.gamepad(),
        Kind::Speaker => d.speaker(),
    }
    let mut dst = Pixmap::new(size, size).unwrap();
    let paint = PixmapPaint {
        quality: FilterQuality::Bilinear,
        ..PixmapPaint::default()
    };
    dst.draw_pixmap(
        0,
        0,
        buffer.as_ref(),
        &paint,
        Transform::from_scale(0.5, 0.5),
        None,
    );
    dst
}

struct Drawing<'a> {
    pix: &'a mut Pixmap,
    t: Transform,
    light: bool,
}
type Ink = Shader<'static>;
fn rgb(c: u32, a: u8) -> Color {
    Color::from_rgba8((c >> 16) as u8, (c >> 8) as u8, c as u8, a)
}
fn ink(c: u32) -> Ink {
    tint(c, 255)
}
fn tint(c: u32, a: u8) -> Ink {
    Shader::SolidColor(rgb(c, a))
}
fn linear([x, y, u, v]: [f32; 4], colors: &[u32]) -> Ink {
    let stops = colors
        .iter()
        .enumerate()
        .map(|(i, &c)| GradientStop::new(i as f32 / (colors.len() - 1) as f32, rgb(c, 255)))
        .collect();
    LinearGradient::new(
        Point::from_xy(x, y),
        Point::from_xy(u, v),
        stops,
        SpreadMode::Pad,
        Transform::identity(),
    )
    .unwrap()
}
fn radial([x, y, r]: [f32; 3], colors: &[u32]) -> Ink {
    let stops = colors
        .iter()
        .enumerate()
        .map(|(i, &c)| GradientStop::new(i as f32 / (colors.len() - 1) as f32, rgb(c, 255)))
        .collect();
    let p = Point::from_xy(x, y);
    RadialGradient::new(p, p, r, stops, SpreadMode::Pad, Transform::identity()).unwrap()
}

fn path(points: &[&[f32]]) -> Path {
    let mut b = PathBuilder::new();
    b.move_to(points[0][0], points[0][1]);
    for p in &points[1..] {
        match **p {
            [x, y] => b.line_to(x, y),
            [a, b1, c, d, x, y] => b.cubic_to(a, b1, c, d, x, y),
            [a, b1, x, y] => b.quad_to(a, b1, x, y),
            [] => b.close(),
            _ => unreachable!(),
        }
    }
    b.finish().unwrap()
}

fn round(x: f32, y: f32, w: f32, h: f32, r: f32) -> Path {
    let (a, b) = (x + w, y + h);
    path(&[
        &[x + r, y],
        &[a - r, y],
        &[a, y, a, y + r],
        &[a, b - r],
        &[a, b, a - r, b],
        &[x + r, b],
        &[x, b, x, b - r],
        &[x, y + r],
        &[x, y, x + r, y],
        &[],
    ])
}
fn oval(x: f32, y: f32, rx: f32, ry: f32) -> Path {
    PathBuilder::from_oval(Rect::from_xywh(x - rx, y - ry, rx * 2., ry * 2.).unwrap()).unwrap()
}

impl Drawing<'_> {
    fn fill(&mut self, path: &Path, shader: Ink) {
        self.pix.fill_path(
            path,
            &Paint {
                shader,
                ..Paint::default()
            },
            FillRule::Winding,
            self.t,
            None,
        );
    }
    fn line(&mut self, path: &Path, width: f32, shader: Ink) {
        let s = Stroke {
            width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        self.pix.stroke_path(
            path,
            &Paint {
                shader,
                ..Paint::default()
            },
            &s,
            self.t,
            None,
        );
    }
    fn shadow(&mut self, outline: &Path, dx: f32, dy: f32) {
        let t = self.t;
        self.t = t.pre_translate(dx, dy);
        let shade = tint(0x040a1b, if self.light { 24 } else { 56 });
        self.fill(outline, shade);
        for (r, alpha) in [(10., 4), (8., 5), (6., 6), (4., 8), (2., 10), (1., 13)] {
            self.line(
                outline,
                r,
                tint(0x020817, if self.light { alpha } else { alpha * 2 }),
            );
        }
        self.t = t;
    }
    fn keys(&mut self) {
        self.t = self
            .t
            .pre_concat(Transform::from_row(0.924, -0.292, 0.407, 0.89, 1.3, 45.5));
        let body = round(0., 0., 89., 38., 4.);
        self.shadow(&body, 0., 4.);
        self.t = self.t.pre_translate(-0.7, 2.4);
        self.fill(
            &body,
            linear([0., 0., 88., 2.], &[0x475161, 0xbbc5d0, 0x697584, 0x444d5e]),
        );
        self.t = self.t.pre_translate(0.7, -2.4);
        self.fill(
            &body,
            linear(
                [12., 1., 74., 33.],
                &[0xf9fcff, 0xd7dfea, 0xb4bfcd, 0x909cac],
            ),
        );
        self.line(&body, 0.7, tint(0xf7fbff, 178));
        // Key widths in units, including a wide spacebar and a separate number pad.
        let mut keys = PathBuilder::new();
        let pitch = 4.8;
        let mut marks = PathBuilder::new();
        let mut add = |col: f32, row: usize, width: f32| {
            let key = round(
                2.4 + col * pitch,
                2.7 + row as f32 * 5.45,
                width * pitch - 0.85,
                if row == 0 { 3.6 } else { 4.4 },
                0.95,
            );
            keys.push_path(&key);
            if row != 0 && row != 5 && width == 1. {
                marks.push_circle(2.4 + col * pitch + 1.6, 4.4 + row as f32 * 5.45, 0.55);
            }
        };
        for (i, (left, n)) in [(1., 11), (1., 11), (1.4, 11), (1.7, 10), (2.1, 9)]
            .into_iter()
            .enumerate()
        {
            add(0., i, left);
            for j in 0..n {
                add(left + j as f32, i, 1.);
            }
            add(left + n as f32, i, 13.4 - left - n as f32);
        }
        let mut x = 0.;
        for w in [1.1, 1.1, 1.2, 5.6, 1.2, 1.1, 1.1, 1.] {
            add(x, 5, w);
            x += w;
        }
        for row in 0..6 {
            for col in 0..4 {
                add(13.8 + col as f32, row, 1.);
            }
        }
        let caps = keys.finish().unwrap();
        self.t = self.t.pre_translate(-0.12, 0.75);
        self.fill(&caps, ink(0x51596b));
        self.t = self.t.pre_translate(0.12, -0.75);
        self.line(&caps, 0.55, tint(0x444c64, 210));
        self.fill(
            &caps,
            linear([10., 1., 80., 25.], &[0xffffff, 0xeff4fa, 0xd9e4f0]),
        );
        self.fill(&marks.finish().unwrap(), tint(0x465876, 118));
        self.fill(&round(2.4, 2.7, 3.95, 3.6, 1.), ink(0x6beac9));
        self.fill(&round(45.6, 29.95, 4.91, 4.4, 1.), ink(0xb8c1cf));
    }

    fn mouse(&mut self) {
        self.t = self.t.pre_rotate_at(-24., 50., 50.);
        let body = path(&[
            &[28., 15.],
            &[34., 7., 63., 8., 71., 17.],
            &[78., 26., 72., 36., 76., 51.],
            &[83., 74., 74., 90., 52., 91.],
            &[27., 92., 17., 77., 22., 57.],
            &[26., 42., 17., 28., 28., 15.],
            &[],
        ]);
        self.shadow(&body, -1., 4.);
        self.fill(
            &body,
            linear(
                [18., 40., 79., 46.],
                &[0x586579, 0x141821, 0x06080e, 0x191d29, 0x7d8999],
            ),
        );
        self.line(&body, 0.95, tint(0xb9c4d2, 182));
        let face = path(&[
            &[30., 14.],
            &[40., 7., 64., 10., 71., 17.],
            &[77., 25., 72., 40., 76., 51.],
            &[82., 74., 72., 85., 54., 85.],
            &[36., 85., 28., 74., 31., 53.],
            &[34., 36., 22., 27., 30., 14.],
            &[],
        ]);
        self.fill(
            &face,
            radial([44., 28., 58.], &[0x949fb1, 0x656e80, 0x373d4c, 0x211f2d]),
        );
        self.line(
            &path(&[
                &[30., 15.],
                &[27., 24., 34., 38., 31., 53.],
                &[29., 65., 32., 74., 39., 80.],
            ]),
            1.25,
            tint(0xbed0db, 134),
        );
        self.line(
            &path(&[&[34., 13.], &[45., 8., 62., 11., 69., 16.]]),
            1.,
            tint(0xffffff, 139),
        );
        self.line(
            &path(&[&[74., 43.], &[64., 40., 50., 48., 32., 42.]]),
            1.25,
            tint(0x050a16, 201),
        );
        self.line(
            &path(&[&[52., 10.], &[54., 26., 53., 45.]]),
            1.7,
            ink(0x0b1019),
        );
        self.fill(&round(47., 16., 11.5, 24., 5.6), ink(0x0f1422));
        self.fill(
            &round(48.5, 17.4, 8.5, 17.9, 4.),
            linear(
                [48., 20., 57., 20.],
                &[0x397d75, 0x71eccc, 0xe3fff9, 0x60b1ac],
            ),
        );
        for y in 0..5 {
            let y = 20.7 + 2.7 * y as f32;
            self.line(
                &path(&[&[50., y], &[53., y - 0.8, 55.6, y]]),
                0.8,
                tint(0x1d3448, 151),
            );
        }
        for y in [34., 46.] {
            self.fill(
                &round(24.4, y, 4.1, 10.6, 1.9),
                linear([24., y, 28.5, y + 0.4], &[0x747f8f, 0x303743, 0x11151e]),
            );
            self.line(
                &path(&[&[25., y + 1.], &[27.6, y + 0.2]]),
                0.8,
                ink(0x9fabba),
            );
        }
        self.line(
            &path(&[&[40., 85.5], &[54., 91., 71., 85., 76., 74.]]),
            1.2,
            tint(0x9a8aff, 172),
        );
    }

    fn audio(&mut self) {
        self.t = self.t.pre_rotate_at(-19., 50., 50.);
        let band = path(&[&[18., 60.], &[7., -1., 93., -1., 82., 60.]]);
        self.line(&band, 13., ink(0x282837));
        self.line(
            &band,
            10.5,
            linear([24., 10., 64., 62.], &[0xc0cef1, 0x535f77, 0x989eb5]),
        );
        self.line(
            &path(&[&[20., 34.], &[27., 5., 75., 0., 83., 40.]]),
            6.,
            ink(0xb7b4f4),
        );
        for (x, a) in [(23., -9.), (77., 9.)] {
            let t = self.t;
            self.t = t.pre_rotate_at(a, x, 63.);
            let shell = round(x - 14., 42., 28., 43., 13.);
            self.shadow(&shell, 0., 4.);
            self.fill(
                &shell,
                linear(
                    [x - 14., 41., x + 14., 77.],
                    &[0xe9edff, 0x999fd6, 0x505073],
                ),
            );
            let pad = x + if x > 50. { -7. } else { 7. };
            self.fill(
                &round(pad - 9., 42., 18., 45., 9.),
                linear(
                    [pad - 10., 46., pad + 10., 75.],
                    &[0x888daa, 0x36384d, 0x151828],
                ),
            );
            self.line(
                &path(&[&[pad - 7., 53.], &[pad - 7., 74.]]),
                1.,
                tint(0xeeedff, 128),
            );
            self.t = t;
        }
    }

    fn gamepad(&mut self) {
        self.t = self.t.pre_rotate_at(-13., 50., 50.);
        let outline = path(&[
            &[9., 55.],
            &[15., 27., 20., 16., 37., 23.],
            &[48., 27., 54., 26., 63., 23.],
            &[80., 16., 85., 27., 91., 55.],
            &[99., 87., 82., 88., 71., 72.],
            &[65., 60., 60., 61., 50., 61.],
            &[40., 61., 35., 60., 29., 72.],
            &[18., 88., 1., 87., 9., 55.],
            &[],
        ]);
        self.shadow(&outline, 0., 4.);
        self.fill(
            &outline,
            linear(
                [32., 22., 55., 81.],
                &[0xf5f8fe, 0xd3dce9, 0x8c9aaa, 0x818499],
            ),
        );
        self.line(&outline, 1.3, ink(0xb2bbca));
        self.fill(&round(19., 37., 19., 6., 1.), ink(0x232839));
        self.fill(&round(25.5, 30.5, 6., 19., 1.), ink(0x232839));
        self.fill(&round(38., 26., 24., 12., 3.), ink(0x66687c));
        for (x, y, c) in [
            (71., 32., 0xa786ff),
            (78., 39., 0xff7186),
            (64., 39., 0x859cdc),
            (71., 46., 0x44eabc),
        ] {
            self.fill(&oval(x, y, 3.8, 3.8), ink(0x222431));
            self.fill(&oval(x, y - 0.7, 2.7, 2.7), ink(c));
        }
        for x in [39., 61.] {
            self.fill(&oval(x, 54., 8., 8.), ink(0x171b25));
            self.fill(
                &oval(x, 52., 6., 6.),
                linear([x, 46., x, 57.], &[0x747c91, 0x242839]),
            );
        }
    }
    fn speaker(&mut self) {
        self.t = self.t.pre_rotate_at(-15., 50., 50.);
        let body = round(23., 12., 54., 76., 16.);
        self.shadow(&body, 0., 4.);
        self.fill(
            &body,
            linear(
                [23., 49., 77., 49.],
                &[0x4c566d, 0x646e8a, 0x42495d, 0x171c2b],
            ),
        );
        self.line(&body, 0.8, tint(0x99a3bf, 185));
        let mut holes = PathBuilder::new();
        for r in 0..10 {
            for c in 0..12 {
                holes.push_circle(
                    27. + c as f32 * 4. + (r % 2) as f32 * 2.,
                    33. + r as f32 * 4.,
                    1.05,
                );
            }
        }
        self.fill(&holes.finish().unwrap(), tint(0x050c13, 175));
        self.fill(&oval(50., 21., 25., 10.), ink(0x9ca5c3));
        self.fill(&oval(50., 21., 22.5, 8.), ink(0x242737));
        self.line(
            &path(&[&[27., 22.], &[33., 32., 66., 32., 73., 22.]]),
            2.,
            ink(0x64ecc7),
        );
        self.line(
            &path(&[&[31., 75.], &[42., 81., 60., 81., 70., 75.]]),
            1.4,
            ink(0xad9ffa),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recognized_devices_keep_distinct_silhouettes() {
        for (name, expected) in [
            ("Logitech MX Keys S", Kind::Keys),
            ("Razer DeathAdder V3 HyperSpeed", Kind::Mouse),
            ("Гарнитура", Kind::Headphones),
            ("Clavier Bluetooth", Kind::Keys),
            ("无线鼠标", Kind::Mouse),
            ("سماعات", Kind::Headphones),
            ("コントローラー", Kind::Gamepad),
            ("DualSense", Kind::Gamepad),
            ("Bluetooth", Kind::Speaker),
        ] {
            assert_eq!(infer_kind(name), expected);
        }
    }

    #[test]
    fn sprites_are_bounded_and_theme_sensitive() {
        let mut dark = Pixmap::new(88, 88).unwrap();
        let mut light = dark.clone();
        draw(&mut dark, Kind::Keys, 8., 8., 72., false);
        draw(&mut light, Kind::Keys, 8., 8., 72., true);
        assert_ne!(dark.data(), light.data());
        assert_eq!(dark.pixel(7, 44).unwrap().alpha(), 0);
        assert_eq!(dark.pixel(80, 44).unwrap().alpha(), 0);
        assert!(dark.pixel(44, 44).unwrap().alpha() > 0);
    }
}
