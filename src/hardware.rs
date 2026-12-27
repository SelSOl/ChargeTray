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
        self.t = self.t.pre_rotate_at(-34., 50., 50.);
        let base = path(&[
            &[25., 14.],
            &[29., 6., 58., 2., 69., 9.],
            &[77., 15., 73., 25., 75., 42.],
            &[76., 55., 83., 76., 70., 87.],
            &[59., 97., 33., 96., 24., 84.],
            &[15., 73., 20., 63., 22., 51.],
            &[25., 34., 17., 25., 25., 14.],
            &[],
        ]);
        self.shadow(&base, -2., 3.);
        self.fill(
            &base,
            linear(
                [17., 52., 76., 40.],
                &[0x474d57, 0x212933, 0x0e1219, 0x242931],
            ),
        );
        self.line(&base, 0.65, tint(0xb1b5b8, 98));
        // Rubber thumb grip, raised front and back switches.
        let grip = path(&[
            &[23., 28.],
            &[34., 30.],
            &[37., 69., 50., 89.],
            &[33., 89., 19., 80., 21., 67.],
            &[26., 47., 23., 28.],
            &[],
        ]);
        self.fill(
            &grip,
            radial([22., 62., 32.], &[0x3e454d, 0x242931, 0x13181e]),
        );
        for i in 0..6 {
            let y = 53. + i as f32 * 3.8;
            self.line(
                &path(&[&[23., y + 5.], &[26., y + 4., 29.9, y - 1.]]),
                0.7,
                tint(0x10161c, 105),
            );
        }
        for y in [30., 41.] {
            let switch = round(24.7, y, 4.4, 9.8, 1.5);
            self.line(&switch, 1.1, ink(0x0b0e13));
            self.fill(
                &switch,
                linear([24., y, 28., y], &[0xb1b2b1, 0x565e68, 0x494e53, 0x393e47]),
            );
        }
        let shell = path(&[
            &[25., 15.],
            &[28., 6., 57., 1., 69., 8.],
            &[78., 13., 73., 25., 75., 42.],
            &[77., 56., 82., 72., 71., 83.],
            &[64., 90., 46., 93., 36., 84.],
            &[23., 73., 34., 50., 29., 36.],
            &[27., 29., 23., 22., 25., 15.],
            &[],
        ]);
        self.fill(
            &shell,
            radial(
                [48., 37., 55.],
                &[0xf3f6f7, 0xf2f4f4, 0xd9dde0, 0xccd0d6, 0x808694, 0x3d4550],
            ),
        );
        // Split buttons with a shallow ridge along each outer edge.
        let split = path(&[&[30., 38.8], &[42., 42., 62., 42., 74.7, 36.]]);
        self.line(&split, 0.8, ink(0x535960));
        self.line(
            &path(&[&[25.8, 14.4], &[23., 21., 29., 31., 30., 38.]]),
            0.6,
            tint(0xffffff, 198),
        );
        self.line(
            &path(&[&[31.3, 40.5], &[34.8, 52., 26., 70., 37., 82.]]),
            0.5,
            tint(0xf1f6ff, 96),
        );
        self.line(
            &path(&[&[51., 5.6], &[53.4, 22., 54., 40.8]]),
            1.25,
            ink(0x252a32),
        );
        self.t = self.t.pre_rotate_at(-5., 52., 23.);
        let slot = round(47.7, 11.8, 9.4, 19.5, 4.7);
        self.line(&slot, 1., ink(0x878d93));
        self.fill(
            &slot,
            linear([48., 20., 57., 20.], &[0x0d1116, 0x343a44, 0x14161b]),
        );
        self.fill(
            &round(49., 13.4, 6.8, 14.9, 3.3),
            linear(
                [48., 22., 55.5, 22.],
                &[0x232b30, 0x9ca3a9, 0x4c565f, 0x1e222b],
            ),
        );
        for i in 0..7 {
            let y = 15.5 + 1.75 * i as f32;
            self.line(
                &path(&[&[49.8, y], &[52., y - 0.8, 55., y]]),
                0.72,
                tint(0x101622, 224),
            );
        }
        self.fill(&round(51.2, 44., 3.8, 1.5, 0.75), ink(0x68707a));
    }

    fn audio(&mut self) {
        self.t = self.t.pre_rotate_at(-13., 50., 50.);
        let band = path(&[
            &[15., 36.],
            &[10., 26., 24., 9., 47., 9.],
            &[69., 9., 83., 24., 81., 36.],
        ]);
        self.line(
            &band,
            10.,
            linear(
                [12., 44., 85., 44.],
                &[0x70747a, 0x36393f, 0x191a1c, 0x31343a, 0x55585d],
            ),
        );
        let inner = path(&[&[19., 37.], &[23., 5., 69., 4., 76., 37.]]);
        self.line(
            &inner,
            5.4,
            linear([19., 19., 76., 21.], &[0x454448, 0x191919, 0x343233]),
        );
        let rim = path(&[
            &[12.6, 37.],
            &[12.6, 19., 28., 7., 47., 7.],
            &[67., 7., 81., 21., 82., 37.],
        ]);
        self.line(
            &rim,
            6.7,
            linear(
                [11., 41., 86., 29.],
                &[
                    0x575958, 0xe1dfd9, 0xb4b1a9, 0x979797, 0xbcbab7, 0xf5f2ee, 0x777878,
                ],
            ),
        );
        for x in [13., 82.] {
            self.fill(
                &round(x - 3.5, 36., 7., 5.5, 1.),
                linear(
                    [x - 3.5, 36., x + 3.5, 36.],
                    &[0x333331, 0xc6c6c2, 0x525451],
                ),
            );
            self.fill(
                &round(x - 2., 40., 4., 16., 1.5),
                linear(
                    [x - 2., 42., x + 2., 42.],
                    &[0x393a38, 0xf4f3ef, 0x868988, 0x414341],
                ),
            );
        }
        // Recessed inner face of the far earpiece.
        let t = self.t;
        self.t = t.pre_rotate_at(-13., 27., 60.);
        let back = round(8., 40., 31., 40., 15.);
        self.shadow(&back, 1., 4.);
        self.fill(
            &back,
            linear(
                [9., 40., 28., 81.],
                &[0xf5f3ed, 0xcbc8c0, 0x747573, 0x42454b],
            ),
        );
        self.fill(
            &round(14., 39., 26., 42., 13.),
            linear([14., 43., 23., 81.], &[0x686967, 0x262a2e, 0x11151b]),
        );
        let cushion = oval(31., 60., 12.5, 21.);
        self.line(&cushion, 0.9, ink(0x1a1d1e));
        self.fill(
            &cushion,
            radial([28., 48., 32.], &[0x7d7e81, 0x515254, 0x28292d, 0x161b23]),
        );
        self.fill(
            &oval(32., 60., 6.5, 13.5),
            linear([32., 47., 31., 73.], &[0x0a0d11, 0x14171a, 0x46484c]),
        );
        self.fill(&oval(30., 59., 4.3, 11.9), ink(0x0e1114));

        // Near earpiece, soft cushion and bevelled aluminium housing.
        self.t = t.pre_rotate_at(24., 70., 71.);
        let pad = round(49., 47., 32., 46., 16.);
        self.shadow(&pad, 0., 3.);
        self.fill(
            &pad,
            linear(
                [47., 58., 79., 65.],
                &[0x919493, 0x34363d, 0x16181d, 0x101216],
            ),
        );
        self.line(&pad, 0.65, tint(0xb9babb, 121));
        self.line(&round(54., 47.5, 31., 45., 15.), 0.65, tint(0x0c1012, 190));
        let cup = round(58., 47., 34., 46., 16.);
        self.shadow(&cup, 0., 2.);
        self.fill(
            &cup,
            linear(
                [63., 47., 70., 93.],
                &[0xe5e6e3, 0xb5b3b0, 0x949695, 0x4e504f, 0x242728],
            ),
        );
        let cap = round(63., 48., 30., 43., 15.);
        self.fill(
            &cap,
            radial([72., 55., 39.], &[0xf9f6f1, 0xdfdcd6, 0xb6b6b5, 0x737572]),
        );
        self.line(&cap, 0.65, tint(0xf4f4f4, 145));
        self.fill(&round(66., 57., 1.1, 6.7, 0.55), ink(0x484c4e));
        self.fill(&round(75., 86., 5., 0.9, 0.45), ink(0x494945));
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
        for size in [36, 78] {
            for kind in [Kind::Keys, Kind::Mouse, Kind::Headphones] {
                let mut dark = Pixmap::new(size + 16, size + 16).unwrap();
                let mut light = dark.clone();
                draw(&mut dark, kind, 8., 8., size as f32, false);
                draw(&mut light, kind, 8., 8., size as f32, true);
                assert_ne!(dark.data(), light.data());
                let mid = 8 + size / 2;
                assert_eq!(dark.pixel(7, mid).unwrap().alpha(), 0);
                assert_eq!(dark.pixel(8 + size, mid).unwrap().alpha(), 0);
                let center = dark.pixel(mid, mid).unwrap().alpha();
                if kind == Kind::Headphones {
                    // The space between the ear cushions must stay open in list view.
                    assert!(center < 64);
                } else {
                    assert!(center > 0);
                }
            }
        }
    }
}
