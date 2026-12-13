# Plan 2 — integration, combined measurement and release gate

## Scope

This plan adds no wishlist feature. It integrates whatever plan 1 actually
landed, re-runs the combined differential and cost measurements, decides whether
`W11` earned a patch release, updates the release text, and produces the owner
handoff. It is the only plan that changes the release version.

Requirements served: the closing/release step of wishlist 4 `W11`. The wishlist's
protocol says a release becomes usable downstream only through an
owner-triggered plan/report, a pin and `PROVENANCE.md` update, the differential,
the gates and a same-session bench row. This plan produces the upstream crate
record only. It does not publish, tag, commit, or touch the downstream
repository or its pin/provenance files.

## Inputs and preconditions

Do not start until:

- `docs/plans/feedback/report_wishlist4_1.md` exists and states the gate
  verdict;
- if plan 1 shipped the fast path, the tree is green under the global gates in
  `docs/plans/feedback/plan_wishlist4_index.md`;
- the owner has confirmed that a patch release is acceptable for an internal,
  behavior-preserving performance change.

If plan 1 kept `W11` open, this plan still produces a short report and does not
bump the version or add release notes for the item.

## Current-tree assessment (synthesis)

The expected shape after plan 1, if the gate passed:

| Item | Expected landed state | Expected public surface |
| --- | --- | --- |
| `W11` | `CASTLING_RIGHTS_LOST` table, zero-rights early return, capture-destination AND, early return before the post-blast cascade, exhaustive unit test, `tests/castling_rights.rs`, `examples/castling_probe.rs` | none (crate-private) |
| Call sites | `do_move`, `hash_after`, `child_view`, `child_effect_with_occupancy` unchanged in signature and semantics | unchanged |
| Keys/perft | `Always`/`Legal` keys, move order, FEN, terminality, `ZOBRIST_VERSION`, 41/41 perft | unchanged |

The integration must confirm this from `report_wishlist4_1.md`, not assume it.

## Decisions and pushback

1. **A patch release only.** The change is internal and behavior-preserving. If
   any existing perft value, move order, FEN output, terminality answer,
   `Always`/`Legal` key or `ZOBRIST_VERSION` changed, the change is not a
   candidate for this release and must be reverted before this plan runs. There
   is no “mostly unchanged” exception.

2. **No release for an unmeasured or reverted `W11`.** If the fast path is
   exact but does not beat the current helper on the decisive experiment, or
   regresses the wall beyond the global blocker, plan 1 keeps `W11` open. This
   plan then does not bump `Cargo.toml` and does not mention the fast path in
   `CHANGELOG.md`/`README.md`.

3. **No public-API pin is added.** There is no new public item, so
   `tests/public_api.rs` stays unchanged. The release pin for this change is the
   new `tests/castling_rights.rs` differential plus the existing child/effect
   suites; the report must name them.

4. **No whole-binary or downstream claim.** The combined benchmark is this
   crate's `castling_probe`, `hotpath_bench` and `effect_bench` on this host. It
   cannot reproduce the downstream ten-FEN probe, the `core`/`easy-win`/
   `deep-win` runs, the `.pvr`, or the proof checker. The report may compare
   same-host instruction diagnostics with the wishlist's prototype; it must not
   state a downstream tree, node count, wall-clock multiplier, or acceptance
   rate.

5. **No new dependency, no new `unsafe`, no search API.** Nothing in the release
   gate relaxes the crate's engineering constraints. Profiling remains an
   external command, not a dependency.

6. **The absence of the cited plan-5 artifacts is recorded.** The wishlist cites
   `../speed/report5.md` and `measurements/plan5/`, which are not in this tree.
   The release notes may name `W11` as the requested item, but they must not
   present those external totals as locally verified.

## Implementation

1. **Collect the landed set.** From `report_wishlist4_1.md`, list:
   - whether the fast path shipped or `W11` stayed open;
   - the exact table contents and early-return shape;
   - the measured `castling_rights_after` and
     `child_effect_with_occupancy` instructions and wall rows;
   - the new test and example files;
   - any deviation from plan 1 and the measurement that motivated it.

   Do not infer a landing from a plan that has no report.

2. **Re-run the combined differential.**
   - One run over the 41-position perft corpus, conformance cases,
     `CHILD_CASES`, effect/board fixtures, edge fixtures and seeded play-outs.
   - For every pseudo-legal move, compare `post_move(...).castling_rights()`,
     `hash_after`, `hash_after_with` and `child_effect` against a cloned
     `do_move` child.
   - Confirm the exhaustive helper test still passes under both feature sets.
   - Confirm the board is not mutated by any speculative query.
   - Confirm the fixture table still covers all six home squares, zero rights,
     partial rights, castling, en passant, quiet back-rank moves and captures
     whose blast removes a home square.

3. **Re-run the cost measurements.**
   - `cargo run --release --example castling_probe` in `child`, `hash` and
     `do-move` modes on the fixed ten-FEN list, both with default features and
     with `--features unsafe-optimizations` (the wishlist baseline).
   - `cargo run --release --example hotpath_bench 9 8` and the compact
     castling-rights split.
   - `cargo run --release --example effect_bench` with the stable arguments.
   - `cargo run --release --example verify_perft 5` (and `6` when time permits).
   - `valgrind --tool=callgrind` on the `profiling` build of the probe, with the
     same commands as plan 1, for the helper and child-effect self instructions.
   - `perf stat -e instructions:u` on the probe when available and stable;
     report the command and batch size.
   - Same-session A/B against the baseline binary saved by plan 1; report the
     median of repeated alternating runs, absolute ns, ratios and node counts.

4. **Run the release gates.**
   - `cargo test`
   - `cargo test --all-features`
   - `cargo test --release`
   - `cargo clippy --all-targets -- -D warnings`
   - `cargo clippy --all-targets --features unsafe-optimizations -- -D warnings`
   - `cargo fmt --check`
   - `RUSTDOCFLAGS="-D warnings" cargo doc --all-features --no-deps`
   - `cargo test --doc`
   - `cargo run --release --example verify_perft` (41/41; depth 5 minimum,
     depth 6 if time permits)
   - all integration suites listed in
     `docs/plans/feedback/plan_wishlist4_index.md`
   - `cargo package --list`
   - `cargo publish --dry-run` (owner-approved dry run; no network publish)
   - perft timing (`--release`, three medians) against the 2.11.0 baseline. A
     regression above ~2% is a blocker, not a note.

5. **Decide the release.**
   - If plan 1's decisive experiment passed and every gate above is green,
     prepare `2.11.1`.
   - If plan 1's relative gate passed but the wishlist's absolute `≤ 16`/`≤ 31`
     targets were missed, the release may still ship as a measured improvement,
     but the CHANGELOG and report must say the absolute target was missed and
     `W11` remains open for a further shape.
   - If plan 1 failed or was reverted, do not bump the version and do not add a
     release note for `W11`.

6. **Update the release text.**
   - `Cargo.toml`: version `2.11.1` only if the fast path shipped and passed its
     gate. Otherwise leave the version unchanged.
   - `CHANGELOG.md`: a `2.11.1` section with a `### Changed` entry (or
     `### Performance` when the table is appropriate) naming only the landed
     change. State that the castling-rights transition now returns early for
     zero rights and uses one 65-entry square table for origin and
     capture-destination clearing; that the post-blast cascade is unchanged;
     and that no existing answer, key, move order, perft value, FEN output,
     terminality answer or `ZOBRIST_VERSION` changed. Include the same-host
     instruction and wall summary, explicitly labelled as local and not a
     downstream claim. If `W11` stayed open, add no `2.11.1` entry for it.
   - `README.md`: update the dependency snippet if it names `2.11.0`. No
     hot-path feature bullet is needed because there is no public API change;
     add one only if plan 1 added a public-facing measurement note that the
     README already advertises.
   - `src/lib.rs`: no change expected; verify no public docs drifted.
   - `docs/plans/feedback/plan_wishlist4_index.md`: if the release decision
     differs from the planned 2.11.1, record the verdict in the final report
     rather than rewriting the plan retroactively.

7. **Package check.** Confirm the `include` list still contains the source,
   tests, markdown/data and no examples; confirm the new test is in the packaged
   test set; confirm the new example is intentionally excluded from the package;
   confirm no new dependency entered `Cargo.lock`.

8. **Produce the handoff and owner checklist.** It is not a publish action:
   - review the combined differential and benchmark tables;
   - review the diff, changelog and the new regression test;
   - confirm the helper is still crate-private and no public API pin changed;
   - tag and publish from the owner's account;
   - downstream: trigger the owner-side `M7` plan/report, update the pin and
     `PROVENANCE.md`, run the differential/gates and record a same-session `MD`
     row. None of those files live in this repository or are modified by this
     plan.

## Tests and measurement summary

The combined differential is the release proof. The report must include:

- number of positions and candidate moves checked;
- number of positions with rights, zero rights, partial rights, captures on each
  home square, castling, en passant, and quiet back-rank moves;
- the exhaustive helper test's input counts and the number of differences
  (expected zero);
- the combined benchmark table with absolute ns, same-session ratios, optional
  instruction counts, and the exact commands;
- perft node counts and timings;
- the `tests/castling_rights.rs`, `tests/child_state.rs`,
  `tests/child_effect.rs`, `tests/effects.rs`, `tests/post_move.rs` and
  `tests/fen_lichess.rs` results.

No new correctness test is invented here unless plan 1 left a gap; in that case
`report_wishlist4_1.md` and its test suite are amended first.

## Files to touch

- `Cargo.toml` — version only, if a release is warranted.
- `CHANGELOG.md` — the `2.11.1` release text, only if released.
- `README.md` — dependency snippet/version only, if released.
- `docs/plans/feedback/report_wishlist4_2.md` — final report.
- No new dependency, no new source module, no new `unsafe`, no public API pin.

## Non-goals

- No feature work, no re-litigating a plan that was reverted or kept open, and
  no second wishlist item.
- No change to the helper's signature, the public API, keys, perft, move order,
  FEN output, terminality or `ZOBRIST_VERSION`.
- No downstream pin, `PROVENANCE.md`, `M7` plan, `.pvr` or proof-checker work.
- No whole-binary or downstream performance claim.
- No new dependency, no new required `unsafe`, no allocation on the hot path.

## Final task

Write `docs/plans/feedback/report_wishlist4_2.md` with:

- the final release version (or “no release”) and the reason;
- the landed plans and the exact crate-private shape;
- the combined differential counts and results;
- the combined benchmark table with commands, medians, ratios and optional
  instruction counts;
- the package diff and `cargo package --list`/dry-run results;
- the owner's manual publish checklist and the downstream `M7` handoff;
- problems encountered, deviations from the plan, unresolved parts, missing
  tests and next steps.
