//! Fixed ten-FEN probe for the castling-rights transition (`W11`).
//!
//! The probe parses the fixed FEN list once, populates a [`StateInfo`] and the
//! [`Counts`] once, generates the pseudo-legal moves once, and then repeatedly
//! calls one of three cost centres over every move:
//!
//! - `child`: [`Board::child_effect_with_occupancy`] with a precomputed
//!   occupancy (the speculative child-rights call site in `src/effects.rs`);
//! - `hash`: [`Board::hash_after`] (the key call site in `src/board.rs`);
//! - `do-move`: clone the board, play the move on the clone, and drop it (the
//!   mutating call site in `Board::do_move`). A second `clone` row measures the
//!   clone alone so the clone cost is visible and not attributed to `do_move`.
//!
//! Usage:
//!
//! ```sh
//! cargo run --release --example castling_probe [child|hash|do-move] [passes] [repeats]
//! ```
//!
//! Defaults are `child 200 9`. The timed loop is allocation-free; only the
//! `do-move` mode allocates, through the explicit clone it measures.

use atomic_movegen::movegen::generate_pseudo_legal;
use atomic_movegen::{Bitboard, Board, Counts, EnPassantMode, Move, MoveList, StateInfo};
use std::hint::black_box;
use std::time::Instant;

/// The fixed probe positions. They deliberately cover the start position, a
/// capture-rich middlegame, full, partial and absent castling rights, captures
/// on home squares, an endgame, a promotion position and an en-passant target.
const FENS: [&str; 10] = [
    // Start position: every right set, only quiet back-rank moves available.
    "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
    // Kiwipete: a capture-rich middlegame with all four rights.
    "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
    // A bare castling board with all rights.
    "r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1",
    // The same placement with no rights at all (the zero-rights early return).
    "r3k2r/8/8/8/8/8/8/R3K2R w - - 0 1",
    // Partial rights: white king-side and black queen-side.
    "r3k2r/8/8/8/8/8/8/R3K2R w Kq - 0 1",
    // Captures that land on H8 and H1 (the queens also attack other home
    // squares), exercising the capture-destination table entry.
    "r3k2r/6Q1/8/8/8/8/6q1/R3K2R w KQkq - 0 1",
    // A rook endgame with an active rook on the fourth rank.
    "8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1",
    // Promotion-heavy board: every pawn on the seventh can promote.
    "n1n5/PPPk4/8/8/8/8/4Kppp/5N1N w - - 0 1",
    // An en-passant target.
    "rnbqkbnr/ppp1pppp/8/3p4/4P3/8/PPPP1PPP/RNBQKBNR w KQkq d6 0 2",
    // Black to move on the bare castling board (the black call sites).
    "r3k2r/8/8/8/8/8/8/R3K2R b KQkq - 0 1",
];

struct Entry {
    fen: &'static str,
    board: Board,
    occupied: Bitboard,
    counts: Counts,
    moves: Vec<Move>,
}

fn entries() -> Vec<Entry> {
    let mut state = StateInfo::new();
    let mut entries = Vec::with_capacity(FENS.len());
    for fen in FENS {
        let board = Board::from_fen(fen).expect("probe FEN must parse");
        board.populate_state(&mut state);
        let occupied = board.occupied();
        let counts = board.counts();
        let mut list = MoveList::new();
        generate_pseudo_legal(&board, &mut list);
        let moves = list.as_slice().to_vec();
        entries.push(Entry {
            fen,
            board,
            occupied,
            counts,
            moves,
        });
    }
    entries
}

fn median(samples: &mut [f64]) -> f64 {
    samples.sort_by(f64::total_cmp);
    samples[samples.len() / 2]
}

/// Run `f` in `repeats` batches of `passes` full move-list passes and return
/// the median nano-seconds per call (one call is one move).
fn bench(mut f: impl FnMut(), calls: usize, passes: usize, repeats: usize) -> f64 {
    assert!(calls > 0);
    let mut samples = Vec::with_capacity(repeats);
    for _ in 0..repeats {
        let start = Instant::now();
        for _ in 0..passes {
            f();
        }
        let ns = start.elapsed().as_nanos() as f64 / (passes * calls) as f64;
        samples.push(ns);
    }
    median(&mut samples)
}

fn run_child(entries: &[Entry], passes: usize, repeats: usize) -> f64 {
    let calls: usize = entries.iter().map(|entry| entry.moves.len()).sum();
    bench(
        || {
            for entry in entries {
                for &m in &entry.moves {
                    black_box(entry.board.child_effect_with_occupancy(
                        black_box(m),
                        black_box(entry.occupied),
                        entry.counts,
                        EnPassantMode::Always,
                    ));
                }
            }
        },
        calls,
        passes,
        repeats,
    )
}

fn run_hash(entries: &[Entry], passes: usize, repeats: usize) -> f64 {
    let calls: usize = entries.iter().map(|entry| entry.moves.len()).sum();
    bench(
        || {
            for entry in entries {
                for &m in &entry.moves {
                    black_box(entry.board.hash_after(black_box(m)));
                }
            }
        },
        calls,
        passes,
        repeats,
    )
}

fn run_do_move(entries: &[Entry], passes: usize, repeats: usize) -> (f64, f64) {
    let calls: usize = entries.iter().map(|entry| entry.moves.len()).sum();
    let mut state = StateInfo::new();
    let do_move = bench(
        || {
            for entry in entries {
                for &m in &entry.moves {
                    let mut child = entry.board.clone();
                    child.do_move(black_box(m), &mut state);
                    black_box(&child);
                }
            }
        },
        calls,
        passes,
        repeats,
    );
    let clone = bench(
        || {
            for entry in entries {
                for _ in &entry.moves {
                    black_box(entry.board.clone());
                }
            }
        },
        calls,
        passes,
        repeats,
    );
    (do_move, clone)
}

fn main() {
    let mut args = std::env::args().skip(1);
    let mode = args.next().unwrap_or_else(|| "child".to_owned());
    let passes: usize = args
        .next()
        .and_then(|s| s.parse().ok())
        .unwrap_or(200)
        .max(1);
    let repeats: usize = args.next().and_then(|s| s.parse().ok()).unwrap_or(9).max(3);

    let entries = entries();
    let nodes = entries.len();
    let calls: usize = entries.iter().map(|entry| entry.moves.len()).sum();

    println!(
        "castling_probe: mode={mode}, passes={passes}, repeats={repeats}, nodes={nodes}, calls={calls}"
    );
    println!("  {:<5} {:>7} fen", "moves", "");
    for entry in &entries {
        println!("  {:<5} {}", entry.moves.len(), entry.fen);
    }
    println!(
        "  calls/node {:.2}, calls/pass {calls}",
        calls as f64 / nodes as f64
    );

    match mode.as_str() {
        "child" => {
            let ns = run_child(&entries, passes, repeats);
            println!("  {:<16} {:>10.3} ns/call", "child-occ", ns);
        }
        "hash" => {
            let ns = run_hash(&entries, passes, repeats);
            println!("  {:<16} {:>10.3} ns/call", "hash_after", ns);
        }
        "do-move" => {
            let (do_move, clone) = run_do_move(&entries, passes, repeats);
            println!("  {:<16} {:>10.3} ns/call", "do_move", do_move);
            println!("  {:<16} {:>10.3} ns/call", "clone", clone);
            println!(
                "  {:<16} {:>10.3} ns/call",
                "do_move-clone",
                do_move - clone
            );
        }
        other => {
            eprintln!("unknown mode {other:?}; expected child, hash, or do-move");
            std::process::exit(2);
        }
    }
}
