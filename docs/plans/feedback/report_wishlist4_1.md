# Report — plan 1: castling-rights fast path (W11)

Status: **landed**, exact, and the decisive relative experiment passes.
`castling_rights_after` is at the local absolute target; the wishlist's
`child_effect_with_occupancy ≤ 31` absolute target is **not** met on this host,
so `W11` stays open for a further shape even though the change is exact and
measurably faster.

All numbers below were produced on one aarch64 container host
(8 vCPUs, `schedutil`, `rustc`/`clippy` 1.100.0). Absolute numbers are not
portable; same-session ratios are the gate.

## Landed shape

`src/board.rs`:

- New crate-private `CASTLING_RIGHTS_LOST: [u8; 65]`, built from the existing
  `WK_CASTLE`/`WQ_CASTLE`/`BK_CASTLE`/`BQ_CASTLE` constants:

  | square | mask |
  | --- | --- |
  | `A1` | `WQ_CASTLE` |
  | `E1` | `WK_CASTLE \| WQ_CASTLE` |
  | `H1` | `WK_CASTLE` |
  | `A8` | `BQ_CASTLE` |
  | `E8` | `BK_CASTLE \| BQ_CASTLE` |
  | `H8` | `BK_CASTLE` |
  | every other square, including index 64 (`Square::NONE`) | `0` |

- `castling_rights_after` keeps its signature and `pub(crate)` visibility:
  - `old_rights == 0` returns `0` immediately;
  - `rights = old_rights & !CASTLING_RIGHTS_LOST[from as usize]`;
  - on a capture, `rights &= !CASTLING_RIGHTS_LOST[to as usize]`, then return
    `0` immediately if no rights remain;
  - otherwise the six post-blast checks run in the original order and with the
    original guards.
- The helper's doc comment now states the zero-rights early return, the
  65-entry table, the shared origin/destination table, and the `NONE` entry.
- No call site, public API, `Always`/`Legal` key table, `ZOBRIST_VERSION`,
  move order, FEN output or terminality code changed.
- Safe indexing only; no new `unsafe` and no `unsafe-optimizations`-gated
  branch. The shipped function carries no inline attribute (the measurement-only
  `#[inline(never)]` was removed).

`examples/hotpath_bench.rs` gains a separate, compact castling-rights split
table (rights zero/non-zero, capture/non-capture, home-square touch) for the
existing `child_effect_with_occupancy` and `hash_after` rows. Existing row
names and columns are untouched; the flags are classified before the timed
loops.

`examples/castling_probe.rs` is a fixed ten-FEN probe (`child`, `hash`,
`do-move` modes) for wall and callgrind A/B. The `do-move` mode reports the
clone-only row separately.

## Equivalence argument

Let `L(s)` be the rights a move touching `s` can lose. The old origin branches
cleared exactly `L(from)`; the old capture-destination branches cleared exactly
`L(to)`. Both rules use the same `L`, so one table serves both. Set difference
commutes:

```text
R1 = R & !L(from) & (is_capture ? !L(to) : !0)
```

The post-blast cascade `C` only clears bits and is applied only on a capture.
Therefore `R1 == 0` implies `C(R1) == 0`, which makes both early returns exact.
`L` and `C` never touch non-castling bits, so unknown bits survive. Index 64 is
zero, so `Square::NONE` keeps the old no-op behavior instead of panicking.

## Tests and input counts

`src/board.rs` (unit):

- `castling_rights_after_reference` is a test-only copy of the pre-`W11` body.
- `castling_rights_after_matches_reference_exhaustively` compares the new
  helper with the reference on:
  - `16 × 65 × 65 × 2 × 2 = 270,400` first-matrix calls (every rights value,
    every `from`/`to` including `NONE`, both capture flags, two post-blast
    arrays);
  - `16 × 65 × 65 × 64 = 4,326,400` capture-cascade calls (every subset of the
    six home squares emptied);
  - `6 × 2 × 16 × 65 × 65 = 811,200` wrong-piece calls (one wrong color and one
    wrong type per home slot).
  - Total: **5,408,000** comparisons, zero differences.
- Targeted tests cover the table entries, zero rights, quiet origin rules,
  capture-destination rules, each cascade branch, `NONE` no-ops, preservation of
  non-castling bits, and the subset property.

`tests/castling_rights.rs` (new public-call-site differential): for every
pseudo-legal move of the 41-position corpus, the fixtures and the seeded
play-outs, it compares a cloned `do_move` child with
`EffectContext::post_move(...).castling_rights()`, `hash_after`,
`hash_after_with` (both modes), and `child_effect(...).key` (both modes), and
checks the parent FEN is unchanged. Observed:

```text
15021 positions (13237 rights-zero), 285648 candidates,
home captures [H1=132, A1=32, E1=49, H8=70, A8=201, E8=78],
381 castling, 38 en passant, 0 mismatches
```

All existing suites remain green: `cargo test`, `cargo test --all-features`,
`cargo test --release`, `cargo clippy --all-targets -- -D warnings`,
`cargo clippy --all-targets --features unsafe-optimizations -- -D warnings`,
`cargo fmt --check`, `RUSTDOCFLAGS="-D warnings" cargo doc --all-features
--no-deps`, `cargo test --doc`, and `verify_perft` 41/41 at depths 5 and 6.

## Instruction census

Measurement-only builds added `#[inline(never)]` to the measured functions and
a temporary `#[ignore]` probe test; both were removed before landing. The
shipped profiling build has **no `castling_rights_after` symbol** (0 `fn=`
entries) in either feature configuration, i.e. the function is inlined with no
call.

| Row | Baseline | New | Delta | Method |
| --- | ---: | ---: | ---: | --- |
| `castling_rights_after` self Ir/call | 26.95 | **10.58** | **−60.7%** | measurement-only out-of-line, 27,900 calls over the ten-FEN child-effect probe |
| `child_effect_with_occupancy` self Ir/call | 102.40 | 102.40 | 0% | same build, body unchanged; helper counted separately |
| combined per `child_effect` call | 128.50 | **112.64** | **−12.34%** | self + helper / 28,800 calls |
| shipped probe `child 20 3`, default | 2,526,210 Ir | 2,341,232 Ir | −7.32% | callgrind, whole probe |
| shipped probe `child 20 3`, `unsafe-optimizations` | 2,465,488 Ir | 2,231,412 Ir | −9.49% | callgrind, whole probe |
| `perf stat` user instructions, `child 200 5`, `unsafe` | 41,168,642 | 30,971,207 | −24.8% | `perf stat -e instructions:u` |
| `perf stat` user instructions, `child 200 5`, default | 41,433,652 | 32,693,545 | −21.1% | `perf stat -e instructions:u` |

The whole-probe figures include setup and loop overhead; the function-level
reduction is the 12.34% row. The helper's out-of-line number meets the
wishlist's `≤ 16` target. `child_effect_with_occupancy`'s local number (102.4
self, 112.6 including the helper) does **not** meet `≤ 31`; the local
measurement forces the whole function out of line and includes its casualty and
key work, so it is not directly comparable to the downstream figure, but the
absolute target is still recorded as missed here.

## Wall measurements

Probe (`castling_probe MODE 300 7`, `taskset -c 2`, median of 11 interleaved
baseline/new runs; the host is noisy without pinning, where medians moved by up
to 2×):

| Config | Mode | Baseline ns | New ns | Ratio |
| --- | --- | ---: | ---: | ---: |
| `unsafe` | child | 18.99 | 16.46 | 0.867× |
| `unsafe` | hash | 17.45 | 14.05 | 0.806× |
| `unsafe` | do-move | 33.89 | 27.38 | 0.808× |
| default | child | 19.54 | 17.18 | 0.879× |
| default | hash | 16.88 | 14.10 | 0.835× |
| default | do-move | 33.94 | 27.32 | 0.805× |

`hotpath_bench 9 8` castling-rights split (default configuration; the
`unsafe-optimizations` run agrees within noise):

| Dataset / row | effect-occ baseline | effect-occ new | hash_after baseline | hash_after new |
| --- | ---: | ---: | ---: | ---: |
| corpus rights-zero | 28.60 | 26.39 | 13.89 | 12.94 |
| corpus rights-nonzero | 28.34 | 26.85 | 14.37 | 13.42 |
| corpus capture | 55.74 | 43.65 | 20.46 | 18.96 |
| corpus home-touch | 28.03 | 25.74 | 15.47 | 12.51 |
| playouts rights-zero | 35.34 | 33.20 | 20.68 | 19.68 |
| playouts rights-nonzero | 32.23 | 30.38 | 17.47 | 16.69 |
| playouts capture | 103.94 | 95.33 | 56.80 | 54.64 |
| playouts home-touch | 52.66 | 50.55 | 37.22 | 31.35 |

`effect_bench 5 1000 2000` medians over its positions: `post_move` 44→38 ns
(default) and 43→38 ns (`unsafe`); `post_move_and_key` 58→52 ns and 57→52 ns;
`hash_after` 20→19 ns and 19→18 ns.

`verify_perft` (`taskset -c 2`): depth 5 median 6.090 s → 6.012 s; depth 6
177.717 s → 176.831 s; 41/41 passed in both configurations.

## Gate verdict

- **Exactness: PASS.** Exhaustive reference test, the new differential test, all
  existing differential suites, and 41/41 perft at depths 5 and 6.
- **Decisive relative experiment: PASS.** The two functions' combined per-call
  instructions fall 12.34% (≥ 10%), the helper alone falls 60.7%, and every wall
  row is faster (0.80–0.89×).
- **Helper absolute target: PASS** (10.58 ≤ 16 out-of-line).
- **`child_effect_with_occupancy` absolute target: MISSED** locally (102.4
  self / 112.6 combined vs ≤ 31).
- **Keys / `ZOBRIST_VERSION`: unchanged.** No key, FEN, move-order or
  terminality difference; the rights bitset is field-for-field equal to the
  reference on 5,408,000 inputs and to the clone oracle on 285,648 candidates.
- **No dependency, no new required `unsafe`, no allocation** on the claimed hot
  path.

Verdict: **pass with the child-effect absolute target missed.** The change is
exact and faster, so plan 2 may ship it as a patch (2.11.1), but `W11` should
stay open for a further shape that reaches the absolute child-effect target
rather than being claimed as fully accepted.

## Changed files

- `src/board.rs` — `CASTLING_RIGHTS_LOST`, rewritten `castling_rights_after`,
  doc comment, test-only reference, exhaustive and targeted unit tests. Also an
  unrelated, semantically identical clippy fix in `recomputed_hash` (see below).
- `tests/castling_rights.rs` — new public-call-site differential.
- `examples/castling_probe.rs` — new fixed ten-FEN probe.
- `examples/hotpath_bench.rs` — separate castling-rights split table.
- `docs/plans/feedback/report_wishlist4_1.md` — this report.

No public module, re-export, `Cargo.toml` feature or dependency changed.

## Problems encountered and deviations

- **Noisy wall clock.** Unpinned medians varied by up to 2× on identical
  binaries. All reported wall numbers were re-run with `taskset -c 2`, baseline
  and new interleaved, and are reported as medians (probe) or single same-pin
  runs (`hotpath_bench`, `effect_bench`, `verify_perft`). Ratios, not absolute
  ns, are the gate.
- **Callgrind function splitting.** The measurement-only `#[inline(never)]`
  build still produced two callgrind symbols (`…` and `…'2`) for the same
  function. Self instructions were summed across both and divided by the known
  call count. The shipped build has no helper symbol at all.
- **Pre-existing clippy failure.** With the installed clippy 1.100.0,
  `recomputed_hash`'s `for sq_idx in 0..64 { self.squares[sq_idx] }` tripped
  `needless_range_loop` on the untouched 2.11.0 source. The clippy gate cannot
  pass without addressing it, so it was rewritten as
  `for (sq_idx, &piece) in self.squares.iter().enumerate()`, which is
  semantically identical and not on the measured path. This is the only change
  outside the `W11` scope.
- **Downstream numbers not reproduced.** The wishlist's `13.26` calls/node,
  `18.32`/`35.48` instruction figures, `1.16%` share and the downstream `470M1`
  result cannot be reproduced from this tree; only local same-host figures are
  reported.

## Unresolved parts and missing tests

- The `child_effect_with_occupancy ≤ 31` absolute target remains unresolved.
- There is no CI regression guard for the instruction/wall probe; it is a manual
  measurement tool. The exhaustive unit test and the differential test are the
  permanent correctness guards.
- The `do_move` and `child_effect_with_occupancy` call sites still build the
  `post_blast` array before the helper can return early. Guarding that
  construction was explicitly out of scope for this plan and remains a separate
  measured change.

## Next steps for plan 2

1. Re-run the combined differential and the same measurement commands in one
   session and confirm the gate on the integration tree.
2. Decide the 2.11.1 patch release from the relative result; keep `W11` open
   because the child-effect absolute target is missed.
3. Do not publish, tag, update a downstream pin, `PROVENANCE.md`, or any `MD`
   row; do not claim the downstream `470M1` result.
4. If the absolute target is pursued later, measure guarding the `post_blast`
   construction and any further child-effect shape as separate changes.
