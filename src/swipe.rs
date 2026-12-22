//! Two-finger swipes on the list of tables, which uncover a row's buttons.
//!
//! `rune_kit::SwipeRow` hears only touchscreens, so this feeds trackpad scrolls to the same state
//! machine. A swipe only uncovers: deleting can't be undone, so it always takes a press.

use rune::{GesturePhase, Tx, WheelEvent};
use rune_kit::{SwipeConfig, SwipeEvent, SwipeRowBounds, SwipeState};

use crate::app::App;

pub const BUTTON_W: f32 = 48.0;
/// The round button centered in each of those widths, as in Notes.
pub const CIRCLE: f32 = 34.0;
pub const BUTTONS: usize = 2;
/// Seconds without movement that end a swipe where the platform doesn't say when fingers lift.
const IDLE: f64 = 0.12;

pub struct Swipe {
    state: SwipeState<String>,
    dx: f32,
    /// When the last movement came, on the events' clock.
    at: f64,
    /// The platform reports when fingers land and lift, as macOS does and browsers don't.
    phased: bool,
    /// When a swipe with no such report counts as over, on the window's clock.
    due: Option<f64>,
}

impl Default for Swipe {
    fn default() -> Self {
        let config = SwipeConfig::default()
            .action_width(BUTTON_W)
            .trailing_full_swipe(false)
            .overswipe_limit(24.0);
        Self {
            state: SwipeState::with_config(config),
            dx: 0.0,
            at: 0.0,
            phased: false,
            due: None,
        }
    }
}

impl Swipe {
    /// How far a row is drawn from its place: negative to the left.
    pub fn offset(&self, id: &str) -> f32 {
        self.state.offset_for(&id.to_string())
    }

    pub fn is_open(&self, id: &str) -> bool {
        self.state.is_open(&id.to_string())
    }

    pub fn close(&mut self) {
        self.due = None;
        drop(self.state.close());
    }

    fn bounds(&self, width: f32) -> SwipeRowBounds {
        SwipeRowBounds::new(width, 0, BUTTONS, self.state.config())
    }

    fn release(&mut self, id: String, width: f32, now: f64) {
        self.due = None;
        drop(self.state.step(SwipeEvent::DragEnd {
            id,
            logical_dx: self.dx,
            bounds: self.bounds(width),
            now,
        }));
    }

    /// A scroll over the row `id`. Returns whether it was a swipe rather than the list scrolling.
    pub fn wheel(&mut self, id: &str, width: f32, ev: WheelEvent, tx: &mut Tx) -> bool {
        let sideways = ev.dx.abs() > ev.dy.abs();
        // The row settles when the fingers lift, so what the system adds afterwards moves nothing.
        if ev.momentum || !ev.precise {
            return ev.momentum && sideways;
        }
        if ev.phase == GesturePhase::Began {
            self.phased = true;
        }
        let id = id.to_string();
        let dragging = self.state.is_dragging(&id);
        let now = ev.time.unwrap_or_else(|| tx.clock());
        if ev.phase == GesturePhase::Ended {
            self.phased = false;
            if dragging && ev.cancelled {
                drop(self.state.step(SwipeEvent::DragCancel { id }));
            } else if dragging {
                self.release(id, width, now);
            }
            return dragging;
        }
        if !dragging {
            if !sideways {
                if ev.dy != 0.0 {
                    self.close();
                }
                return false;
            }
            self.dx = 0.0;
            let (id, bounds) = (id.clone(), self.bounds(width));
            drop(self.state.step(SwipeEvent::DragStart { id, bounds, now }));
        }
        self.dx += ev.dx;
        self.at = now;
        drop(self.state.step(SwipeEvent::DragMove {
            id,
            logical_dx: self.dx,
            bounds: self.bounds(width),
            now,
        }));
        self.due = (!self.phased).then(|| tx.clock() + IDLE);
        if let Some(due) = self.due {
            tx.wake_at(due);
        }
        true
    }

    /// Ends a swipe that went quiet. Returns whether it did.
    fn poll(&mut self, width: f32, clock: f64, tx: &mut Tx) -> bool {
        match self.due {
            Some(due) if clock >= due => {
                let rune_kit::SwipePhase::Dragging { id, .. } = self.state.phase() else {
                    self.due = None;
                    return false;
                };
                self.release(id.clone(), width, self.at + 1.0);
                true
            }
            Some(due) => {
                tx.wake_at(due);
                false
            }
            None => false,
        }
    }
}

impl App {
    pub fn poll_swipe(&mut self, clock: f64, tx: &mut Tx) -> bool {
        self.swipe.poll(crate::ui::ENTRY_W, clock, tx)
    }
}
