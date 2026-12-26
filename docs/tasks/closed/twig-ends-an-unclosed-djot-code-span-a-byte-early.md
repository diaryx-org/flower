---
status: done
created: 2026-12-26
updated: 2026-12-26
part_of: '[Closed tasks](/docs/tasks/closed/closed.md)'
---
# twig ends an unclosed Djot code span's content a byte early

**Status.** Done. twig 7.1.1 ends the content where the span ends (`0bb7c2e`
there), and the guards are gone. They had also missed a span whose last
characters are backticks that do not close it, `` `b`` ``. One check stays, in
`mark_edge_fix` (`doc/splice.rs`): emptying a code span takes its two fences
with it, and one that nothing closes has only the one.

**Where.** twig's `twig-djot` (7.1.0), with a guard in `crates/flower-doc`:
`is_unclosed_code` in `doc/text.rs`, and `inline_verbatim` in
`wysiwyg/builder/mod.rs`.

**What.** Djot runs a code span nothing closes to the end of its paragraph.
twig gives `` a `bc `` a `verbatim` spanning `2..5` whose text is `bc`, and a
content span of `3..4`: a byte short, as if a closing fence stood there. The
same goes for a formula, `` $`x ``. When the last character is more than one
byte the content ends inside it, and slicing the source there panicked.

Flower tells such a span by its source and does not use the content's end. When
twig ends the content at the span's end, the guard can go. The test is
`a_djot_code_span_nothing_closes_ends_at_its_last_character` in
`doc/tests/random_edits.rs`.
