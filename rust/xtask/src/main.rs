// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Attrezzi di sviluppo di Organizer (non fanno parte del programma).
//!
//!   cargo run -p xtask -- lingue <comando>      vedi `lingue::USO`
//!   cargo run -p xtask -- terzi                 licenze delle librerie in THIRD_PARTY.md
//!   cargo run -p xtask -- firma <comando>       firma dei file per l'aggiornamento dal programma
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use std::path::{Path, PathBuf};
use std::process::ExitCode;

mod firma;
mod lingue;
mod terzi;

const USO: &str = "Attrezzi di sviluppo di Organizer.\n\n  cargo run -p xtask -- lingue <comando>   \
                   testi e cataloghi delle lingue (senza comando: l'aiuto)\n  \
                   cargo run -p xtask -- terzi              rifa la tabella delle librerie in THIRD_PARTY.md\n  \
                   cargo run -p xtask -- firma <comando>    firma i file di un rilascio (senza comando: l'aiuto)\n";

/// La cartella `rust/` del progetto (quella del workspace).
fn radice() -> PathBuf {
    let xtask = Path::new(env!("CARGO_MANIFEST_DIR"));
    xtask.parent().map(Path::to_path_buf).unwrap_or_else(|| xtask.to_path_buf())
}

fn main() -> ExitCode {
    let argomenti: Vec<String> = std::env::args().skip(1).collect();
    let codice = match argomenti.first().map(String::as_str) {
        Some("lingue") => lingue::main(&radice(), argomenti.get(1..).unwrap_or(&[])),
        Some("terzi") => terzi::main(&radice()),
        Some("firma") => firma::main(argomenti.get(1..).unwrap_or(&[])),
        _ => {
            print!("{USO}");
            2
        }
    };
    ExitCode::from(codice)
}
