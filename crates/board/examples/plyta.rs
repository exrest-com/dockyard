//! Wypisuje to, co widać na płycie i procesorze, co dwie sekundy. Niczego nie zmienia.
//! Wymaga administratora i sterownika PawnIO.

use board::{Board, Modules};
use std::{
    thread,
    time::{Duration, Instant},
};

fn main() {
    println!("PawnIO: {:?}, {:?}", board::pawnio::version(), board::ready());
    let mut board = match Board::open(Modules::OURS) {
        Ok(board) => board,
        Err(trouble) => return println!("{trouble}"),
    };
    for _ in 0..5 {
        let start = Instant::now();
        let now = board.read();
        println!("\n== {} ms\n{now:#?}", start.elapsed().as_millis());
        thread::sleep(Duration::from_secs(2));
    }
}
