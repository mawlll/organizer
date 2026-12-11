// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Impronte: un elenco di SHA-256 dei file di una cartella, salvato NELLA cartella
//! (`.organizer_impronte.json`, così viaggia col disco). La verifica rilegge i file e dice quali sono
//! cambiati SENZA che nessuno li abbia toccati (stessa dimensione e stessa data, contenuto diverso =
//! disco che perde dati), quali mancano e quali sono nuovi. Non cancella e non sposta mai niente.
//!
//! Il file è lo stesso della versione Python (chiavi, numeri, ordine): uno scritto da una si
//! verifica con l'altra.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::base::{Ferma, nome};
use crate::nuvola;
use crate::sicuro::tutti;
use crate::{Errore, Esito, t};

pub const NOME: &str = ".organizer_impronte.json";
pub const VERSIONE: i64 = 1;
pub const PEZZO: usize = 1024 * 1024;

/// `avanzamento(fatti, totale, unità)`: qui in MB letti.
pub use crate::base::AvanzamentoMb;

/// SHA-256 in esadecimale minuscolo. Fermato = errore `Interrupted`.
fn sha(p: &Path, ferma: Option<&Ferma>, letti: &mut dyn FnMut(usize)) -> io::Result<String> {
    let mut h = Sha256::new();
    let mut f = fs::File::open(p)?;
    let mut buf = vec![0u8; PEZZO];
    loop {
        if ferma.is_some_and(Ferma::richiesto) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, t("fermato dall'utente")));
        }
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(buf.get(..n).unwrap_or(&[]));
        letti(n);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// `st_mtime_ns` di Python: nanosecondi dal 1970 (negativi prima).
fn mtime_ns(m: &fs::Metadata) -> Option<i64> {
    let quando = m.modified().ok()?;
    match quando.duration_since(UNIX_EPOCH) {
        Ok(d) => i64::try_from(d.as_nanos()).ok(),
        Err(e) => i64::try_from(e.duration().as_nanos()).ok().map(|n| -n),
    }
}

/// Un file di adesso: percorso, byte, data in ns.
type Adesso = (PathBuf, u64, i64);

/// {rel con le «/»: (percorso, byte, mtime_ns)} dei file di adesso, senza il file delle impronte.
fn elenco(cartella: &Path, sottocartelle: bool) -> BTreeMap<String, Adesso> {
    let mut out = BTreeMap::new();
    for p in tutti(cartella, sottocartelle, None) {
        if !p.is_file() || nome(&p) == NOME {
            continue;
        }
        let Ok(m) = fs::metadata(&p) else { continue };
        let Some(mtime) = mtime_ns(&m) else { continue };
        let Ok(rel) = p.strip_prefix(cartella) else { continue };
        let rel: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
        out.insert(rel.join("/"), (p.clone(), m.len(), mtime));
    }
    out
}

/// Le impronte salvate ({rel: [sha, byte, mtime_ns]}), o None se non ci sono o non valgono.
pub fn leggi(cartella: &Path) -> Option<BTreeMap<String, Vec<Value>>> {
    let testo = fs::read_to_string(cartella.join(NOME)).ok()?;
    let d: Value = serde_json::from_str(&testo).ok()?;
    let voci = d.get("file")?.as_object()?;
    if d.get("versione").and_then(Value::as_i64) != Some(VERSIONE) {
        return None;
    }
    Some(
        voci.iter()
            .filter_map(|(k, v)| v.as_array().filter(|a| a.len() == 3).map(|a| (k.clone(), a.clone())))
            .collect(),
    )
}

/// Byte e data salvati sono quelli di adesso?
fn stessi(salvata: &[Value], byte: u64, mtime: i64) -> bool {
    salvata.get(1).and_then(Value::as_u64) == Some(byte) && salvata.get(2).and_then(Value::as_i64) == Some(mtime)
}

fn contatore<'a>(avanzamento: AvanzamentoMb<'a>, totale: u64) -> impl FnMut(usize) + 'a {
    let mut fatti: u64 = 0;
    let tot = usize::try_from((totale / PEZZO as u64).max(1)).unwrap_or(usize::MAX);
    move |n| {
        fatti += n as u64;
        if let Some(a) = avanzamento {
            a(usize::try_from(fatti / PEZZO as u64).unwrap_or(usize::MAX), tot, "MB");
        }
    }
}

/// Il risultato di [`crea`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Creato {
    pub file: usize,
    pub nuovi: usize,
    pub tolti: usize,
}

/// Il JSON con `indent=0` di Python: a capo fra le voci, nessun rientro.
fn json_indent0(v: &Value) -> io::Result<Vec<u8>> {
    let mut out = Vec::new();
    let formato = serde_json::ser::PrettyFormatter::with_indent(b"");
    let mut s = serde_json::Serializer::with_formatter(&mut out, formato);
    serde::Serialize::serialize(v, &mut s).map_err(io::Error::other)?;
    Ok(out)
}

/// Crea o aggiorna le impronte. Un file con dimensione e data uguali a quelle salvate tiene la
/// sua impronta vecchia SENZA essere riletto: è voluto, altrimenti un file rovinato dal disco
/// verrebbe «benedetto» col contenuto rovinato.
/// Fermato a metà: nessun file scritto (le impronte di prima restano intere).
pub fn crea(cartella: &Path, sottocartelle: bool, ferma: Option<&Ferma>, avanzamento: AvanzamentoMb) -> Esito<Creato> {
    let vecchie = leggi(cartella).unwrap_or_default();
    let ora = elenco(cartella, sottocartelle);
    let da_fare = |k: &str, byte: u64, mtime: i64| vecchie.get(k).is_none_or(|v| !stessi(v, byte, mtime));
    // i file solo cloud non si leggono (leggerli li scarica): niente impronta nuova, e restano
    // contati; quella vecchia, se c'e', resta com'e'
    let totale: u64 =
        ora.iter().filter(|(k, v)| da_fare(k, v.1, v.2) && !nuvola::da_saltare(&v.0)).map(|(_, v)| v.1).sum();
    let mut letti = contatore(avanzamento, totale);
    let mut voci = Map::new();
    let mut nuovi = 0usize;
    for (rel, (p, byte, mtime)) in &ora {
        if da_fare(rel, *byte, *mtime) {
            if nuvola::da_saltare(p) {
                continue;
            }
            match sha(p, ferma, &mut letti) {
                Ok(h) => {
                    voci.insert(rel.clone(), json!([h, byte, mtime]));
                    nuovi += 1;
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => return Err(Errore::Annullato),
                // illeggibile adesso: senza impronta, la verifica lo dirà nuovo
                Err(_) => continue,
            }
        } else if let Some(v) = vecchie.get(rel) {
            voci.insert(rel.clone(), Value::Array(v.clone()));
        }
    }
    let creato = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let documento = json!({"versione": VERSIONE, "creato": creato, "sottocartelle": sottocartelle, "file": voci});
    let tmp = cartella.join(format!("{NOME}.tmp"));
    {
        let mut f = fs::File::create(&tmp)?; // file nostro: si riscrive
        f.write_all(&json_indent0(&documento)?)?;
        f.sync_all()?;
    }
    if let Err(e) = fs::rename(&tmp, cartella.join(NOME)) {
        let _ = fs::remove_file(&tmp);
        return Err(e.into());
    }
    let tolti = vecchie.keys().filter(|k| !ora.contains_key(*k)).count();
    Ok(Creato { file: voci.len(), nuovi, tolti })
}

/// Il risultato di [`verifica`]: percorsi relativi con le «/», in ordine.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Verifica {
    pub controllati: usize,
    /// contenuto cambiato con dimensione e data uguali
    pub rovinati: Vec<String>,
    /// data o dimensione diverse (qualcuno l'ha cambiato: non è un guasto)
    pub modificati: Vec<String>,
    pub mancanti: Vec<String>,
    pub nuovi: Vec<String>,
    pub illeggibili: Vec<String>,
}

pub fn verifica(cartella: &Path, ferma: Option<&Ferma>, avanzamento: AvanzamentoMb) -> Esito<Verifica> {
    let Some(salvate) = leggi(cartella) else {
        return Err(Errore::valore(t("qui non ci sono impronte: creale prima")));
    };
    let sotto = fs::read_to_string(cartella.join(NOME))
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|d| d.get("sottocartelle").map(|v| v.as_bool().unwrap_or(true)))
        .unwrap_or(true);
    let ora = elenco(cartella, sotto);
    let totale: u64 = salvate.keys().filter_map(|k| ora.get(k)).filter(|v| !nuvola::da_saltare(&v.0)).map(|v| v.1).sum();
    let mut letti = contatore(avanzamento, totale);
    let mut r = Verifica::default();
    for (rel, salvata) in &salvate {
        let Some((p, byte, mtime)) = ora.get(rel) else {
            r.mancanti.push(rel.clone());
            continue;
        };
        if !stessi(salvata, *byte, *mtime) {
            r.modificati.push(rel.clone());
            continue;
        }
        // solo cloud: non si legge, quindi non si sa (ne' controllato ne' rovinato ne' illeggibile)
        if nuvola::da_saltare(p) {
            continue;
        }
        let uguale = match sha(p, ferma, &mut letti) {
            Ok(h) => salvata.first().and_then(Value::as_str) == Some(h.as_str()),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => return Err(Errore::Annullato),
            Err(_) => {
                r.illeggibili.push(rel.clone());
                continue;
            }
        };
        r.controllati += 1;
        if !uguale {
            r.rovinati.push(rel.clone());
        }
    }
    r.nuovi = ora.keys().filter(|k| !salvate.contains_key(*k)).cloned().collect();
    Ok(r)
}

#[cfg(test)]
mod prove;
