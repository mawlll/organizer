// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! «Installa» e «Aggiorna» di un programma esterno (Ghostscript, 7-Zip) dalla sezione che lo usa:
//! chiede, lancia il comando del gestore di pacchetti del sistema, poi la sezione rilegge dove sta.

use std::path::PathBuf;

use organizer_core::esterni::Esterno;
use organizer_core::tf;

use crate::scheda::{Finestra, Scheda};

/// Chiede conferma (mostrando il comando) e installa o aggiorna `esterno`. `trova` dice dove sta
/// adesso; `dopo` lo rilegge nella sezione, a lavoro finito (bene o male).
pub fn installa<S: Scheda>(
    f: &mut Finestra,
    esterno: &'static Esterno,
    aggiorna: bool,
    trova: fn() -> Option<PathBuf>,
    dopo: fn(&mut S),
) {
    let comando = match esterno.comando(aggiorna) {
        Ok(c) => c.join(" "),
        Err(e) => return f.attenzione(esterno.nome, e),
    };
    let domanda = if aggiorna {
        tf("Aggiornare {0} con questo comando?\n{1}", &[&esterno.nome, &comando])
    } else {
        tf("Installare {0} con questo comando?\n{1}", &[&esterno.nome, &comando])
    };
    f.chiedi::<S>(esterno.nome, domanda, move |_, f| {
        let lavoro = if aggiorna { tf("Aggiornamento di {0}", &[&esterno.nome]) } else { tf("Installazione di {0}", &[&esterno.nome]) };
        f.in_fondo::<S, Result<(), String>>(
            &lavoro,
            true,
            move |ferma, _| Ok(esterno.installa(aggiorna, ferma, &trova)),
            move |s, esito, f| {
                match esito {
                    Ok(()) => f.avviso(esterno.nome, tf("{0}: fatto.", &[&esterno.nome])),
                    Err(e) => f.attenzione(esterno.nome, tf("Installazione non riuscita: {0}", &[&e])),
                }
                dopo(s);
            },
        );
    });
}
