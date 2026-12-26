//! The model `carry.rs` is held to, and the laws of it. Only Verus compiles
//! this file.
//!
//! A text is known here by where its bytes came from: a byte of the new text
//! is `Some(i)` if it is the old text's byte `i`, and `None` if the edit
//! wrote it. [`origins`] is that for a list of changes, [`written`] for a
//! list of splices, and [`lands`] is where a place goes.

use vstd::prelude::*;

use super::{Change, Splice};

verus! {

// ── what changes mean ──────────────────────────────────────────────────────

/// The old text's bytes `[from, to)`, kept.
pub open spec fn kept(from: int, to: int) -> Seq<Option<int>> {
    Seq::new((if to > from { to - from } else { 0 }) as nat, |i: int| Some(from + i))
}

/// `n` bytes the edit wrote.
pub open spec fn new_bytes(n: int) -> Seq<Option<int>> {
    Seq::new((if n > 0 { n } else { 0 }) as nat, |i: int| None)
}

/// How many bytes of the old text the changes read.
pub open spec fn reads(c: Seq<Change>) -> nat
    decreases c.len(),
{
    if c.len() == 0 {
        0
    } else {
        reads(c.drop_last()) + match c.last() {
            Change::Keep(n) | Change::Drop(n) => n as nat,
            Change::Write(_) => 0,
        }
    }
}

/// How many bytes they write.
pub open spec fn writes(c: Seq<Change>) -> nat
    decreases c.len(),
{
    if c.len() == 0 {
        0
    } else {
        writes(c.drop_last()) + match c.last() {
            Change::Write(n) => n as nat,
            _ => 0,
        }
    }
}

/// What the changes make of the part of the old text they read.
pub open spec fn origins(c: Seq<Change>) -> Seq<Option<int>>
    decreases c.len(),
{
    if c.len() == 0 {
        seq![]
    } else {
        let at = reads(c.drop_last()) as int;
        origins(c.drop_last()) + match c.last() {
            Change::Keep(n) => kept(at, at + n),
            Change::Write(n) => new_bytes(n as int),
            Change::Drop(_) => seq![],
        }
    }
}

/// The whole new text, for an old one of `len` bytes. What the changes do
/// not reach is kept.
pub open spec fn text(c: Seq<Change>, len: int) -> Seq<Option<int>> {
    origins(c) + kept(reads(c) as int, len)
}

// ── what splices mean ──────────────────────────────────────────────────────

pub open spec fn ordered(s: Seq<Splice>) -> bool {
    &&& forall|i: int| 0 <= i < s.len() ==> (#[trigger] s[i]).start <= s[i].end
    &&& forall|i: int, j: int|
        0 <= i < j < s.len() ==> (#[trigger] s[i]).end <= (#[trigger] s[j]).start
}

/// Where in the old text the last splice ends.
pub open spec fn end_of(s: Seq<Splice>) -> int {
    if s.len() == 0 { 0 } else { s.last().end as int }
}

/// The new text up to the end of what the last splice wrote.
pub open spec fn written(s: Seq<Splice>) -> Seq<Option<int>>
    decreases s.len(),
{
    if s.len() == 0 {
        seq![]
    } else {
        written(s.drop_last()) + kept(end_of(s.drop_last()), s.last().start as int)
            + new_bytes(s.last().inserted as int)
    }
}

/// The splices and the changes are one edit.
pub open spec fn describes(s: Seq<Splice>, c: Seq<Change>) -> bool {
    &&& end_of(s) <= reads(c)
    &&& written(s) + kept(end_of(s), reads(c) as int) == origins(c)
}

/// The splices written out, and the one still being read.
pub open spec fn with(out: Seq<Splice>, open: Option<Splice>) -> Seq<Splice> {
    match open {
        Some(s) => out.push(s),
        None => out,
    }
}

/// Where place `p` goes.
pub open spec fn lands(s: Seq<Splice>, p: int) -> int
    decreases s.len(),
{
    if s.len() == 0 {
        p
    } else if p >= s.last().end {
        written(s).len() + (p - s.last().end)
    } else if p > s.last().start {
        written(s).len() as int
    } else {
        lands(s.drop_last(), p)
    }
}

// ── splices ────────────────────────────────────────────────────────────────

pub proof fn lemma_kept_joins(a: int, b: int, c: int)
    requires a <= b <= c,
    ensures kept(a, b) + kept(b, c) == kept(a, c),
{
    assert(kept(a, b) + kept(b, c) =~= kept(a, c));
}

pub proof fn lemma_counts_grow(c: Seq<Change>, i: int)
    requires 0 <= i <= c.len(),
    ensures
        reads(c.take(i)) <= reads(c),
        writes(c.take(i)) <= writes(c),
    decreases c.len(),
{
    if i < c.len() {
        lemma_counts_grow(c.drop_last(), i);
        assert(c.drop_last().take(i) =~= c.take(i));
    } else {
        assert(c.take(i) =~= c);
    }
}

pub proof fn lemma_next(c: Seq<Change>, i: int)
    requires 0 <= i < c.len(),
    ensures
        c.take(i + 1).drop_last() == c.take(i),
        c.take(i + 1).last() == c[i],
        reads(c.take(i + 1)) <= reads(c),
        writes(c.take(i + 1)) <= writes(c),
{
    assert(c.take(i + 1).drop_last() =~= c.take(i));
    lemma_counts_grow(c, i + 1);
}

/// The splice being read, or a new one at `at`, takes in `dropped` more of
/// the old text and `n` more written bytes.
pub proof fn lemma_grown(
    out: Seq<Splice>,
    was: Option<Splice>,
    now: Option<Splice>,
    at: int,
    dropped: int,
    n: int,
)
    requires
        ordered(with(out, was)),
        end_of(with(out, was)) <= at,
        dropped >= 0,
        n >= 0,
        was matches Some(s) ==> s.end == at,
        dropped == 0 && n == 0 ==> now == was,
        dropped > 0 || n > 0 ==> now is Some && now->0.end == at + dropped && match was {
            Some(s) => now->0.start == s.start && now->0.inserted == s.inserted + n,
            None => now->0.start == at && now->0.inserted == n,
        },
    ensures
        ordered(with(out, now)),
        end_of(with(out, now)) <= at + dropped,
        written(with(out, now)) + kept(end_of(with(out, now)), at + dropped)
            == written(with(out, was)) + kept(end_of(with(out, was)), at) + new_bytes(n),
{
    let a = with(out, was);
    let b = with(out, now);
    if dropped == 0 && n == 0 {
        assert(written(a) + kept(end_of(a), at) + new_bytes(0) =~= written(a) + kept(end_of(a), at));
    } else {
        let s = now->0;
        assert(b.drop_last() =~= out);
        assert forall|i: int| 0 <= i < out.len() implies (#[trigger] out[i]).start <= out[i].end
            && out[i].end <= s.start by {
            assert(a[i] == out[i]);
            if was is Some {
                assert(a[out.len() as int] == was->0);
            } else if i < out.len() - 1 {
                assert(a[i].end <= a[out.len() - 1].start);
                assert(a[out.len() - 1].start <= a[out.len() - 1].end);
            }
        }
        assert forall|i: int, j: int| 0 <= i < j < b.len() implies (#[trigger] b[i]).end <= (
        #[trigger] b[j]).start by {
            assert(a[i] == out[i]);
            if j < out.len() {
                assert(a[j] == out[j]);
            }
        }
        match was {
            Some(w) => {
                assert(a.drop_last() =~= out);
                assert(new_bytes(w.inserted as int) + new_bytes(n) =~= new_bytes(w.inserted + n));
            },
            None => {},
        }
        assert(written(b) + kept(end_of(b), at + dropped) =~= written(a) + kept(end_of(a), at)
            + new_bytes(n));
    }
}

// ── carry ──────────────────────────────────────────────────────────────────

/// One more splice of `s`, seen from the first `i`.
pub proof fn lemma_prefix(s: Seq<Splice>, i: int)
    requires
        ordered(s),
        0 <= i < s.len(),
    ensures
        s.take(i + 1).drop_last() == s.take(i),
        s.take(i + 1).last() == s[i],
        end_of(s.take(i)) <= s[i].start <= s[i].end,
        written(s.take(i + 1)).len() == written(s.take(i)).len() + (s[i].start - end_of(s.take(i)))
            + s[i].inserted,
{
    assert(s.take(i + 1).drop_last() =~= s.take(i));
    if i > 0 {
        assert(s.take(i).last() == s[i - 1]);
    }
}

pub proof fn lemma_shorter(s: Seq<Splice>, i: int)
    requires 0 <= i <= s.len(),
    ensures written(s.take(i)).len() <= written(s).len(),
    decreases s.len(),
{
    if i < s.len() {
        lemma_shorter(s.drop_last(), i);
        assert(s.drop_last().take(i) =~= s.take(i));
    } else {
        assert(s.take(i) =~= s);
    }
}

pub proof fn lemma_ordered_front(s: Seq<Splice>)
    requires
        ordered(s),
        s.len() > 0,
    ensures
        ordered(s.drop_last()),
        end_of(s.drop_last()) <= s.last().start <= s.last().end,
{
    let f = s.drop_last();
    assert forall|i: int| 0 <= i < f.len() implies (#[trigger] f[i]).start <= f[i].end by {
        assert(f[i] == s[i]);
    }
    assert forall|i: int, j: int| 0 <= i < j < f.len() implies (#[trigger] f[i]).end <= (
    #[trigger] f[j]).start by {
        assert(f[i] == s[i] && f[j] == s[j]);
    }
    if f.len() > 0 {
        assert(f.last() == s[f.len() - 1]);
    }
}

/// Splices from the `i`th on that all start at or after `p`, and do not end
/// at it, have no say in where it goes.
pub proof fn lemma_past(s: Seq<Splice>, i: int, p: int)
    requires
        ordered(s),
        0 <= i <= s.len(),
        i < s.len() ==> p <= s[i].start && p < s[i].end || i > 0 && p < s[i - 1].end,
    ensures
        lands(s, p) == lands(s.take(i), p),
    decreases s.len(),
{
    if i < s.len() {
        let last = s.len() - 1;
        assert(s[last].start <= s[last].end);
        if i < last {
            assert(s[i].end <= s[last].start);
            assert(s[i].start <= s[i].end);
        }
        if i > 0 {
            assert(s[i - 1].end <= s[last].start);
        }
        lemma_ordered_front(s);
        lemma_past(s.drop_last(), i, p);
        assert(s.drop_last().take(i) =~= s.take(i));
    } else {
        assert(s.take(i) =~= s);
    }
}

// ── the laws ───────────────────────────────────────────────────────────────

/// If the new text has the old one's byte `p`, at `j`, then `p` lands on `j`.
proof fn lemma_follows(s: Seq<Splice>, len: int, p: int, j: int)
    requires
        ordered(s),
        end_of(s) <= len,
        0 <= j < (written(s) + kept(end_of(s), len)).len(),
        (written(s) + kept(end_of(s), len))[j] == Some(p),
    ensures
        lands(s, p) == j,
        p < len,
    decreases s.len(),
{
    if s.len() > 0 && j < written(s).len() {
        lemma_ordered_front(s);
        let front = written(s.drop_last()) + kept(end_of(s.drop_last()), s.last().start as int);
        assert(written(s) == front + new_bytes(s.last().inserted as int));
        assert(written(s)[j] == Some(p));
        assert(j < front.len());
        lemma_follows(s.drop_last(), s.last().start as int, p, j);
    }
}

proof fn lemma_within(s: Seq<Splice>, len: int, p: int)
    requires
        ordered(s),
        0 <= p <= len,
        end_of(s) <= len,
    ensures
        0 <= lands(s, p) <= written(s).len() + (len - end_of(s)),
        p == len ==> lands(s, p) == written(s).len() + (len - end_of(s)),
    decreases s.len(),
{
    if s.len() > 0 && p <= s.last().start && p < s.last().end {
        lemma_ordered_front(s);
        lemma_within(s.drop_last(), s.last().start as int, p);
    }
}

proof fn lemma_in_order(s: Seq<Splice>, p: int, q: int)
    requires
        ordered(s),
        0 <= p <= q,
    ensures
        lands(s, p) <= lands(s, q),
    decreases s.len(),
{
    if s.len() > 0 && p <= s.last().start && p < s.last().end {
        lemma_ordered_front(s);
        lemma_in_order(s.drop_last(), p, q);
        if !(q <= s.last().start && q < s.last().end) {
            lemma_within(s.drop_last(), s.last().start as int, p);
        }
    }
}

/// What [`super::carry`] over [`super::splices`] of `c` promises, of the new
/// text itself.
pub proof fn theorem_carry(c: Seq<Change>, s: Seq<Splice>, len: int)
    requires
        ordered(s),
        describes(s, c),
        reads(c) <= len,
    ensures
        // A place on a byte that was kept is still on it.
        forall|p: int, j: int|
            0 <= j < text(c, len).len() && #[trigger] text(c, len)[j] == Some(p)
                ==> #[trigger] lands(s, p) == j,
        // The end is still the end, and nothing is past it.
        lands(s, len) == text(c, len).len(),
        forall|p: int| 0 <= p <= len ==> 0 <= #[trigger] lands(s, p) <= text(c, len).len(),
        // Places keep their order.
        forall|p: int, q: int|
            0 <= p <= q ==> #[trigger] lands(s, p) <= #[trigger] lands(s, q),
{
    let all = written(s) + kept(end_of(s), len);
    lemma_kept_joins(end_of(s), reads(c) as int, len);
    assert(text(c, len) =~= all);
    assert forall|p: int, j: int|
        0 <= j < text(c, len).len() && #[trigger] text(c, len)[j] == Some(p) implies #[trigger] lands(
        s,
        p,
    ) == j by {
        lemma_follows(s, len, p, j);
    }
    lemma_within(s, len, len);
    assert forall|p: int| 0 <= p <= len implies 0 <= #[trigger] lands(s, p) <= text(
        c,
        len,
    ).len() by {
        lemma_within(s, len, p);
    }
    assert forall|p: int, q: int| 0 <= p <= q implies #[trigger] lands(s, p) <= #[trigger] lands(
        s,
        q,
    ) by {
        lemma_in_order(s, p, q);
    }
}

/// A place in what splice `i` took out: at its start, before what replaced
/// it; further in, after.
pub proof fn theorem_carry_dropped(s: Seq<Splice>, i: int, p: int)
    requires
        ordered(s),
        0 <= i < s.len(),
        s[i].start <= p < s[i].end,
    ensures
        p > s[i].start ==> lands(s, p) == written(s.take(i + 1)).len(),
        p == s[i].start ==> lands(s, p) == written(s.take(i + 1)).len() - s[i].inserted,
{
    lemma_past(s, i + 1, p);
    lemma_prefix(s, i);
    if p == s[i].start {
        lemma_past(s, i, p);
    }
}

} // verus!
