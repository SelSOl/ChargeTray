//! The indicator panel and quick menu share the same layout units, colors and motion.
use crate::{
    Device, Link, Reading,
    canvas::{Canvas, Frame, SHADOW, arc, gradient, rgba, rounded, solid, tint},
    hardware,
    i18n::{self, t},
    motion::Motion,
    preferences::ThemeMode,
};
use std::{
    cell::RefCell,
    f32::consts::{FRAC_PI_2, PI, TAU},
    ptr::null_mut,
};
use tiny_skia::{
    GradientStop, Paint, PathBuilder, Pixmap, Point, RadialGradient, SpreadMode, Transform,
};
use windows_sys::{Win32::System::Registry::*, core::w};

const WIDTH: i32 = 454;
const HEADER: i32 = 68;
const ROW: i32 = 114;
const FOOTER: i32 = 54;
const LIST_WIDTH: i32 = 404;
const LIST_HEADER: i32 = 58;
const LIST_ROW: i32 = 48;
const LIST_GAP: i32 = 8;
const MENU_HEADER: i32 = 58;
const MENU_BOTTOM: i32 = 8;
const EXIT_GAP: i32 = 8;
const MENU_STEP: i32 = 44;
const QUICK: [Action; 7] = [
    Action::Show,
    Action::Refresh,
    Action::Compact,
    Action::Themes,
    Action::Startup,
    Action::Languages,
    Action::Exit,
];
pub const THEMES: [ThemeMode; 3] = [ThemeMode::System, ThemeMode::Light, ThemeMode::Dark];
const THEME_ACTIONS: [Action; 3] = [
    Action::SetTheme(THEMES[0]),
    Action::SetTheme(THEMES[1]),
    Action::SetTheme(THEMES[2]),
];
const LANG_ROW: i32 = 35;
const LANG_COL: i32 = 216;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Screen {
    Devices,
    Menu,
    Themes,
    Languages,
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Close,
    Refresh,
    Prev,
    Next,
    More,
    Show,
    Compact,
    Themes,
    SetTheme(ThemeMode),
    Startup,
    Languages,
    Select(usize),
    Exit,
    Device(usize),
    #[default]
    None,
}

#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub dpi: u32,
    pub page: usize,
    pub rows: usize,
    pub pages: usize,
    pub height: i32,
    pub width: i32,
    pub screen: Screen,
    pub compact: bool,
}
impl Layout {
    pub fn new(count: usize, page: usize, dpi: u32, available: i32, compact: bool) -> Self {
        let (width, header, row, gap, limit) = if compact {
            (LIST_WIDTH, LIST_HEADER, LIST_ROW, LIST_GAP, 12)
        } else {
            (WIDTH, HEADER, ROW, 0, 6)
        };
        let space = available * 96 / dpi as i32 - header - FOOTER - gap - 2 * SHADOW;
        let fit = (space / row).clamp(1, limit) as usize;
        let pages = count.div_ceil(fit).max(1);
        // Balance list pages and keep the pager under the pointer on the last page.
        let rows = if compact {
            count.div_ceil(pages)
        } else {
            count.min(fit)
        };
        let page = page.min(pages - 1);
        let body = if count == 0 {
            ROW
        } else {
            row * rows as i32 + gap
        };
        Self {
            dpi,
            page,
            rows,
            pages,
            width,
            height: header + body + FOOTER,
            screen: Screen::Devices,
            compact,
        }
    }
    pub fn menu(dpi: u32, compact: bool, available: i32) -> Self {
        let mut layout = Self {
            dpi,
            page: 0,
            rows: 0,
            pages: 1,
            width: 334,
            height: MENU_HEADER + MENU_BOTTOM + EXIT_GAP,
            screen: Screen::Menu,
            compact,
        };
        let space = available * 96 / dpi as i32 - 2 * SHADOW - layout.height;
        let step = (space / QUICK.len() as i32).clamp(28, MENU_STEP);
        layout.height += step * QUICK.len() as i32;
        layout
    }
    pub fn themes(dpi: u32) -> Self {
        Self {
            screen: Screen::Themes,
            height: MENU_HEADER + MENU_BOTTOM + MENU_STEP * THEMES.len() as i32,
            dpi,
            page: 0,
            rows: 0,
            pages: 1,
            width: 334,
            compact: false,
        }
    }
    pub fn languages(dpi: u32, page: usize, available: i32) -> Self {
        let count = i18n::ALL.len() + 1;
        let fit =
            ((available * 96 / dpi as i32 - HEADER - 12 - 2 * SHADOW) / LANG_ROW).max(1) as usize;
        let rows = count.div_ceil(2).min(fit);
        let pages = count.div_ceil(2 * rows);
        Self {
            dpi,
            page: page.min(pages - 1),
            rows,
            pages,
            width: WIDTH,
            height: HEADER + rows as i32 * LANG_ROW + 12,
            screen: Screen::Languages,
            compact: false,
        }
    }

    fn menu_actions(&self) -> &'static [Action] {
        match self.screen {
            Screen::Menu => &QUICK,
            Screen::Themes => &THEME_ACTIONS,
            _ => &[],
        }
    }
    fn menu_row(&self, i: usize) -> std::ops::Range<i32> {
        let actions = self.menu_actions();
        let gap = if self.screen == Screen::Menu {
            EXIT_GAP
        } else {
            0
        };
        let step = (self.height - MENU_HEADER - MENU_BOTTOM - gap) / actions.len() as i32;
        let top = MENU_HEADER + step * i as i32 + if actions[i] == Action::Exit { gap } else { 0 };
        top..top + step - 2
    }
    fn pager(&self) -> (i32, i32) {
        let right = if self.screen == Screen::Languages {
            329
        } else {
            self.width - 151
        };
        (right - 77, right)
    }

    pub fn px(&self, n: i32) -> i32 {
        (n * self.dpi as i32 + 48) / 96
    }
    pub fn hit(&self, x: i32, y: i32) -> Action {
        let x = x * 96 / self.dpi as i32 - SHADOW;
        let x = if i18n::rtl() { self.width - 1 - x } else { x };
        let y = y * 96 / self.dpi as i32 - SHADOW;
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return Action::None;
        }
        if (self.width - 52..self.width - 12).contains(&x) && (10..52).contains(&y) {
            return Action::Close;
        }
        if self.screen == Screen::Themes && (12..52).contains(&x) && (10..52).contains(&y) {
            return Action::More;
        }
        if !self.menu_actions().is_empty() {
            if (10..self.width - 10).contains(&x) {
                for (i, &action) in self.menu_actions().iter().enumerate() {
                    if self.menu_row(i).contains(&y) {
                        return action;
                    }
                }
            }
            return Action::None;
        }
        if (12..54).contains(&y) {
            if self.screen == Screen::Devices && (self.width - 132..self.width - 92).contains(&x) {
                return Action::Compact;
            }
            if (self.screen == Screen::Devices && (self.width - 92..self.width - 52).contains(&x))
                || (self.screen == Screen::Languages && (12..52).contains(&x))
            {
                return Action::More;
            }
            if self.pages > 1 {
                let (prev, next) = self.pager();
                if (prev - 17..prev + 17).contains(&x) {
                    return Action::Prev;
                }
                if (next - 17..next + 17).contains(&x) {
                    return Action::Next;
                }
            }
        }
        if self.screen == Screen::Languages {
            if (14..14 + LANG_COL * 2).contains(&x)
                && (HEADER..self.height - 12).contains(&y)
                && (x - 14) % LANG_COL < LANG_COL - 6
                && (y - HEADER) % LANG_ROW < LANG_ROW - 2
            {
                let i = self.page * 2 * self.rows
                    + ((y - HEADER) / LANG_ROW * 2 + (x - 14) / LANG_COL) as usize;
                if i <= i18n::ALL.len() {
                    return Action::Select(i);
                }
            }
            return Action::None;
        }
        if (self.height - 50..self.height - 14).contains(&y)
            && (self.width - 144..self.width - 16).contains(&x)
        {
            return Action::Refresh;
        }
        if self.rows == 0 {
            return Action::None;
        }
        if self.compact {
            if (14..self.width - 14).contains(&x)
                && (LIST_HEADER..self.height - FOOTER - LIST_GAP).contains(&y)
            {
                return Action::Device(((y - LIST_HEADER) / LIST_ROW) as usize);
            }
        } else if (14..WIDTH - 14).contains(&x)
            && (HEADER..self.height - FOOTER).contains(&y)
            && (y - HEADER) % ROW < ROW - 10
        {
            return Action::Device(((y - HEADER) / ROW) as usize);
        }
        Action::None
    }

    pub fn cycle(&self, current: Action, step: isize) -> Action {
        if self.screen == Screen::Languages {
            let count = (i18n::ALL.len() + 1) as isize;
            let origin = match current {
                Action::Select(n) => n,
                _ if i18n::choice() / (2 * self.rows) == self.page => i18n::choice(),
                _ => self.page * 2 * self.rows,
            };
            return Action::Select((origin as isize + step).rem_euclid(count) as usize);
        }
        let list: &[Action] = if !self.menu_actions().is_empty() {
            self.menu_actions()
        } else if self.pages > 1 {
            &[
                Action::Refresh,
                Action::Prev,
                Action::Next,
                Action::Compact,
                Action::More,
                Action::Close,
            ]
        } else {
            &[
                Action::Refresh,
                Action::Compact,
                Action::More,
                Action::Close,
            ]
        };
        let pos = list.iter().position(|&a| a == current);
        if step < 0 {
            list[(pos.unwrap_or(0) + list.len() - 1) % list.len()]
        } else {
            list[pos.map_or(0, |p| (p + 1) % list.len())]
        }
    }
}
pub fn theme_name(mode: ThemeMode) -> &'static str {
    match mode {
        ThemeMode::System => t().system_theme,
        ThemeMode::Light => t().light,
        ThemeMode::Dark => t().dark,
    }
}

pub fn light_theme(mode: ThemeMode) -> bool {
    match mode {
        ThemeMode::Light => return true,
        ThemeMode::Dark => return false,
        ThemeMode::System => {}
    }
    let (mut value, mut size) = (1u32, 4);
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut value as *mut u32).cast(),
            &mut size,
        );
    }
    value != 0
}

struct Theme {
    bg: u32,
    surface: u32,
    text: u32,
    muted: u32,
    accent: u32,
    secondary: u32,
    amber: u32,
    critical: u32,
    line: u32,
}
const DARK: Theme = Theme {
    bg: 0x12151c,
    surface: 0x1e222b,
    text: 0xf7f9fd,
    muted: 0xa8b2c2,
    accent: 0x61efc2,
    secondary: 0xb1a5ff,
    amber: 0xffc15e,
    critical: 0xff7a7a,
    line: 0x343b47,
};
const LIGHT: Theme = Theme {
    bg: 0xf1f4f8,
    surface: 0xffffff,
    text: 0x1a2535,
    muted: 0x526479,
    accent: 0x008965,
    secondary: 0x7056d5,
    amber: 0xb86506,
    critical: 0xcd343d,
    line: 0xd9e1eb,
};
impl Theme {
    fn color(&self, n: Option<u8>, index: usize) -> u32 {
        match n {
            Some(0..=10) => self.critical,
            Some(11..=20) => self.amber,
            Some(_) if index % 2 == 1 => self.secondary,
            Some(_) => self.accent,
            _ => self.muted,
        }
    }
}

fn glow(x: f32, y: f32, r: f32, color: u32, alpha: f32) -> Paint<'static> {
    let center = Point::from_xy(x, y);
    Paint {
        shader: RadialGradient::new(
            center,
            center,
            r,
            vec![
                GradientStop::new(0., rgba(color, alpha)),
                GradientStop::new(1., rgba(color, 0.)),
            ],
            SpreadMode::Pad,
            Transform::identity(),
        )
        .unwrap(),
        ..Default::default()
    }
}

fn bolt(c: &mut Canvas, x: f32, y: f32, s: f32, color: u32) {
    let mut path = PathBuilder::new();
    for (i, (a, b)) in [
        (19.5, 4.5),
        (7.5, 17.5),
        (15., 17.5),
        (12.5, 27.5),
        (24.5, 14.5),
        (17., 14.5),
    ]
    .into_iter()
    .enumerate()
    {
        let a = if i18n::rtl() { 32. - a } else { a };
        let (u, v) = (x + a * s / 32., y + b * s / 32.);
        if i == 0 {
            path.move_to(u, v)
        } else {
            path.line_to(u, v)
        }
    }
    path.close();
    let path = path.finish().unwrap();
    c.fill(&path, &solid(color, 1.));
    c.stroke(&path, &solid(color, 1.), s * 0.055);
}

fn refresh_icon(c: &mut Canvas, x: f32, y: f32, angle: f32, color: u32) {
    for a in [angle, angle + PI] {
        let start = a + 0.28;
        c.stroke(&arc(x, y, 6.7, start, 2.30), &solid(color, 1.), 1.65);
        let pt = |dx: f32, dy: f32| {
            (
                x + dx * a.cos() - dy * a.sin(),
                y + dy * a.cos() + dx * a.sin(),
            )
        };
        c.line(
            &[pt(-5.80, 7.25), pt(-5.80, 3.32), pt(-1.87, 3.32)],
            1.65,
            color,
        );
    }
}

fn check(c: &mut Canvas, x: f32, y: f32, color: u32) {
    let d = if i18n::rtl() { -1. } else { 1. };
    c.line(
        &[
            (x - 5.8 * d, y),
            (x - 1.6 * d, y + 4.4),
            (x + 6.6 * d, y - 4.1),
        ],
        2.,
        color,
    );
}

fn globe(c: &mut Canvas, x: f32, y: f32, color: u32) {
    let paint = solid(color, 1.);
    c.stroke(&PathBuilder::from_circle(x, y, 8.).unwrap(), &paint, 1.45);
    c.stroke(
        &PathBuilder::from_oval(tiny_skia::Rect::from_xywh(x - 3.4, y - 8., 6.8, 16.).unwrap())
            .unwrap(),
        &paint,
        1.2,
    );
    c.line(&[(x - 7.5, y), (x + 7.5, y)], 1.3, color);
}

fn view_icon(c: &mut Canvas, x: f32, y: f32, color: u32, cards: bool) {
    if cards {
        for u in [-4.6, 4.6] {
            for v in [-4.6, 4.6] {
                c.stroke(
                    &rounded([x + u - 3.1, y + v - 3.1, 6.2, 6.2], 1.5),
                    &solid(color, 1.),
                    1.45,
                );
            }
        }
    } else {
        for dy in [-5.6, 0., 5.6] {
            c.circle(x - 7., y + dy, 1.25, color, 1.);
            c.line(&[(x - 2.7, y + dy), (x + 7.5, y + dy)], 1.65, color);
        }
    }
}

fn theme_icon(c: &mut Canvas, x: f32, y: f32, mode: ThemeMode, color: u32) {
    let paint = solid(color, 1.);
    match mode {
        ThemeMode::System => {
            c.stroke(&PathBuilder::from_circle(x, y, 7.7).unwrap(), &paint, 1.55);
            c.fill(&arc(x, y, 6., FRAC_PI_2, PI), &paint);
        }
        ThemeMode::Light => {
            c.stroke(&PathBuilder::from_circle(x, y, 4.).unwrap(), &paint, 1.45);
            for i in 0..8 {
                let (u, v) = (i as f32 * TAU / 8.).sin_cos();
                c.line(
                    &[(x + 6.6 * u, y + 6.6 * v), (x + 8.8 * u, y + 8.8 * v)],
                    1.5,
                    color,
                );
            }
        }
        ThemeMode::Dark => {
            let mut path = PathBuilder::new();
            path.move_to(x + 7.6, y + 2.7);
            path.cubic_to(x + 3.6, y + 12.6, x - 12., y + 7.3, x - 6.9, y - 3.6);
            path.quad_to(x - 5.3, y - 6.9, x - 1., y - 7.9);
            path.cubic_to(x - 4.1, y - 2.9, x + 0.2, y + 4.8, x + 7.6, y + 2.7);
            c.stroke(&path.finish().unwrap(), &paint, 1.55);
        }
    }
}

fn clock(c: &mut Canvas, x: f32, y: f32, color: u32) {
    c.stroke(
        &PathBuilder::from_circle(x, y, 6.6).unwrap(),
        &solid(color, 1.),
        1.35,
    );
    c.line(
        &[(x, y - 3.6), (x, y + 0.3), (x + 2.55, y + 1.9)],
        1.35,
        color,
    );
}

fn connection(c: &mut Canvas, x: f32, y: f32, link: Link, color: u32) {
    match link {
        Link::Radio => {
            for k in [0., PI] {
                for r in [4.1, 7.2] {
                    c.stroke(&arc(x, y, r, k - 0.8, 1.6), &solid(color, 1.), 1.32);
                }
            }
            c.circle(x, y, 1.65, color, 1.);
        }
        Link::Bluetooth => {
            // Counter the layout mirror so the Bluetooth symbol stays upright in RTL.
            let dx = if i18n::rtl() { -4.5 } else { 4.5 };
            c.line(
                &[
                    (x - dx, y - 4.5),
                    (x + dx, y + 4.5),
                    (x, y + 9.),
                    (x, y - 9.),
                    (x + dx, y - 4.5),
                    (x - dx, y + 4.5),
                ],
                1.65,
                color,
            );
        }
        Link::Usb => {
            c.line(
                &[
                    (x - 5., y - 3.),
                    (x + 5., y - 3.),
                    (x + 5., y + 1.),
                    (x + 2., y + 4.),
                    (x - 2., y + 4.),
                    (x - 5., y + 1.),
                    (x - 5., y - 3.),
                ],
                1.35,
                color,
            );
            for u in [-2.5, 2.5] {
                c.line(&[(x + u, y - 6.), (x + u, y - 3.)], 1.35, color);
            }
            c.line(&[(x, y + 4.), (x, y + 7.)], 1.4, color);
        }
    }
}

fn identity(name: &str) -> (&str, &str) {
    if let Some((brand, model)) = name.split_once(' ')
        && !model.trim().is_empty()
        && [
            "logitech",
            "razer",
            "microsoft",
            "sony",
            "keychron",
            "corsair",
            "jabra",
            "bose",
            "apple",
            "samsung",
            "steelseries",
            "hyperx",
            "huawei",
            "asus",
            "jbl",
            "anker",
            "logi",
            "dell",
            "hp",
            "lenovo",
        ]
        .iter()
        .any(|b| brand.eq_ignore_ascii_case(b))
    {
        (brand, model)
    } else {
        ("", name)
    }
}

// Reuse the background, soft shadow and top edge highlight while the gauges move.
type Base = ((i32, i32, u32, bool), Pixmap);
thread_local! {static BASE: RefCell<Option<Base>>= const {RefCell::new(None)};}

pub struct View<'a> {
    pub layout: Layout,
    pub light: bool,
    pub theme: ThemeMode,
    pub pending: bool,
    pub motion: &'a Motion,
    pub now: u64,
    pub startup: Option<bool>,
    pub pressed: Action,
}
impl View<'_> {
    fn hot(&self, a: Action) -> f32 {
        self.motion.highlight(self.now, a)
    }
    fn base(&self, c: &mut Canvas, p: &Theme) {
        let l = self.layout;
        let key = (l.width, l.height, l.dpi, self.light);
        BASE.with_borrow_mut(|cache| {
            if let Some((k, base)) = cache
                && *k == key
            {
                c.pix.data_mut().copy_from_slice(base.data());
                return;
            }
            let (w, h) = (l.width as f32, l.height as f32);
            for i in (0..=11).rev() {
                let d = i as f32;
                c.pill(
                    [-d, 4. - d, w + d * 2., h + d * 2.],
                    20. + d,
                    0x030916,
                    (12. - d) * if self.light { 0.003 } else { 0.006 },
                );
            }
            let shape = rounded([0.6, 0.6, w - 1.2, h - 1.2], 19.5);
            c.fill(&shape, &solid(p.bg, 1.));
            c.fill(
                &shape,
                &glow(
                    30.,
                    -28.,
                    210.,
                    p.accent,
                    if self.light { 0.08 } else { 0.105 },
                ),
            );
            c.fill(&shape, &glow(w - 15., h + 74., 225., p.secondary, 0.06));
            c.stroke(
                &shape,
                &solid(p.text, if self.light { 0.14 } else { 0.19 }),
                1. / c.scale,
            );
            *cache = Some((key, c.pix.clone()));
        })
    }

    fn header(&self, c: &mut Canvas, p: &Theme) {
        let l = self.layout;
        let small = l.compact || !l.menu_actions().is_empty();
        let y = if small { 29. } else { 34. };
        let s = if small { 26. } else { 32. };
        let icon = [19., y - s / 2., s, s];
        if matches!(l.screen, Screen::Languages | Screen::Themes) {
            let h = self.hot(Action::More);
            c.pill([15., y - 17., 34., 34.], 11., p.accent, 0.07 + h * 0.15);
            c.line(&[(35., y - 6.), (29., y), (35., y + 6.)], 2., p.accent);
        } else {
            c.fill(
                &rounded(icon, s * 0.26),
                &gradient(icon, 0x68f3c3, 0x34d9b3),
            );
            bolt(c, icon[0], icon[1], s, 0x092229);
        }
        let title_x = icon[0] + s + 10.;
        let title_end = if l.pages > 1 {
            l.pager().0 - 20
        } else {
            l.width - 55
        };
        c.label(
            [title_x, y - 17., title_end as f32 - title_x, 34.],
            match l.screen {
                Screen::Languages => t().language,
                Screen::Themes => t().theme,
                _ => "ChargeTray",
            },
            if small { -17. } else { -20. },
            p.text,
            false,
        );
        let mut button = |a, x: f32| {
            let h = self.hot(a);
            let fg = tint(p.muted, p.text, h);
            c.pill(
                [x - 17., y - 17., 34., 34.],
                11.,
                if a == Action::Close {
                    p.critical
                } else {
                    p.text
                },
                h * if a == Action::Close { 0.19 } else { 0.1 },
            );
            let y = if self.pressed == a { y + 1. } else { y };
            match a {
                Action::Compact => view_icon(c, x, y, fg, l.compact),
                Action::Close => {
                    for d in [-5., 5.] {
                        c.line(&[(x - 5., y - d), (x + 5., y + d)], 1.65, fg);
                    }
                }
                Action::More => {
                    for i in [-6., 0., 6.] {
                        c.circle(x + i, y, 1.6, fg, 1.)
                    }
                }
                _ => {
                    let dx = if a == Action::Next { 2.25 } else { -2.25 };
                    c.line(
                        &[(x - dx, y - 4.5), (x + dx, y), (x - dx, y + 4.5)],
                        1.6,
                        fg,
                    );
                }
            }
        };
        button(Action::Close, self.layout.width as f32 - 32.);
        if l.screen == Screen::Devices {
            button(Action::Compact, (l.width - 112) as f32);
            button(Action::More, (l.width - 72) as f32);
        }
        if self.layout.pages > 1 {
            let (prev, next) = l.pager();
            button(Action::Prev, prev as f32);
            button(Action::Next, next as f32);
            c.label(
                [(prev + 17) as f32, y - 12., 43., 24.],
                format!("{}/{}", self.layout.page + 1, self.layout.pages),
                13.,
                p.muted,
                true,
            );
        }
    }

    fn device(&self, c: &mut Canvas, p: &Theme, d: &Device, row: usize) {
        let idx = self.layout.page * self.layout.rows + row;
        let number = d.level.percent();
        let color = p.color(d.live_percent(), idx);
        let hover = self.hot(Action::Device(row));
        let y = (HEADER + ROW * row as i32) as f32 + self.motion.shift(self.now, row);
        let tile = rounded([14., y, WIDTH as f32 - 28., 104.], 15.);
        c.fill(&tile, &solid(tint(p.surface, color, 0.026 * hover), 1.));
        c.fill(
            &tile,
            &glow(
                47.,
                y + 22.,
                145.,
                color,
                if self.light { 0.10 } else { 0.105 } + hover * 0.075,
            ),
        );
        c.stroke(
            &tile,
            &solid(tint(p.line, color, 0.45 * hover), 0.84),
            1. / c.scale,
        );
        let x = c.px(25.);
        let top = c.px(y + 13. - hover * 2.);
        hardware::draw(&mut c.pix, d.kind(), x, top, 78. * c.scale, self.light);
        let (brand, title) = identity(&d.name);
        let w = if number.is_some() { 223. } else { 193. };
        let offset = if brand.is_empty() { -10. } else { 0. };
        if !brand.is_empty() {
            c.label([117., y + 16., w, 18.], brand, 13., p.muted, false);
        }
        c.label(
            [117., y + 34. + offset, w, 25.],
            title,
            if title.chars().count() > 23 {
                -15.5
            } else {
                -17.
            },
            p.text,
            false,
        );
        let baseline = y + 76. + offset;
        if let Some(seen) = &d.last_seen {
            clock(c, 125., baseline, p.muted);
            c.label(
                [139., baseline - 10., w - 22., 20.],
                seen.label(),
                13.,
                p.muted,
                false,
            );
        } else {
            connection(c, 125., baseline, d.link, p.muted);
            c.label(
                [
                    139.,
                    baseline - 10.,
                    if d.charging { 85. } else { 165. },
                    20.,
                ],
                d.link.label(),
                13.,
                p.muted,
                false,
            );
            if d.charging {
                let x = match d.link {
                    Link::Radio => 228.,
                    Link::Usb => 171.,
                    Link::Bluetooth => 212.,
                };
                bolt(c, x, baseline - 8., 16., p.accent);
                c.label(
                    [x + 17., baseline - 10., 93., 20.],
                    t().charging,
                    12.5,
                    p.accent,
                    false,
                );
            }
        }
        let (cx, cy) = (387., y + 52.);
        if let Some(n) = number {
            let progress = self.motion.gauge(self.now, idx, row, n);
            let r = 32. + hover * 0.75;
            let path = PathBuilder::from_circle(cx, cy, r).unwrap();
            c.stroke(
                &path,
                &solid(
                    tint(p.surface, color, if self.light { 0.125 } else { 0.145 }),
                    1.,
                ),
                5.6,
            );
            if progress > 0.0001 {
                let sweep = arc(cx, cy, r, -FRAC_PI_2, TAU * progress);
                let shade = if self.light { 0xffffff } else { 0x060918 };
                let paint = gradient(
                    [cx - r, cy + r, r * 1.35, -r * 1.9],
                    tint(color, shade, 0.32),
                    color,
                );
                c.stroke(&sweep, &paint, 5.6);
            }
            c.label(
                [cx - 30., cy - 16., 60., 32.],
                format!("{n}%"),
                if n == 100 { -18. } else { -20. },
                if n <= 20 || d.last_seen.is_some() {
                    color
                } else {
                    p.text
                },
                true,
            );
        } else {
            c.label(
                [312., cy - 15., 114., 30.],
                d.level.label(),
                -13.,
                p.muted,
                true,
            );
        }
    }

    fn compact_list(&self, c: &mut Canvas, p: &Theme, devices: &[Device]) {
        let l = self.layout;
        let first = l.page * l.rows;
        let items = devices.iter().skip(first).take(l.rows);
        if items.len() == 0 {
            return;
        }
        let top = LIST_HEADER as f32;
        let width = (l.width - 28) as f32;
        let height = (LIST_ROW as usize * items.len()) as f32;
        let sheet = rounded([14., top, width, height], 14.);
        c.fill(&sheet, &solid(p.surface, 1.));
        c.stroke(&sheet, &solid(p.line, 0.85), 1. / c.scale);
        for (row, device) in items.enumerate() {
            let idx = first + row;
            let level = device.level.percent();
            let color = p.color(device.live_percent(), idx);
            let hover = self.hot(Action::Device(row));
            let y = top + (row as i32 * LIST_ROW) as f32;
            let mid = y + LIST_ROW as f32 * 0.5 + self.motion.shift(self.now, row) * 0.4;
            if row > 0 {
                c.pill([63., y, width - 63., 1. / c.scale], 0., p.line, 0.9);
            }
            if hover > 0. {
                c.pill(
                    [17., y + 3., width - 6., LIST_ROW as f32 - 6.],
                    10.,
                    color,
                    0.09 * hover,
                );
            }
            let x = c.px(20.);
            let icon_y = c.px(mid - 18. - hover);
            hardware::draw(
                &mut c.pix,
                device.kind(),
                x,
                icon_y,
                36. * c.scale,
                self.light,
            );
            // Make room for a long model number before shrinking the type.
            let name = if device.name.chars().count() > 23 {
                identity(&device.name).1
            } else {
                &device.name
            };
            let link_x = if device.charging { 244. } else { 254. };
            let mut title_y = mid;
            if let Some(seen) = &device.last_seen {
                title_y -= 9.;
                c.label(
                    [63., mid + 1., 179., 19.],
                    seen.label(),
                    12.,
                    p.muted,
                    false,
                );
                clock(c, link_x, mid, p.muted);
            } else {
                connection(c, link_x, mid, device.link, p.muted);
            }
            c.label(
                [63., title_y - 11., link_x - 76., 22.],
                name,
                -14.5,
                p.text,
                false,
            );
            if device.charging {
                bolt(c, 254., mid - 9., 18., p.accent);
            }
            if let Some(n) = level {
                let progress = self.motion.gauge(self.now, idx, row, n);
                let track = [276., mid - 3., 54., 6.];
                c.pill(track, 3., tint(p.surface, color, 0.18), 1.);
                if progress > 0.0001 {
                    c.pill(
                        [track[0], track[1], track[2] * progress, track[3]],
                        3.,
                        color,
                        1.,
                    );
                }
                c.label(
                    [333., mid - 13., 54., 26.],
                    format!("{n}%"),
                    -15.5,
                    if n <= 20 || device.last_seen.is_some() {
                        color
                    } else {
                        p.text
                    },
                    true,
                );
            } else {
                c.label(
                    [273., mid - 13., 109., 26.],
                    device.level.label(),
                    -13.,
                    p.muted,
                    true,
                );
            }
        }
    }

    fn footer(&self, c: &mut Canvas, p: &Theme, data: &Reading) {
        let y = self.layout.height as f32 - 32.;
        let left = self.layout.width as f32 - 144.;
        let good = self.motion.success(self.now);
        let status = if data.time.is_empty() {
            t().initial.into()
        } else if self.pending {
            t().checking.into()
        } else if !data.errors.is_empty() && data.devices.is_empty() {
            t().failed.into()
        } else if !data.errors.is_empty() {
            t().partial.into()
        } else {
            t().updated.replace("{time}", &data.time)
        };
        c.label([43., y - 12., left - 56., 24.], status, 13., p.muted, false);
        clock(c, 28., y, p.muted);
        let hover = self.hot(Action::Refresh);
        let y = y + if self.pressed == Action::Refresh {
            1.5
        } else {
            0.
        };
        let bg = tint(
            p.bg,
            p.accent,
            if self.light { 0.10 } else { 0.12 } + hover * 0.095,
        );
        let shape = rounded([left, y - 18., 128., 36.], 11.);
        c.fill(&shape, &solid(bg, 1.));
        c.stroke(&shape, &solid(p.accent, 0.19 + hover * 0.25), 1. / c.scale);
        let fg = if self.light { 0x006a53 } else { p.accent };
        let x = left + 23.;
        if good {
            check(c, x, y, fg);
        } else {
            refresh_icon(
                c,
                x,
                y,
                if self.pending {
                    self.motion.spin(self.now)
                } else {
                    hover * 0.42
                },
                fg,
            );
        }
        let label = if good {
            t().done
        } else if self.pending {
            t().busy
        } else {
            t().refresh
        };
        c.label([left + 33., y - 14., 84., 28.], label, -14., fg, true);
    }
    fn quick(&self, c: &mut Canvas, p: &Theme) {
        if self.layout.screen == Screen::Menu {
            let divider = self.layout.menu_row(QUICK.len() - 1).start as f32 - 5.;
            c.pill([18., divider, 298., 1.], 0., p.line, 0.85);
        }
        for (i, &a) in self.layout.menu_actions().iter().enumerate() {
            let h = self.hot(a);
            let row = self.layout.menu_row(i);
            let top = row.start as f32;
            let height = (row.end - row.start) as f32;
            let y = top + height / 2. + if self.pressed == a { 1. } else { 0. };
            let accent = if a == Action::Exit {
                p.critical
            } else {
                p.accent
            };
            let chosen =
                a == Action::SetTheme(self.theme) || (a == Action::Compact && self.layout.compact);
            let fg = if chosen {
                accent
            } else {
                tint(p.muted, accent, h)
            };
            c.pill(
                [10., top, 314., height],
                11.,
                accent,
                h * 0.11 + if chosen { 0.08 } else { 0. },
            );
            if chosen {
                check(c, 299., y, accent);
            }
            let x = 32.;
            let label = match a {
                Action::Show => {
                    c.stroke(
                        &rounded([x - 9., y - 5., 16., 10.], 2.3),
                        &solid(fg, 1.),
                        1.5,
                    );
                    c.line(&[(x + 9.4, y - 1.7), (x + 9.4, y + 1.7)], 1.8, fg);
                    c.pill([x - 6.5, y - 2.6, 8.5, 5.2], 1.2, fg, 1.);
                    t().devices
                }
                Action::Refresh => {
                    refresh_icon(c, x, y, h * 0.55, fg);
                    t().refresh
                }
                Action::Compact => {
                    view_icon(c, x, y, fg, false);
                    t().compact
                }
                Action::SetTheme(mode) => {
                    theme_icon(c, x, y, mode, fg);
                    theme_name(mode)
                }
                Action::Languages | Action::Themes => {
                    let (label, current) = if a == Action::Languages {
                        globe(c, x, y, fg);
                        (t().language, t().name)
                    } else {
                        theme_icon(c, x, y, self.theme, fg);
                        (t().theme, theme_name(self.theme))
                    };
                    c.label([145., y - 13., 135., 26.], current, 12.5, p.muted, true);
                    c.line(&[(297., y - 4.), (301., y), (297., y + 4.)], 1.6, fg);
                    label
                }
                Action::Startup => {
                    c.stroke(
                        &rounded([x - 8., y - 7., 16., 12.], 2.5),
                        &solid(fg, 1.),
                        1.5,
                    );
                    c.line(&[(x - 4., y + 8.), (x + 4., y + 8.)], 1.45, fg);
                    c.line(&[(x, y + 5.), (x, y + 8.)], 1.45, fg);
                    c.line(&[(x - 2.6, y), (x, y - 2.6), (x + 2.6, y)], 1.5, fg);
                    if let Some(on) = self.startup {
                        let position = self.motion.switch(self.now, on);
                        c.pill(
                            [269., y - 10.5, 39., 21.],
                            10.5,
                            tint(p.line, p.accent, position),
                            1.,
                        );
                        c.circle(
                            279.5 + 18. * position,
                            y,
                            7.3,
                            if self.light {
                                0xffffff
                            } else {
                                tint(0xedf2ff, 0x0e2625, position)
                            },
                            1.,
                        );
                        t().startup
                    } else {
                        t().unavailable
                    }
                }
                _ => {
                    c.stroke(
                        &arc(x, y + 0.6, 7.2, -0.89, PI + 1.78),
                        &solid(fg, 1.),
                        1.75,
                    );
                    c.line(&[(x, y - 8.), (x, y - 0.8)], 1.85, fg);
                    t().exit
                }
            };
            c.label(
                [
                    54.,
                    y - 14.,
                    match a {
                        Action::Startup if self.startup.is_some() => 211.,
                        Action::Languages | Action::Themes => 90.,
                        Action::Compact | Action::SetTheme(_) => 222.,
                        _ => 260.,
                    },
                    28.,
                ],
                label,
                14.5,
                if a == Action::Exit {
                    tint(p.text, p.critical, h)
                } else {
                    p.text
                },
                false,
            );
        }
    }

    fn languages(&self, c: &mut Canvas, p: &Theme) {
        let l = self.layout;
        let start = l.page * l.rows * 2;
        for i in start..(start + l.rows * 2).min(i18n::ALL.len() + 1) {
            let slot = i - start;
            let x = (14 + (slot % 2) as i32 * LANG_COL) as f32;
            let y = (HEADER + (slot / 2) as i32 * LANG_ROW) as f32;
            let hot = self.hot(Action::Select(i));
            let chosen = i18n::choice() == i;
            let color = if chosen { p.accent } else { p.text };
            let mid = y + 16.5;
            c.pill(
                [x, y, 210., 33.],
                9.,
                color,
                if chosen {
                    0.14 + hot * 0.08
                } else {
                    hot * 0.08
                },
            );
            let mark = if chosen { p.accent } else { p.muted };
            if i == 0 {
                globe(c, x + 20., mid, mark);
            } else {
                let tag = i18n::ALL[i - 1].tag.split('-').next().unwrap();
                c.pill([x + 6., y + 6., 28., 21.], 6., mark, 0.12);
                c.label(
                    [x + 6., y + 6., 28., 21.],
                    tag.to_ascii_uppercase(),
                    -10.5,
                    mark,
                    true,
                );
            }
            c.label(
                [x + 41., y + 2., if chosen { 145. } else { 164. }, 29.],
                i18n::option_name(i),
                if chosen { -14. } else { 14. },
                color,
                false,
            );
            if chosen {
                check(c, x + 196., mid, p.accent);
            }
        }
    }

    pub fn render(&self, data: &Reading) -> Result<Frame, String> {
        let l = self.layout;
        let mut c = Canvas::new(l.width, l.height, l.dpi);
        let p = if self.light { &LIGHT } else { &DARK };
        self.base(&mut c, p);
        self.header(&mut c, p);
        if l.screen == Screen::Languages {
            self.languages(&mut c, p);
        } else if !l.menu_actions().is_empty() {
            self.quick(&mut c, p);
        } else {
            if data.devices.is_empty() {
                let y = if l.compact { LIST_HEADER } else { HEADER } as f32;
                let width = l.width as f32;
                c.pill([14., y, width - 28., 104.], 15., p.surface, 1.);
                let (title, note) = if data.time.is_empty() {
                    (t().checking, t().searching)
                } else if let Some(error) = data.errors.first() {
                    (t().read_error, error.label())
                } else {
                    (t().empty, t().connect)
                };
                c.label([24., y + 26., width - 48., 26.], title, -16., p.text, true);
                c.label([24., y + 55., width - 48., 24.], note, 13.5, p.muted, true);
            } else if l.compact {
                self.compact_list(&mut c, p, &data.devices);
            } else {
                for (i, d) in data
                    .devices
                    .iter()
                    .skip(l.page * l.rows)
                    .take(l.rows)
                    .enumerate()
                {
                    self.device(&mut c, p, d, i);
                }
            }
            self.footer(&mut c, p, data);
        }
        c.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn animation_changes_the_frame_and_settles_in_both_themes() {
        let mut motion = Motion::default();
        motion.open(0, true);
        let sample = Reading {
            devices: vec![Device {
                id: crate::DeviceId::Hid(vec![1]),
                last_seen: None,
                name: "Logitech MX Keys S".into(),
                kind: None,
                link: Link::Radio,
                level: crate::Level::Percent(50),
                charging: false,
            }],
            time: "12:05:00".into(),
            ..Reading::default()
        };
        let draw = |compact, light, now| {
            let layout = Layout::new(1, 0, 96, 800, compact);
            let mut frame = View {
                layout,
                light,
                theme: ThemeMode::System,
                pending: false,
                motion: &motion,
                now,
                startup: None,
                pressed: Action::None,
            }
            .render(&sample)
            .unwrap();
            assert_eq!(frame.size.cx, layout.px(layout.width + 2 * SHADOW));
            assert_eq!(frame.size.cy, layout.px(layout.height + 2 * SHADOW));
            frame.bytes().to_vec()
        };
        for compact in [false, true] {
            let dark = draw(compact, false, 1200);
            let light = draw(compact, true, 1200);
            assert!(dark != light);
            for (is_light, settled) in [(false, dark), (true, light)] {
                assert!(draw(compact, is_light, 390) != settled);
                assert!(draw(compact, is_light, 1600) == settled);
            }
        }
    }

    #[test]
    fn compact_paging_handles_empty_and_partial_pages() {
        let layout = |n, page| Layout::new(n, page, 96, 900, true);
        let full = layout(24, 0);
        assert_eq!((full.rows, full.pages), (12, 2));
        let balanced = layout(13, 0);
        assert_eq!((balanced.rows, balanced.pages), (7, 2));
        let last = layout(13, 9);
        assert_eq!(last.page, 1);
        assert_eq!(last.height, balanced.height);
        assert_eq!(layout(3, 0).height, layout(1, 0).height + 2 * LIST_ROW);
        assert!(layout(3, 0).height < Layout::new(3, 0, 96, 900, false).height);
        let first = LIST_HEADER + LIST_ROW / 2 + SHADOW;
        assert_eq!(last.hit(100, first), Action::Device(0));
        assert_eq!(last.hit(100, first + 5 * LIST_ROW), Action::Device(5));
        assert_eq!(layout(0, 99).hit(100, first), Action::None);
        assert_eq!(full.cycle(Action::Next, 1), Action::Compact);
        assert_eq!(last.cycle(Action::Compact, 1), Action::More);
    }

    #[test]
    fn appearance_controls_fit_short_displays_and_work_with_the_keyboard() {
        assert!(light_theme(ThemeMode::Light));
        assert!(!light_theme(ThemeMode::Dark));
        for dpi in [96, 120, 144, 192] {
            for layout in [Layout::menu(dpi, true, 620), Layout::themes(dpi)] {
                assert!(layout.px(layout.height + 2 * SHADOW) <= 620);
                let mut focus = Action::None;
                for (i, &action) in layout.menu_actions().iter().enumerate() {
                    focus = layout.cycle(focus, 1);
                    assert_eq!(focus, action);
                    let row = layout.menu_row(i);
                    let x = layout.px(160 + SHADOW);
                    let y = layout.px((row.start + row.end) / 2 + SHADOW);
                    assert_eq!(layout.hit(x, y), action);
                }
            }
        }
    }

    #[test]
    fn buttons_match_their_painted_centers() {
        for dpi in [96, 120, 144, 168, 192] {
            let l = Layout::new(9, 99, dpi, 850 * dpi as i32 / 96, false);
            assert_eq!(l.pages, 2);
            assert_eq!(l.page, 1);
            let px = |v: i32| l.px(v + SHADOW);
            for (x, y, action) in [
                (380, 34, Action::More),
                (422, 34, Action::Close),
                (226, 35, Action::Prev),
                (303, 30, Action::Next),
                (342, 34, Action::Compact),
                (374, l.height - 30, Action::Refresh),
                (154, 120, Action::Device(0)),
            ] {
                assert_eq!(l.hit(px(x), px(y)), action);
            }
            let m = Layout::menu(dpi, false, 1200);
            for (i, act) in QUICK.iter().enumerate() {
                assert_eq!(m.hit(px(152), px(m.menu_row(i).start + 21)), *act);
            }
            assert_eq!(m.cycle(Action::Compact, -1), Action::Refresh);
            assert_eq!(m.cycle(Action::Exit, 1), Action::Show);
        }
    }
    #[test]
    fn identity_leaves_unknown_names_intact() {
        assert_eq!(identity("Logitech MX Keys S"), ("Logitech", "MX Keys S"));
        assert_eq!(identity("Мои наушники"), ("", "Мои наушники"));
    }
}
