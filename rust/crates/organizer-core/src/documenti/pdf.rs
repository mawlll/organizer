// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! PDF: dizionario Info (e XMP, se c'e'). Si riscrive il documento intero in un file nuovo.

use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::io::{BufWriter, Write};
use std::path::Path;

use lopdf::{Dictionary, Document, Object};

use super::{DC, Modifiche, PDF, TETTO_OPF, Valori, chiave, xml};
use crate::lingua::t;
use crate::{Errore, Esito};

const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
const NS_PDF: &str = "http://ns.adobe.com/pdf/1.3/";
/// (spazio dei nomi, nome, contenitore rdf o None se testo semplice)
type VoceXmp = (&'static str, &'static str, Option<&'static str>);
/// campo -> voce XMP
const XMP: &[(&str, VoceXmp)] = &[
    ("title", (DC, "title", Some("Alt"))),
    ("artist", (DC, "creator", Some("Seq"))),
    ("comment", (DC, "description", Some("Alt"))),
    ("genre", (NS_PDF, "Keywords", None)),
];

fn errore_pdf(e: lopdf::Error) -> Errore {
    match e {
        lopdf::Error::IO(e) => Errore::Io(e),
        altro => Errore::valore(format!("PDF: {altro}")),
    }
}

fn protetto() -> Errore {
    Errore::valore(t("PDF protetto da password: non lo modifico"))
}

/// Apre il PDF; protetto da password (anche solo con la password del proprietario) = errore.
fn apri(p: &Path) -> Esito<Document> {
    crate::nuvola::permetti_lettura(p)?; // solo cloud: leggerlo lo scarica
    let dati = std::fs::read(p)?;
    match Document::load_mem(&dati) {
        Ok(doc) if doc.is_encrypted() || doc.was_encrypted() => Err(protetto()),
        Ok(doc) => Ok(doc),
        Err(e) => {
            if Document::load_metadata_mem(&dati).is_ok_and(|m| m.encrypted) {
                Err(protetto())
            } else {
                Err(errore_pdf(e))
            }
        }
    }
}

/// Firmato digitalmente: `/Perms` nel catalogo o `/SigFlags` con il primo bit nel modulo.
fn firmato(doc: &Document) -> bool {
    let Ok(radice) = doc.catalog() else { return false };
    if radice.has(b"Perms") {
        return true;
    }
    let Ok(modulo) = radice.get(b"AcroForm") else { return false };
    let Ok((_, modulo)) = doc.dereference(modulo) else { return false };
    let Ok(modulo) = modulo.as_dict() else { return false };
    modulo
        .get(b"SigFlags")
        .ok()
        .and_then(|f| doc.dereference(f).ok())
        .and_then(|(_, f)| f.as_i64().ok())
        .is_some_and(|f| f & 1 == 1)
}

/// Il dizionario Info (copia), se c'e'.
fn info(doc: &Document) -> Option<Dictionary> {
    let voce = doc.trailer.get(b"Info").ok()?;
    let (_, voce) = doc.dereference(voce).ok()?;
    voce.as_dict().ok().cloned()
}

/// Un valore del dizionario Info come testo (`str()` di pypdf).
fn testo(doc: &Document, valore: &Object) -> String {
    let Ok((_, valore)) = doc.dereference(valore) else { return String::new() };
    match valore {
        Object::String(byte, _) => {
            lopdf::decode_text_string(valore).unwrap_or_else(|_| byte.iter().map(|&b| char::from(b)).collect())
        }
        Object::Name(n) => format!("/{}", String::from_utf8_lossy(n)),
        Object::Integer(i) => i.to_string(),
        Object::Real(r) => r.to_string(),
        Object::Boolean(true) => "True".to_string(),
        Object::Boolean(false) => "False".to_string(),
        _ => String::new(),
    }
}

pub(super) fn leggi(p: &Path) -> Esito<BTreeMap<String, String>> {
    let doc = apri(p)?;
    let meta = info(&doc).unwrap_or_default();
    Ok(PDF
        .iter()
        .map(|(campo, k)| {
            let chiave = k.trim_start_matches('/').as_bytes();
            let v = meta.get(chiave).map(|v| testo(&doc, v)).unwrap_or_default();
            (campo.to_string(), v.trim().to_string())
        })
        .collect())
}

pub(super) fn scrivi(p: &Path, tmp: &Path, valori: &Valori) -> Esito<()> {
    let mut doc = apri(p)?;
    if firmato(&doc) {
        return Err(Errore::valore(t("PDF firmato digitalmente: riscriverlo annullerebbe la firma")));
    }
    let pagine = doc.get_pages().len();
    let mut meta = info(&doc).unwrap_or_default();
    for (campo, v) in valori {
        let Some(k) = chiave(PDF, campo) else { continue };
        let k = k.trim_start_matches('/');
        match v {
            None => {
                meta.remove(k.as_bytes());
            }
            Some(v) => meta.set(k, lopdf::text_string(v)),
        }
    }
    // il dizionario nuovo prende il posto del vecchio (che non resta nel file con i valori vecchi)
    let vecchio = doc.trailer.get(b"Info").ok().and_then(|v| v.as_reference().ok());
    match (vecchio, meta.is_empty()) {
        (Some(id), false) => {
            doc.objects.insert(id, Object::Dictionary(meta));
        }
        (Some(id), true) => {
            doc.trailer.remove(b"Info");
            doc.objects.remove(&id);
        }
        (None, false) => {
            let id = doc.add_object(Object::Dictionary(meta));
            doc.trailer.set("Info", Object::Reference(id));
        }
        (None, true) => {
            doc.trailer.remove(b"Info");
        }
    }
    xmp_aggiorna(&mut doc, valori);
    let file = OpenOptions::new().write(true).create_new(true).open(tmp)?;
    let mut w = BufWriter::new(file);
    doc.save_to(&mut w)?;
    w.flush()?;
    drop(w);
    if apri(tmp)?.get_pages().len() != pagine {
        return Err(Errore::valore(t("la copia nuova non ha le stesse pagine: originale lasciato com'era")));
    }
    Ok(())
}

/// Molti lettori (Acrobat per primo) leggono i metadati XMP prima del dizionario Info: se il PDF
/// li ha, i campi cambiati si aggiornano anche li', altrimenti la modifica sembrerebbe non fatta.
/// Si toccano solo i campi che l'XMP ha gia'; XMP illeggibile o insolito = lasciato com'e'.
fn xmp_aggiorna(doc: &mut Document, valori: &Valori) {
    let Ok(id) = doc.catalog().and_then(|c| c.get(b"Metadata")).and_then(Object::as_reference) else {
        return;
    };
    let Ok(dati) = doc
        .get_object(id)
        .and_then(Object::as_stream)
        .and_then(|s| s.get_plain_content_with_limit(TETTO_OPF as usize + 1))
    else {
        return;
    };
    let Ok((testo, albero)) = xml(&dati) else { return };
    let mut m = Modifiche::nuove();
    let mut cambiato = false;
    let descrizioni = albero.cerca(Some(RDF), "Description");
    for (campo, v) in valori {
        let Some((_, (ns, nome, cont))) = XMP.iter().find(|(c, _)| c == campo) else { continue };
        for &desc in &descrizioni {
            if let Some(a) = albero.attributo(desc, Some(ns), nome) {
                // forma breve: attributo
                match v {
                    None => m.togli_attributo(a),
                    Some(v) => m.valore_attributo(a, v),
                }
                cambiato = true;
            }
            let figli: Vec<usize> = albero
                .get(desc)
                .map(|d| d.figli.iter().copied().filter(|&f| albero.e(f, Some(ns), nome)).collect())
                .unwrap_or_default();
            for el in figli {
                match (v, cont) {
                    (None, _) => m.togli(&albero, el),
                    (Some(v), None) => m.contenuto(&albero, el, v),
                    (Some(v), Some(_)) => {
                        let voci = albero.cerca_sotto(el, Some(RDF), "li");
                        let Some((&prima, altre)) = voci.split_first() else {
                            continue; // struttura insolita: non si tocca
                        };
                        for &li in altre {
                            m.togli(&albero, li);
                        }
                        m.contenuto(&albero, prima, v);
                    }
                }
                cambiato = true;
            }
        }
    }
    if !cambiato {
        return;
    }
    let Ok(nuovo) = m.applica(&albero, &testo) else { return };
    if let Ok(flusso) = doc.get_object_mut(id).and_then(Object::as_stream_mut) {
        flusso.set_plain_content(nuovo.into_bytes());
    }
}
