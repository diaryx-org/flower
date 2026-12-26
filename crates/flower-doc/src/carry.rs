//! Where a place in the text goes when the text changes around it: what
//! carries the caret and the selection through an edit made elsewhere.
//!
//! These are proved with [Verus](https://github.com/verus-lang/verus): the
//! code that runs is the code that is proved. Each function's specification
//! is beside it in a `verus_spec` attribute, the model it speaks of and the
//! laws are in `carry_proof.rs`, and all of it is behind `verus_keep_ghost`,
//! a cfg nothing but Verus sets, so an ordinary build compiles plain Rust.
//! `scripts/proofs.sh` checks it.
//!
//! What is proved, of any changes to a text and any place in it:
//!
//! - nothing here panics or overflows, for lengths a text can have;
//! - a place on a byte the changes keep lands on that same byte, wherever it
//!   now is, and the end of the text lands on the end;
//! - a place inside bytes that were taken out lands after what replaced
//!   them, and one at their start before it;
//! - no place lands past the end of the new text, and no two change order,
//!   so a selection never turns inside out.
//!
//! Lengths and offsets are all it deals in: that the changes are the ones
//! that were made is its caller's to see to. Verus is run on this file as a
//! crate root, which is why it names nothing else in flower.

#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene, cfg_eval))]
#![cfg_attr(verus_keep_ghost, verifier::allow(autoderive_clone_without_spec))]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
#[path = "carry_proof.rs"]
pub mod proof;
#[cfg(verus_keep_ghost)]
use proof::*;

/// One step of an edit, read against the old text from its start: a
/// `twig::Op` with an insert's bytes counted.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// The next bytes stay.
    Keep(usize),
    /// This many bytes are written here.
    Write(usize),
    /// The next bytes are taken out.
    Drop(usize),
}

/// One place that changed: the bytes `[start, end)` of the old text gave way
/// to `inserted` bytes.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Splice {
    pub start: usize,
    pub end: usize,
    pub inserted: usize,
}

/// The places `changes` change, in order. Writes and drops with nothing kept
/// between them are one place.
#[cfg_attr(verus_keep_ghost, verus_spec(out =>
    requires
        reads(changes@) <= usize::MAX,
        writes(changes@) <= usize::MAX,
    ensures
        ordered(out@),
        describes(out@, changes@),
))]
pub fn splices(changes: &[Change]) -> Vec<Splice> {
    let mut out: Vec<Splice> = Vec::new();
    // The place being read, if the last step was part of one.
    let mut open: Option<Splice> = None;
    let mut at = 0usize;
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            i <= changes@.len(),
            reads(changes@) <= usize::MAX,
            writes(changes@) <= usize::MAX,
            at == reads(changes@.take(i as int)),
            open matches Some(s) ==> s.end == at && s.inserted <= writes(changes@.take(i as int)),
            ordered(with(out@, open)),
            describes(with(out@, open), changes@.take(i as int)),
        decreases changes@.len() - i,
    ))]
    while i < changes.len() {
        #[cfg(verus_keep_ghost)]
        proof! {
            lemma_next(changes@, i as int);
        }
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost before = with(out@, open);
            let ghost was = open;
            let ghost from = at as int;
        }
        match changes[i] {
            Change::Keep(n) => {
                if n > 0 {
                    if let Some(s) = open {
                        out.push(s);
                    }
                    open = None;
                    at += n;
                }
                #[cfg(verus_keep_ghost)]
                proof! {
                    assert(with(out@, open) =~= before);
                    lemma_kept_joins(end_of(before), from, from + n);
                    assert(written(before) + kept(end_of(before), from) + kept(from, from + n)
                        =~= written(before) + kept(end_of(before), from + n));
                }
            }
            Change::Write(n) => {
                if n > 0 {
                    let s = open.unwrap_or(Splice {
                        start: at,
                        end: at,
                        inserted: 0,
                    });
                    open = Some(Splice {
                        start: s.start,
                        end: at,
                        inserted: s.inserted + n,
                    });
                }
                #[cfg(verus_keep_ghost)]
                proof! {
                    lemma_grown(out@, was, open, from, 0, n as int);
                }
            }
            Change::Drop(n) => {
                if n > 0 {
                    let s = open.unwrap_or(Splice {
                        start: at,
                        end: at,
                        inserted: 0,
                    });
                    at += n;
                    open = Some(Splice {
                        start: s.start,
                        end: at,
                        inserted: s.inserted,
                    });
                }
                #[cfg(verus_keep_ghost)]
                proof! {
                    lemma_grown(out@, was, open, from, n as int, 0);
                    assert(written(before) + kept(end_of(before), from) + new_bytes(0)
                        =~= origins(changes@.take(i as int)) + seq![]);
                }
            }
        }
        i += 1;
    }
    if let Some(s) = open {
        out.push(s);
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(changes@.take(i as int) =~= changes@);
    }
    out
}

/// Where offset `p` of the old text lands in the new one: moved along by each
/// change that ends at or before it; inside one, at the end of what replaced
/// it; otherwise where it was. `splices` are in order and none overlaps the
/// next, as [`splices`] gives them.
#[cfg_attr(verus_keep_ghost, verus_spec(to =>
    requires
        ordered(splices@),
        written(splices@).len() + p <= usize::MAX,
    ensures
        to == lands(splices@, p as int),
))]
pub fn carry(p: usize, splices: &[Splice]) -> usize {
    // The old text up to `from` has become the new text up to `to`.
    let mut from = 0usize;
    let mut to = 0usize;
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            i <= splices@.len(),
            ordered(splices@),
            written(splices@).len() + p <= usize::MAX,
            from == end_of(splices@.take(i as int)),
            from <= p,
            to == written(splices@.take(i as int)).len(),
        decreases splices@.len() - i,
    ))]
    while i < splices.len() {
        let s = &splices[i];
        #[cfg(verus_keep_ghost)]
        proof! {
            lemma_prefix(splices@, i as int);
            lemma_shorter(splices@, i as int);
            lemma_shorter(splices@, i as int + 1);
        }
        if p < s.end && p <= s.start {
            #[cfg(verus_keep_ghost)]
            proof! {
                lemma_past(splices@, i as int, p as int);
            }
            return to + (p - from);
        }
        to += (s.start - from) + s.inserted;
        from = s.end;
        if p < from {
            #[cfg(verus_keep_ghost)]
            proof! {
                lemma_past(splices@, i as int + 1, p as int);
            }
            return to;
        }
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(splices@.take(i as int) =~= splices@);
    }
    to + (p - from)
}
