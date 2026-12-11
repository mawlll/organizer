// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Attrezzo dei cataloghi delle lingue (non fa parte del programma: serve a chi lo sviluppa).
//! E' `strumenti/lingue_strumento.py` per i sorgenti Rust.
//!
//! I testi si trovano leggendo il codice (`crates/*/src/**/*.rs`, non i file `prove.rs`): le
//! stringhe letterali passate a `t`, `tf`, `tn`, `segna` (vedi `lessico`). I cataloghi sono
//! `lingue/<codice>.json` {italiano: tradotto}, uno per ogni lingua di `lingua::LINGUE` tranne
//! l'italiano. Il controllo cerca solo errori certi: testi mancanti, segnaposto diversi, testi
//! vuoti, a-capo e spazi ai bordi diversi, lunghezze fuori misura, caratteri di controllo.
//!
//! Differenze volute da Python: `controlla` e `aggiungi` leggono i testi dal codice ogni volta
//! (non da `_chiavi.json`, che puo' essere vecchio); le voci dei cataloghi non piu' usate nel
//! codice sono un elenco, non un errore, e `aggiungi` le tiene (le toglie solo con `--pota`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use organizer_core::lingua::{self, come_repr};
use serde_json::{Map, Value};

pub mod formato;
pub mod lessico;

pub const USO: &str = "\
Attrezzo dei cataloghi delle lingue (per chi sviluppa Organizer).

  cargo run -p xtask -- lingue estrai
        riscrive lingue/_chiavi.json con i testi trovati nel codice (per chi traduce)
  cargo run -p xtask -- lingue controlla [codice...] [--elenco]
        controlla ogni catalogo lingue/<codice>.json rispetto ai testi del codice;
        esce con 1 se c'e' un errore. --elenco: tutte le voci non piu' usate
  cargo run -p xtask -- lingue aggiungi <codice> [--pota]
        unisce lingue/_delta_<codice>.json {testo italiano: traduzione} al catalogo e lo controlla;
        --pota toglie dal catalogo le voci non piu' usate nel codice

I testi sono le stringhe letterali passate a t(\"...\"), tf(\"...\"), tn(\"...\"), segna(\"...\")
in crates/*/src/**/*.rs (i file prove.rs no).
";

/// Quanti errori si stampano al massimo (come Python).
const MASSIMO_ERRORI: usize = 200;
/// Quante voci non piu' usate si stampano senza `--elenco`.
const MASSIMO_INUTILI: usize = 30;

/// Il progetto Rust: `radice` e' la cartella `rust/`.
pub struct Progetto {
    pub radice: PathBuf,
}

/// Dove e' usato un testo: (file relativo alla radice, riga).
pub type Posti = Vec<(String, usize)>;

/// I testi del codice, ognuno coi posti dove e' usato, piu' i problemi di lettura dei sorgenti.
#[derive(Default)]
pub struct Testi {
    pub chiavi: BTreeMap<String, Posti>,
    pub errori: Vec<String>,
    pub file: usize,
}

impl Testi {
    /// Le chiavi in ordine (quello di `sorted()` di Python: per punto di codice).
    pub fn attese(&self) -> Vec<String> {
        self.chiavi.keys().cloned().collect()
    }
}

/// Esame di un catalogo: errori certi, e le voci non piu' usate (non sono errori).
#[derive(Debug, Default, PartialEq)]
pub struct Esame {
    pub errori: Vec<String>,
    pub inutili: Vec<String>,
}

impl Progetto {
    pub fn lingue(&self) -> PathBuf {
        self.radice.join("lingue")
    }

    pub fn catalogo(&self, codice: &str) -> PathBuf {
        self.lingue().join(format!("{codice}.json"))
    }

    /// I sorgenti `crates/*/src/**/*.rs`, ordinati, senza i collaudi (`prove*.rs`, cartelle `prove/`).
    pub fn sorgenti(&self) -> Vec<PathBuf> {
        let mut file = Vec::new();
        if let Ok(voci) = fs::read_dir(self.radice.join("crates")) {
            for voce in voci.flatten() {
                if voce.file_type().is_ok_and(|t| t.is_dir()) {
                    rs_sotto(&voce.path().join("src"), &mut file);
                }
            }
        }
        file.sort();
        file
    }

    /// I testi da tradurre di un elenco di sorgenti.
    pub fn testi_di(&self, sorgenti: &[PathBuf]) -> Testi {
        let mut testi = Testi::default();
        for f in sorgenti {
            let nome = f.strip_prefix(&self.radice).unwrap_or(f).to_string_lossy().replace('\\', "/");
            testi.file += 1;
            let sorgente = match fs::read_to_string(f) {
                Ok(s) => s,
                Err(e) => {
                    testi.errori.push(format!("{nome}: non si legge ({e})"));
                    continue;
                }
            };
            match lessico::testi_di(&sorgente) {
                Ok(trovati) => {
                    for t in trovati {
                        testi.chiavi.entry(t.testo).or_default().push((nome.clone(), t.riga));
                    }
                }
                Err(e) => testi.errori.push(format!("{nome}: {e}")),
            }
        }
        testi
    }

    /// I testi di tutto il codice.
    pub fn testi(&self) -> Testi {
        let mut testi = self.testi_di(&self.sorgenti());
        if testi.file == 0 {
            testi.errori.push(format!("nessun sorgente in {}", self.radice.join("crates").display()));
        }
        testi
    }

    /// Errori certi di lingue/<codice>.json rispetto alle chiavi attese (`errori_catalogo()` di
    /// Python), piu' l'elenco delle voci che il codice non usa piu'.
    pub fn esamina(&self, codice: &str, attese: &[String]) -> Esame {
        let mut esame = Esame::default();
        let voci = match leggi_oggetto(&self.catalogo(codice)) {
            Ok(Some(v)) => v,
            Ok(None) => {
                esame.errori.push(format!("{codice}: non e' un dizionario"));
                return esame;
            }
            Err(e) => {
                esame.errori.push(format!("{codice}: non si legge ({e})"));
                return esame;
            }
        };
        let insieme: BTreeSet<&str> = attese.iter().map(String::as_str).collect();
        let mancano: Vec<&String> = attese.iter().filter(|k| !voci.contains_key(*k)).collect();
        esame.inutili = voci.keys().filter(|k| !insieme.contains(k.as_str())).cloned().collect();
        if let Some(primo) = mancano.first() {
            esame.errori.push(format!("{codice}: mancano {} testi, il primo: {}", mancano.len(), come_repr(primo)));
        }
        for k in attese {
            let Some(v) = voci.get(k) else { continue };
            esame.errori.extend(errori_voce(codice, k, v));
        }
        esame
    }
}

/// I controlli su una voce presente (il ciclo di `errori_catalogo()` di Python).
fn errori_voce(codice: &str, k: &str, v: &Value) -> Vec<String> {
    let mut out = Vec::new();
    let rk = come_repr(k);
    let v = match v {
        Value::String(s) if !s.trim_matches(formato::spazio).is_empty() => s.as_str(),
        _ => return vec![format!("{codice}: vuoto: {rk}")],
    };
    let rv = come_repr(v);
    match (formato::segnaposto(v), formato::segnaposto(k)) {
        (Ok(a), Ok(b)) if a == b => {}
        (Ok(_), Ok(_)) => out.push(format!("{codice}: segnaposto diversi: {rk} -> {rv}")),
        _ => out.push(format!("{codice}: graffe sbagliate: {rk} -> {rv}")),
    }
    if formato::bordi(v) != formato::bordi(k) {
        out.push(format!("{codice}: spazi o a-capo ai bordi diversi: {rk} -> {rv}"));
    }
    if v.matches('\n').count() != k.matches('\n').count() {
        out.push(format!("{codice}: numero di a-capo diverso: {rk}"));
    }
    if v.chars().any(formato::invisibile) {
        out.push(format!("{codice}: carattere invisibile in: {rk}"));
    }
    let (lk, lv) = (k.chars().count(), v.chars().count());
    if lk >= 12 {
        let rapporto = lv as f64 / lk as f64;
        let (minimo, massimo) = if codice == "zh" { (0.1, 2.0) } else { (0.25, 3.5) };
        if !(minimo..=massimo).contains(&rapporto) {
            out.push(format!("{codice}: lunghezza sospetta: {rk} -> {rv}"));
        }
    }
    out
}

fn rs_sotto(cartella: &Path, file: &mut Vec<PathBuf>) {
    let Ok(voci) = fs::read_dir(cartella) else { return };
    for voce in voci.flatten() {
        // file_type() di una voce non segue i collegamenti: un collegamento non e' ne' file ne' cartella
        let Ok(tipo) = voce.file_type() else { continue };
        let p = voce.path();
        // i collaudi (`prove.rs`, `prove_*.rs`, cartelle `prove/`) non sono testi del programma
        let collaudo = p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("prove"));
        if tipo.is_dir() {
            if !collaudo {
                rs_sotto(&p, file);
            }
        } else if tipo.is_file() && p.extension().is_some_and(|e| e == "rs") && !collaudo {
            file.push(p);
        }
    }
}

/// Un file JSON che deve essere un oggetto: `Ok(None)` se e' JSON ma non un oggetto.
fn leggi_oggetto(percorso: &Path) -> Result<Option<Map<String, Value>>, String> {
    let testo = fs::read_to_string(percorso).map_err(|e| e.to_string())?;
    match serde_json::from_str::<Value>(&testo).map_err(|e| e.to_string())? {
        Value::Object(m) => Ok(Some(m)),
        _ => Ok(None),
    }
}

/// L'a-capo di un file che c'e' gia' (le differenze restano leggibili); per un file nuovo quello
/// che scriverebbe Python in modo testo su questo sistema.
fn a_capo_di(percorso: &Path) -> &'static str {
    match fs::read(percorso) {
        Ok(b) if b.windows(2).any(|w| w == b"\r\n") => "\r\n",
        Ok(b) if b.contains(&b'\n') => "\n",
        _ if cfg!(windows) => "\r\n",
        _ => "\n",
    }
}

/// Scrive un file NOSTRO (catalogo, elenco dei testi) senza lasciarlo mai scritto a meta':
/// file temporaneo accanto, poi sostituzione (`os.replace`).
fn scrivi(percorso: &Path, testo: &str) -> Result<(), String> {
    let nome = percorso.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let tmp = percorso.with_file_name(format!("{nome}.{}.tmp", std::process::id()));
    if let Err(e) = fs::write(&tmp, testo.as_bytes()) {
        let _ = fs::remove_file(&tmp);
        return Err(format!("{}: non si scrive ({e})", percorso.display()));
    }
    fs::rename(&tmp, percorso).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("{}: non si scrive ({e})", percorso.display())
    })
}

/// Le lingue che devono avere un catalogo: tutte tranne l'italiano (`lingue_attese()` di Python).
pub fn lingue_attese() -> Vec<String> {
    lingua::LINGUE.iter().filter(|(c, _)| *c != "it").map(|(c, _)| c.to_string()).collect()
}

fn stampa_errori_sorgenti(testi: &Testi) {
    for e in &testi.errori {
        println!("  {e}");
    }
}

/// `estrai`: lingue/_chiavi.json con i testi del codice.
pub fn estrai(p: &Progetto) -> u8 {
    let testi = p.testi();
    stampa_errori_sorgenti(&testi);
    let attese = testi.attese();
    let uscita = p.lingue().join("_chiavi.json");
    if let Err(e) = fs::create_dir_all(p.lingue()) {
        println!("{}: {e}", p.lingue().display());
        return 1;
    }
    if let Err(e) = scrivi(&uscita, &formato::json_elenco(&attese, a_capo_di(&uscita))) {
        println!("{e}");
        return 1;
    }
    println!("{} testi in lingue/_chiavi.json ({} sorgenti)", attese.len(), testi.file);
    u8::from(!testi.errori.is_empty())
}

/// `controlla`: ogni catalogo rispetto ai testi del codice. 0 = nessun errore, 1 = errori.
pub fn controlla(p: &Progetto, codici: &[String], elenco_intero: bool) -> u8 {
    let testi = p.testi();
    let attese = testi.attese();
    let codici = if codici.is_empty() { lingue_attese() } else { codici.to_vec() };
    let mut tutti: Vec<String> = testi.errori.clone();
    let mut inutili: BTreeSet<String> = BTreeSet::new();
    let mut mancanti: BTreeMap<&String, usize> = BTreeMap::new();
    for c in &codici {
        let esame = p.esamina(c, &attese);
        let stato = if esame.errori.is_empty() { "ok".to_string() } else { format!("{} errori", esame.errori.len()) };
        let piu = if esame.inutili.is_empty() {
            String::new()
        } else {
            format!(" ({} voci non piu' usate)", esame.inutili.len())
        };
        println!("{c}: {stato}{piu}");
        if let Ok(Some(voci)) = leggi_oggetto(&p.catalogo(c)) {
            for k in attese.iter().filter(|k| !voci.contains_key(*k)) {
                *mancanti.entry(k).or_default() += 1;
            }
        }
        tutti.extend(esame.errori);
        inutili.extend(esame.inutili);
    }
    for e in tutti.iter().take(MASSIMO_ERRORI) {
        println!("  {e}");
    }
    if !mancanti.is_empty() {
        println!("testi del codice che mancano nei cataloghi: {}", mancanti.len());
        for (k, quante) in mancanti.iter().take(MASSIMO_ERRORI) {
            let posti = testi.chiavi.get(*k).map(|v| v.as_slice()).unwrap_or(&[]);
            let dove = posti.first().map(|(f, r)| format!("{f}:{r}")).unwrap_or_default();
            println!("  {dove}: {} (manca in {quante} lingue)", come_repr(k));
        }
    }
    if !inutili.is_empty() {
        println!("voci dei cataloghi non piu' usate nel codice (non e' un errore): {}", inutili.len());
        let quante = if elenco_intero { inutili.len() } else { MASSIMO_INUTILI };
        for k in inutili.iter().take(quante) {
            println!("  {}", come_repr(k));
        }
        if inutili.len() > quante {
            println!("  ... e altre {} (--elenco per vederle tutte)", inutili.len() - quante);
        }
    }
    println!("{} testi nel codice ({} sorgenti), {} errori", attese.len(), testi.file, tutti.len());
    u8::from(!tutti.is_empty())
}

/// `aggiungi`: unisce lingue/_delta_<codice>.json al catalogo, lo riscrive in ordine di testo
/// (come Python) e lo controlla. Con `pota` restano solo i testi usati nel codice (come Python).
pub fn aggiungi(p: &Progetto, codice: &str, pota: bool) -> u8 {
    if !lingue_attese().iter().any(|c| c == codice) {
        println!("{codice}: non e' una lingua del programma");
        return 2;
    }
    let catalogo = p.catalogo(codice);
    let delta = p.lingue().join(format!("_delta_{codice}.json"));
    let mut voci = match leggi_oggetto(&catalogo) {
        Ok(Some(v)) => v,
        Ok(None) => {
            println!("{}: non e' un dizionario", catalogo.display());
            return 1;
        }
        Err(e) => {
            println!("{}: non si legge ({e})", catalogo.display());
            return 1;
        }
    };
    let nuove = match leggi_oggetto(&delta) {
        Ok(Some(v)) => v,
        Ok(None) => {
            println!("{}: non e' un dizionario", delta.display());
            return 1;
        }
        Err(e) => {
            println!("{}: non si legge ({e})", delta.display());
            return 1;
        }
    };
    let testi = p.testi();
    let fuori = nuove.keys().filter(|k| !testi.chiavi.contains_key(*k)).count();
    let aggiunte = nuove.len();
    voci.extend(nuove);
    let mut chiavi: Vec<String> = voci.keys().cloned().collect();
    if pota {
        chiavi.retain(|k| testi.chiavi.contains_key(k));
    }
    chiavi.sort();
    let tolte = voci.len().saturating_sub(chiavi.len());
    let mut ordinate = Map::new();
    for k in chiavi {
        if let Some(v) = voci.remove(&k) {
            ordinate.insert(k, v);
        }
    }
    if let Err(e) = scrivi(&catalogo, &formato::json_oggetto(&ordinate, a_capo_di(&catalogo))) {
        println!("{e}");
        return 1;
    }
    println!("{codice}: {aggiunte} voci dal delta, {} voci nel catalogo", ordinate.len());
    if fuori > 0 {
        println!("{codice}: {fuori} voci del delta non sono usate nel codice");
    }
    if tolte > 0 {
        println!("{codice}: tolte {tolte} voci non piu' usate");
    }
    controlla(p, &[codice.to_string()], false)
}

/// `lingue <comando> ...`; restituisce il codice di uscita (2 = uso sbagliato, come Python).
pub fn main(radice: &Path, argomenti: &[String]) -> u8 {
    let p = Progetto { radice: radice.to_path_buf() };
    let parole: Vec<&str> = argomenti.iter().map(String::as_str).collect();
    match parole.as_slice() {
        ["estrai"] => estrai(&p),
        ["controlla", resto @ ..] => {
            let elenco = resto.contains(&"--elenco");
            let codici: Vec<String> = resto.iter().filter(|a| **a != "--elenco").map(|a| a.to_string()).collect();
            controlla(&p, &codici, elenco)
        }
        ["aggiungi", codice] => aggiungi(&p, codice, false),
        ["aggiungi", codice, "--pota"] | ["aggiungi", "--pota", codice] => aggiungi(&p, codice, true),
        _ => {
            print!("{USO}");
            2
        }
    }
}

#[cfg(test)]
mod prove;
