// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! EPUB: metadati Dublin Core dentro l'OPF. Si riscrive lo zip intero in un file nuovo.

use std::collections::BTreeMap;
use std::fs::{File, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::Path;

use chrono::{Datelike, Timelike};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use super::{Albero, DC, EPUB, Modifiche, TETTO_EPUB, Valori, chiave, errore_zip, voce, xml};
use crate::lingua::t;
use crate::{Errore, Esito};

fn apri(p: &Path) -> Esito<ZipArchive<File>> {
    crate::nuvola::permetti_lettura(p)?; // solo cloud: leggerlo lo scarica
    ZipArchive::new(File::open(p)?).map_err(errore_zip)
}

/// (nome del file OPF dentro lo zip, testo, albero, indice dell'elemento metadata).
fn opf(z: &mut ZipArchive<File>) -> Esito<(String, String, Albero, usize)> {
    let (_, contenitore) = xml(&voce(z, "META-INF/container.xml")?)?;
    let radici = contenitore.cerca(None, "rootfile");
    let Some(&prima) = radici.first() else {
        return Err(Errore::valore(t("EPUB senza indice")));
    };
    let nome = contenitore.attributo(prima, None, "full-path").map(|a| a.valore.clone()).unwrap_or_default();
    let (testo, albero) = xml(&voce(z, &nome)?)?;
    let Some(&meta) = albero.cerca(None, "metadata").first() else {
        return Err(Errore::valore(t("EPUB senza metadati")));
    };
    Ok((nome, testo, albero, meta))
}

/// Il testo dei figli diretti, senza spazi ai lati (`_testo` di Python).
fn testo_di(albero: &Albero, i: usize) -> String {
    albero.get(i).map(|e| e.testo_diretto.trim().to_string()).unwrap_or_default()
}

pub(super) fn leggi(p: &Path) -> Esito<BTreeMap<String, String>> {
    let mut z = apri(p)?;
    let (_, _, albero, meta) = opf(&mut z)?;
    Ok(EPUB
        .iter()
        .map(|(campo, nome)| {
            let testi: Vec<String> = albero
                .cerca_sotto(meta, Some(DC), nome)
                .into_iter()
                .map(|i| testo_di(&albero, i))
                .filter(|s| !s.is_empty())
                .collect();
            (campo.to_string(), testi.join("; "))
        })
        .collect())
}

/// Le modifiche all'OPF (`_epub_modifica` di Python).
fn modifica(albero: &Albero, testo: &str, meta: usize, valori: &Valori) -> Esito<String> {
    let mut m = Modifiche::nuove();
    for (campo, v) in valori {
        let Some(nome) = chiave(EPUB, campo) else { continue };
        let nodi = albero.cerca_sotto(meta, Some(DC), nome);
        let Some(v) = v else {
            if campo == "title" {
                return Err(Errore::valore(t("un EPUB deve avere un titolo: non lo cancello")));
            }
            for &n in &nodi {
                m.togli(albero, n);
            }
            continue;
        };
        match nodi.split_first() {
            Some((&primo, altri)) => {
                for &n in altri {
                    m.togli(albero, n);
                }
                m.contenuto(albero, primo, v);
            }
            None => {
                let nuovo = format!("<dc:{nome} xmlns:dc=\"{DC}\">{}</dc:{nome}>", xml::testo_xml(v));
                m.in_fondo(albero, meta, &nuovo);
            }
        }
    }
    m.applica(albero, testo)
}

/// L'ora attuale per una voce zip (come `writestr` di Python, che mette l'ora locale).
fn adesso() -> zip::DateTime {
    let ora = chrono::Local::now().naive_local();
    let anno = u16::try_from(ora.year()).unwrap_or(1980);
    zip::DateTime::from_date_and_time(
        anno,
        ora.month() as u8,
        ora.day() as u8,
        ora.hour() as u8,
        ora.minute() as u8,
        ora.second() as u8,
    )
    .unwrap_or_default()
}

pub(super) fn scrivi(p: &Path, tmp: &Path, valori: &Valori) -> Esito<()> {
    let mut z = apri(p)?;
    let quante = z.len();
    let mut totale: u64 = 0;
    let mut nomi: Vec<String> = Vec::with_capacity(quante);
    for i in 0..quante {
        let f = z.by_index_raw(i).map_err(errore_zip)?;
        totale = totale.saturating_add(f.size());
        nomi.push(f.name().map_err(errore_zip)?.into_owned());
    }
    if totale > TETTO_EPUB {
        return Err(Errore::valore(t("EPUB troppo grande una volta scompattato")));
    }
    if z.has_duplicate_names() {
        return Err(Errore::valore(t("EPUB con voci doppie: non lo riscrivo")));
    }
    if nomi.iter().any(|n| n == "META-INF/signatures.xml") {
        return Err(Errore::valore(t("EPUB firmato: riscriverlo annullerebbe la firma")));
    }
    let (nome_opf, testo, albero, meta) = opf(&mut z)?;
    let nuovo = modifica(&albero, &testo, meta, valori)?;

    let file = OpenOptions::new().write(true).create_new(true).open(tmp)?;
    let mut out = ZipWriter::new(BufWriter::new(file));
    // "mimetype" per primo e non compresso, come vuole lo standard
    let mut ordine: Vec<usize> = (0..quante).collect();
    ordine.sort_by_key(|&i| nomi.get(i).is_none_or(|n| n != "mimetype"));
    for i in ordine {
        let Some(nome) = nomi.get(i) else { continue };
        if *nome == nome_opf {
            let opzioni = SimpleFileOptions::default()
                .compression_method(CompressionMethod::Deflated)
                .last_modified_time(adesso());
            out.start_file(nome.as_str(), opzioni).map_err(errore_zip)?;
            out.write_all(nuovo.as_bytes())?;
            continue;
        }
        let mut f = z.by_index(i).map_err(errore_zip)?;
        let metodo = if nome == "mimetype" { CompressionMethod::Stored } else { CompressionMethod::Deflated };
        let mut opzioni = SimpleFileOptions::default()
            .compression_method(metodo)
            .last_modified_time(f.last_modified().unwrap_or_default())
            .large_file(f.size() >= 0xFFFF_FFFF);
        if let Some(modo) = f.unix_mode() {
            opzioni = opzioni.unix_permissions(modo);
        }
        if f.is_dir() {
            out.add_directory(nome.as_str(), opzioni).map_err(errore_zip)?;
            continue;
        }
        out.start_file(nome.as_str(), opzioni).map_err(errore_zip)?;
        std::io::copy(&mut f, &mut out)?; // a pezzi: niente file interi in memoria
    }
    let mut scritto = out.finish().map_err(errore_zip)?;
    scritto.flush()?;
    drop(scritto);

    if !integro(tmp, quante) {
        return Err(Errore::valore(t("la copia nuova non è integra: originale lasciato com'era")));
    }
    Ok(())
}

/// Lo zip si apre, ogni voce si legge fino in fondo (controllo CRC, come `testzip`) e ne ha `quante`.
fn integro(p: &Path, quante: usize) -> bool {
    let Ok(mut z) = apri(p) else { return false };
    if z.len() != quante || z.has_duplicate_names() {
        return false;
    }
    (0..z.len()).all(|i| match z.by_index(i) {
        Ok(mut f) => std::io::copy(&mut f, &mut std::io::sink()).is_ok(),
        Err(_) => false,
    })
}
