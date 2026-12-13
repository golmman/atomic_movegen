//! Differential test for the castling-rights transition (`W11`).
//!
//! The clone oracle is the only authority: for every pseudo-legal move of the
//! perft corpus, the fixtures below and the seeded play-outs, a cloned
//! `do_move` child is compared with the speculative call sites that read the
//! same pure helper:
//!
//! ```text
//! EffectContext::post_move(b, m).castling_rights() == child.castling_rights()
//! b.hash_after(m)                                  == child.hash()
//! b.hash_after_with(m, mode)                       == child.hash_with(mode)
//! b.child_effect(m, counts, mode).key              == child.hash_with(mode)
//! ```
//!
//! Both en-passant key modes are checked, and the parent FEN is compared
//! before and after every query to prove the speculative paths do not mutate
//! the board.

mod common;

use atomic_movegen::movegen::generate_pseudo_legal;
use atomic_movegen::types::MoveType;
use atomic_movegen::{Board, EnPassantMode, MoveList, Square, StateInfo};
use common::{walk_corpus_and_fixtures, walk_playouts};

const MODES: [EnPassantMode; 2] = [EnPassantMode::Always, EnPassantMode::Legal];

/// Rights-focused fixtures: full, partial and absent rights, captures on every
/// home square, captures elsewhere whose blast removes every home square, a
/// castling move and an en-passant target.
const FIXTURES: &[&str] = &[
    // Start position and Kiwipete.
    "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
    "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
    // All rights, both sides to move.
    "r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1",
    "r3k2r/8/8/8/8/8/8/R3K2R b KQkq - 0 1",
    // Partial rights, so the zero-rights early return is not the only branch.
    "r3k2r/8/8/8/8/8/8/R3K2R w KQ - 0 1",
    "r3k2r/8/8/8/8/8/8/R3K2R w kq - 0 1",
    // No rights at all (the zero-rights early return).
    "r3k2r/8/8/8/8/8/8/R3K2R w - - 0 1",
    // Captures landing on each home square.
    "r3k2r/8/8/8/8/8/7q/R3K2R b KQkq - 0 1",  // H1
    "r3k2r/8/8/8/8/8/q7/R3K2R b KQkq - 0 1",  // A1
    "r3k2r/8/8/8/8/8/4q3/R3K2R b KQkq - 0 1", // E1
    "r3k2r/8/8/8/8/8/7Q/R3K2R w KQkq - 0 1",  // H8
    "r3k2r/8/8/8/8/8/Q7/R3K2R w KQkq - 0 1",  // A8
    "r3k2r/8/8/8/8/8/4Q3/R3K2R w KQkq - 0 1", // E8
    // Captures elsewhere whose blast removes each home square.
    "r3k2r/8/8/8/8/8/6Q1/R3K1nR w KQkq - 0 1", // G1 blasts H1
    "r3k2r/8/8/8/8/8/1Q6/Rn2K2R w KQkq - 0 1", // B1 blasts A1
    "r3k2r/8/8/8/8/8/3Q4/R2nK2R w KQkq - 0 1", // D1 blasts E1
    "r3k1nr/8/8/8/8/8/6Q1/R3K2R w KQkq - 0 1", // G8 blasts H8
    "rn2k2r/8/8/8/8/8/1Q6/R3K2R w KQkq - 0 1", // B8 blasts A8
    "r2nk2r/8/8/8/8/8/3Q4/R3K2R w KQkq - 0 1", // D8 blasts E8
    // An en-passant target on a board with all rights.
    "rnbqkbnr/ppp1pppp/8/3p4/4P3/8/PPPP1PPP/RNBQKBNR w KQkq d6 0 2",
];

const HOME_SQUARES: [Square; 6] = [
    Square::H1,
    Square::A1,
    Square::E1,
    Square::H8,
    Square::A8,
    Square::E8,
];

#[derive(Default)]
struct Stats {
    positions: usize,
    candidates: usize,
    rights_zero_positions: usize,
    captures_on_home: [usize; 6],
    castling: usize,
    en_passant: usize,
    rights_mismatches: usize,
}

fn check_position(board: &Board, state: &StateInfo, stats: &mut Stats) {
    let counts = board.counts();
    let ctx = board.effect_context_with_state(state);
    let fen_before = board.fen();
    if board.castling_rights() == 0 {
        stats.rights_zero_positions += 1;
    }

    let mut pseudo = MoveList::new();
    generate_pseudo_legal(board, &mut pseudo);
    stats.positions += 1;

    for &m in pseudo.as_slice() {
        stats.candidates += 1;
        match m.move_type() {
            MoveType::Castling => stats.castling += 1,
            MoveType::EnPassant => stats.en_passant += 1,
            _ => {}
        }
        if board.is_capture(m)
            && let Some(slot) = HOME_SQUARES.iter().position(|&sq| sq == m.to_sq())
        {
            stats.captures_on_home[slot] += 1;
        }

        let post = ctx
            .post_move(board, m)
            .expect("pseudo-legal move must have a summary");

        let mut child = board.clone();
        let mut child_state = StateInfo::new();
        child.do_move(m, &mut child_state);

        if post.castling_rights() != child.castling_rights() {
            stats.rights_mismatches += 1;
        }
        assert_eq!(
            post.castling_rights(),
            child.castling_rights(),
            "{fen_before} {m}: post_move rights"
        );
        assert_eq!(
            board.hash_after(m),
            child.hash(),
            "{fen_before} {m}: hash_after"
        );
        for mode in MODES {
            assert_eq!(
                board.hash_after_with(m, mode),
                child.hash_with(mode),
                "{fen_before} {m} {mode:?}: hash_after_with"
            );
            let effect = board
                .child_effect(m, counts, mode)
                .unwrap_or_else(|| panic!("{fen_before} {m} {mode:?}: child effect"));
            assert_eq!(
                effect.key,
                child.hash_with(mode),
                "{fen_before} {m} {mode:?}: child_effect key"
            );
        }
        assert_eq!(board.fen(), fen_before, "{m}: query mutated the board");
    }
}

#[test]
fn castling_rights_match_clone_oracle() {
    let mut stats = Stats::default();
    walk_corpus_and_fixtures(FIXTURES, &mut |board, state| {
        check_position(board, state, &mut stats);
    });
    walk_playouts(&mut |board, state| {
        check_position(board, state, &mut stats);
    });

    assert_eq!(stats.rights_mismatches, 0, "rights must match the clone");
    assert!(stats.positions > 0);
    assert!(stats.candidates > 0);
    assert!(
        stats.rights_zero_positions > 0,
        "the zero-rights early return must be exercised"
    );
    for (slot, square) in HOME_SQUARES.iter().enumerate() {
        assert!(
            stats.captures_on_home[slot] > 0,
            "no capture on {square:?} in the fixture set"
        );
    }
    assert!(stats.castling > 0, "no castling move in the fixture set");
    assert!(
        stats.en_passant > 0,
        "no en-passant move in the fixture set"
    );

    eprintln!(
        "castling rights: {} positions ({} rights-zero), {} candidates, \
         home captures {:?}, {} castling, {} en passant, {} mismatches",
        stats.positions,
        stats.rights_zero_positions,
        stats.candidates,
        stats.captures_on_home,
        stats.castling,
        stats.en_passant,
        stats.rights_mismatches,
    );
}
