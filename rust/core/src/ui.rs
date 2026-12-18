//! Wording, colours and places the windows share; no drawing.

use std::cmp::Reverse;

use crate::sessions::{duration, permission_subject, project, rank};
use crate::state::Session;
use crate::transitions::{Event, EventKind};
use crate::usage::Window;

/// Colours as 0xAARRGGBB.
pub const BRAND: u32 = 0xFFD9_7757;
pub const AMBER: u32 = 0xFFF2_BA2E;
pub const BLUE: u32 = 0xFF5B_A4E6;
pub const GREY: u32 = 0xFFC0_C0C0;
pub const IDLE: u32 = 0x80FF_FFFF;

const USAGE_BAR_HEIGHT: f64 = 18.0; // matches the icon
const USAGE_WARN_PERCENT: f64 = 80.0;
const MAX_DOTS: usize = 5;
const DOT_SIZE: f64 = 6.0;

/// A usage limit in words. `local`: the weekday and short time of a unix time, in the user's
/// time zone and language; None for a time it can't express, and then there is no text either.
pub fn describe(
    window: Option<Window>,
    with_day: bool,
    local: impl Fn(i64) -> Option<(String, String)>,
) -> Option<String> {
    let Some(w) = window else {
        return Some("no data".into());
    };
    let used = format!("{}% used", w.percent.round_ties_even());
    if w.resets_at <= 0.0 {
        return Some(used);
    }
    let (day, time) = local(w.resets_at as i64)?;
    Some(if with_day {
        format!("{used} · resets {day} {time}")
    } else {
        format!("{used} · resets {time}")
    })
}

/// Height and colour of a usage bar.
pub fn bar(window: Option<Window>) -> (f64, u32) {
    let percent = window.map_or(0.0, |w| w.percent);
    let height = (USAGE_BAR_HEIGHT * percent / 100.0).round_ties_even();
    (
        // A sliver stays visible.
        if percent > 0.0 { height.max(2.0) } else { 0.0 },
        if percent >= USAGE_WARN_PERCENT {
            BRAND
        } else {
            GREY
        },
    )
}

pub fn dot_color(state: &str) -> u32 {
    match state {
        "thinking" | "tool" => BRAND,
        "permission" => AMBER,
        "background" => BLUE,
        _ => IDLE,
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Dot {
    pub id: String,
    pub color: u32,
    pub size: f64,
    pub ring: bool,
}

/// One dot per session, from two sessions up.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Dots {
    pub dots: Vec<Dot>,
    /// Sessions without a dot, shown as "+N".
    pub hidden: usize,
    /// Any session is working, shown or not: the panel's dots pulse with the pill's.
    pub pulsing: bool,
}

pub fn dots(sessions: &[Session], focus: &str, hover: Option<&str>) -> Dots {
    if sessions.len() < 2 {
        return Dots::default();
    }
    // With more sessions than dots, the ones that most need attention, in their usual order.
    let mut shown: Vec<usize> = (0..sessions.len()).collect();
    if sessions.len() > MAX_DOTS {
        shown.sort_by_key(|&i| Reverse(rank(&sessions[i].state)));
        shown.truncate(MAX_DOTS - 1);
        shown.sort_unstable();
    }
    let dot = |i: &usize| {
        let s = &sessions[*i];
        let hovered = hover == Some(s.id.as_str());
        Dot {
            id: s.id.clone(),
            color: dot_color(&s.state),
            size: if hovered { DOT_SIZE + 2.0 } else { DOT_SIZE },
            ring: hovered || s.id == focus,
        }
    };
    Dots {
        dots: shown.iter().map(dot).collect(),
        hidden: sessions.len() - shown.len(),
        pulsing: sessions.iter().any(|s| dot_color(&s.state) == BRAND),
    }
}

/// The second line of a notification.
pub fn toast_detail(event: &Event) -> String {
    let s = &event.session;
    let detail = match event.kind {
        EventKind::PermissionRequested if s.detail.is_empty() => "Needs your permission".into(),
        EventKind::PermissionRequested => {
            format!("Needs permission · {}", permission_subject(&s.detail))
        }
        _ => format!("Finished · {}", duration(s.last_turn_seconds)),
    };
    // Last, so a long project name is cut before what happened.
    match project(s) {
        "" => detail,
        project => format!("{detail} · {project}"),
    }
}

pub const MAX_TOASTS: usize = 3;
const TOAST_GAP: f64 = 6.0;
/// Narrowest a notification gets, e.g. before the pill has been measured.
const TOAST_MIN_WIDTH: f64 = 220.0;

/// Left, top and width of `count` notifications of one height, newest first: above the pill, as
/// wide as it and aligned with it. All in device-independent pixels.
pub fn place_toasts(
    pill_left: f64,
    pill_width: f64,
    pill_top: f64,
    count: usize,
    height: f64,
) -> Vec<(f64, f64, f64)> {
    let width = pill_width.max(TOAST_MIN_WIDTH);
    let left = pill_left + pill_width - width; // right edges line up even when clamped
    let tops = toast_tops(pill_top, &vec![height; count]);
    tops.into_iter().map(|top| (left, top, width)).collect()
}

/// Top edges for notifications of these heights, newest first, stacked upwards from `anchor`.
pub fn toast_tops(anchor: f64, heights: &[f64]) -> Vec<f64> {
    let mut bottom = anchor - TOAST_GAP;
    let top = |height: &f64| {
        let top = bottom - height;
        bottom = top - TOAST_GAP;
        top
    };
    heights.iter().map(top).collect()
}
