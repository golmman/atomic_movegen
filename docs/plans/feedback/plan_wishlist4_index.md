# wishlist 4 — implementation plan index and sequencing

## Purpose

This index turns `docs/plans/feedback/wishlist4.md` into independently
reviewable implementation plans. It is a plan, not an implementation. Each
numbered plan follows `AGENTS.md` and ends with an implementation report
(`docs/plans/feedback/report_wishlist4_N.md`).

Wishlist 4 contains one item, `W11`, written against released
`atomic-movegen` 2.11.0 (`0aaf958`, `unsafe-optimizations`). `W11` asks for a
castling-rights fast path in the crate-private child-rights transition: an
early return when the old rights are zero, one square-indexed table for the
origin and capture-destination clearing, and an early return before the
post-blast cascade when no rights remain. The wishlist explicitly excludes a
second item, a key or `ZOBRIST_VERSION` change, a rules change, and any
downstream pin/provenance work.

The wishlist cites `../speed/report5.md` and
`../speed/measurements/plan5/README.md`. Those artifacts are not present in
this tree. The ten-FEN probe, the `470M1` tree and the callgrind census are
therefore treated as supplied downstream evidence, not as facts this
repository can reproduce. This repository can prove exactness on its own
corpus, measure a local probe, and report same-host wall and instruction
diagnostics; it cannot measure the downstream long-band search.

| # | Ask | Type | Priority | Plan |
| --- | --- | --- | --- | --- |
| `W11` | castling-rights fast path in the child effect | internal hot-path change | P2 | 1 |
| — | integration, combined measurement and release gate | release gate | final | 2 |

## Current-tree assessment (2.11.0)

| Item | Current state | Plan |
| --- | --- | --- |
| `castling_rights_after` | `src/board.rs` has a `pub(crate)` pure helper with four independent origin/capture-destination branches (`from == E1/H1/A1/E8/H8/A8` and, on a capture, `to == the same home squares`) followed by a six-square post-blast cascade over `H1, A1, E1, H8, A8, E8`. It has no early return for zero rights and no table. | 1 |
| Call sites | `Board::do_move` (`src/board.rs`), `Board::hash_after_classified` (two branches), `position::child_view`, and `Board::child_effect_with_occupancy` (`src/effects.rs`) all call the same helper. The first and last always call it for non-castling moves; `hash_after` already skips it for captures that touch no castle square and for quiet moves that touch neither back rank. | 1 |
| `Square` and table indexing | `Square` is `#[repr(u8)]` with `NONE = 64`. A table indexed by `from as usize` must have 65 entries, or `NONE` must be special-cased, so malformed input keeps today's no-op behavior instead of panicking. | 1 |
| Existing coverage | `tests/child_state.rs` compares `PostMove::castling_rights()` with a cloned `do_move` child over the corpus, fixtures and seeded play-outs; `tests/child_effect.rs` compares child keys; `tests/fen_lichess.rs` covers rights parsing. There is no direct unit test of the helper's full input space. | 1 |
| Bench | `examples/hotpath_bench.rs` already has `child_effect_with_occupancy` rows by move class, and `examples/effect_bench.rs` has child rows, but neither splits by rights state or exposes the helper directly. The helper is usually inlined in release builds, so a symbol-only profile cannot see it. | 1, 2 |

The wishlist's premise is correct: the helper is shared by the mutating and
speculative paths, so one table-driven rewrite reaches `do_move`, `hash_after`,
`child_view`, and `child_effect_with_occupancy` at once. The risk is also
shared: a table entry or an early return that differs from today's branch
changes every one of those paths and every child key. The plan therefore makes
an exhaustive equivalence test against the current body the first gate, before
any cost measurement.

## What each plan does

1. **`plan_wishlist4_1.md` — W11: castling-rights fast path.**
   Add a single 65-entry `CASTLING_RIGHTS_LOST` table and rewrite
   `castling_rights_after` to:
   - return `0` immediately when `old_rights == 0`;
   - clear the origin square's rights with one table load and one AND;
   - on a capture, also AND the destination square's entry, return early if no
     rights remain, and otherwise run the existing post-blast cascade unchanged;
   - keep the castling, en-passant and blast semantics, the call sites and the
     helper's signature exactly as they are.

   The plan adds an exhaustive unit test against a test-only copy of the current
   body, a public-call-site differential test, a fixed ten-FEN probe example for
   callgrind, and a same-session A/B gate. It does not change any public API, key
   table, `ZOBRIST_VERSION`, perft value, move order, FEN output or terminality
   answer.

2. **`plan_wishlist4_2.md` — integration, combined measurement and release
   gate.**
   This plan adds no feature. It starts only after plan 1 has a report. It
   re-runs the combined differential and measurements, decides whether `W11`
   earned a patch release, updates the release text, and produces the owner
   handoff. It does not publish, tag, commit, or update a downstream pin,
   `PROVENANCE.md`, or `MD` row.

## Dependency order

```text
plan 1 (W11: table-driven rights transition + local census)
                 |
                 +--> plan 2 (combined differential, measurement, release gate)
```

Plan 2 must not start until `report_wishlist4_1.md` exists and its gate verdict
is known. If plan 1's gate fails, plan 2 still writes a short report, does not
bump the version, and leaves `W11` open.

## Release strategy

- **2.11.1** (patch) if plan 1 reports exactness and the decisive experiment
  passes: the two functions' instructions fall by at least 10% on the local
  probe and the wall does not regress. No public API changes, so no minor bump
  and no `tests/public_api.rs` pin.
- **No release for a reverted or unmeasured experiment.** If the table shape is
  exact but does not beat the current helper, or regresses the wall beyond the
  global blocker, plan 1's report says so and the change is reverted. `W11`
  stays open.
- **The wishlist's absolute targets are diagnostics, not portable gates.** The
  report records the local per-call instructions and compares them with the
  wishlist's `≤ 16` helper and `≤ 31` child-effect targets. If the relative gate
  passes but the absolute target is missed, the report says so; plan 2 may ship
  the measured improvement as a patch but must keep `W11` open for a further
  shape rather than claim the wishlist's acceptance.
- **No downstream claim.** The report may compare same-host instructions and
  wall with the wishlist's prototype. It must not state a downstream tree, node
  count, `.pvr`, proof acceptance, or whole-binary multiplier. The downstream
  owner's `M7` plan, pin, `PROVENANCE.md`, differential and same-session row are
  outside this repository.

## Global gates for both plans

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
- `cargo test --test perft_tests`, `--test move_order_golden`,
  `--test verify_moves`, `--test conformance`, `--test effects`,
  `--test post_move`, `--test terminal_after`, `--test child_state`,
  `--test child_effect`, `--test ep_key`, `--test null_for`,
  `--test legality_context`, `--test counts`, `--test public_api`,
  `--test interchange`, `--test fen_lichess`, `--test robustness`
- perft timing (`--release`, three runs, median) for any change that could
  affect `Board::legal`, `populate_state`, the generator, `do_move`,
  `hash_after` or the child-effect path. A regression above ~2% is a blocker,
  not a note.

No new dependency, no new required `unsafe`, no allocation on a claimed hot
path, and no change to the `Always`/`Legal` key tables, move order, FEN parsing
defaults, `ZOBRIST_VERSION`, or terminal/outcome precedence.

## Differential corpus and measurement protocol

Every exactness gate uses the same inputs as the wishlist-2/3 legality plans:

- the 41 positions in `tests/perft_values.md`;
- `conformance::CASES` and `conformance::CHILD_CASES`;
- the effect fixtures in `src/effects.rs` (`CORPUS`) and the board fixtures in
  `src/board.rs`;
- the edge fixtures already listed in `tests/legality_context.rs` and
  `tests/child_state.rs`;
- the seeded play-outs from `tests/common/mod.rs` (the six play-out starts,
  16 seeds, 300 plies, plus the corpus walk).

Every cost gate uses the same host, the same binary arguments and the same
dataset in one session, in both the default and `unsafe-optimizations`
configurations; the wishlist baseline is the feature build. The fixed probe is
added **before** the helper is edited, its baseline binary is saved outside the
tree, and the baseline and new binaries are run alternately after the edit.
Absolute ns and instruction counts are reported with the command; ratios are
the gate.

When `valgrind` is available, use the `profiling` profile (debug symbols,
unstripped) and:

```sh
valgrind --tool=callgrind --callgrind-out-file=/tmp/callgrind.out \
  ./target/profiling/examples/castling_probe 1 child
callgrind_annotate --auto=yes --inclusive=yes /tmp/callgrind.out
```

If the helper is inlined and has no symbol, run a measurement-only build with
`#[inline(never)]` on the helper to obtain its out-of-line per-call count. That
attribute is not part of the shipped diff. When `perf stat -e instructions:u`
is available and stable, report the command, batch size and instructions per
call as a second diagnostic; do not turn the wishlist's totals into a portable
gate.

## Pushback recorded against the wishlist

- **The cited plan-5 artifacts are absent.** The plan can implement and measure
  this crate's helper and child-effect rows; it cannot confirm the `13.26`
  calls/node, the `18.32`/`35.48` instruction counts, the `1.16%` share on
  `dfc0`, or the downstream `470M1` result from this tree. The report must say
  which numbers were reproduced and which are downstream-only.
- **A 64-entry table is not equivalent.** `Square::NONE` is index 64 and the
  current helper treats it as “no home square”. The table must have 65 entries
  (with entry 64 = 0) or explicitly special-case `NONE`; otherwise malformed
  input would panic or clear the wrong rights.
- **The helper is inlined.** A symbol-only release profile cannot see it, and
  the wishlist's own note says the same. The census must use callgrind and a
  measurement-only `#[inline(never)]` build for the out-of-line number, or
  report “inlined, no call” for the shipped shape.
- **The table is the same for `from` and `to`.** The origin rule and the
  capture-destination rule clear exactly the same rights for each home square,
  so one table serves both. This is a simplification, not a second rule.
- **Call sites stay unchanged in the first pass.** `do_move` and
  `child_effect_with_occupancy` may still build the `post_blast` array before
  calling a helper that immediately returns `0`. Guarding that construction is
  a separate measured change, not part of the requested shape; it must not be
  folded in silently.
- **No second item.** `Board::is_pseudo_legal` and `legal_in` are outside this
  wishlist. The plan does not touch them.

## Final task for each plan

Write `docs/plans/feedback/report_wishlist4_N.md` with item-by-item status,
the exact crate-private shape as implemented, the equivalence argument,
exhaustive and differential counts, the instruction and wall tables with
commands and medians, changed files, problems encountered, deviations from the
plan with the measurement that motivated them, unresolved parts, missing
tests, and next steps. Plan 1's report must state the gate verdict explicitly.
Plan 2's report must state the final release version (or “no release”), the
landed plans, the package diff, and the owner's manual publish checklist.
