// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Esporta un elenco (le righe di una tabella) in CSV, per Excel e LibreOffice.

use std::collections::hash_map::RandomState;
use std::fs::{self, OpenOptions};
use std::hash::{BuildHasher, Hasher};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::Esito;

/// L'inizio che trasforma una cella in una formula.
pub const FORMULE: [char; 6] = ['=', '+', '-', '@', '\t', '\r'];

/// Testo di una cella. Un nome di file che comincia con = + - @ in un foglio di calcolo
/// diventerebbe una formula: gli si mette davanti un apostrofo.
/// (Il `None` di Python, cella vuota, qui e' "": lo converte chi chiama.)
pub fn cella(v: &str) -> String {
    if v.starts_with(FORMULE) { format!("'{v}") } else { v.to_string() }
}

/// Una riga come la scrive `csv.writer(delimiter=";")` di Python (QUOTE_MINIMAL, a capo «\r\n»):
/// fra virgolette solo le celle con «;», «"», a capo; le virgolette dentro raddoppiate; una riga
/// fatta di una sola cella vuota diventa `""` (altrimenti sarebbe una riga vuota).
fn riga_csv<I, C>(celle: I) -> String
where
    I: IntoIterator<Item = C>,
    C: AsRef<str>,
{
    let celle: Vec<String> = celle.into_iter().map(|c| cella(c.as_ref())).collect();
    let mut out = String::new();
    if let [sola] = celle.as_slice()
        && sola.is_empty()
    {
        out.push_str("\"\"");
    } else {
        for (i, c) in celle.iter().enumerate() {
            if i > 0 {
                out.push(';');
            }
            if c.contains([';', '"', '\r', '\n']) {
                out.push('"');
                out.push_str(&c.replace('"', "\"\""));
                out.push('"');
            } else {
                out.push_str(c);
            }
        }
    }
    out.push_str("\r\n");
    out
}

/// Dieci cifre esadecimali a caso (`uuid.uuid4().hex[:10]`).
fn a_caso() -> String {
    let mut h = RandomState::new().build_hasher();
    h.write_u128(SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0));
    h.write_u32(std::process::id());
    format!("{:010x}", h.finish() & 0xff_ffff_ffff)
}

/// Scrive il CSV (UTF-8 con BOM, punto e virgola: si apre bene in Excel italiano).
/// Il file nasce intero o non nasce. Ritorna le righe scritte.
/// Ogni riga e' un elenco di celle gia' in testo (il `None` di Python = "").
pub fn scrivi_csv<R, I, C>(file: &Path, intestazioni: &[&str], righe: R) -> Esito<usize>
where
    R: IntoIterator<Item = I>,
    I: IntoIterator<Item = C>,
    C: AsRef<str>,
{
    // il file temporaneo e' nostro e nuovo: create_new, mai sopra un altro file
    let (tmp, aperto) = loop {
        let tmp = file.with_file_name(format!(".orgtmp_{}.csv", a_caso()));
        match OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(f) => break (tmp, f),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    };
    let esito = scrivi(aperto, intestazioni, righe).and_then(|n| {
        fs::rename(&tmp, file)?; // il nome l'ha scelto l'utente nella finestra «Salva» (os.replace)
        Ok(n)
    });
    togli_se_resta(&tmp);
    Ok(esito?)
}

fn scrivi<R, I, C>(aperto: fs::File, intestazioni: &[&str], righe: R) -> io::Result<usize>
where
    R: IntoIterator<Item = I>,
    I: IntoIterator<Item = C>,
    C: AsRef<str>,
{
    let mut out = BufWriter::new(aperto);
    out.write_all("\u{feff}".as_bytes())?; // utf-8-sig
    out.write_all(riga_csv(intestazioni).as_bytes())?;
    let mut n = 0usize;
    for r in righe {
        out.write_all(riga_csv(r).as_bytes())?;
        n = n.saturating_add(1);
    }
    out.into_inner().map_err(|e| e.into_error())?.sync_all()?;
    Ok(n)
}

fn togli_se_resta(tmp: &PathBuf) {
    if tmp.exists() {
        let _ = fs::remove_file(tmp); // il nostro file temporaneo, mai quello dell'utente
    }
}

#[cfg(test)]
mod prove;
