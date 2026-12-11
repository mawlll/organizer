// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Nomi problematici: trova quello che Windows (o un disco condiviso con Windows) non sa usare
//! e che gli altri strumenti saltano: percorsi troppo lunghi, nomi che finiscono con punto o
//! spazio, caratteri non ammessi, nomi riservati (CON, NUL...), più file vuoti e collegamenti rotti.
//!
//! Sistemare = rinominare (mai sopra un altro file; registro per annullare) o, per i file vuoti,
//! Cestino. Su Windows si lavora con i percorsi lunghi «\\?\», gli unici che arrivano a questi nomi.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::base::{Avanzamento, Ferma, testo};
use crate::lingua::segna;
use crate::sicuro::{self, NOMI_RISERVATI, carattere_vietato};
use crate::{t, tf};

/// MAX_PATH di Windows.
pub const LUNGO: usize = 260;

/// (chiave, testo da tradurre con `t`) dei problemi.
pub const PROBLEMI: [(&str, &str); 6] = [
    ("lungo", segna("percorso troppo lungo")),
    ("fine", segna("finisce con punto o spazio")),
    ("carattere", segna("carattere non ammesso su Windows")),
    ("riservato", segna("nome riservato di Windows")),
    ("vuoto", segna("file vuoto (0 byte)")),
    ("rotto", segna("collegamento che non porta a niente")),
];

/// Problemi che si sistemano cambiando il nome.
pub const RINOMINA: [&str; 3] = ["fine", "carattere", "riservato"];

/// Il testo tradotto di un problema.
pub fn descrizione(chiave: &str) -> String {
    PROBLEMI.iter().find(|(k, _)| *k == chiave).map(|(_, d)| t(d)).unwrap_or_else(|| chiave.to_string())
}

/// Percorso che Windows legge alla lettera: niente limite di 260, niente punto finale tolto.
pub fn lungo(p: &str) -> String {
    if !cfg!(windows) {
        return p.to_string();
    }
    let p = if p.starts_with(r"\\?\") { p.to_string() } else { testo(&sicuro::assoluto(Path::new(p))) };
    if p.starts_with(r"\\?\") {
        return p;
    }
    if let Some(resto) = p.strip_prefix(r"\\") {
        return format!(r"\\?\UNC\{resto}");
    }
    format!(r"\\?\{p}")
}

/// Il contrario di [`lungo`].
pub fn corto(p: &str) -> String {
    if let Some(resto) = p.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{resto}");
    }
    p.strip_prefix(r"\\?\").unwrap_or(p).to_string()
}

fn riservato(nome: &str) -> bool {
    let primo = nome.split('.').next().unwrap_or("").to_uppercase();
    NOMI_RISERVATI.contains(&primo.trim_end())
}

/// Chiave di [`PROBLEMI`] per un nome, o None.
pub fn problema(nome: &str) -> Option<&'static str> {
    if nome.ends_with([' ', '.']) {
        return Some("fine");
    }
    if nome.chars().any(carattere_vietato) {
        return Some("carattere");
    }
    if riservato(nome) {
        return Some("riservato");
    }
    None
}

/// Il nome più vicino che Windows accetta.
pub fn nome_sistemato(nome: &str) -> String {
    let mut n: String = nome
        .chars()
        .map(|c| if carattere_vietato(c) { '_' } else { c })
        .collect::<String>()
        .trim_end_matches([' ', '.'])
        .to_string();
    if n.is_empty() {
        n = t("senza nome");
    }
    if riservato(&n) {
        n = format!("_{n}");
    }
    n
}

/// Un nome con un problema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Voce {
    /// già nella forma lunga su Windows
    pub percorso: String,
    pub nome: String,
    /// chiave di [`PROBLEMI`]
    pub problema: &'static str,
    pub cartella: bool,
    /// nome proposto o ""
    pub nuovo: String,
}

/// Cerca i nomi problematici. Non entra in collegamenti e giunzioni.
pub fn cerca(
    cartella: &Path,
    sottocartelle: bool,
    vuoti: bool,
    ferma: Option<&Ferma>,
    avanzamento: Avanzamento,
) -> Vec<Voce> {
    let radice = lungo(&testo(cartella));
    let mut out = Vec::new();
    let mut pila = vec![PathBuf::from(radice)];
    let mut visti = 0usize;
    while let Some(d) = pila.pop() {
        if ferma.is_some_and(Ferma::richiesto) {
            break;
        }
        let Ok(lettura) = fs::read_dir(&d) else { continue };
        let mut voci: Vec<fs::DirEntry> = Vec::new();
        let mut rotta = false;
        for v in lettura {
            match v {
                Ok(v) => voci.push(v),
                Err(_) => {
                    rotta = true;
                    break;
                }
            }
        }
        if rotta {
            continue;
        }
        voci.sort_by_key(fs::DirEntry::file_name);
        for v in voci {
            visti += 1;
            if visti.is_multiple_of(500)
                && let Some(a) = avanzamento
            {
                a(visti, 0);
            }
            let p = v.path();
            let nome = v.file_name().to_string_lossy().into_owned();
            let percorso = testo(&p);
            let link = sicuro::collegamento(&p);
            let e_cartella = v.file_type().is_ok_and(|t| t.is_dir()) && !link;
            let voce = |chiave: &'static str, nuovo: String| Voce {
                percorso: percorso.clone(),
                nome: nome.clone(),
                problema: chiave,
                cartella: e_cartella,
                nuovo,
            };
            let chiave = problema(&nome);
            if let Some(c) = chiave {
                out.push(voce(c, nome_sistemato(&nome)));
            }
            if corto(&percorso).chars().count() >= LUNGO {
                out.push(voce("lungo", String::new()));
            }
            if link {
                if fs::metadata(&p).is_err() {
                    out.push(voce("rotto", String::new()));
                }
                continue;
            }
            if e_cartella {
                if sottocartelle {
                    pila.push(p);
                }
            } else if vuoti && chiave.is_none() && fs::symlink_metadata(&p).is_ok_and(|m| m.len() == 0) {
                out.push(voce("vuoto", String::new()));
            }
        }
    }
    out
}

/// `os.path.splitext`: (base, estensione col punto); i punti iniziali non fanno estensione.
fn splitext(nome: &str) -> (&str, &str) {
    match nome.rfind('.') {
        Some(i) if nome.get(..i).is_some_and(|prima| prima.chars().any(|c| c != '.')) => {
            (nome.get(..i).unwrap_or(nome), nome.get(i..).unwrap_or(""))
        }
        _ => (nome, ""),
    }
}

fn unisci(cartella: &str, nome: &str) -> String {
    testo(&Path::new(cartella).join(nome))
}

/// Primo nome libero nella cartella: «x.txt», «x (2).txt»... (controllo sul percorso lungo).
fn libero(cartella: &str, nome: &str, promessi: &mut HashSet<String>) -> String {
    let (base, est) = splitext(nome);
    let mut cand = nome.to_string();
    let mut n = 2usize;
    while sicuro::occupato(Path::new(&unisci(cartella, &cand)))
        || promessi.contains(&unisci(cartella, &cand).to_lowercase())
    {
        cand = format!("{base} ({n}){est}");
        n += 1;
    }
    promessi.insert(unisci(cartella, &cand).to_lowercase());
    cand
}

/// Il risultato di [`sistema`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Esito {
    /// (da, a) nella forma corta
    pub rinominati: Vec<(String, String)>,
    pub cestinati: usize,
    pub errori: Vec<String>,
    pub registro: Option<String>,
}

fn errore(testo: String) -> io::Error {
    io::Error::other(testo)
}

fn sistema_una(v: &Voce, promessi: &mut HashSet<String>, rinominati: &mut Vec<(String, String)>) -> io::Result<bool> {
    let da = &v.percorso;
    if RINOMINA.contains(&v.problema) {
        let cartella = Path::new(da).parent().map(testo).unwrap_or_default();
        let nuovo = nome_sistemato(&v.nome);
        if nuovo == v.nome {
            return Err(errore(t("non so che nome dargli")));
        }
        let a = unisci(&cartella, &libero(&cartella, &nuovo, promessi));
        sicuro::rinomina_esclusiva(Path::new(da), Path::new(&a))?; // mai sopra un altro file
        rinominati.push((corto(da), corto(&a)));
        Ok(false)
    } else if v.problema == "vuoto" {
        if fs::metadata(da)?.len() != 0 {
            return Err(errore(t("non e' piu' vuoto")));
        }
        sicuro::cestino(Path::new(&corto(da)), true)?;
        Ok(true)
    } else {
        Err(errore(t("questo problema non si sistema da qui")))
    }
}

/// Rinomina i nomi sbagliati e cestina i file vuoti scelti. Le cartelle si rinominano dal
/// fondo, così i percorsi delle voci dentro restano validi.
pub fn sistema(voci: &[Voce], ferma: Option<&Ferma>, avanzamento: Avanzamento) -> Esito {
    let separatore = std::path::MAIN_SEPARATOR;
    let mut ordinate: Vec<&Voce> = voci.iter().collect();
    ordinate.sort_by_key(|a| std::cmp::Reverse(a.percorso.matches(separatore).count()));
    let mut rinominati = Vec::new();
    let mut errori = Vec::new();
    let mut cestinati = 0usize;
    let mut promessi = HashSet::new();
    sicuro::giro_cestino(&t("nomi: file vuoti"), || {
        let totale = ordinate.len();
        for (i, v) in ordinate.iter().enumerate() {
            if ferma.is_some_and(Ferma::richiesto) {
                break;
            }
            match sistema_una(v, &mut promessi, &mut rinominati) {
                Ok(true) => cestinati += 1,
                Ok(false) => {}
                Err(e) => errori.push(format!("{}: {e}", v.nome)),
            }
            if let Some(a) = avanzamento {
                a(i + 1, totale);
            }
        }
    });
    // nel registro solo i nomi che Windows sa riscrivere: uno che finiva con punto o spazio non
    // si può rimettere com'era (Windows lo toglierebbe di nuovo)
    let annullabili: Vec<(PathBuf, PathBuf)> = rinominati
        .iter()
        .filter(|(a, _)| {
            let nome = Path::new(a).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            !(cfg!(windows) && sicuro::problema_nome(&nome).is_some())
        })
        .map(|(a, b)| (PathBuf::from(a), PathBuf::from(b)))
        .collect();
    let mut registro = None;
    if !annullabili.is_empty() {
        // registro «rinomina»: (da, a) come li scrive la scheda Rinomina
        match sicuro::scrivi_registro("rinomina", &annullabili, &tf("{0} nomi sistemati", &[&annullabili.len()])) {
            Ok(r) => registro = r.map(|r| testo(&r)),
            Err(e) => errori.push(tf("rinominati, ma registro non scritto (annullamento non disponibile): {0}", &[&e])),
        }
    }
    Esito { rinominati, cestinati, errori, registro }
}

#[cfg(test)]
mod prove;
