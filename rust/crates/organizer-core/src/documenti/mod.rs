// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Metadati di PDF ed EPUB, con gli stessi nomi di campo dei tag audio.
//! Il file va riscritto per intero: qui si prepara e si controlla la copia nuova; la copia
//! dell'originale e lo scambio li fa `tag`. Mai una scrittura sopra l'originale.
//!
//! Come si usa (da `tag`):
//! - [`ESTENSIONI`] dice quali file passano da qui; [`campi`] quali campi ha quel tipo di file;
//! - [`leggi`] da' i valori attuali (`campo -> testo`, gia' senza spazi ai lati);
//! - [`prepara`] scrive in un file temporaneo NUOVO la versione con i valori cambiati e la rilegge:
//!   se non torna e' un errore e l'originale non e' stato toccato.
//!
//! `rinomina` usa [`voce`] e [`xml`] per leggere titolo e autore di un EPUB con gli stessi tetti.

use std::collections::BTreeMap;
use std::path::Path;

use crate::base::suffisso_minuscolo;
use crate::lingua::t;
use crate::{Errore, Esito};

mod epub;
mod pdf;
pub mod xml;

pub use xml::{Albero, Elemento, Modifiche};

/// Campo di Organizer -> chiave del dizionario Info del PDF.
pub const PDF: &[(&str, &str)] =
    &[("title", "/Title"), ("artist", "/Author"), ("comment", "/Subject"), ("genre", "/Keywords")];
/// Campo di Organizer -> elemento Dublin Core dell'EPUB.
pub const EPUB: &[(&str, &str)] =
    &[("title", "title"), ("artist", "creator"), ("comment", "description"), ("genre", "subject"), ("date", "date")];
/// I file che passano da questo modulo (minuscole, col punto).
pub const ESTENSIONI: &[&str] = &[".pdf", ".epub"];
/// Spazio dei nomi del Dublin Core.
pub const DC: &str = "http://purl.org/dc/elements/1.1/";
/// Tetto di un file di metadati (OPF, container.xml, XMP).
pub const TETTO_OPF: u64 = 5 * 1024 * 1024;
/// Somma delle voci scompattate di un EPUB: oltre e' una bomba zip.
pub const TETTO_EPUB: u64 = 500 * 1024 * 1024;

/// I valori da scrivere: campo -> testo, `None` = cancella il campo. In ordine, come il `dict` di Python.
pub type Valori = [(String, Option<String>)];

/// `p` e' un PDF o un EPUB (dall'estensione)?
pub fn gestito(p: &Path) -> bool {
    ESTENSIONI.contains(&suffisso_minuscolo(p).as_str())
}

/// I campi di quel tipo di file (campo, chiave nel file): [`PDF`] per i `.pdf`, altrimenti [`EPUB`].
pub fn campi(p: &Path) -> &'static [(&'static str, &'static str)] {
    if suffisso_minuscolo(p) == ".pdf" { PDF } else { EPUB }
}

fn chiave(campi: &'static [(&'static str, &'static str)], campo: &str) -> Option<&'static str> {
    campi.iter().find(|(c, _)| *c == campo).map(|(_, k)| *k)
}

/// Controlla e decodifica un file XML preso da un EPUB o da un PDF (`_xml` di Python): tetto di
/// dimensione, niente DOCTYPE/ENTITY ne' byte nulli (le bombe XML passano da li'), UTF-8 (con o
/// senza BOM). Restituisce il testo e il suo albero ([`Albero`]); le posizioni dell'albero sono
/// nel testo restituito.
pub fn xml(dati: &[u8]) -> Esito<(String, Albero)> {
    if dati.len() as u64 > TETTO_OPF {
        return Err(Errore::valore(t("EPUB con metadati troppo grandi")));
    }
    let senza_bom = dati.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(dati);
    let controllo = String::from_utf8_lossy(senza_bom);
    let maiuscolo = controllo.to_uppercase();
    if maiuscolo.contains("<!DOCTYPE") || maiuscolo.contains("<!ENTITY") || controllo.contains('\0') {
        return Err(Errore::valore(t("EPUB con XML non ammesso")));
    }
    let testo = std::str::from_utf8(senza_bom)
        .map_err(|e| Errore::valore(format!("XML: not well-formed (invalid token): {e}")))?
        .to_string();
    let albero = Albero::nuovo(&testo)?;
    Ok((testo, albero))
}

/// Legge una voce di uno zip con il tetto dei metadati (`_voce` di Python): voce che manca =
/// «EPUB incompleto», troppo grande = «EPUB con metadati troppo grandi».
pub fn voce<R: std::io::Read + std::io::Seek>(z: &mut zip::ZipArchive<R>, nome: &str) -> Esito<Vec<u8>> {
    use std::io::Read;
    let f = match z.by_name(nome) {
        Ok(f) => f,
        Err(zip::result::ZipError::FileNotFound) => return Err(Errore::valore(t("EPUB incompleto"))),
        Err(e) => return Err(errore_zip(e)),
    };
    if f.size() > TETTO_OPF {
        return Err(Errore::valore(t("EPUB con metadati troppo grandi")));
    }
    let mut dati = Vec::new();
    // anche se l'intestazione mente sulla dimensione, non si legge oltre il tetto
    f.take(TETTO_OPF + 1).read_to_end(&mut dati)?;
    if dati.len() as u64 > TETTO_OPF {
        return Err(Errore::valore(t("EPUB con metadati troppo grandi")));
    }
    Ok(dati)
}

/// Un errore della libreria zip come errore del nucleo (i problemi di disco restano `Io`).
pub(crate) fn errore_zip(e: zip::result::ZipError) -> Errore {
    match e {
        zip::result::ZipError::Io(e) => Errore::Io(e),
        altro => Errore::valore(altro.to_string()),
    }
}

/// I metadati attuali: campo -> testo (vuoto se manca), per tutti i campi di [`campi`].
/// PDF protetti da password ed EPUB rotti o sospetti sono un errore, mai un arresto.
pub fn leggi(p: &Path) -> Esito<BTreeMap<String, String>> {
    if suffisso_minuscolo(p) == ".pdf" { pdf::leggi(p) } else { epub::leggi(p) }
}

/// Scrive in `tmp` (che NON deve esistere: si crea in modo esclusivo) la versione di `p` con i
/// valori nuovi e controlla che torni: stesse pagine o zip integro, e rilette i valori richiesti.
/// `p` non si tocca mai. Se qualcosa va storto `tmp` si cancella (solo se l'ha creato questa funzione).
pub fn prepara(p: &Path, tmp: &Path, valori: &Valori) -> Esito<()> {
    let esisteva = tmp.symlink_metadata().is_ok();
    let esito = prepara_dentro(p, tmp, valori);
    if esito.is_err() && !esisteva {
        let _ = std::fs::remove_file(tmp); // file temporaneo nostro
    }
    esito
}

fn prepara_dentro(p: &Path, tmp: &Path, valori: &Valori) -> Esito<()> {
    let ammessi = campi(p);
    if valori.iter().any(|(k, _)| chiave(ammessi, k).is_none()) {
        return Err(Errore::valore(t("campo non previsto per ") + &suffisso_minuscolo(p)));
    }
    if suffisso_minuscolo(p) == ".pdf" {
        pdf::scrivi(p, tmp, valori)?;
    } else {
        epub::scrivi(p, tmp, valori)?;
    }
    let letti = leggi(tmp)?;
    let uguali =
        valori.iter().all(|(k, v)| v.as_deref().unwrap_or("") == letti.get(k).map(String::as_str).unwrap_or(""));
    if !uguali {
        return Err(Errore::valore(t("la copia nuova non ha i valori richiesti: originale lasciato com'era")));
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod prove;
