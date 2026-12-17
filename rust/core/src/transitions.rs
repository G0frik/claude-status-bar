//! Successive polls turned into events, and what becomes a notification.

use std::collections::{HashMap, HashSet};

use crate::settings::Settings;
use crate::state::Session;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    PermissionRequested,
    /// Approved, denied, or moved on.
    PermissionResolved,
    /// A turn of any length ended; see [`should_show`].
    Finished,
    Ended,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub kind: EventKind,
    pub session: Session,
}

/// A session seen for the first time produces no event, so starting the widget never fires a
/// burst of stale notifications.
#[derive(Default)]
pub struct Transitions {
    // A .NET dictionary lists its entries by slot and fills the slot freed last first. Ended
    // events come in that order, so it is kept here.
    slots: Vec<Option<Session>>,
    free: Vec<usize>,
    by_id: HashMap<String, usize>,
}

impl Transitions {
    pub fn update(&mut self, sessions: &[Session]) -> Vec<Event> {
        let mut events = Vec::new();
        for s in sessions {
            let slot = self.slot(&s.id);
            let Some(previous) = self.slots[slot].replace(s.clone()) else {
                continue;
            };
            if previous.state == s.state {
                continue;
            }
            let kinds = [
                (
                    previous.state == "permission",
                    EventKind::PermissionResolved,
                ),
                (s.state == "permission", EventKind::PermissionRequested),
                (s.state == "done", EventKind::Finished),
            ];
            for (_, kind) in kinds.into_iter().filter(|(happened, _)| *happened) {
                let session = s.clone();
                events.push(Event { kind, session });
            }
        }

        // Compared with the list's length, as the original does: a repeated id can delay an end.
        if self.by_id.len() > sessions.len() {
            let live: HashSet<&str> = sessions.iter().map(|s| s.id.as_str()).collect();
            for (slot, entry) in self.slots.iter_mut().enumerate() {
                if let Some(session) = entry.take_if(|s| !live.contains(s.id.as_str())) {
                    self.by_id.remove(&session.id);
                    self.free.push(slot);
                    let kind = EventKind::Ended;
                    events.push(Event { kind, session });
                }
            }
        }
        events
    }

    fn slot(&mut self, id: &str) -> usize {
        if let Some(&slot) = self.by_id.get(id) {
            return slot;
        }
        let slot = self.free.pop().unwrap_or_else(|| {
            self.slots.push(None);
            self.slots.len() - 1
        });
        self.by_id.insert(id.to_owned(), slot);
        slot
    }
}

/// Turns shorter than this finish quietly: you were most likely still watching.
pub const FINISHED_MIN_SECONDS: f64 = 20.0;

/// `busy`: Windows reports a fullscreen app, presentation mode or quiet hours.
/// `looking`: the session's window is the foreground window.
pub fn should_show(event: &Event, settings: &Settings, busy: bool, looking: bool) -> bool {
    if !settings.show_notifications || busy || looking {
        return false;
    }
    match event.kind {
        EventKind::PermissionRequested => settings.notify_permission,
        EventKind::Finished => {
            settings.notify_finished && event.session.last_turn_seconds >= FINISHED_MIN_SECONDS
        }
        _ => false,
    }
}

/// Events that take an existing notification for the session away.
pub fn dismisses(kind: EventKind) -> bool {
    matches!(kind, EventKind::PermissionResolved | EventKind::Ended)
}
