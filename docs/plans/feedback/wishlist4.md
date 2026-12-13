# Wishlist 4 — a castling-rights fast path for `atomic-movegen`

**Status:** a request list, not a plan. One item, `W11`, raised by the `speed`
plan 5 measurement ([`../speed/report5.md`](../speed/report5.md),
[`../speed/measurements/plan5/`](../speed/measurements/plan5/README.md)).
**Baseline:** `atomic-movegen` 2.11.0 (`0aaf958`, MIT), `unsafe-optimizations`.
**Supersedes nothing:** [`wishlist1.md`](wishlist1.md) stays open (`W4`
watchlist, `W5` only on a key-driven regression), [`wishlist2.md`](wishlist2.md)
is closed into 2.10.0 and [`wishlist3.md`](wishlist3.md) into 2.11.0.

**Protocol.** We own `golmman/atomic_movegen`, so an item is a request we may
implement upstream, not a commitment by this repository. A release enters
`470M1` only by an owner-triggered `planN.md`/`reportN.md`, a pin and
`PROVENANCE.md` update, the differential, the gates and a same-session bench
row. No fork, path dependency or implicit sync.

## Priority

| # | Ask | Expected saving | Priority | 2.11.0 |
| --- | --- | ---: | --- | --- |
| `W11` | castling-rights fast path in the child effect | ~0.3–1.0% of long-band wall | P2 | open |

## W11 — castling-rights fast path

**Why.** On the ten-FEN probe the adopted tree calls
`castling_rights_after` **13.26 times per node** at **18.32 instructions per
call** (callgrind, two passes identical; `child_effect_with_occupancy` is
**35.48** instructions per call at **81.20 calls per node**). On `dfc0` the
rights helper alone is **1.16%** of the run's instructions. The helper has no
early return and tests every origin and every capture destination in four
independent branches, then up to six `piece_on` reads on a capture. The
symbol-only profile of the release binary cannot see it: it is inlined into
our frames (`atomic_movegen::*` self is 0.67% there), so the callgrind census
is the measurement.

**Proposal (crate-side shape, names not binding).**

```rust
pub(crate) fn castling_rights_after(
    old_rights: u8, from: Square, to: Square,
    is_capture: bool, post_blast: &[Piece; 6],
) -> u8
```

- return `0` immediately when `old_rights == 0`;
- clear the rights a move from a home square can lose with one table indexed
  by `from` (one load and one AND for a non-capture);
- on a capture, also AND the table entry for `to`, return early if no rights
  remain, then keep the existing post-blast checks;
- keep the castling, en-passant and blast semantics exactly as they are.

**Measured prototype.** A local copy of 2.11.0 with only this change (no
product source, no pin) passes the crate's 196 unit tests. On the same ten-FEN
census it makes the helper fully inlined (no out-of-line call), lowers
`child_effect_with_occupancy` from **33.15 to 30.61** instructions per call on
the no-PGO debug builds, and lowers the two functions' instructions by
**13.84%** with the same nodes. The prototype is evidence, not a release.

**Acceptance.** Field-for-field equal to today's helper on the differential
corpus, the fixture positions and seeded play-outs; per-call instructions on
the ten-FEN probe at **≤ 16** when out-of-line, or inlined with no call, and
`child_effect_with_occupancy` at **≤ 31**; no key or `ZOBRIST_VERSION` change;
a whole-binary long-band A/B that is not worse. If the shape cannot go below
~16, say so and keep the item open.

**Decisive experiment.** Apply the patch to a local crate copy, run the crate
tests and the ten-FEN callgrind census, then build the prover and run a
same-session long-band A/B. Keep the ask only if the two functions' instructions
fall by at least 10% and the wall does not regress; integrate only through the
owner-triggered `M7` plan.

## Not asking for

- A change to capture, blast, castling, en-passant or post-blast semantics.
- A prover-side copy of the rights rule (`MD5`).
- A key or `ZOBRIST_VERSION` change.
- A second item: the only other out-of-line crate frame above 0.3% is
  `Board::is_pseudo_legal` (0.34% aggregate, 0.64% on `db6a`), and no cheaper
  shape for it is measured; `legal_in` is 0.22%, below the bar.
- An unreleased dependency: an item is usable only in a released version
  recorded by a plan and a provenance pin.
