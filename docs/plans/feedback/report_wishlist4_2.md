# Report — plan 2: integration, combined measurement and release gate

Status: **released as 2.11.1** (release text and version updated, not published
or tagged). Plan 1's `W11` fast path is exact and measurably faster; the
wishlist's local `child_effect_with_occupancy ≤ 31` absolute target is still
missed, so `W11` remains open for a further shape.

All numbers below were produced on one aarch64 container host (8 vCPUs,
`rustc`/`clippy` 1.100.1, `valgrind` 3.x, `perf` with Apple PMU counters).
Absolute ns and instruction counts are not portable; same-session ratios are
the gate. No downstream tree, node count, `.pvr`, proof acceptance or
whole-binary multiplier is claimed.

## Release decision

- **Final version: `2.11.1` (patch).**
- Reason: plan 1 shipped a behavior-preserving, crate-private change whose
  exhaustive and differential tests are exact, whose combined per-call
  instruction gate passes, and whose wall measurements do not regress. The
  release is a measured improvement, not the wishlist's full acceptance.
- `W11` stays open because the local `child_effect_with_occupancy` absolute
  target (`≤ 31` self instructions) is not met. The CHANGELOG says so.
- No public API changed, so `tests/public_api.rs` and `ZOBRIST_VERSION` are
  untouched and no pin was added.

## Landed plans and crate-private shape

Only plan 1 landed (`report_wishlist4_1.md`). Plan 2 adds no feature.

`src/board.rs`:

- `CASTLING_RIGHTS_LOST: [u8; 65]` — `A1 = WQ_CASTLE`,
  `E1 = WK_CASTLE | WQ_CASTLE`, `H1 = WK_CASTLE`, `A8 = BQ_CASTLE`,
  `E8 = BK_CASTLE | BQ_CASTLE`, `H8 = BK_CASTLE`; every other square,
  including index 64 (`Square::NONE`), is `0`.
- `pub(crate) fn castling_rights_after(old_rights, from, to, is_capture,
  post_blast) -> u8`:
  - `old_rights == 0` returns `0` immediately;
  - `rights = old_rights & !CASTLING_RIGHTS_LOST[from as usize]`;
  - on a capture, `rights &= !CASTLING_RIGHTS_LOST[to as usize]`, then `0`
    early return if no rights remain;
  - otherwise the original six post-blast checks run in the original order.
- Signature, visibility and all call sites (`do_move`, `hash_after`,
  `child_view`, `child_effect_with_occupancy`) are unchanged.
- Safe indexing only; no new `unsafe`, no `unsafe-optimizations`-gated branch,
  no allocation.

Measurement-only scaffolding from plan 1 (test-only reference function,
`#[inline(never)]` builds, temporary `#[ignore]` probe) is not in the shipped
tree. `examples/castling_probe.rs` and the separate `hotpath_bench` split table
are measurement tools; examples are excluded from the package.

## Combined differential

Re-run on the final integration tree with the same corpus as the wishlist-2/3
plans: the 41-position perft corpus, `conformance::CASES`,
`conformance::CHILD_CASES`, the effect/board fixtures, the edge fixtures and
the seeded play-outs.

`cargo test --test castling_rights -- --nocapture`:

```text
15021 positions (13237 rights-zero, 1784 rights-nonzero, 1158 partial,
12592 with quiet back-rank moves), 285648 candidates,
home captures [H1=132, A1=32, E1=49, H8=70, A8=201, E8=78],
381 castling, 38 en passant, 0 mismatches
```

- For every pseudo-legal move, `post_move(...).castling_rights()`,
  `hash_after`, `hash_after_with` (both modes) and `child_effect(...).key`
  (both modes) were compared with a cloned `do_move` child.
- The parent FEN was compared before and after every query; no speculative
  query mutated the board.
- The fixture set covers all six home squares, zero rights, full and partial
  rights, castling, en passant, quiet back-rank moves, and captures elsewhere
  whose blast removes a home square.
- The exhaustive helper test compares the new body with a test-only copy of the
  pre-`W11` body on **5,408,000** inputs (16 rights values × 65 `from` × 65
  `to` × capture flag × post-blast variants, plus every subset of the six home
  squares emptied and wrong-piece cases): **zero differences**. It passes in
  the default and `--all-features` runs.
- Existing suites remain green: `tests/child_state.rs` (7),
  `tests/child_effect.rs` (6), `tests/effects.rs` (12),
  `tests/post_move.rs` (5), `tests/fen_lichess.rs` (9), and the rest of the
  index list.

## Release gates (final tree, version 2.11.1)

| Gate | Result |
| --- | --- |
| `cargo test` | pass: 204 unit + 21 integration binaries, 0 failures |
| `cargo test --all-features` | pass, 0 failures |
| `cargo test --release` | pass, 0 failures |
| `cargo clippy --all-targets -- -D warnings` | pass |
| `cargo clippy --all-targets --features unsafe-optimizations -- -D warnings` | pass |
| `cargo fmt --check` | pass |
| `RUSTDOCFLAGS="-D warnings" cargo doc --all-features --no-deps` | pass |
| `cargo test --doc` | pass: 18 doctests |
| `cargo run --release --example verify_perft 5` | 41/41, 6.134 s |
| depth-6 release run | 41/41 in both feature configurations |
| `cargo package --list --allow-dirty` | 43 files; new test included, examples excluded |
| `cargo publish --dry-run --allow-dirty` | pass; upload aborted by dry run |

Perft against the 2.11.0 baseline (release, `taskset -c 2`; depth-5 medians of
three interleaved runs, depth 6 one run each):

| Config | Depth | Baseline s | 2.11.1 s | Ratio |
| --- | ---: | ---: | ---: | ---: |
| default | 5 | 6.089 | 6.012 | 0.987× |
| unsafe | 5 | 6.115 | 6.063 | 0.992× |
| default | 6 | 179.009 | 175.438 | 0.980× |
| unsafe | 6 | 178.211 | 175.904 | 0.987× |

No perft regression; all runs were 41/41.

## Combined benchmark

Commands are given verbatim; all runs used `taskset -c 2` and alternated the
saved 2.11.0 baseline binary with the 2.11.1 binary in the same session.

### Fixed ten-FEN probe

`castling_probe MODE 300 7`, median of 31 alternating pairs (`do-move` rows:
15 pairs). Nodes: 10 FENs, 288 pseudo-legal calls.

| Config | Mode / row | Baseline ns | 2.11.1 ns | Ratio |
| --- | --- | ---: | ---: | ---: |
| default | child-occ | 20.015 | 17.358 | 0.867× |
| default | hash_after | 20.408 | 17.080 | 0.837× |
| default | do_move | 33.917 | 27.315 | 0.805× |
| default | clone | 4.860 | 4.860 | 1.000× |
| unsafe | child-occ | 23.019 | 19.947 | 0.867× |
| unsafe | hash_after | 21.021 | 16.877 | 0.803× |
| unsafe | do_move | 33.986 | 27.407 | 0.806× |
| unsafe | clone | 4.859 | 4.857 | 1.000× |

The clone row is unchanged, so the `do_move` reduction is not a clone effect.

### `hotpath_bench 9 8` castling-rights split

Median of 7 alternating runs, default configuration. Corpus: 77 nodes,
1,724 moves. Playouts: 38,700 nodes, 835,794 moves.

| Dataset / row | effect-occ base | effect-occ new | Ratio | hash_after base | hash_after new | Ratio |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| corpus rights-zero | 28.62 | 26.48 | 0.925× | 13.94 | 12.97 | 0.930× |
| corpus rights-nonzero | 28.35 | 26.82 | 0.946× | 14.45 | 13.51 | 0.935× |
| corpus capture | 55.54 | 44.32 | 0.798× | 20.52 | 18.97 | 0.924× |
| corpus non-capture | 25.70 | 24.38 | 0.949× | 13.55 | 12.57 | 0.928× |
| corpus home-touch | 27.86 | 25.67 | 0.921× | 15.59 | 12.54 | 0.804× |
| playouts rights-zero | 35.44 | 33.24 | 0.938× | 20.67 | 19.59 | 0.948× |
| playouts rights-nonzero | 32.35 | 30.12 | 0.931× | 17.49 | 16.52 | 0.945× |
| playouts capture | 103.81 | 95.11 | 0.916× | 56.07 | 54.09 | 0.965× |
| playouts non-capture | 32.35 | 30.83 | 0.953× | 20.17 | 19.34 | 0.959× |
| playouts home-touch | 52.62 | 50.50 | 0.960× | 37.23 | 31.46 | 0.845× |

No split row regresses; the capture and home-touch rows gain the most, as
expected from the capture-destination AND and the early return.

### `effect_bench 5 1000 2000`

Median of 5 alternating runs. Positions: `deep-win`, `middlegame-13`,
`middlegame-21`.

| Config | Position | post_move base→new | Ratio | post_move_and_key base→new | Ratio | hash_after base→new | Ratio |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| default | deep-win | 43→36 | 0.837× | 57→51 | 0.895× | 20→19 | 0.950× |
| default | middlegame-13 | 44→38 | 0.864× | 58→52 | 0.897× | 19→19 | 1.000× |
| default | middlegame-21 | 48→42 | 0.875× | 64→56 | 0.875× | 21→19 | 0.905× |
| unsafe | deep-win | 43→36 | 0.837× | 56→51 | 0.911× | 19→18 | 0.947× |
| unsafe | middlegame-13 | 43→38 | 0.884× | 57→52 | 0.912× | 19→18 | 0.947× |
| unsafe | middlegame-21 | 48→41 | 0.854× | 62→56 | 0.903× | 20→19 | 0.950× |

### Instruction counts

Shipped profiling build, `valgrind --tool=callgrind` on
`castling_probe child 20 3` (no `#[inline(never)]`):

| Config | Baseline Ir | 2.11.1 Ir | Delta |
| --- | ---: | ---: | ---: |
| default | 2,526,210 | 2,297,022 | −9.07% |
| unsafe | 2,465,531 | 2,281,431 | −7.47% |

The shipped build has no `castling_rights_after` function symbol (the helper is
inlined); the only annotation hits are source-line references with zero cost.
The whole-probe counts include setup and loop overhead.

Measurement-only `#[inline(never)]` build (helper forced out of line, probe
`child 20 3`):

| Build | Calls | Helper self Ir | Ir/call |
| --- | ---: | ---: | ---: |
| 2.11.0 baseline | 21,900 (two symbols) | 451,140 | 20.60 |
| 2.11.1 | 16,740 | 177,060 | 10.58 |

The 2.11.1 figure `10.58` reproduces plan 1 exactly. Plan 1 reported a baseline
of `26.95` using a different two-symbol/call accounting; this run's baseline is
`20.60`. Under either accounting the helper reduction is at least **48.6%**,
far above the 10% gate. The `child_effect_with_occupancy` body is unchanged
(plan 1's `102.40` self Ir/call); its absolute `≤ 31` target is still missed.

`perf stat -e instructions:u`, probe `child 200 5`:

| Config | Baseline | 2.11.1 | Delta |
| --- | ---: | ---: | ---: |
| default | 36,197,990 | 32,451,296 | −10.35% |
| unsafe | 35,038,169 | 30,809,041 | −12.07% |

This host exposes Apple `firestorm` and `icestorm` PMUs; only
`apple_icestorm_pmu/instructions/u` counted (`firestorm` reported
`<not counted>`), so these are the counted-core figures for the exact command
above.

## Package

`git diff --stat` on the release tree:

```text
 CHANGELOG.md | 34 ++++++++++++++++++++++++++++++++++
 Cargo.toml   |  2 +-
 README.md    |  2 +-
 3 files changed, 36 insertions(+), 2 deletions(-)
```

- `Cargo.toml`: version only, `2.11.0` → `2.11.1`.
- `README.md`: dependency snippet only, `2.11.0` → `2.11.1`.
- `CHANGELOG.md`: the `2.11.1` `### Changed` section; it names only the
  landed castling-rights shape, states that the cascade and all answers/keys/
  perft/FEN/terminality/`ZOBRIST_VERSION` are unchanged, gives the local
  instruction and wall summary, and says `W11` remains open.
- No source, test, example, feature or dependency change in this plan.

`cargo package --list --allow-dirty`: **43 files**, 1.2 MiB (276.0 KiB
compressed). It contains `src/**`, all `tests/*.rs` including
`tests/castling_rights.rs`, `tests/*.md`, `tests/data/*.tsv`, `Cargo.lock`,
`README.md`, `CHANGELOG.md` and `LICENSE`. It contains **no** `examples/`
entry, so the new `castling_probe` and the modified `hotpath_bench` are
intentionally excluded. `Cargo.lock` has no diff and no dependency was added.

`cargo publish --dry-run --allow-dirty` packages and verifies
`atomic-movegen v2.11.1` successfully and aborts the upload as a dry run. The
`--allow-dirty` flag is required only because the plan forbids committing; the
three release-text files are the only uncommitted changes.

## Owner handoff

Manual publish checklist (not performed by this plan):

1. Review the combined differential and benchmark tables above.
2. Review the diff (`Cargo.toml`, `CHANGELOG.md`, `README.md`) and confirm no
   source/test/public-API change is in the release commit.
3. Confirm `castling_rights_after` is still `pub(crate)` and
   `tests/public_api.rs` is unchanged.
4. Commit the three release-text files and tag `v2.11.1`.
5. `cargo publish` from the owner's account, then verify the docs.rs build.

Downstream `M7` handoff (outside this repository, not modified here):

- Trigger the owner-side `M7` plan/report.
- Update the downstream pin and `PROVENANCE.md` to `2.11.1`.
- Run the downstream differential and gates.
- Record a same-session `MD` row.
- Do not claim the downstream `470M1` result, the `.pvr`, or the proof checker
  from this report; they were not measured here.

## Problems encountered and deviations

- **Noisy wall clock.** The host shows two stable frequency states, roughly
  2× apart, even with `taskset -c 2`. A 15-pair default `child` session gave
  0.880×, another gave 0.729×, and a 31-pair session gave 0.867×. All reported
  probe ratios are medians of alternating pairs; the clone row is 1.000× and
  the matched-state ratio is stable at ~0.87×. Ratios, not absolute ns, are the
  gate.
- **Callgrind symbol splitting.** The baseline `#[inline(never)]` build still
  emits two helper symbols (`castling_rights_after` and `...'2`) with different
  call counts; the new build emits one. Self instructions were summed per
  symbol and divided by the summed calls. Plan 1's baseline `26.95` and this
  run's `20.60` use different accounting; both pass the relative gate and the
  new `10.58` matches plan 1.
- **`perf` PMU limitation.** `firestorm` instructions were not counted on this
  host, so the reported `instructions:u` values are `icestorm` only. The
  command, batch size and counter name are stated with the table.
- **No saved `verify_perft` baseline binary.** Plan 1 saved probe and bench
  binaries but not `verify_perft`. The baseline was rebuilt from the
  pre-plan-1 `/tmp/atomic_base` tree after verifying its `src/board.rs` is
  byte-identical to `75ce44a:src/board.rs`.
- **Package commands need `--allow-dirty`.** The plan forbids committing, and
  `cargo package`/`cargo publish --dry-run` refuse uncommitted changes without
  the flag.
- **Temporary instrumentation.** To report partial-rights and quiet-back-rank
  position counts, `tests/castling_rights.rs` was instrumented locally, run, and
  restored byte-for-byte; the shipped test is unchanged.
- **Plan 1's child-effect target.** `child_effect_with_occupancy` remains at
  plan 1's local `102.40` self / `112.64` combined Ir/call; the wishlist's
  `≤ 31` absolute target is not met. This is recorded, not hidden.

## Unresolved parts and missing tests

- `W11` is not fully accepted: the `child_effect_with_occupancy ≤ 31` absolute
  target remains unresolved.
- No CI guard exists for the instruction/wall probe; it is a manual tool. The
  exhaustive unit test and `tests/castling_rights.rs` are the permanent
  correctness guards.
- `do_move` and `child_effect_with_occupancy` still build the `post_blast`
  array before the helper can return early. Guarding that construction was out
  of scope for plan 1 and remains a separate measured change.
- No new correctness test was invented; plan 1 left no coverage gap.

## Next steps

1. Owner reviews, commits, tags and publishes `2.11.1`.
2. Downstream `M7`: pin/`PROVENANCE.md` update, differential, gates and `MD`
   row.
3. A further `W11` shape (for example, guarding the `post_blast` construction)
   must be measured as its own change before the absolute child-effect target
   can be claimed.
