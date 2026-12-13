# Plan 1 — castling-rights fast path (W11)

## Scope

Rewrite the crate-private castling-rights transition
(`src/board.rs::castling_rights_after`) without changing its contract:

- return `0` immediately when the old rights are zero;
- replace the four independent origin branches with one square-indexed table
  load and one AND;
- on a capture, also AND the same table entry for the destination square, return
  early if no rights remain, and otherwise keep the existing post-blast cascade
  exactly as it is;
- keep the signature, the call sites, the castling/en-passant/blast semantics,
  the public API, the `Always`/`Legal` key tables and `ZOBRIST_VERSION`
  unchanged.

Requirements served: wishlist 4 `W11` (P2). The wishlist acceptance is
field-for-field equality with today's helper on the differential corpus,
fixtures and seeded play-outs; per-call instructions at `≤ 16` when out-of-line
(or inlined with no call) and `child_effect_with_occupancy` at `≤ 31`; no key or
`ZOBRIST_VERSION` change; and a whole-binary long-band A/B that is not worse.
The wishlist's ten-FEN probe and callgrind census are downstream evidence; this
plan builds a local fixed probe and reports both absolute and relative results.
The plan does not promise the downstream `470M1` result.

## Current-tree assessment

`castling_rights_after` is a `pub(crate)` pure function in `src/board.rs`. It
takes `old_rights`, `from`, `to`, `is_capture`, and `post_blast: &[Piece; 6]`.
Its current body has four independent branches:

```text
from == E1 || from == H1 || (is_capture && (to == H1 || to == E1))  -> clear WK
from == E1 || from == A1 || (is_capture && (to == A1 || to == E1))  -> clear WQ
from == E8 || from == H8 || (is_capture && (to == H8 || to == E8))  -> clear BK
from == E8 || from == A8 || (is_capture && (to == A8 || to == E8))  -> clear BQ
```

and then, only when `is_capture`, a six-square cascade over `post_blast`:

```text
H1 != white rook    -> clear WK
A1 != white rook    -> clear WQ
H8 != black rook    -> clear BK
A8 != black rook    -> clear BQ
E1 != white commoner -> clear WK | WQ
E8 != black commoner -> clear BK | BQ
```

Each post-blast check is guarded by the corresponding right still being set.
The function never sets a right; it only clears bits.

The call sites are:

- `Board::do_move` (`src/board.rs`) — always calls the helper for a
  non-castling move, after the blast and after reading the six post-blast
  squares;
- `Board::hash_after_classified` (`src/board.rs`) — calls it for captures whose
  removed set touches a castle square, and for quiet moves touching the first
  or last rank; otherwise it keeps the old rights;
- `position::child_view` (`src/position.rs`) — calls it for a non-castling move
  with the child placement's six home squares when the move is a capture or en
  passant, and with `[NO_PIECE; 6]` otherwise;
- `Board::child_effect_with_occupancy` (`src/effects.rs`) — calls it for a
  non-castling move, with a computed post-blast array on a capture and a
  constant array otherwise.

`Square` is `#[repr(u8)]` with `NONE = 64`. The current helper's comparisons all
fail for `NONE`, so `from = NONE` or `to = NONE` leaves the rights unchanged.
A table indexed by `from as usize` must therefore have 65 entries with entry 64
equal to `0`, or explicitly special-case `NONE`; a 64-entry table would panic.

Existing coverage:

- `tests/child_state.rs` compares `PostMove::castling_rights()` with a cloned
  `do_move` child for every pseudo-legal move of the corpus, fixtures and
  seeded play-outs;
- `tests/child_effect.rs` compares child keys, which include the rights
  contribution, over the same corpus and play-outs;
- `tests/fen_lichess.rs` covers rights parsing and sanitization;
- `src/board.rs` has fixture tests for castling-rights FEN round-trips and
  `has_castling_right`, but no direct exhaustive test of the transition.

The helper is small and crate-private; in release builds it is usually inlined
into its callers. The wishlist's symbol-only profile cannot see it, which is why
the plan uses a callgrind census on a fixed probe and a measurement-only
`#[inline(never)]` build for the out-of-line number.

## Why the rewrite is equivalent

Let `R` be the old rights bitset and `L(s)` the rights a move touching square
`s` can lose:

```text
L(E1) = WK | WQ
L(H1) = WK
L(A1) = WQ
L(E8) = BK | BQ
L(H8) = BK
L(A8) = BQ
L(s)  = 0 for every other square, including NONE
```

The current origin branches clear exactly `L(from)`. The current capture
destination branches clear exactly `L(to)` on a capture. Because the origin and
destination rules clear the same rights for the same home square, the same `L`
table serves both. Set difference is `R & !L`, and the two differences commute,
so:

```text
R1 = R & !L(from) & (if is_capture { !L(to) } else { !0 })
```

is exactly the rights bitset after the current origin/destination branches.

The post-blast cascade `C` only clears bits and is applied only when
`is_capture`. It is a function of `R1` and `post_blast`:

- `C` is idempotent and never sets a bit;
- if `R1 == 0`, then `C(R1) == 0`, so returning early before reading
  `post_blast` is exact;
- if `R1 != 0`, the new code runs the same six guarded checks in the same order
  as today.

The `old_rights == 0` early return is exact for the same reason: `L` and `C`
can only clear, so zero stays zero. Unknown bits outside the four castling bits
are never cleared by `L` or `C`; they survive exactly as they do today. A
`NONE` origin or destination indexes the table's zero entry, matching the old
comparison failures.

Therefore every input returns the same `u8` as the current body, including
malformed `NONE` input and rights bitsets with non-castling bits set.

## Proposed shape

```rust
/// Rights a move touching `sq` can lose. Index 64 is `Square::NONE` and is
/// deliberately zero: the transition treats a missing square as "not a home
/// square", exactly as the previous comparison chain did.
const CASTLING_RIGHTS_LOST: [u8; 65] = {
    let mut table = [0u8; 65];
    table[Square::A1 as usize] = WQ_CASTLE;
    table[Square::E1 as usize] = WK_CASTLE | WQ_CASTLE;
    table[Square::H1 as usize] = WK_CASTLE;
    table[Square::A8 as usize] = BQ_CASTLE;
    table[Square::E8 as usize] = BK_CASTLE | BQ_CASTLE;
    table[Square::H8 as usize] = BK_CASTLE;
    table
};

pub(crate) fn castling_rights_after(
    old_rights: u8,
    from: Square,
    to: Square,
    is_capture: bool,
    post_blast: &[Piece; 6],
) -> u8 {
    if old_rights == 0 {
        return 0;
    }

    let mut rights = old_rights & !CASTLING_RIGHTS_LOST[from as usize];
    if is_capture {
        rights &= !CASTLING_RIGHTS_LOST[to as usize];
        if rights == 0 {
            return 0;
        }

        let [h1, a1, e1, h8, a8, e8] = *post_blast;
        // Existing six-square cascade, unchanged.
        if rights & WK_CASTLE != 0 && h1 != make_piece(Color::White, PieceType::Rook) {
            rights &= !WK_CASTLE;
        }
        // ... WQ, BK, BQ, E1 commoner, E8 commoner ...
    }

    rights
}
```

Implementation notes:

- The table is 65 entries, not 64, so `Square::NONE` is safe and preserves the
  old no-op behavior. Add a unit test that entry 64 is `0` and that the six
  home entries are exactly the masks above.
- Keep the current inline posture (the function has no explicit attribute
  today). Do not add `#[inline(always)]` unless the census shows an out-of-line
  call that the baseline did not have; if a forced inline is needed, record both
  shapes.
- Safe indexing is the default. If the `unsafe-optimizations` feature is on and
  the safe bounds check is visible in the census, follow the existing
  `piece_key_raw` precedent: a debug assertion plus `get_unchecked` under the
  feature. Do not add unconditional `unsafe`.
- The table is a `const`; it must be built from the existing `WK_CASTLE`,
  `WQ_CASTLE`, `BK_CASTLE`, `BQ_CASTLE` constants so it cannot drift from the
  rights encoding.
- The function remains `pub(crate)`. No public API, re-export, feature or
  documentation surface changes.
- Keep the call sites unchanged in this plan. In particular, `do_move` and
  `child_effect_with_occupancy` may still build `post_blast` before the early
  return. Guarding that construction is a separate measured change and is not
  part of the requested shape.

## Implementation

1. **Add the table and rewrite the helper.** Put
   `CASTLING_RIGHTS_LOST` next to the helper (or next to the `*_CASTLE`
   constants) and replace the four origin branches with the table ANDs and the
   zero-rights early return. Keep the six post-blast checks byte-for-byte
   equivalent in behavior and order. Do not change the signature or the
   `pub(crate)` visibility.

2. **Update the helper's doc comment.** State the zero-rights early return, the
   65-entry table, the fact that the same table serves origin and capture
   destination, and the `NONE` entry. Keep the existing explanation of
   `is_capture` and `post_blast`.

3. **Add the test-only reference.** In `src/board.rs`'s `#[cfg(test)] mod tests`,
   add `castling_rights_after_reference` containing the current body verbatim
   (the four branches and the six-square cascade). It exists only to prove the
   rewrite and is not called from production code.

4. **Add the exhaustive equivalence test.** Compare the new helper with the
   reference for:
   - every `old_rights` in `0..16`;
   - every `from` in `0..=64` (`64 == Square::NONE`) and every `to` in
     `0..=64`;
   - both `is_capture` values;
   - a “nothing removed” post-blast array with the correct rook/commoner on
     each home square, and an all-`NO_PIECE` array;
   - every subset of the six home squares emptied on a capture, using the
     correct piece for a present square and `NO_PIECE` for an emptied one;
   - one wrong piece at a time in each of the six home slots (wrong color or
     wrong type), to exercise each cascade branch independently.

   The first matrix is `16 * 65 * 65 * 2 * 2` calls; the capture cascade matrix
   is `16 * 65 * 65 * 64` calls; the wrong-piece matrix is
   `6 * 16 * 65 * 65` calls. If debug runtime is a problem, keep the full first
   matrix and replace the two large matrices with a deterministic sample plus
   the full six-home-subset matrix restricted to the six home origins and
   destinations; record the reduction in the report rather than dropping
   branches silently.

5. **Add targeted unit tests.** Cover at least:
   - zero rights with every `from`/`to`/`is_capture` and representative
     post-blast arrays returns zero;
   - all rights, a quiet E1 move clears both white rights; a quiet H1 move
     clears WK; a quiet A1 move clears WQ; the black analogues;
   - a capture on H1/E1/A1/H8/E8/A8 clears exactly the same rights as the
     origin rule for that square;
   - a capture elsewhere whose blast empties H1 clears WK, and the analogous
     A1/H8/A8/E1/E8 cases;
   - a capture whose blast empties E1 clears WK and WQ together;
   - a capture whose blast leaves the correct rook/commoner does not clear the
     right;
   - `from = NONE` and `to = NONE` leave the rights unchanged;
   - an `old_rights` value with a non-castling bit set preserves that bit;
   - the result is always a subset of `old_rights` (`new & !old == 0`).

6. **Add the public-call-site differential.** Add
   `tests/castling_rights.rs` (using `mod common;`) with a rights-focused
   fixture table and the corpus/play-out walk. For every pseudo-legal move of
   every position, compare a cloned `do_move` child with:
   - `EffectContext::post_move(&board, m).castling_rights()`;
   - `board.hash_after(m) == child.hash()` and
     `board.hash_after_with(m, mode) == child.hash_with(mode)` for both modes;
   - `board.child_effect(m, counts, mode).key == child.hash_with(mode)` for
     both modes;
   - `board.fen()` before and after the queries, to prove the queries do not
     mutate the board.

   The fixture table must include:
   - the start position and Kiwipete;
   - `r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1` and its black-to-move counterpart;
   - the same placement with `KQ`, `kq`, and no rights, so the zero-rights early
     return is exercised;
   - positions where a capture lands on each of `H1, A1, E1, H8, A8, E8`;
   - positions where a capture elsewhere has a blast that removes each of the
     six home squares;
   - a castling move and an en-passant capture;
   - a quiet back-rank move that clears a right;
   - a quiet move touching neither back rank, which `hash_after` short-circuits
     before the helper.

   If a fixture cannot produce the intended capture under the current encoder,
   replace it with one that does rather than dropping the branch. Record the
   position count, candidate count, number of rights-zero positions, number of
   captures on home squares, castling and en-passant counts, and the number of
   moves whose helper result differs from the reference (expected zero).

7. **Add the fixed probe.** Add `examples/castling_probe.rs` with a documented
   fixed ten-FEN list that covers the start position, Kiwipete, all-rights and
   no-rights castling boards, partial rights, a capture-rich middlegame, an
   endgame, a promotion position and an en-passant position. The example:
   - parses each FEN once, populates `StateInfo` and `Counts`, generates the
     pseudo-legal moves once;
   - accepts a mode (`child`, `hash`, or `do-move`) and a pass count;
   - in `child` mode calls `Board::child_effect_with_occupancy` for every move
     with a precomputed occupancy, in `hash` mode calls `Board::hash_after`,
     and in `do-move` mode clones a board and calls `do_move` on the clone;
   - prints the FEN list, total calls, calls per node, and median ns/call;
   - is allocation-free in the timed loop except for the `do-move` clone; the
     `do-move` output includes a clone-only row so the clone cost is visible
     and not attributed to `do_move`.

   The probe is a measurement tool, not a public API. It must not add a
   dependency or change the library.

8. **Extend the broad harness only where it adds a fact.** In
   `examples/hotpath_bench.rs`, add a compact “castling rights” split for the
   existing `child_effect_with_occupancy` and `hash_after` rows: rights `== 0`
   versus `!= 0`, capture versus non-capture, and moves whose origin or
   destination is a home square. Keep every existing row name and output
   column stable; add suffixes or a separate table. The timed loops must not
   construct contexts, populate state, or classify moves.

9. **Record the baseline before editing the helper.** Add the probe and the
   harness split first, build the `profiling` and `release` binaries, save the
   baseline executables outside the tree (for example under `/tmp`), and run
   the baseline measurements. Then apply the helper rewrite and run the same
   commands. This avoids a source-level A/B that changes two variables and
   avoids writing git state.

10. **Keep the risk concentrated.** If any existing perft value, move order,
    FEN output, terminality answer, `Always`/`Legal` key or `ZOBRIST_VERSION`
    changes, the rewrite is wrong; stop and fix it rather than adjusting a
    test. If the helper is exact but the cost gate fails, revert the helper
    rewrite and keep the report's measurements; the new differential test and
    probe may remain as regression/measurement artifacts even when the rewrite
    is reverted, and the report must say which files remain. Do not ship a
    slower shape.

## Tests

### Unit tests in `src/board.rs`

The exhaustive reference comparison is the primary correctness proof for the
pure function. The targeted tests make failures readable and cover the
semantic cases a random sample might miss. Both run under the normal `cargo
test` debug build and under `cargo test --all-features`; the
`unsafe-optimizations` feature must not change any answer.

### Differential test in `tests/castling_rights.rs`

The clone oracle is the only authority. The test checks the two speculative
call sites (`post_move`/`child_view` and `child_effect`) and the key call site
(`hash_after`) against `do_move`, over the same corpus and play-outs as the
other differential suites. It also checks the no-mutation contract of the
queries. The helper unit test proves the transition itself; this test proves
the call sites still feed it the same inputs.

### Existing regression suites

All of the following must remain green and are part of the gate:

- `cargo test`
- `cargo test --all-features`
- `cargo test --release`
- `cargo clippy --all-targets -- -D warnings`
- `cargo clippy --all-targets --features unsafe-optimizations -- -D warnings`
- `cargo fmt --check`
- `RUSTDOCFLAGS="-D warnings" cargo doc --all-features --no-deps`
- `cargo test --doc`
- `cargo run --release --example verify_perft` (41/41; depth 5 minimum, depth
  6 when time permits)
- the integration suites listed in
  `docs/plans/feedback/plan_wishlist4_index.md`

The `tests/child_state.rs`, `tests/child_effect.rs`, `tests/effects.rs`,
`tests/post_move.rs`, `tests/ep_key.rs`, `tests/interchange.rs` and
`tests/fen_lichess.rs` suites are the most directly affected; they must not be
weakened to make the rewrite pass.

## Benchmark and shipping gate

Harness and commands:

- `examples/castling_probe.rs` on the fixed ten-FEN list, modes `child`,
  `hash`, `do-move`, built both with default features and with
  `--features unsafe-optimizations` (the wishlist baseline is the feature
  build);
- `examples/hotpath_bench.rs` with stable arguments (for example `9 8`) over
  the corpus and seeded play-outs, in both feature configurations;
- `examples/effect_bench.rs` with stable arguments;
- `cargo run --release --example verify_perft 5` (and `6` when time permits);
- `valgrind --tool=callgrind` on the `profiling` build of `castling_probe`;
- `perf stat -e instructions:u` on the probe when available and stable.

Report for both baseline and new binaries:

| Row | Purpose |
| --- | --- |
| `castling_rights_after` self instructions / calls | primary target, out-of-line or “inlined, no call” |
| `child_effect_with_occupancy` self instructions / calls | wishlist's `≤ 31` target |
| `castling_probe child` ns/call | targeted wall |
| `castling_probe hash` ns/call | key-path wall |
| `hotpath_bench` `effect-occ` rows | broad child-effect wall |
| `hotpath_bench` rights-zero / rights-nonzero split | early-return effect |
| `effect_bench` child rows | broad child wall |
| `verify_perft` depth 5/6 wall | whole-crate long-band proxy |
| perft node counts | exactness |

Gate:

- **Exactness is mandatory.** The exhaustive reference test, the new
  differential test, the existing differential suites and 41/41 perft must
  pass. Any key, FEN, move-order or terminality difference is a failure.
- **Decisive experiment (from the wishlist).** Keep the change only if the two
  functions' instructions fall by at least 10% on the local probe and the wall
  does not regress. The wall gate uses the median of repeated same-session A/B
  runs; a regression above the global ~2% blocker is a failure, and a
  regression above ~1% on the primary `effect-occ` row should be treated as a
  warning that must be explained.
- **Wishlist targets.** Record whether the helper is `≤ 16` instructions per
  call when out-of-line (or inlined with no call) and whether
  `child_effect_with_occupancy` is `≤ 31`. If the relative gate passes but the
  absolute target is missed, say so explicitly and keep `W11` open for a
  further shape rather than claiming acceptance.
- **No key or `ZOBRIST_VERSION` change.** The helper must not alter the rights
  bitset, so no key table, version or hash value may change.
- **No allocation, no new dependency, no new required `unsafe`.** The probe is
  an example; the library remains zero-dependency and safe by default.
- If the gate fails, revert the helper rewrite, keep the report's measurements,
  and leave `W11` open. Do not ship a change that is exact but slower or a
  change that misses the decisive experiment.

## Files to touch

- `src/board.rs` — `CASTLING_RIGHTS_LOST`, rewritten `castling_rights_after`,
  doc comment, test-only reference, exhaustive and targeted unit tests.
- `tests/castling_rights.rs` — new public-call-site differential over the
  corpus, fixtures and seeded play-outs.
- `examples/castling_probe.rs` — new fixed ten-FEN probe for callgrind and wall
  A/B.
- `examples/hotpath_bench.rs` — compact rights split for the existing child
  and hash rows, with stable row names.
- `docs/plans/feedback/report_wishlist4_1.md` — final report.

No public source module, no re-export, no `Cargo.toml` feature and no
dependency changes.

## Non-goals

- No change to capture, blast, castling, en-passant or post-blast semantics.
- No change to the public API, `Board::do_move`, `Board::hash_after`,
  `position::child_view`, `Board::child_effect_with_occupancy`, or their
  signatures.
- No change to the `Always`/`Legal` key tables, `ZOBRIST_VERSION`, move order,
  FEN parsing/output, terminality or perft values.
- No caller-side `post_blast` guard in this plan. It is a separate measured
  change if the census shows the construction dominates.
- No work on `Board::is_pseudo_legal`, `legal_in`, or any other wishlist item.
- No new dependency, no new required `unsafe`, no allocation on the hot path,
  and no downstream pin/provenance/`M7` work.
- No claim that the local probe reproduces the downstream ten-FEN probe or the
  `470M1` result.

## Final task

Write `docs/plans/feedback/report_wishlist4_1.md` with:

- the exact landed shape (table contents, early returns, call sites unchanged);
- the equivalence argument and the exhaustive test's input counts;
- differential counts: positions, candidates, rights-zero positions, captures
  on each home square, castling, en passant, and the number of helper results
  that differed from the reference (expected zero);
- the instruction table with commands, `castling_rights_after` and
  `child_effect_with_occupancy` self instructions/calls, and the inlined or
  out-of-line status;
- the wall table with absolute ns, same-session ratios, medians, and the
  `verify_perft`/`hotpath_bench`/`effect_bench` results;
- the gate verdict: pass, fail, or pass-with-absolute-target-missed, and
  whether `W11` remains open;
- changed files, problems encountered, deviations from the plan with the
  measurement that motivated them, unresolved parts, missing tests, and next
  steps for plan 2.
