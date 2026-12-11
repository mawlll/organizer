// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Un albero XML piccolo, con le posizioni di ogni pezzo nel testo originale.
//!
//! In Python i metadati di EPUB e XMP passano da `xml.dom.minidom`, che riscrive il documento
//! intero. Qui l'albero serve solo a TROVARE gli elementi (per spazio dei nomi e nome locale, come
//! `getElementsByTagNameNS`); le modifiche sono «tagli» sul testo originale ([`Modifiche`]), cosi'
//! tutto il resto del file (spazi, commenti, ordine degli attributi, `<?xpacket?>`) resta byte per
//! byte com'era.
//!
//! Il lettore e' `quick-xml` (Rust puro) usato solo per spezzare il testo: nomi, spazi dei nomi,
//! attributi e riferimenti (`&amp;`, `&#233;`) li risolve questo modulo. Le DTD non sono ammesse
//! (si rifiutano gia' prima, in [`super::xml`]).

use std::collections::HashSet;

use quick_xml::events::Event;

use crate::{Errore, Esito};

/// Spazio dei nomi del prefisso `xml:` (sempre definito).
pub const NS_XML: &str = "http://www.w3.org/XML/1998/namespace";
/// Spazio dei nomi delle dichiarazioni `xmlns` / `xmlns:x`.
pub const NS_XMLNS: &str = "http://www.w3.org/2000/xmlns/";

/// Un attributo di un elemento, con il pezzo di testo che occupa (spazio davanti compreso).
#[derive(Clone, Debug)]
pub struct Attributo {
    /// Spazio dei nomi (`None` = nessuno: gli attributi senza prefisso non ne hanno).
    pub ns: Option<String>,
    /// Nome locale (senza prefisso).
    pub locale: String,
    /// Nome come scritto nel file (`pdf:Keywords`).
    pub qname: String,
    /// Valore gia' decodificato (`&amp;` = `&`).
    pub valore: String,
    /// Inizio nel testo: lo spazio che lo precede.
    pub inizio: usize,
    /// Fine nel testo: subito dopo le virgolette di chiusura.
    pub fine: usize,
}

/// Un elemento dell'albero. Gli elementi stanno in ordine di documento: i discendenti di `i`
/// sono `i+1 ..= ultimo_discendente`.
#[derive(Clone, Debug)]
pub struct Elemento {
    pub ns: Option<String>,
    pub locale: String,
    pub qname: String,
    pub attributi: Vec<Attributo>,
    /// Inizio del tag di apertura (`<`).
    pub inizio: usize,
    /// Subito dopo il `>` del tag di apertura (per `<a/>` = `fine`).
    pub fine_apertura: usize,
    /// Inizio del tag di chiusura `</a>` (per `<a/>` = `fine`).
    pub inizio_chiusura: usize,
    /// Subito dopo l'elemento intero.
    pub fine: usize,
    /// Scritto come `<a/>`.
    pub vuoto: bool,
    pub genitore: Option<usize>,
    pub figli: Vec<usize>,
    pub ultimo_discendente: usize,
    /// Il testo dei figli diretti di tipo testo e CDATA, uniti (come `_testo` di Python, senza strip).
    pub testo_diretto: String,
}

/// L'albero: solo posizioni e nomi, il testo resta a chi l'ha letto.
#[derive(Clone, Debug, Default)]
pub struct Albero {
    pub elementi: Vec<Elemento>,
}

fn errore(messaggio: impl std::fmt::Display) -> Errore {
    Errore::valore(format!("XML: {messaggio}"))
}

impl Albero {
    /// Legge `testo` (XML gia' decodificato). Errore se non e' ben formato.
    pub fn nuovo(testo: &str) -> Esito<Albero> {
        let mut lettore = quick_xml::Reader::from_str(testo);
        lettore.config_mut().check_end_names = true;
        let mut elementi: Vec<Elemento> = Vec::new();
        let mut pila: Vec<usize> = Vec::new();
        // spazi dei nomi in vigore: una lista di (prefisso, uri) per ogni elemento aperto
        let mut ambiti: Vec<Vec<(String, String)>> = Vec::new();
        let mut radici = 0usize;
        loop {
            let inizio = posizione(lettore.buffer_position())?;
            let evento = lettore.read_event().map_err(errore)?;
            let fine = posizione(lettore.buffer_position())?;
            let grezzo = testo.get(inizio..fine).ok_or_else(|| errore("posizione"))?;
            match evento {
                Event::Start(_) | Event::Empty(_) => {
                    let vuoto = matches!(evento, Event::Empty(_));
                    if pila.is_empty() {
                        radici += 1;
                        if radici > 1 {
                            return Err(errore("junk after document element"));
                        }
                    }
                    let (qname, attr_grezzi) = leggi_tag(grezzo, inizio)?;
                    let mut ambito = Vec::new();
                    for a in &attr_grezzi {
                        if a.qname == "xmlns" {
                            ambito.push((String::new(), a.valore.clone()));
                        } else if let Some(pref) = a.qname.strip_prefix("xmlns:") {
                            ambito.push((pref.to_string(), a.valore.clone()));
                        }
                    }
                    ambiti.push(ambito);
                    let (prefisso, locale) = dividi(&qname);
                    let ns = risolvi(&ambiti, prefisso, true)?;
                    let mut attributi = Vec::with_capacity(attr_grezzi.len());
                    let mut visti = HashSet::new();
                    for a in attr_grezzi {
                        let (ap, al) = dividi(&a.qname);
                        let ans = if a.qname == "xmlns" || ap == Some("xmlns") {
                            Some(NS_XMLNS.to_string())
                        } else {
                            risolvi(&ambiti, ap, false)?
                        };
                        if !visti.insert((ans.clone(), al.to_string())) {
                            return Err(errore("duplicate attribute"));
                        }
                        attributi.push(Attributo {
                            ns: ans,
                            locale: al.to_string(),
                            qname: a.qname,
                            valore: a.valore,
                            inizio: a.inizio,
                            fine: a.fine,
                        });
                    }
                    let i = elementi.len();
                    let genitore = pila.last().copied();
                    if let Some(g) = genitore
                        && let Some(el) = elementi.get_mut(g)
                    {
                        el.figli.push(i);
                    }
                    elementi.push(Elemento {
                        ns,
                        locale: locale.to_string(),
                        qname,
                        attributi,
                        inizio,
                        fine_apertura: fine,
                        inizio_chiusura: fine,
                        fine,
                        vuoto,
                        genitore,
                        figli: Vec::new(),
                        ultimo_discendente: i,
                        testo_diretto: String::new(),
                    });
                    if vuoto {
                        ambiti.pop();
                        chiudi(&mut elementi, i);
                    } else {
                        pila.push(i);
                    }
                }
                Event::End(_) => {
                    let i = pila.pop().ok_or_else(|| errore("mismatched tag"))?;
                    ambiti.pop();
                    if let Some(el) = elementi.get_mut(i) {
                        el.inizio_chiusura = inizio;
                        el.fine = fine;
                    }
                    chiudi(&mut elementi, i);
                }
                Event::Text(_) | Event::GeneralRef(_) => {
                    let pezzo = decodifica(&normalizza_righe(grezzo))?;
                    match pila.last().and_then(|&i| elementi.get_mut(i)) {
                        Some(el) => el.testo_diretto.push_str(&pezzo),
                        None if pezzo.chars().all(|c| matches!(c, ' ' | '\t' | '\n' | '\r')) => {}
                        None => return Err(errore("text outside the document element")),
                    }
                }
                Event::CData(_) => {
                    let dentro = grezzo
                        .strip_prefix("<![CDATA[")
                        .and_then(|r| r.strip_suffix("]]>"))
                        .ok_or_else(|| errore("CDATA"))?;
                    match pila.last().and_then(|&i| elementi.get_mut(i)) {
                        Some(el) => el.testo_diretto.push_str(&normalizza_righe(dentro)),
                        None => return Err(errore("CDATA outside the document element")),
                    }
                }
                Event::DocType(_) => return Err(errore("DOCTYPE")),
                Event::Decl(_) | Event::PI(_) | Event::Comment(_) => {}
                Event::Eof => break,
            }
        }
        if !pila.is_empty() {
            return Err(errore("no element found"));
        }
        if radici == 0 {
            return Err(errore("no element found"));
        }
        Ok(Albero { elementi })
    }

    pub fn get(&self, i: usize) -> Option<&Elemento> {
        self.elementi.get(i)
    }

    /// Gli indici dei discendenti di `i` (escluso `i`), in ordine di documento.
    pub fn discendenti(&self, i: usize) -> std::ops::Range<usize> {
        match self.elementi.get(i) {
            Some(el) => (i + 1)..(el.ultimo_discendente + 1),
            None => 0..0,
        }
    }

    /// `getElementsByTagNameNS(ns, locale)` su tutto il documento (radice compresa).
    /// `ns = None` = qualunque spazio dei nomi (il `"*"` di minidom).
    pub fn cerca(&self, ns: Option<&str>, locale: &str) -> Vec<usize> {
        (0..self.elementi.len()).filter(|&i| self.e(i, ns, locale)).collect()
    }

    /// `getElementsByTagNameNS(ns, locale)` sui discendenti di `i`.
    pub fn cerca_sotto(&self, i: usize, ns: Option<&str>, locale: &str) -> Vec<usize> {
        self.discendenti(i).filter(|&j| self.e(j, ns, locale)).collect()
    }

    /// L'elemento `i` ha questo spazio dei nomi (`None` = qualunque) e questo nome locale?
    pub fn e(&self, i: usize, ns: Option<&str>, locale: &str) -> bool {
        self.elementi.get(i).is_some_and(|el| el.locale == locale && ns.is_none_or(|n| el.ns.as_deref() == Some(n)))
    }

    /// L'attributo di `i` con questo spazio dei nomi (`None` = senza) e nome locale.
    pub fn attributo(&self, i: usize, ns: Option<&str>, locale: &str) -> Option<&Attributo> {
        self.elementi.get(i)?.attributi.iter().find(|a| a.locale == locale && a.ns.as_deref() == ns)
    }
}

fn posizione(p: u64) -> Esito<usize> {
    usize::try_from(p).map_err(|_| errore("posizione"))
}

/// Chiude l'elemento `i`: il suo ultimo discendente e' l'ultimo elemento letto.
fn chiudi(elementi: &mut [Elemento], i: usize) {
    let ultimo = elementi.len().saturating_sub(1);
    if let Some(el) = elementi.get_mut(i) {
        el.ultimo_discendente = ultimo.max(i);
    }
}

fn dividi(qname: &str) -> (Option<&str>, &str) {
    match qname.split_once(':') {
        Some((p, l)) => (Some(p), l),
        None => (None, qname),
    }
}

/// Lo spazio dei nomi di un prefisso; senza prefisso: quello predefinito per gli elementi,
/// nessuno per gli attributi.
fn risolvi(ambiti: &[Vec<(String, String)>], prefisso: Option<&str>, elemento: bool) -> Esito<Option<String>> {
    let cercato = match prefisso {
        None if !elemento => return Ok(None),
        None => "",
        Some("xml") => return Ok(Some(NS_XML.to_string())),
        Some(p) => p,
    };
    for ambito in ambiti.iter().rev() {
        if let Some((_, uri)) = ambito.iter().rev().find(|(p, _)| p == cercato) {
            // xmlns="" toglie lo spazio predefinito
            return Ok(if uri.is_empty() { None } else { Some(uri.clone()) });
        }
    }
    if cercato.is_empty() { Ok(None) } else { Err(errore(format!("unbound prefix {cercato}"))) }
}

struct AttrGrezzo {
    qname: String,
    valore: String,
    inizio: usize,
    fine: usize,
}

/// Nome e attributi di un tag di apertura (`<a x="1">` o `<a/>`); `base` = la sua posizione.
fn leggi_tag(tag: &str, base: usize) -> Esito<(String, Vec<AttrGrezzo>)> {
    let b = tag.as_bytes();
    let spazio = |c: u8| matches!(c, b' ' | b'\t' | b'\n' | b'\r');
    let mut i = 1usize; // dopo '<'
    while i < b.len() && !spazio(b[i]) && b[i] != b'/' && b[i] != b'>' {
        i += 1;
    }
    let nome = tag.get(1..i).ok_or_else(|| errore("tag"))?.to_string();
    if nome.is_empty() {
        return Err(errore("tag"));
    }
    let mut attributi = Vec::new();
    loop {
        let prima = i;
        while i < b.len() && spazio(b[i]) {
            i += 1;
        }
        if i >= b.len() || b[i] == b'/' || b[i] == b'>' {
            break;
        }
        if i == prima {
            return Err(errore("not well-formed (invalid token)"));
        }
        let inizio_nome = i;
        while i < b.len() && !spazio(b[i]) && b[i] != b'=' {
            i += 1;
        }
        let qname = tag.get(inizio_nome..i).ok_or_else(|| errore("tag"))?.to_string();
        while i < b.len() && spazio(b[i]) {
            i += 1;
        }
        if b.get(i) != Some(&b'=') {
            return Err(errore("not well-formed (invalid token)"));
        }
        i += 1;
        while i < b.len() && spazio(b[i]) {
            i += 1;
        }
        let virgolette = match b.get(i) {
            Some(&q @ (b'"' | b'\'')) => q,
            _ => return Err(errore("not well-formed (invalid token)")),
        };
        let inizio_valore = i + 1;
        let fine_valore = b
            .get(inizio_valore..)
            .and_then(|r| r.iter().position(|&c| c == virgolette))
            .map(|n| inizio_valore + n)
            .ok_or_else(|| errore("unclosed token"))?;
        let grezzo = tag.get(inizio_valore..fine_valore).ok_or_else(|| errore("tag"))?;
        if grezzo.contains('<') {
            return Err(errore("not well-formed (invalid token)"));
        }
        // normalizzazione degli attributi: a-capo e tabulazioni diventano spazi
        let normale: String =
            normalizza_righe(grezzo).chars().map(|c| if matches!(c, '\t' | '\n') { ' ' } else { c }).collect();
        i = fine_valore + 1;
        attributi.push(AttrGrezzo { qname, valore: decodifica(&normale)?, inizio: base + prima, fine: base + i });
    }
    Ok((nome, attributi))
}

/// `\r\n` e `\r` diventano `\n`, come fa ogni lettore XML.
fn normalizza_righe(s: &str) -> String {
    if s.contains('\r') { s.replace("\r\n", "\n").replace('\r', "\n") } else { s.to_string() }
}

/// Sostituisce i riferimenti (`&amp;`, `&lt;`, `&#233;`, `&#xE9;`); un'entita' sconosciuta e' un errore.
pub fn decodifica(s: &str) -> Esito<String> {
    if !s.contains('&') {
        return Ok(s.to_string());
    }
    let mut out = String::with_capacity(s.len());
    let mut resto = s;
    while let Some(pos) = resto.find('&') {
        out.push_str(resto.get(..pos).unwrap_or(""));
        let dopo = resto.get(pos + 1..).unwrap_or("");
        let fine = dopo.find(';').ok_or_else(|| errore("not well-formed (invalid token)"))?;
        let nome = dopo.get(..fine).unwrap_or("");
        let c = match nome {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            "apos" => '\'',
            _ => {
                let numero = if let Some(h) = nome.strip_prefix("#x") {
                    u32::from_str_radix(h, 16).ok()
                } else if let Some(d) = nome.strip_prefix('#') {
                    d.parse::<u32>().ok()
                } else {
                    return Err(errore(format!("undefined entity &{nome};")));
                };
                numero
                    .and_then(char::from_u32)
                    .filter(|&c| c != '\0')
                    .ok_or_else(|| errore("reference to invalid character number"))?
            }
        };
        out.push(c);
        resto = dopo.get(fine + 1..).unwrap_or("");
    }
    out.push_str(resto);
    Ok(out)
}

/// Testo pronto per stare dentro un elemento (`&`, `<`, `>`).
pub fn testo_xml(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Testo pronto per stare in un attributo fra virgolette doppie.
pub fn attributo_xml(s: &str) -> String {
    testo_xml(s).replace('"', "&quot;").replace('\t', "&#9;").replace('\n', "&#10;").replace('\r', "&#13;")
}

/// I tagli da fare sul testo originale. Si raccolgono tutti, poi [`applica`](Modifiche::applica)
/// li mette in fila: un taglio che sta dentro un pezzo gia' sostituito o tolto si scarta (e' quello
/// che succede in un DOM: togliere un elemento toglie anche le modifiche fatte dentro).
#[derive(Debug, Default)]
pub struct Modifiche {
    tagli: Vec<(usize, usize, String, usize)>,
    aperti: HashSet<usize>,
    prossimo: usize,
}

impl Modifiche {
    pub fn nuove() -> Self {
        Self::default()
    }

    pub fn vuote(&self) -> bool {
        self.tagli.is_empty()
    }

    fn taglio(&mut self, inizio: usize, fine: usize, nuovo: String) {
        self.prossimo += 1;
        self.tagli.push((inizio, fine, nuovo, self.prossimo));
    }

    /// Toglie l'elemento intero (`removeChild`).
    pub fn togli(&mut self, albero: &Albero, i: usize) {
        if let Some(el) = albero.get(i) {
            self.taglio(el.inizio, el.fine, String::new());
        }
    }

    /// Toglie un attributo (con lo spazio che lo precede).
    pub fn togli_attributo(&mut self, a: &Attributo) {
        self.taglio(a.inizio, a.fine, String::new());
    }

    /// Cambia il valore di un attributo (testo semplice: lo codifica qui).
    pub fn valore_attributo(&mut self, a: &Attributo, valore: &str) {
        self.taglio(a.inizio, a.fine, format!(" {}=\"{}\"", a.qname, attributo_xml(valore)));
    }

    /// Mette `testo` (semplice: lo codifica qui) al posto di tutto il contenuto dell'elemento.
    pub fn contenuto(&mut self, albero: &Albero, i: usize, testo: &str) {
        let Some(el) = albero.get(i) else { return };
        let t = testo_xml(testo);
        if el.vuoto {
            // <a/> diventa <a>testo</a>
            self.taglio(el.fine.saturating_sub(2), el.fine, format!(">{t}</{}>", el.qname));
        } else {
            self.taglio(el.fine_apertura, el.inizio_chiusura, t);
        }
    }

    /// Aggiunge `xml` (gia' codificato) in fondo al contenuto dell'elemento (`appendChild`).
    pub fn in_fondo(&mut self, albero: &Albero, i: usize, xml: &str) {
        let Some(el) = albero.get(i) else { return };
        if el.vuoto {
            if self.aperti.insert(i) {
                self.taglio(el.fine.saturating_sub(2), el.fine, ">".to_string());
            }
            self.taglio(el.fine, el.fine, xml.to_string());
        } else {
            self.taglio(el.inizio_chiusura, el.inizio_chiusura, xml.to_string());
        }
    }

    /// Il testo con tutti i tagli fatti.
    pub fn applica(mut self, albero: &Albero, testo: &str) -> Esito<String> {
        // chiusure degli elementi <a/> riaperti: dopo tutto quello che vi si e' aggiunto
        let mut aperti: Vec<usize> = self.aperti.iter().copied().collect();
        aperti.sort_unstable();
        for i in aperti {
            if let Some(el) = albero.get(i) {
                self.tagli.push((el.fine, el.fine, format!("</{}>", el.qname), usize::MAX));
            }
        }
        self.tagli.sort_by_key(|t| (t.0, t.3));
        let mut tenuti: Vec<(usize, usize, String)> = Vec::new();
        for (inizio, fine, nuovo, _) in self.tagli {
            let dentro = tenuti.iter().any(|(ti, tf, _)| {
                ti < tf && *ti <= inizio && fine <= *tf && !(inizio == fine && (inizio == *ti || inizio == *tf))
            });
            if dentro {
                continue;
            }
            tenuti.push((inizio, fine, nuovo));
        }
        let mut out = String::with_capacity(testo.len());
        let mut pos = 0usize;
        for (inizio, fine, nuovo) in tenuti {
            if inizio < pos || fine < inizio {
                return Err(errore("modifiche sovrapposte"));
            }
            out.push_str(testo.get(pos..inizio).ok_or_else(|| errore("posizione"))?);
            out.push_str(&nuovo);
            pos = fine;
        }
        out.push_str(testo.get(pos..).ok_or_else(|| errore("posizione"))?);
        Ok(out)
    }
}
