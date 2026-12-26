//! The edits a host sends on: every change to the text as twig's retain,
//! insert and delete ops, gathered until the host takes them.
//!
//! twig reports each edit as the ops it made — the fewest for a gesture, so
//! bold over a word is two inserts and the word kept, and the span asked for
//! a keystroke. [`refresh`](Doc::refresh), the funnel every change comes
//! through, folds them in order into one list against the text the host last
//! took. A host sends that list in place of the whole body, and a replica
//! that holds the same text applies it with [`twig::Op::apply`].

use super::*;
use crate::carry::{Change, carry, splices};

impl Doc {
    /// Every change to the text since the last call, or since the document
    /// was opened, as one list of ops against the text then: typing, a
    /// gesture, an undo, a [`replace_source`](Self::replace_source), a
    /// reload. Empty when nothing changed. What a host sends on instead of
    /// the whole body; [`twig::Op::apply`] of them to the text it last had
    /// gives [`source`](Self::source).
    pub fn take_ops(&mut self) -> Vec<Op> {
        self.ops_base.clone_from(&self.source);
        std::mem::take(&mut self.ops)
    }

    /// Whether the text changed since the ops were last taken.
    pub fn has_ops(&self) -> bool {
        !self.ops.is_empty()
    }

    /// Fold the change [`refresh`](Self::refresh) just read into the ops not
    /// yet taken. `before` is the text before it.
    ///
    /// twig's ops for its last edit are the change when exactly one edit
    /// landed since the last fold. Where more did (a gesture that edited and
    /// rolled back before refreshing) or the editor is a new one (a reload
    /// twig refused to splice), the change is the diff of the two texts.
    pub(super) fn record_ops(&mut self, before: &str) {
        let revision = self.editor.revision();
        let exact = revision == self.ops_revision + 1;
        self.ops_revision = revision;
        let edit = match exact.then(|| self.editor.last_ops().ok()).flatten() {
            Some(ops) => ops,
            None => Op::diff(before, &self.source),
        };
        if edit.is_empty() {
            return;
        }
        self.ops = match Op::compose(&self.ops_base, &self.ops, &edit) {
            Ok(ops) => ops,
            // Only ops that split a character twig inserted, which twig's own
            // never do; the text the host last took is still a sound start.
            Err(_) => Op::diff(&self.ops_base, &self.source),
        };
    }

    /// Bring the source to `text` by `ops`, with the caret and selection
    /// carried through every place they change — see
    /// [`replace_source`](Self::replace_source). One undo step, bracketed by
    /// the caret before and after as [`splice_exact`](Self::splice_exact)
    /// brackets one.
    pub(super) fn apply_ops(&mut self, ops: &[Op]) -> bool {
        if self.read_only {
            return false;
        }
        let (caret, anchor) = (self.caret, self.anchor);
        let (pending_marks, pending_at) = (self.pending_marks, self.pending_at);
        self.last_edit_kind = None;
        self.record_caret();
        if let Err(e) = self.editor.apply(ops) {
            self.status = Some(format!("edit: {e}"));
            return false;
        }
        self.refresh();
        self.dirty = self.source != self.clean_source;
        self.status = None;
        let splices = splices(&changes(ops));
        self.caret = carry(caret, &splices);
        self.anchor = anchor
            .map(|a| carry(a, &splices))
            .filter(|&a| a != self.caret);
        if pending_at == Some(caret) {
            self.pending_marks = pending_marks;
            self.pending_at = Some(self.caret);
        } else {
            self.clear_pending();
        }
        self.goal_col = None;
        self.clamp_caret();
        // The caret the step leaves, so a redo puts it back here too.
        self.record_caret();
        true
    }
}

/// `ops` as [`carry`](crate::carry) reads them, an insert's bytes counted.
pub(super) fn changes(ops: &[Op]) -> Vec<Change> {
    ops.iter()
        .map(|op| match op {
            Op::Retain(n) => Change::Keep(*n),
            Op::Insert(t) => Change::Write(t.len()),
            Op::Delete(n) => Change::Drop(*n),
        })
        .collect()
}
