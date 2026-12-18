//! Decisions of the widget that need no Windows: where it goes, which monitors it is on, which
//! verb it shows, when it quits.

use status_core::verbs;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Monitor {
    pub device: String,
    pub primary: bool,
    pub full: Rect,
    /// Without the taskbar.
    pub work: Rect,
    pub scale: f32,
}

/// Right edge, top and height, in pixels, of the widget in the monitor's horizontal taskbar; None
/// when it has none.
pub fn dock(monitor: &Monitor, tray_left: impl Fn() -> Option<i32>) -> Option<(i32, i32, i32)> {
    let (full, work) = (monitor.full, monitor.work);
    let (top, height) = if work.bottom < full.bottom {
        (work.bottom, full.bottom - work.bottom)
    } else if work.top > full.top {
        (full.top, work.top - full.top)
    } else {
        return None;
    };
    let px = |dip: f32| (dip * monitor.scale).round() as i32;
    let right = if !monitor.primary {
        full.right - px(120.0)
    } else if let Some(left) = tray_left() {
        left - px(8.0)
    } else {
        full.right - px(220.0)
    };
    Some((right, top, height))
}

/// The monitor a window belongs on now: its own, or the primary one while its own is missing.
pub fn monitor_of<'a>(monitors: &'a [Monitor], device: &str) -> Option<&'a Monitor> {
    let own = monitors.iter().find(|m| m.device == device);
    own.or_else(|| monitors.iter().find(|m| m.primary))
        .or(monitors.first())
}

/// The monitors setting: device names, the primary monitor when there are none.
pub type Saved = Option<Vec<Option<String>>>;

pub fn is_chosen(saved: &Saved, monitor: &Monitor) -> bool {
    match saved.as_deref() {
        None | Some([]) => monitor.primary,
        Some(devices) => devices.iter().flatten().any(|d| *d == monitor.device),
    }
}

/// The devices to show the widget on: the saved ones that are connected, else the primary one.
pub fn chosen(saved: &Saved, monitors: &[Monitor]) -> Vec<String> {
    let of = |keep: &dyn Fn(&Monitor) -> bool| -> Vec<String> {
        let kept = monitors.iter().filter(|m| keep(m));
        kept.map(|m| m.device.clone()).collect()
    };
    let mut devices = of(&|m| is_chosen(saved, m));
    if devices.is_empty() {
        devices = of(&|m| m.primary);
    }
    if devices.is_empty() {
        devices.extend(monitors.first().map(|m| m.device.clone()));
    }
    devices
}

/// The saved list after a click on one monitor in the menu. Never empty while there is a primary.
pub fn toggle(saved: &Saved, monitors: &[Monitor], clicked: &Monitor) -> Saved {
    let primary = || {
        let primary = monitors.iter().find(|m| m.primary);
        primary.map(|m| Some(m.device.clone()))
    };
    let start = match saved.as_deref() {
        None | Some([]) => primary().into_iter().collect(),
        Some(devices) => devices.to_vec(),
    };
    let mut set: Vec<Option<String>> = Vec::new();
    for device in start {
        if !set.contains(&device) {
            set.push(device);
        }
    }
    let device = Some(clicked.device.clone());
    if is_chosen(saved, clicked) {
        set.retain(|d| *d != device);
    } else {
        set.push(device);
    }
    if set.is_empty() {
        set.extend(primary());
    }
    Some(set)
}

/// The verb shown while a session thinks: another one every 4 seconds.
#[derive(Default)]
pub struct Verb {
    index: Option<usize>,
    since: Option<f64>,
}

impl Verb {
    /// `ticks`: the clock in 100 ns steps, for the choice.
    pub fn label(&mut self, now: f64, ticks: u64) -> String {
        if self.since.is_none_or(|since| now - since >= 4.0) {
            self.since = Some(now);
            let count = verbs::ALL.len();
            let step = 8 + (ticks % (count as u64 - 1)) as usize;
            let from = self.index.unwrap_or(count - 1); // the original starts at -1
            let next = (from + step) % count;
            self.index = Some(if Some(next) == self.index {
                (next + 1) % count
            } else {
                next
            });
        }
        format!("{}…", verbs::ALL[self.index.unwrap_or(0)])
    }

    /// Choose another one the next time.
    pub fn reset(&mut self) {
        self.since = None;
    }
}

/// When the widget quits by itself: 30 seconds after the last session went away, if there was one.
/// Times are seconds since launch.
#[derive(Default)]
pub struct Lifecycle {
    saw_session: bool,
    idle_since: Option<f64>,
}

impl Lifecycle {
    pub fn is_over(&mut self, now: f64, sessions: impl FnOnce() -> usize) -> bool {
        if now < 8.0 {
            return false;
        }
        if sessions() > 0 {
            self.saw_session = true;
            self.idle_since = None;
            return false;
        }
        self.saw_session && now - *self.idle_since.get_or_insert(now) >= 30.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(device: &str, primary: bool, scale: f32) -> Monitor {
        let full = Rect {
            right: 1920,
            bottom: 1080,
            ..Rect::default()
        };
        let taskbar = (40.0 * scale) as i32;
        Monitor {
            device: device.into(),
            primary,
            full,
            work: Rect {
                bottom: 1080 - taskbar,
                ..full
            },
            scale,
        }
    }

    #[test]
    fn docks_before_the_tray() {
        let m = monitor("a", true, 1.0);
        assert_eq!(dock(&m, || Some(1700)), Some((1692, 1040, 40)));
        assert_eq!(dock(&m, || None), Some((1700, 1040, 40)));
        let m = monitor("a", true, 1.5);
        assert_eq!(dock(&m, || Some(1700)), Some((1688, 1020, 60)));
        let m = monitor("b", false, 1.0);
        assert_eq!(dock(&m, || unreachable!()), Some((1800, 1040, 40)));
    }

    #[test]
    fn docks_only_in_a_horizontal_taskbar() {
        let mut m = monitor("a", true, 1.0);
        m.work = m.full;
        m.work.top = 40;
        assert_eq!(dock(&m, || Some(1700)), Some((1692, 0, 40)));
        m.work = m.full;
        m.work.left = 60;
        assert_eq!(dock(&m, || Some(1700)), None);
    }

    #[test]
    fn a_missing_monitor_falls_back_to_the_primary_one() {
        let all = [monitor("a", false, 1.0), monitor("b", true, 1.0)];
        assert_eq!(monitor_of(&all, "a").unwrap().device, "a");
        assert_eq!(monitor_of(&all, "gone").unwrap().device, "b");
        assert_eq!(monitor_of(&all[..1], "gone").unwrap().device, "a");
        assert!(monitor_of(&[], "a").is_none());
        assert_eq!(chosen(&Some(vec![Some("gone".into())]), &all), ["b"]);
        assert_eq!(chosen(&None, &all), ["b"]);
        assert_eq!(chosen(&Some(vec![Some("a".into())]), &all), ["a"]);
    }

    #[test]
    fn toggling_never_leaves_no_monitor() {
        let all = [monitor("a", true, 1.0), monitor("b", false, 1.0)];
        let list = |names: &[&str]| -> Saved {
            Some(names.iter().map(|n| Some((*n).to_owned())).collect())
        };
        let empty = list(&[]);
        assert!(is_chosen(&empty, &all[0]) && !is_chosen(&empty, &all[1]));
        assert_eq!(toggle(&empty, &all, &all[1]), list(&["a", "b"]));
        assert_eq!(toggle(&empty, &all, &all[0]), list(&["a"]));
        assert_eq!(toggle(&list(&["a", "b"]), &all, &all[0]), list(&["b"]));
        assert_eq!(toggle(&list(&["b"]), &all, &all[1]), list(&["a"]));
    }

    #[test]
    fn verbs_change_every_four_seconds() {
        let mut verb = Verb::default();
        let first = verb.label(100.0, 0);
        assert_eq!(first, format!("{}…", verbs::ALL[7])); // as the C# version from a fresh start
        assert_eq!(verb.label(103.0, 5), first);
        let mut last = first;
        for i in 1..2000_u64 {
            let next = verb.label(100.0 + 4.0 * i as f64, i * 7919);
            assert_ne!(next, last);
            last = next;
        }
        verb.reset();
        assert_ne!(verb.label(0.0, 3), last);
    }

    #[test]
    fn quits_30_seconds_after_the_last_session() {
        let mut life = Lifecycle::default();
        assert!(!life.is_over(7.0, || unreachable!()));
        assert!(!life.is_over(100.0, || 0)); // never saw a session
        assert!(!life.is_over(200.0, || 0));
        assert!(!life.is_over(201.0, || 1));
        assert!(!life.is_over(202.0, || 0));
        assert!(!life.is_over(220.0, || 1)); // back again: starts over
        assert!(!life.is_over(230.0, || 0));
        assert!(!life.is_over(259.0, || 0));
        assert!(life.is_over(260.0, || 0));
    }
}
