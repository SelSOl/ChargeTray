//! Native Windows notification icon and message loop. The UI only ever receives
//! completed readings. The worker has no access to the window's Rust state.
use crate::{
    Reading,
    canvas::SHADOW,
    i18n::{self, t},
    icon,
    motion::{self, Motion},
    panel::{self, Action, Layout, Screen, View},
    preferences::{self, ThemeMode},
    startup,
};
use std::{
    cell::{Cell, RefCell},
    path::PathBuf,
    process::Command,
    ptr::{null, null_mut},
    sync::mpsc::{self, Receiver, SyncSender},
    time::{Duration, Instant},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
        UI::{
            Controls::WM_MOUSELEAVE, HiDpi::*, Input::KeyboardAndMouse::*, Shell::*,
            WindowsAndMessaging::*,
        },
    },
    core::{PCWSTR, w},
};

const CLASS: PCWSTR = w!("ChargeTray.PeripheralStatus.v1");
const TRAY: u32 = WM_APP + 1;
const READY: u32 = WM_APP + 2;
const OPEN: u32 = WM_APP + 3;
const POLL: usize = 1;
const HOTPLUG: usize = 2;
const RETRY_ICON: usize = 3;
const ANIMATE: usize = 4;
const ROTATE: usize = 5;
const EXPIRE: usize = 6;
const ROTATE_MS: u32 = 60_000;
const PERIOD_MS: u32 = 120_000;
const ID: u32 = 1;
const KEY_SELECT: u32 = NIN_SELECT | NINF_KEY;
const MENU_SHOW: i32 = 1;
const MENU_REFRESH: i32 = 2;
const MENU_EXIT: i32 = 3;
const MENU_STARTUP: i32 = 4;
const MENU_COMPACT: i32 = 5;
const MENU_THEME: i32 = 10;
const MENU_LANGUAGE: i32 = 100;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Launch {
    Manual,
    Show,
    SignIn,
}

fn launch_installed(exe: PathBuf, launch: Launch) -> Result<(), String> {
    let folder = exe.parent().ok_or(t().path_error)?;
    let mut command = Command::new(&exe);
    // Drop the portable program's working directory; the local copy should
    // never require a mounted project volume, even in this session.
    command.current_dir(folder);
    if launch == Launch::Show {
        command.arg("--show");
    }
    if launch == Launch::SignIn {
        command.arg("--startup");
    }
    command
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("{}\n{}\n{e}", t().launch_error, exe.display()))
}

/// Rebuild the menu on every click, including changes made outside ChargeTray.
fn create_menu(autostart: Option<bool>, compact: bool, theme: ThemeMode) -> HMENU {
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return menu;
        }
        let (flags, label) = match autostart {
            Some(true) => (MF_CHECKED, t().startup),
            Some(false) => (MF_UNCHECKED, t().startup),
            None => (MF_UNCHECKED, t().unavailable),
        };
        AppendMenuW(
            menu,
            MF_STRING,
            MENU_SHOW as usize,
            wide(t().devices).as_ptr(),
        );
        AppendMenuW(
            menu,
            MF_STRING,
            MENU_REFRESH as usize,
            wide(t().refresh).as_ptr(),
        );
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(
            menu,
            MF_STRING | flags,
            MENU_STARTUP as usize,
            wide(label).as_ptr(),
        );
        AppendMenuW(
            menu,
            MF_STRING | if compact { MF_CHECKED } else { MF_UNCHECKED },
            MENU_COMPACT as usize,
            wide(t().compact).as_ptr(),
        );
        let themes = CreatePopupMenu();
        if !themes.is_null() {
            for (i, &mode) in panel::THEMES.iter().enumerate() {
                AppendMenuW(
                    themes,
                    MF_STRING
                        | if mode == theme {
                            MF_CHECKED
                        } else {
                            MF_UNCHECKED
                        },
                    MENU_THEME as usize + i,
                    wide(panel::theme_name(mode)).as_ptr(),
                );
            }
            if AppendMenuW(menu, MF_POPUP, themes as usize, wide(t().theme).as_ptr()) == 0 {
                DestroyMenu(themes);
            }
        }
        let languages = CreatePopupMenu();
        if !languages.is_null() {
            for i in 0..=i18n::ALL.len() {
                let check = if i == i18n::choice() {
                    MF_CHECKED
                } else {
                    MF_UNCHECKED
                };
                AppendMenuW(
                    languages,
                    MF_STRING | check,
                    MENU_LANGUAGE as usize + i,
                    wide(i18n::option_name(i)).as_ptr(),
                );
            }
            if AppendMenuW(
                menu,
                MF_POPUP,
                languages as usize,
                wide(t().language).as_ptr(),
            ) == 0
            {
                DestroyMenu(languages);
            }
        }
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, MENU_EXIT as usize, wide(t().exit).as_ptr());
        menu
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub fn show_error(message: &str) {
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(message).as_ptr(),
            w!("ChargeTray"),
            MB_ICONERROR
                | if i18n::rtl() {
                    MB_RTLREADING | MB_RIGHT
                } else {
                    0
                },
        );
    }
}

fn tip(s: &str) -> [u16; 128] {
    let mut dst = [0; 128];
    let mut len = 0;
    for c in s.chars() {
        if len + c.len_utf16() > 127 {
            if len == 127 {
                len -= 1;
                if (0xdc00..=0xdfff).contains(&dst[len]) {
                    len -= 1;
                }
            }
            dst[len] = 0x2026;
            dst[len + 1] = 0;
            break;
        }
        len += c.encode_utf16(&mut dst[len..]).len();
    }
    dst
}

fn notification(hwnd: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: ID,
        ..Default::default()
    }
}

fn update_icon(hwnd: HWND, percent: Option<u8>, tooltip: &str, add: bool) {
    unsafe {
        let size = GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem()).clamp(16, 128);
        let dib = icon::dib(size as usize, percent);
        let hicon = CreateIconFromResourceEx(
            dib.as_ptr(),
            dib.len() as u32,
            1,
            0x30000,
            size,
            size,
            LR_DEFAULTCOLOR,
        );
        let mut info = notification(hwnd);
        info.uFlags = NIF_TIP | NIF_MESSAGE | NIF_SHOWTIP;
        info.uCallbackMessage = TRAY;
        info.szTip = tip(&format!("ChargeTray\n{tooltip}"));
        info.hIcon = hicon;
        if !hicon.is_null() {
            info.uFlags |= NIF_ICON;
        }
        let actions = if add {
            [NIM_ADD, NIM_MODIFY]
        } else {
            [NIM_MODIFY, NIM_ADD]
        };
        let ok = actions
            .into_iter()
            .any(|op| Shell_NotifyIconW(op, &info) != 0);
        if ok {
            info.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            Shell_NotifyIconW(NIM_SETVERSION, &info);
            KillTimer(hwnd, RETRY_ICON);
        } else {
            SetTimer(hwnd, RETRY_ICON, 5_000, None);
        }
        if !hicon.is_null() {
            DestroyIcon(hicon);
        }
    }
}

fn pointer() -> POINT {
    let mut p = POINT::default();
    unsafe {
        GetCursorPos(&mut p);
    }
    p
}

fn anchor(hwnd: HWND) -> POINT {
    let key = NOTIFYICONIDENTIFIER {
        cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
        hWnd: hwnd,
        uID: ID,
        ..Default::default()
    };
    let mut r = RECT::default();
    if unsafe { Shell_NotifyIconGetRect(&key, &mut r) } == 0 {
        POINT {
            x: (r.left + r.right) / 2,
            y: (r.top + r.bottom) / 2,
        }
    } else {
        pointer()
    }
}

struct State {
    restart: Cell<Option<PathBuf>>,
    request: SyncSender<()>,
    replies: Receiver<(Instant, Reading)>,
    data: RefCell<Reading>,
    icon_device: Cell<Option<usize>>,
    rotating: Cell<bool>,
    pending: Cell<bool>,
    last: Cell<Option<Instant>>,
    layout: Cell<Layout>,
    motion: RefCell<Motion>,
    epoch: Instant,
    light: Cell<bool>,
    theme: Cell<ThemeMode>,
    compact: Cell<bool>,
    shown: Cell<bool>,
    ticking: Cell<bool>,
    manual: Cell<bool>,
    pressed: Cell<Action>,
    at: Cell<POINT>,
    direction: Cell<i32>,
    autostart: Cell<Option<bool>>,
    origin: Cell<POINT>,
    taskbar_created: u32,
}

impl State {
    fn new(hwnd: HWND) -> Result<Self, String> {
        let (request, rx) = mpsc::sync_channel(1);
        let (tx, replies) = mpsc::channel();
        // HWND is only used as an address for PostMessage, never dereferenced.
        let target = hwnd as usize;
        std::thread::Builder::new()
            .name("battery".into())
            .spawn(move || {
                while rx.recv().is_ok() {
                    let reading =
                        std::panic::catch_unwind(crate::scan).unwrap_or_else(|_| Reading {
                            errors: vec![crate::ScanError::Failed],
                            time: "—".into(),
                            ..Default::default()
                        });
                    if tx.send((Instant::now(), reading)).is_err() {
                        break;
                    }
                    unsafe {
                        PostMessageW(target as HWND, READY, 0, 0);
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        let compact = preferences::compact();
        Ok(Self {
            restart: Cell::new(None),
            request,
            replies,
            data: RefCell::default(),
            icon_device: Cell::new(None),
            rotating: Cell::new(false),
            pending: Cell::new(false),
            last: Cell::new(None),
            layout: Cell::new(Layout::new(0, 0, 96, 800, compact)),
            motion: RefCell::default(),
            epoch: Instant::now(),
            light: Cell::new(false),
            theme: Cell::new(preferences::theme()),
            compact: Cell::new(compact),
            shown: Cell::new(false),
            ticking: Cell::new(false),
            manual: Cell::new(false),
            pressed: Cell::new(Action::None),
            at: Cell::new(POINT::default()),
            direction: Cell::new(1),
            autostart: Cell::new(None),
            origin: Cell::new(POINT::default()),
            taskbar_created: unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) },
        })
    }

    fn now(&self) -> u64 {
        self.epoch.elapsed().as_millis() as u64
    }

    fn publish_icon(&self, hwnd: HWND, add: bool) {
        let selected = self.icon_device.get();
        let data = self.data.borrow();
        let percent = selected
            .and_then(|i| data.devices.get(i))
            .and_then(|d| d.live_percent());
        let tooltip = data.summary(false, selected);
        drop(data);
        update_icon(hwnd, percent, &tooltip, add);
    }

    fn set_reading(&self, hwnd: HWND, reading: Reading, manual: bool) {
        if self.shown.get() {
            self.motion
                .borrow_mut()
                .complete(self.now(), &self.data.borrow(), &reading, manual);
        }
        let previous = self.data.replace(reading);
        let data = self.data.borrow();
        let current = self.icon_device.get();
        let retained = current.and_then(|i| data.retain_icon(&previous, i));
        self.icon_device
            .set(retained.or_else(|| data.icon_from(current.unwrap_or(0))));

        // SetTimer resets the countdown. Leave it alone on ordinary refreshes.
        let multiple = data.percentage_indices().nth(1).is_some();
        unsafe {
            if multiple && (!self.rotating.get() || retained.is_none()) {
                self.rotating
                    .set(SetTimer(hwnd, ROTATE, ROTATE_MS, None) != 0);
            } else if !multiple && self.rotating.replace(false) {
                KillTimer(hwnd, ROTATE);
            }
            // Expiry only changes the snapshot. It never sends another HID ping.
            if let Some(deadline) = data.next_expiry() {
                let delay = deadline.saturating_duration_since(Instant::now());
                SetTimer(hwnd, EXPIRE, delay.as_millis().max(1) as u32, None);
            } else {
                KillTimer(hwnd, EXPIRE);
            }
        }
        drop(data);
        self.publish_icon(hwnd, false);
        let layout = self.layout.get();
        if self.shown.get() && layout.screen == Screen::Devices {
            self.arrange(layout.page, Screen::Devices);
            self.redraw(hwnd);
        }
    }

    fn rotate_icon(&self, hwnd: HWND) {
        let current = self.icon_device.get();
        let next = self.data.borrow().icon_from(current.map_or(0, |i| i + 1));
        if current != next {
            self.icon_device.set(next);
            self.publish_icon(hwnd, false);
        }
    }

    fn refresh(&self, hwnd: HWND, manual: bool) {
        if !self.pending.get() && self.request.try_send(()).is_ok() {
            self.pending.set(true);
            self.manual.set(manual);
            self.motion.borrow_mut().refresh(self.now());
            self.redraw(hwnd);
        }
    }

    fn arrange(&self, page: usize, screen: Screen) {
        let pt = self.origin.get();
        unsafe {
            let monitor = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(monitor, &mut mi) == 0 {
                return;
            }
            let (mut dpi, mut dy) = (96, 96);
            if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dy) < 0 {
                dpi = 96;
            }
            let b = mi.rcWork;
            let l = match screen {
                Screen::Menu => Layout::menu(dpi, self.compact.get(), b.bottom - b.top),
                Screen::Themes => Layout::themes(dpi),
                Screen::Languages => Layout::languages(dpi, page, b.bottom - b.top),
                Screen::Devices => Layout::new(
                    self.data.borrow().devices.len(),
                    page,
                    dpi,
                    b.bottom - b.top,
                    self.compact.get(),
                ),
            };
            self.layout.set(l);
            let (w, h) = (l.px(l.width), l.px(l.height));
            let (gap, pad) = (l.px(10), l.px(SHADOW));
            let x = (pt.x - w / 2).min(b.right - w - gap).max(b.left + gap);
            let below = pt.y < (b.top + b.bottom) / 2;
            let preferred = if below {
                pt.y + gap * 2
            } else {
                pt.y - h - gap * 2
            };
            let y = preferred.min(b.bottom - h - gap).max(b.top + gap);
            self.at.set(POINT {
                x: x - pad,
                y: y - pad,
            });
            self.direction.set(if below { -1 } else { 1 });
        }
    }

    fn stop_timer(&self, hwnd: HWND) {
        if self.ticking.replace(false) {
            unsafe {
                KillTimer(hwnd, ANIMATE);
            }
        }
    }

    fn hide(&self, hwnd: HWND) {
        self.stop_timer(hwnd);
        self.shown.set(false);
        self.pressed.set(Action::None);
        unsafe {
            ShowWindow(hwnd, SW_HIDE);
        }
    }

    fn close(&self, hwnd: HWND) {
        if self.shown.get() {
            self.motion.borrow_mut().close(self.now());
            self.redraw(hwnd);
        }
    }

    fn redraw(&self, hwnd: HWND) {
        if !self.shown.get() {
            return;
        }
        let now = self.now();
        let opacity = self.motion.borrow().opacity(now);
        if opacity <= 0. {
            self.hide(hwnd);
            return;
        }
        let l = self.layout.get();
        let pending = self.pending.get();
        let mut at = self.at.get();
        at.y += self.direction.get() * ((1. - opacity) * l.px(12) as f32).round() as i32;
        // Never hold a RefCell borrow across UpdateLayeredWindow or ShowWindow.
        // Windows may dispatch display/focus events during those calls.
        let frame = View {
            layout: l,
            light: self.light.get(),
            theme: self.theme.get(),
            pending,
            motion: &self.motion.borrow(),
            now,
            startup: self.autostart.get(),
            pressed: self.pressed.get(),
        }
        .render(&self.data.borrow());
        if let Err(message) = frame.and_then(|f| f.present(hwnd, at, opacity)) {
            self.hide(hwnd);
            show_error(&format!("{}\n{message}", t().panel_error));
            return;
        }
        let active = self
            .motion
            .borrow()
            .active(now, l.screen != Screen::Devices, pending);
        if active && !self.ticking.get() {
            let timer = unsafe { SetTimer(hwnd, ANIMATE, 16, None) };
            self.ticking.set(timer != 0);
            if timer == 0 {
                self.motion.borrow_mut().animate = false;
                self.redraw(hwnd);
            }
        } else if !active {
            self.stop_timer(hwnd);
        }
    }

    fn present(&self, hwnd: HWND, screen: Screen) {
        self.origin.set(anchor(hwnd));
        self.light.set(panel::light_theme(self.theme.get()));
        self.pressed.set(Action::None);
        self.autostart.set(if screen == Screen::Menu {
            startup::enabled().ok()
        } else {
            None
        });
        self.motion
            .borrow_mut()
            .open(self.now(), motion::animations_enabled());
        self.arrange(0, screen);
        if screen == Screen::Languages {
            let page = i18n::choice() / (2 * self.layout.get().rows);
            if page != 0 {
                self.arrange(page, screen);
            }
        }
        self.shown.set(true);
        self.redraw(hwnd);
        if !self.shown.get() {
            return;
        }
        unsafe {
            SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
            );
            SetForegroundWindow(hwnd);
        }
        if screen == Screen::Devices
            && self
                .last
                .get()
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(15))
        {
            self.refresh(hwnd, false);
        }
    }

    fn open(&self, hwnd: HWND) {
        self.present(hwnd, Screen::Devices);
    }

    fn menu(&self, hwnd: HWND) {
        let mut reader = 0i32;
        unsafe {
            SystemParametersInfoW(SPI_GETSCREENREADER, 0, (&mut reader as *mut i32).cast(), 0);
        }
        if reader != 0 {
            self.native_menu(hwnd, anchor(hwnd));
        } else {
            self.present(hwnd, Screen::Menu);
        }
    }

    fn action(&self, hwnd: HWND, a: Action) {
        let l = self.layout.get();
        match a {
            Action::Refresh => {
                if l.screen != Screen::Devices {
                    self.open(hwnd);
                }
                self.refresh(hwnd, true);
                self.manual.set(true);
            }
            Action::More => self.menu(hwnd),
            Action::Compact => {
                let compact = !self.compact.get();
                if let Err(e) = preferences::set_compact(compact) {
                    show_error(&format!("{}\n{e}", t().preference_error));
                    return;
                }
                self.compact.set(compact);
                if l.screen == Screen::Devices && self.shown.get() {
                    // Keep the first device on this page visible when row density changes.
                    self.arrange(0, Screen::Devices);
                    let page = l.page * l.rows / self.layout.get().rows.max(1);
                    if page != 0 {
                        self.arrange(page, Screen::Devices);
                    }
                    self.motion.borrow_mut().page(self.now());
                    self.redraw(hwnd);
                } else {
                    self.open(hwnd);
                }
            }
            Action::Themes => self.present(hwnd, Screen::Themes),
            Action::SetTheme(mode) => {
                if let Err(e) = preferences::set_theme(mode) {
                    show_error(&format!("{}\n{e}", t().preference_error));
                    return;
                }
                self.theme.set(mode);
                self.light.set(panel::light_theme(mode));
                if l.screen == Screen::Themes && self.shown.get() {
                    self.menu(hwnd);
                } else {
                    self.redraw(hwnd);
                }
            }
            Action::Languages => self.present(hwnd, Screen::Languages),
            Action::Select(option) if option <= i18n::ALL.len() => {
                if let Err(message) = i18n::select(option) {
                    show_error(&message);
                    return;
                }
                self.publish_icon(hwnd, false);
                if l.screen == Screen::Languages && self.shown.get() {
                    self.menu(hwnd);
                } else {
                    self.redraw(hwnd);
                }
            }
            Action::Show => self.open(hwnd),
            Action::Close => self.close(hwnd),
            Action::Next | Action::Prev if l.pages > 1 => {
                let delta = if a == Action::Next { 1 } else { l.pages - 1 };
                self.arrange((l.page + delta) % l.pages, l.screen);
                if l.screen == Screen::Languages {
                    self.motion.borrow_mut().hover(self.now(), Action::None);
                }
                self.motion.borrow_mut().page(self.now());
                self.redraw(hwnd);
            }
            Action::Startup => {
                let result = startup::enabled().and_then(|enabled| startup::set(!enabled));
                match result {
                    Ok(Some(exe)) => {
                        self.restart.set(Some(exe));
                        unsafe {
                            DestroyWindow(hwnd);
                        }
                    }
                    Ok(None) => {
                        self.autostart.set(startup::enabled().ok());
                        self.motion.borrow_mut().switched(self.now());
                        self.redraw(hwnd);
                    }
                    Err(message) => show_error(&message),
                }
            }
            Action::Exit => unsafe {
                DestroyWindow(hwnd);
            },
            _ => (),
        }
    }

    fn navigate(&self, hwnd: HWND, step: isize) {
        let current = self.motion.borrow().hovered();
        let next = self.layout.get().cycle(current, step);
        if let Action::Select(i) = next {
            let l = self.layout.get();
            let page = i / (2 * l.rows);
            if page != l.page {
                self.arrange(page, Screen::Languages);
            }
        }
        self.motion.borrow_mut().hover(self.now(), next);
        self.redraw(hwnd);
    }

    // Keep Windows' native menu for screen readers and the keyboard menu key.
    fn native_menu(&self, hwnd: HWND, pt: POINT) {
        let autostart = startup::enabled();
        unsafe {
            let menu = create_menu(
                autostart.as_ref().ok().copied(),
                self.compact.get(),
                self.theme.get(),
            );
            if menu.is_null() {
                return;
            }
            SetForegroundWindow(hwnd);
            let id = TrackPopupMenu(
                menu,
                TPM_RIGHTBUTTON
                    | TPM_RETURNCMD
                    | TPM_NONOTIFY
                    | TPM_RIGHTALIGN
                    | TPM_WORKAREA
                    | if i18n::rtl() { TPM_LAYOUTRTL } else { 0 },
                pt.x,
                pt.y,
                0,
                hwnd,
                null(),
            );
            DestroyMenu(menu);
            PostMessageW(hwnd, WM_NULL, 0, 0);
            match id {
                MENU_SHOW => self.open(hwnd),
                MENU_REFRESH => self.refresh(hwnd, true),
                MENU_COMPACT => self.action(hwnd, Action::Compact),
                n if (MENU_THEME..MENU_THEME + panel::THEMES.len() as i32).contains(&n) => self
                    .action(
                        hwnd,
                        Action::SetTheme(panel::THEMES[(n - MENU_THEME) as usize]),
                    ),
                MENU_STARTUP => self.action(hwnd, Action::Startup),
                MENU_EXIT => self.action(hwnd, Action::Exit),
                n if n >= MENU_LANGUAGE => {
                    self.action(hwnd, Action::Select((n - MENU_LANGUAGE) as usize))
                }
                _ => {
                    Shell_NotifyIconW(NIM_SETFOCUS, &notification(hwnd));
                }
            }
        }
    }
}

fn xy(lp: LPARAM) -> (i32, i32) {
    (lp as i16 as i32, (lp >> 16) as i16 as i32)
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // The box in run() is installed after creation and kept alive through WM_NCDESTROY.
    unsafe {
        let state = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const State;
        let Some(s) = state.as_ref() else {
            return DefWindowProcW(hwnd, msg, wp, lp);
        };
        match msg {
            OPEN => s.open(hwnd),
            TRAY => match lp as u16 as u32 {
                NIN_SELECT | KEY_SELECT => s.open(hwnd),
                WM_CONTEXTMENU => s.menu(hwnd),
                _ => (),
            },
            READY => {
                if let Ok((sampled_at, mut reading)) = s.replies.try_recv() {
                    if let Some(previous_at) = s.last.replace(Some(sampled_at)) {
                        reading.keep_keyboards(&s.data.borrow(), previous_at, Instant::now());
                    }
                    s.pending.set(false);
                    s.set_reading(hwnd, reading, s.manual.replace(false));
                }
            }
            WM_TIMER if wp == EXPIRE => {
                let mut reading = s.data.borrow().clone();
                reading.expire_keyboards(Instant::now());
                s.set_reading(hwnd, reading, false);
            }
            WM_TIMER if wp == ANIMATE => s.redraw(hwnd),
            WM_TIMER if wp == ROTATE => s.rotate_icon(hwnd),
            WM_TIMER if wp == RETRY_ICON => s.publish_icon(hwnd, true),
            WM_TIMER if wp == POLL || wp == HOTPLUG => {
                if wp == HOTPLUG {
                    KillTimer(hwnd, HOTPLUG);
                }
                s.refresh(hwnd, false);
            }
            WM_DEVICECHANGE if wp as u32 == DBT_DEVNODES_CHANGED => {
                SetTimer(hwnd, HOTPLUG, 1800, None);
                return 1;
            }
            WM_POWERBROADCAST if wp as u32 == PBT_APMRESUMEAUTOMATIC => {
                if s.data.borrow().next_expiry().is_some() {
                    PostMessageW(hwnd, WM_TIMER, EXPIRE, 0);
                }
                SetTimer(hwnd, HOTPLUG, 2500, None);
                return 1;
            }
            WM_ACTIVATE if wp & 0xffff == 0 => s.close(hwnd),
            WM_PAINT => {
                ValidateRect(hwnd, null());
            }
            WM_ERASEBKGND => return 1,
            WM_NCHITTEST => {
                let (x, y) = xy(lp);
                let mut pt = POINT { x, y };
                ScreenToClient(hwnd, &mut pt);
                let l = s.layout.get();
                if s.motion.borrow().closing()
                    || !(l.px(SHADOW)..l.px(SHADOW + l.width)).contains(&pt.x)
                    || !(l.px(SHADOW)..l.px(SHADOW + l.height)).contains(&pt.y)
                {
                    return HTTRANSPARENT as isize;
                }
                return HTCLIENT as isize;
            }
            WM_MOUSEMOVE | WM_MOUSELEAVE => {
                let (x, y) = xy(lp);
                let a = if msg == WM_MOUSELEAVE {
                    Action::None
                } else {
                    s.layout.get().hit(x, y)
                };
                let cursor = if matches!(a, Action::None | Action::Device(_)) {
                    IDC_ARROW
                } else {
                    IDC_HAND
                };
                if msg == WM_MOUSEMOVE {
                    SetCursor(LoadCursorW(null_mut(), cursor));
                }
                let changed = s.motion.borrow_mut().hover(s.now(), a);
                if changed {
                    if msg == WM_MOUSEMOVE {
                        let mut e = TRACKMOUSEEVENT {
                            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        TrackMouseEvent(&mut e);
                    } else {
                        s.pressed.set(Action::None);
                    }
                    s.redraw(hwnd);
                }
            }
            WM_LBUTTONDOWN => {
                let (x, y) = xy(lp);
                s.pressed.set(s.layout.get().hit(x, y));
                s.redraw(hwnd);
            }
            WM_LBUTTONUP => {
                let (x, y) = xy(lp);
                let action = s.layout.get().hit(x, y);
                let original = s.pressed.replace(Action::None);
                s.redraw(hwnd);
                if action == original {
                    s.action(hwnd, action);
                }
            }
            WM_RBUTTONUP => s.menu(hwnd),
            WM_MOUSEWHEEL if s.layout.get().pages > 1 => {
                s.action(
                    hwnd,
                    if (wp >> 16) as i16 > 0 {
                        Action::Prev
                    } else {
                        Action::Next
                    },
                );
            }
            WM_KEYDOWN => match wp as u16 {
                VK_ESCAPE | VK_BACK
                    if matches!(s.layout.get().screen, Screen::Languages | Screen::Themes) =>
                {
                    s.menu(hwnd)
                }
                VK_ESCAPE => s.close(hwnd),
                VK_F5 => s.action(hwnd, Action::Refresh),
                key @ (VK_LEFT | VK_RIGHT) => {
                    let forward = (key == VK_RIGHT) != i18n::rtl();
                    if s.layout.get().screen == Screen::Languages {
                        s.navigate(hwnd, if forward { 1 } else { -1 });
                    } else {
                        s.action(hwnd, if forward { Action::Next } else { Action::Prev });
                    }
                }
                VK_PRIOR => s.action(hwnd, Action::Prev),
                VK_NEXT => s.action(hwnd, Action::Next),
                VK_TAB => s.navigate(
                    hwnd,
                    if GetKeyState(VK_SHIFT as i32) < 0 {
                        -1
                    } else {
                        1
                    },
                ),
                VK_UP => s.navigate(hwnd, -2),
                VK_DOWN => s.navigate(hwnd, 2),
                VK_SPACE | VK_RETURN => {
                    let a = s.motion.borrow().hovered();
                    let default = match s.layout.get().screen {
                        Screen::Menu => Action::Show,
                        Screen::Devices => Action::Refresh,
                        Screen::Languages | Screen::Themes => Action::More,
                    };
                    s.action(
                        hwnd,
                        if matches!(a, Action::None | Action::Device(_)) {
                            default
                        } else {
                            a
                        },
                    );
                }
                VK_APPS => s.native_menu(hwnd, anchor(hwnd)),
                _ => return DefWindowProcW(hwnd, msg, wp, lp),
            },
            WM_SETTINGCHANGE | WM_DISPLAYCHANGE | WM_THEMECHANGED => {
                i18n::refresh_system();
                if s.shown.get() {
                    s.light.set(panel::light_theme(s.theme.get()));
                    s.motion.borrow_mut().animate = motion::animations_enabled();
                    let layout = s.layout.get();
                    s.arrange(layout.page, layout.screen);
                    s.redraw(hwnd);
                }
                s.publish_icon(hwnd, false);
            }
            WM_CLOSE => s.close(hwnd),
            WM_DESTROY => {
                Shell_NotifyIconW(NIM_DELETE, &notification(hwnd));
                PostQuitMessage(0);
            }
            WM_NCDESTROY => {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                return DefWindowProcW(hwnd, msg, wp, lp);
            }
            _ if msg != 0 && msg == s.taskbar_created => s.publish_icon(hwnd, true),
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
    0
}

pub fn run(launch: Launch) -> Result<(), String> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let lock = CreateMutexW(null(), 0, w!(r"Local\ChargeTray.PeripheralStatus.v1"));
        if lock.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let other = FindWindowW(CLASS, null());
            if launch != Launch::SignIn && !other.is_null() {
                PostMessageW(other, OPEN, 0, 0);
            }
            CloseHandle(lock);
            return Ok(());
        }
        match startup::prepare_launch() {
            Ok(Some(exe)) => {
                CloseHandle(lock);
                return launch_installed(exe, launch);
            }
            Ok(None) => (),
            Err(message) => show_error(&message),
        }
        let instance = GetModuleHandleW(null());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: instance,
            lpszClassName: CLASS,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED,
            CLASS,
            w!("ChargeTray"),
            WS_POPUP,
            0,
            0,
            1,
            1,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let state = Box::new(State::new(hwnd)?);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, (&*state) as *const State as isize);
        state.publish_icon(hwnd, true);
        SetTimer(hwnd, POLL, PERIOD_MS, None);
        state.refresh(hwnd, false);
        if launch == Launch::Show {
            state.open(hwnd);
        }
        let mut msg = MSG::default();
        loop {
            match GetMessageW(&mut msg, null_mut(), 0, 0) {
                -1 => return Err(std::io::Error::last_os_error().to_string()),
                0 => break,
                _ => {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
        CloseHandle(lock);
        if let Some(exe) = state.restart.take() {
            return launch_installed(exe, Launch::SignIn);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn native_menu_lists_languages_with_the_default_checked() {
        unsafe {
            let menu = create_menu(Some(false), false, ThemeMode::System);
            let options = GetSubMenu(menu, 6);
            assert!(!options.is_null());
            assert_eq!(GetMenuItemCount(options) as usize, i18n::ALL.len() + 1);
            for i in 0..=i18n::ALL.len() {
                let state = GetMenuState(options, MENU_LANGUAGE as u32 + i as u32, MF_BYCOMMAND);
                assert_ne!(state, u32::MAX);
                assert_eq!(state & MF_CHECKED != 0, i == i18n::choice());
            }
            DestroyMenu(menu);
        }
    }
    #[test]
    fn native_menu_checks_the_selected_view_and_only_one_theme() {
        for mode in panel::THEMES {
            for compact in [false, true] {
                unsafe {
                    let menu = create_menu(None, compact, mode);
                    let flags = GetMenuState(menu, MENU_COMPACT as u32, MF_BYCOMMAND);
                    assert_ne!(flags, u32::MAX);
                    assert_eq!(flags & MF_CHECKED != 0, compact);
                    let options = GetSubMenu(menu, 5);
                    assert!(!options.is_null());
                    assert_eq!(GetMenuItemCount(options) as usize, panel::THEMES.len());
                    for (i, &item) in panel::THEMES.iter().enumerate() {
                        let flags =
                            GetMenuState(options, MENU_THEME as u32 + i as u32, MF_BYCOMMAND);
                        assert_ne!(flags, u32::MAX);
                        assert_eq!(flags & MF_CHECKED != 0, item == mode);
                    }
                    DestroyMenu(menu);
                }
            }
        }
    }
    #[test]
    fn menu_checkmark_matches_startup_setting() {
        for enabled in [false, true, false] {
            let menu = create_menu(Some(enabled), false, ThemeMode::System);
            assert!(!menu.is_null());
            unsafe {
                let flags = GetMenuState(menu, MENU_STARTUP as u32, MF_BYCOMMAND);
                DestroyMenu(menu);
                assert_ne!(flags, u32::MAX);
                assert_eq!(flags & MF_CHECKED != 0, enabled);
            }
        }
    }
    #[test]
    fn tip_is_terminated_and_never_splits_utf16() {
        for len in 0..=135 {
            let s = format!("{}🔋{}", "А".repeat(len), "z".repeat(4));
            let t = tip(&s);
            let end = t.iter().position(|u| *u == 0).unwrap();
            let text = String::from_utf16(&t[..end]).unwrap();
            if s.encode_utf16().count() > 127 {
                assert!(text.ends_with('…'));
            } else {
                assert_eq!(s, text);
            }
        }
    }
}
