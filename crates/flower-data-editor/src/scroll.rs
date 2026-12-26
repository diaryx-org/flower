//! The panes' scrolling: by the wheel, a trackpad, or a finger, which pull a
//! pane past either end as a phone's list is pulled, and leave it moving as
//! they let go (`unit::scroll`). The cursor stays where it is, as a settings
//! window's does.

use dioxus::prelude::*;
use flower_data::Backend;
use unit::scroll::{Glide, Hand, Tracker, Wheel, Wheeled};

use crate::editor::{Editor, set};

/// A finger that moves further than this, in CSS pixels, scrolls its pane:
/// short of it, it is a tap on a row.
const SLOP: f64 = 8.0;

/// What is moving the panes.
#[derive(Default)]
pub(crate) struct Motion {
    wheel: Wheel,
    finger: Option<Finger>,
    /// The pane moving by itself, and how.
    glide: Option<(usize, Glide)>,
}

/// A finger on a pane: where it came down, and the pane's offset then.
struct Finger {
    slot: usize,
    y: f64,
    from: f64,
    scrolling: bool,
    tracker: Tracker,
}

impl<B: Backend + 'static> Editor<B> {
    /// Pane `slot`'s offset, and the furthest it scrolls.
    fn scrolled(&self, slot: usize) -> Option<(f64, f64)> {
        let height = self.geometry().pane_height;
        let scroll = self.st.scroll.borrow();
        let s = scroll.get(slot)?;
        Some((s.offset, (s.content - height).max(0.0)))
    }

    /// Scroll pane `slot` to `offset`, past its ends or not.
    fn scroll_to(&self, slot: usize, offset: f64) {
        if let Some(s) = self.st.scroll.borrow_mut().get_mut(slot) {
            s.offset = offset;
        }
        let n = *self.sig.tick.peek();
        set(self.sig.tick, n.wrapping_add(1));
    }

    /// The wheel or the trackpad over pane `slot`, in CSS pixels, a positive
    /// delta toward the top.
    pub fn wheel(&self, slot: usize, hand: Hand, dy: f64) {
        let Some((at, max)) = self.scrolled(slot) else {
            return;
        };
        let height = self.geometry().pane_height;
        let now = unit::scroll::now();
        let turned = self
            .st
            .motion
            .borrow_mut()
            .wheel
            .turn(hand, -dy, at, (0.0, max), height, now);
        match turned {
            Wheeled::Stay => {}
            Wheeled::To(y) => {
                self.st.motion.borrow_mut().glide = None;
                if y != at {
                    self.scroll_to(slot, y);
                }
            }
            Wheeled::Go(vel) => self.carry_on(slot, vel),
        }
    }

    /// A finger came down on pane `slot`, `y` down the window: it holds the
    /// pane where it is.
    pub(crate) fn finger_down(&self, slot: usize, y: f64) {
        let Some((from, _)) = self.scrolled(slot) else {
            return;
        };
        let mut tracker = Tracker::default();
        tracker.push(unit::scroll::now(), y);
        let mut motion = self.st.motion.borrow_mut();
        motion.glide = None;
        motion.finger = Some(Finger {
            slot,
            y,
            from,
            scrolling: false,
            tracker,
        });
    }

    /// The finger is `y` down the window now. Once it has gone far enough to
    /// be no tap, the pane follows it.
    pub(crate) fn finger_moved(&self, y: f64) {
        let (slot, raw) = {
            let mut motion = self.st.motion.borrow_mut();
            let Some(f) = motion.finger.as_mut() else {
                return;
            };
            f.tracker.push(unit::scroll::now(), y);
            f.scrolling |= (y - f.y).abs() > SLOP;
            if !f.scrolling {
                return;
            }
            (f.slot, f.from - (y - f.y))
        };
        set_if(self.sig.dragging, true);
        if let Some((_, max)) = self.scrolled(slot) {
            let height = self.geometry().pane_height;
            self.scroll_to(slot, unit::scroll::rubber(raw, 0.0, max, height));
        }
    }

    /// The finger lifted, or was taken away: the pane goes on at its speed,
    /// or back from past an end.
    pub(crate) fn finger_up(&self) {
        let Some(f) = self.st.motion.borrow_mut().finger.take() else {
            return;
        };
        set_if(self.sig.dragging, false);
        if let Some((at, max)) = self.scrolled(f.slot)
            && (f.scrolling || at < 0.0 || at > max)
        {
            self.carry_on(f.slot, -f.tracker.velocity(unit::scroll::now()));
        }
    }

    /// Pane `slot` moves on by itself, at `vel` CSS pixels a millisecond
    /// down.
    fn carry_on(&self, slot: usize, vel: f64) {
        let Some((pos, max)) = self.scrolled(slot) else {
            return;
        };
        let glide = Glide {
            pos,
            vel,
            min: 0.0,
            max,
        };
        self.st.motion.borrow_mut().glide = Some((slot, glide));
        let ed = self.clone();
        unit::scroll::frames(self.st.unit, self.sig.gliding, move |dt| {
            let Some((slot, mut glide)) = ed.st.motion.borrow_mut().glide.take() else {
                return false;
            };
            let Some((_, max)) = ed.scrolled(slot) else {
                return false;
            };
            glide.max = max;
            let moving = glide.step(dt);
            ed.scroll_to(slot, glide.pos);
            if moving {
                ed.st.motion.borrow_mut().glide = Some((slot, glide));
            }
            moving
        });
    }

    /// Stop what is moving a pane by itself: the cursor has scrolled it.
    pub(crate) fn stop_glide(&self) {
        self.st.motion.borrow_mut().glide = None;
    }
}

/// Set a signal that is not so already.
fn set_if(s: Signal<bool>, v: bool) {
    if *s.peek() != v {
        set(s, v);
    }
}
