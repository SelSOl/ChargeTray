//! Time-based transitions. A stopped timeline never requests another timer tick.
use crate::{Reading, panel::Action};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW,
};

pub fn animations_enabled() -> bool {
    let mut value = 1i32;
    unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            (&mut value as *mut i32).cast(),
            0,
        );
    }
    value != 0
}

fn ease(t: f32) -> f32 {
    1. - (1. - t.clamp(0., 1.)).powi(3)
}
fn elapsed(now: u64, start: u64) -> f32 {
    now.saturating_sub(start) as f32
}

#[derive(Default)]
pub struct Motion {
    pub animate: bool,
    opened: u64,
    closing: Option<(u64, f32)>,
    hovered: Action,
    previous: Action,
    hover_start: u64,
    gauge_start: u64,
    from: Vec<Option<u8>>,
    refresh_start: u64,
    completed: Option<u64>,
    switched: Option<u64>,
}

impl Motion {
    pub fn open(&mut self, now: u64, animate: bool) {
        *self = Self {
            animate,
            opened: now,
            gauge_start: now,
            refresh_start: now,
            ..Self::default()
        };
    }
    pub fn page(&mut self, now: u64) {
        self.from.clear();
        self.gauge_start = now;
    }
    pub fn close(&mut self, now: u64) {
        if self.closing.is_none() {
            self.closing = Some((now, self.opacity(now)));
        }
    }
    pub fn closing(&self) -> bool {
        self.closing.is_some()
    }
    pub fn opacity(&self, now: u64) -> f32 {
        if let Some((start, alpha)) = self.closing {
            if !self.animate {
                return 0.;
            }
            return alpha * (1. - (elapsed(now, start) / 125.).powi(2)).max(0.);
        }
        if self.animate {
            0.06 + 0.94 * ease(elapsed(now, self.opened) / 215.)
        } else {
            1.
        }
    }
    pub fn hover(&mut self, now: u64, action: Action) -> bool {
        if action == self.hovered {
            return false;
        }
        self.previous = self.hovered;
        self.hovered = action;
        self.hover_start = now;
        true
    }
    pub fn hovered(&self) -> Action {
        self.hovered
    }
    pub fn highlight(&self, now: u64, a: Action) -> f32 {
        let t = if self.animate {
            ease(elapsed(now, self.hover_start) / 150.)
        } else {
            1.
        };
        if a == self.hovered {
            t
        } else if a == self.previous {
            1. - t
        } else {
            0.
        }
    }
    pub fn refresh(&mut self, now: u64) {
        self.refresh_start = now;
        self.completed = None;
    }
    pub fn complete(&mut self, now: u64, old: &Reading, new: &Reading, manual: bool) {
        if manual && new.errors.is_empty() {
            self.completed = Some(now);
        }
        if old.devices.len() == new.devices.len()
            && old
                .devices
                .iter()
                .zip(&new.devices)
                .all(|(a, b)| a.id == b.id && a.level == b.level)
        {
            return;
        }
        self.gauge_start = now;
        self.from = new
            .devices
            .iter()
            .map(|d| {
                old.devices
                    .iter()
                    .find(|a| a.id == d.id)
                    .and_then(|a| a.level.percent())
            })
            .collect();
    }
    pub fn gauge(&self, now: u64, idx: usize, row: usize, value: u8) -> f32 {
        let target = value as f32 / 100.;
        if !self.animate {
            return target;
        }
        let start = self.from.get(idx).copied().flatten().unwrap_or(0) as f32 / 100.;
        // All rows, including long compact lists, must settle before the timer stops.
        let t = (elapsed(now, self.gauge_start) - 55. - 65. * row.min(5) as f32) / 630.;
        let t = t.clamp(0., 1.);
        start + (target - start) * (1. - (1. - t).powi(3) * (1. + 3. * t))
    }
    pub fn shift(&self, now: u64, row: usize) -> f32 {
        if !self.animate {
            return 0.;
        }
        8. * (1. - ease((elapsed(now, self.opened) - 38. * row.min(5) as f32) / 320.))
    }
    pub fn spin(&self, now: u64) -> f32 {
        if !self.animate {
            return 0.;
        }
        (now.saturating_sub(self.refresh_start) % 900) as f32 / 900. * std::f32::consts::TAU
    }
    pub fn success(&self, now: u64) -> bool {
        self.animate
            && self
                .completed
                .is_some_and(|start| elapsed(now, start) < 1050.)
    }
    pub fn switched(&mut self, now: u64) {
        self.switched = Some(now);
    }
    pub fn switch(&self, now: u64, on: bool) -> f32 {
        let t = self
            .switched
            .filter(|_| self.animate)
            .map_or(1., |start| ease(elapsed(now, start) / 205.));
        if on { t } else { 1. - t }
    }
    pub fn active(&self, now: u64, menu: bool, pending: bool) -> bool {
        if !self.animate {
            return false;
        }
        if self.closing() {
            return self.opacity(now) > 0.;
        }
        elapsed(now, self.opened) < 240.
            || elapsed(now, self.hover_start) < 165.
            || self.switched.is_some_and(|s| elapsed(now, s) < 220.)
            || (!menu && (pending || elapsed(now, self.gauge_start) < 1040. || self.success(now)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timing_is_bounded_and_stops() {
        let mut m = Motion::default();
        m.open(10, true);
        let mut last = 0.;
        for ms in 10..1200 {
            let v = m.gauge(ms, 0, 0, 72);
            assert!(v + 0.00001 >= last && v <= 0.72001);
            last = v;
        }
        assert!((last - 0.72).abs() < 0.00001);
        assert!(!m.active(1250, false, false));
        assert_eq!(m.gauge(1050, 11, 11, 80), 0.8);
        assert_eq!(m.shift(1050, 11), 0.);
        m.close(1300);
        assert_eq!(m.opacity(1500), 0.);
        assert!(!m.active(1500, false, true));
    }
    #[test]
    fn refresh_tracks_the_device_when_the_order_changes() {
        let device = |name: &str, value| crate::Device {
            id: crate::DeviceId::Hid(name.as_bytes().to_vec()),
            last_seen: None,
            name: name.into(),
            kind: None,
            level: crate::Level::Percent(value),
            link: crate::Link::Radio,
            charging: false,
        };
        let initial = Reading {
            devices: vec![device("Keyboard", 52), device("Mouse", 21)],
            ..Reading::default()
        };
        let updated = Reading {
            devices: vec![device("Mouse", 20), device("Keyboard", 54)],
            ..Reading::default()
        };
        let mut m = Motion::default();
        m.open(0, true);
        m.refresh(1500);
        m.complete(1900, &initial, &updated, true);
        assert_eq!(m.gauge(1900, 0, 0, 20), 0.21);
        assert_eq!(m.gauge(1900, 1, 1, 54), 0.52);
        assert!(m.success(2450));
        assert!((m.gauge(3100, 0, 0, 20) - 0.20).abs() < 0.00001);
        assert!(!m.active(3100, false, false));
    }
    #[test]
    fn reduced_motion_uses_final_values_immediately() {
        let mut m = Motion::default();
        m.open(50, false);
        assert_eq!(m.opacity(50), 1.);
        assert_eq!(m.gauge(50, 2, 2, 37), 0.37);
        assert!(!m.active(50, false, true));
        m.close(51);
        assert_eq!(m.opacity(51), 0.);
    }
}
