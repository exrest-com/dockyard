//! Wypisuje to, co widać na płycie i procesorze, co dwie sekundy. Niczego nie zmienia.
//! Wymaga administratora i sterownika PawnIO. Argument: folder z plikami `LpcIO.bin`, `AMDFamily17.bin` i `IntelMSR.bin`.

use board::{Board, Modules};
use std::{env, fs, path::Path, thread, time::{Duration, Instant}};

fn main() {
    let folder = env::args().nth(1).expect("podaj folder z modułami");
    let file = |name| fs::read(Path::new(&folder).join(name)).unwrap_or_default();
    let (lpc_io, amd_family_17, intel_msr) = (file("LpcIO.bin"), file("AMDFamily17.bin"), file("IntelMSR.bin"));
    let modules = Modules { lpc_io: &lpc_io, amd_family_17: &amd_family_17, intel_msr: &intel_msr };
    println!("PawnIO: {:?}", board::pawnio::version());
    let mut board = match Board::open(modules) {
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
