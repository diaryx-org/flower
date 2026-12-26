//! Which editor in a window is the live one.
//!
//! A window may hold more than one editor: a page slid over another shows
//! both. The keys, the input method and assistive tech have one text to work
//! on, so one editor is live, and the rest are drawn and no more
//! ([`Editor::set_live`](crate::Editor::set_live)).

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::Hash;

use dioxus_native::winit::window::WindowId;

/// The editor whose input method each window's is, by window.
///
/// Editors come and go in either order as one takes another's place, so one
/// that goes puts the input method away only while it is still its own.
struct Holders<W>(HashMap<W, usize>);

impl<W: Eq + Hash> Holders<W> {
    /// Editor `ed` has `window`'s now; whether another had it.
    fn take(&mut self, window: W, ed: usize) -> bool {
        self.0.insert(window, ed).is_some_and(|had| had != ed)
    }

    /// Editor `ed` wants it no more; whether it was its own.
    fn let_go(&mut self, window: W, ed: usize) -> bool {
        let own = self.0.get(&window) == Some(&ed);
        if own {
            self.0.remove(&window);
        }
        own
    }
}

thread_local! {
    static HOLDERS: RefCell<Holders<WindowId>> = RefCell::new(Holders(HashMap::new()));
}

pub(crate) fn take(window: WindowId, ed: usize) -> bool {
    HOLDERS.with(|h| h.borrow_mut().take(window, ed))
}

pub(crate) fn let_go(window: WindowId, ed: usize) -> bool {
    HOLDERS.with(|h| h.borrow_mut().let_go(window, ed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_editor_gone_after_the_next_has_come_puts_nothing_away() {
        let mut h = Holders(HashMap::new());
        assert!(!h.take('w', 1), "the window's first");
        assert!(h.take('w', 2), "another had it");
        assert!(!h.let_go('w', 1), "it is the second's now");
        assert!(h.let_go('w', 2));
        assert!(!h.let_go('w', 2), "once");
    }

    #[test]
    fn each_window_has_its_own() {
        let mut h = Holders(HashMap::new());
        h.take('a', 1);
        assert!(!h.take('b', 2));
        assert!(h.let_go('a', 1) && h.let_go('b', 2));
    }
}
