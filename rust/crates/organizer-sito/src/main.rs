// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! organizer-sito: genera il sito di Organizer (vedi lib.rs per l'uso).

use std::io::Write as _;

fn main() {
    let argomenti: Vec<String> = std::env::args().skip(1).collect();
    let codice = match organizer_sito::leggi_argomenti(&argomenti) {
        Ok(o) => {
            let mut out = std::io::stdout().lock();
            organizer_sito::esegui(&o, &mut out)
        }
        Err(e) => {
            let mut err = std::io::stderr().lock();
            let _ = writeln!(err, "{e}\n\n{}", organizer_sito::USO);
            2
        }
    };
    std::process::exit(codice);
}
