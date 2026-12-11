// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! «Copia informazioni per la segnalazione»: un testo breve da incollare in una segnalazione su
//! GitHub (il programma non manda niente da solo). Versione, sistema, lingua, aspetto, programmi
//! esterni trovati ed errori di questa sessione; mai percorsi personali (la cartella di casa e il
//! nome utente diventano `~` e `<utente>`).

use organizer_core::{VERSIONE, ambiente, archivi, ffmpeg, lingua, pacchetti_linux, pdf_cbz};

use crate::tema::{self, Tema};

/// Dove si aprono le segnalazioni.
pub const SEGNALAZIONI: &str = "https://github.com/mawlll/master-organizer/issues";

/// Il testo da copiare. `errori` = (sezione, messaggio) delle sezioni rotte in questa sessione.
pub fn rapporto(tema: Tema, errori: &[(String, String)]) -> String {
    let sistema = match ambiente::sistema() {
        ambiente::Sistema::Windows => "Windows".to_string(),
        _ => pacchetti_linux::nome_sistema(None),
    };
    let si_no = |c: bool| if c { "yes" } else { "no" };
    let mut righe = vec![
        format!("Master Organizer {VERSIONE}"),
        format!("System: {sistema} ({})", std::env::consts::ARCH),
        format!("Language: {}", lingua::attuale()),
        format!("Look: {}, {}", tema::aspetto().nome(), tema.nome()),
        format!("Edition: {}", if ambiente::portatile() { "portable" } else { "installed" }),
        format!("FFmpeg: {}", si_no(ffmpeg::programmi().is_some())),
        format!("Ghostscript: {}", si_no(pdf_cbz::trova_ghostscript().is_some())),
        format!("7-Zip: {}", si_no(archivi::sette_zip().is_some())),
    ];
    if ambiente::mac() {
        righe.push(format!("Homebrew: {}", si_no(pacchetti_linux::brew().is_some())));
    }
    if errori.is_empty() {
        righe.push("Errors in this session: none".to_string());
    } else {
        righe.push("Errors in this session:".to_string());
        righe.extend(errori.iter().map(|(s, m)| format!("- {s}: {}", anonimo(m))));
    }
    righe.join("\n")
}

/// Toglie dal testo la cartella di casa e il nome utente.
pub fn anonimo(testo: &str) -> String {
    let mut t = testo.to_string();
    let casa = ambiente::casa();
    for forma in [casa.display().to_string(), casa.display().to_string().replace('\\', "/")] {
        if forma.len() > 3 {
            t = t.replace(&forma, "~");
        }
    }
    for var in ["USERNAME", "USER"] {
        if let Some(nome) = ambiente::variabile_piena(var).filter(|n| n.len() > 2) {
            t = t.replace(&nome, "<user>");
        }
    }
    t
}

#[cfg(test)]
mod prove {
    use super::*;
    use organizer_core::prova::Prova;

    #[test]
    fn niente_percorsi_personali() {
        let p = Prova::nuova();
        p.casa(std::path::Path::new("C:/Users/mario"));
        p.ambiente("USERNAME", Some("mario"));
        let r = rapporto(Tema::Scuro, &[("Rinomina".into(), "panic in C:/Users/mario/foto: mario".into())]);
        assert!(r.starts_with(&format!("Master Organizer {VERSIONE}")));
        assert!(r.contains("- Rinomina: panic in ~/foto: <user>"), "{r}");
        assert!(!r.contains("mario"), "{r}");
        assert!(r.contains("Edition: "));
    }
}
