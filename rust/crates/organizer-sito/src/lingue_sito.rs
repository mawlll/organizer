// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Testi del sito nelle altre lingue: un file lingue/<codice>.json per lingua (sito/lingue_sito.py).
//!
//! Italiano e inglese restano scritti nel programma (`testi.json`); le altre lingue sono traduzioni
//! dell'inglese con la stessa forma. Il file di una lingua si usa solo se passa `controlla`.
//!
//! ```text
//! organizer-sito esporta           scrive lingue/_it.json e lingue/_en.json (da tradurre)
//! organizer-sito controlla [cod]   controlla le traduzioni presenti
//! ```

use std::fs;
use std::path::Path;

use serde_json::Value;

/// codice (cartella del sito e file) -> (nome nella lingua stessa, valore dell'attributo lang)
pub const LINGUE: &[(&str, (&str, &str))] = &[
    ("en", ("English", "en")),
    ("it", ("Italiano", "it")),
    ("fr", ("Français", "fr")),
    ("de", ("Deutsch", "de")),
    ("es", ("Español", "es")),
    ("pt", ("Português", "pt")),
    ("nl", ("Nederlands", "nl")),
    ("pl", ("Polski", "pl")),
    ("ro", ("Română", "ro")),
    ("cs", ("Čeština", "cs")),
    ("sk", ("Slovenčina", "sk")),
    ("hu", ("Magyar", "hu")),
    ("sv", ("Svenska", "sv")),
    ("da", ("Dansk", "da")),
    ("no", ("Norsk", "nb")),
    ("fi", ("Suomi", "fi")),
    ("el", ("Ελληνικά", "el")),
    ("bg", ("Български", "bg")),
    ("hr", ("Hrvatski", "hr")),
    ("sr", ("Српски", "sr-Cyrl")),
    ("sl", ("Slovenščina", "sl")),
    ("lt", ("Lietuvių", "lt")),
    ("lv", ("Latviešu", "lv")),
    ("et", ("Eesti", "et")),
    ("ru", ("Русский", "ru")),
    ("uk", ("Українська", "uk")),
    ("zh", ("简体中文", "zh-Hans")),
];
/// le altre scrivono 61,4 MB
pub const PUNTO_DECIMALE: &[&str] = &["en", "zh"];

/// nei testi legali il nome e il contatto del titolare restano segnaposto: li mette il generatore
pub const SEGNA_TITOLARE: &str = "[[TITOLARE]]";
pub const SEGNA_CONTATTO: &str = "[[CONTATTO]]";

const TAG_VUOTI: &[&str] = &["br", "img", "hr", "wbr"];

/// (nome, attributo lang) di una lingua del sito.
pub fn lingua(codice: &str) -> Option<(&'static str, &'static str)> {
    LINGUE.iter().find(|(c, _)| *c == codice).map(|(_, v)| *v)
}

/// `str.isspace()` di Python: gli spazi Unicode piu' i separatori 0x1c-0x1f.
pub(crate) fn spazio_py(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// `str.strip()` di Python.
pub(crate) fn strip_py(s: &str) -> &str {
    s.trim_matches(spazio_py)
}

// ---- le espressioni regolari di Python, scritte a mano (stesse corrispondenze di re.findall) ----

/// Le corrispondenze di `pattern` da sinistra a destra, senza sovrapposizioni: `prova(s, i)` dice
/// la lunghezza in byte della corrispondenza che comincia in `i`, se c'e'.
fn trova_tutte(s: &str, prova: impl Fn(&str, usize) -> Option<usize>) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < s.len() {
        if let Some(n) = prova(s, i)
            && n > 0
        {
            out.push((i, s.get(i..i + n).unwrap_or("")));
            i += n;
            continue;
        }
        // avanti di un carattere
        i += s.get(i..).and_then(|r| r.chars().next()).map_or(1, char::len_utf8);
    }
    out
}

/// Byte da `i` in poi che rispettano `classe` (tutti ASCII).
fn corsa(s: &str, i: usize, classe: impl Fn(u8) -> bool) -> usize {
    s.as_bytes().get(i..).map_or(0, |b| b.iter().take_while(|&&c| classe(c)).count())
}

/// `\{[a-z_]+(:[^{}<>]*)?\}|\[\[[A-Z]+\]\]`: anche gli esempi della documentazione («{nome}»,
/// «{data:%Y-%m-%d}»), che come gli altri segnaposto devono restare uguali al riferimento.
fn segnaposto_in(s: &str, i: usize) -> Option<usize> {
    let b = s.as_bytes();
    if b.get(i) == Some(&b'{') {
        let n = corsa(s, i + 1, |c| c.is_ascii_lowercase() || c == b'_');
        if n > 0 {
            let mut j = i + 1 + n;
            if b.get(j) == Some(&b':') {
                j += 1 + corsa(s, j + 1, |c| !matches!(c, b'{' | b'}' | b'<' | b'>'));
            }
            if b.get(j) == Some(&b'}') {
                return Some(j + 1 - i);
            }
        }
    }
    if b.get(i) == Some(&b'[') && b.get(i + 1) == Some(&b'[') {
        let n = corsa(s, i + 2, |c| c.is_ascii_uppercase());
        if n > 0 && b.get(i + 2 + n) == Some(&b']') && b.get(i + 3 + n) == Some(&b']') {
            return Some(n + 4);
        }
    }
    None
}

/// `<[^<>]*>`
fn tag_in(s: &str, i: usize) -> Option<usize> {
    let b = s.as_bytes();
    if b.get(i) != Some(&b'<') {
        return None;
    }
    let resto = b.get(i + 1..)?;
    let j = resto.iter().position(|&c| c == b'<' || c == b'>')?;
    (resto.get(j) == Some(&b'>')).then_some(j + 2)
}

/// `&[a-zA-Z#0-9]+;`
fn entita_in(s: &str, i: usize) -> Option<usize> {
    let b = s.as_bytes();
    if b.get(i) != Some(&b'&') {
        return None;
    }
    let n = corsa(s, i + 1, |c| c.is_ascii_alphanumeric() || c == b'#');
    (n > 0 && b.get(i + 1 + n) == Some(&b';')).then_some(n + 2)
}

fn tutte(s: &str, prova: impl Fn(&str, usize) -> Option<usize>) -> Vec<String> {
    trova_tutte(s, prova).into_iter().map(|(_, m)| m.to_string()).collect()
}

fn ordinate(s: &str, prova: impl Fn(&str, usize) -> Option<usize>) -> Vec<String> {
    let mut v = tutte(s, prova);
    v.sort();
    v
}

/// `re.sub(pattern, "", s)`
fn togli(s: &str, prova: impl Fn(&str, usize) -> Option<usize>) -> String {
    let mut out = String::with_capacity(s.len());
    let mut da = 0;
    for (i, m) in trova_tutte(s, prova) {
        out.push_str(s.get(da..i).unwrap_or(""));
        da = i + m.len();
    }
    out.push_str(s.get(da..).unwrap_or(""));
    out
}

/// `<\s*(/?)\s*([a-zA-Z0-9]+)` all'inizio del tag: (chiude, nome)
fn nome_tag(t: &str) -> Option<(bool, String)> {
    let r = t.strip_prefix('<')?.trim_start_matches(spazio_py);
    let (chiude, r) = match r.strip_prefix('/') {
        Some(dopo) => (true, dopo.trim_start_matches(spazio_py)),
        None => (false, r),
    };
    let n = corsa(r, 0, |c| c.is_ascii_alphanumeric());
    if n == 0 {
        return None;
    }
    Some((chiude, r.get(..n)?.to_ascii_lowercase()))
}

/// True se ogni tag aperto si chiude, nell'ordine giusto: «</em>x<em>» ha gli stessi tag di
/// «<em>x</em>» ma rompe la pagina.
fn annidati(testo: &str) -> bool {
    let mut pila: Vec<String> = Vec::new();
    for t in tutte(testo, tag_in) {
        let Some((chiude, nome)) = nome_tag(&t) else {
            return false;
        };
        let senza_ultimo = t.get(..t.len().saturating_sub(1)).unwrap_or("");
        if TAG_VUOTI.contains(&nome.as_str()) || senza_ultimo.trim_end_matches(spazio_py).ends_with('/') {
            continue;
        }
        if chiude {
            if pila.pop().as_deref() != Some(nome.as_str()) {
                return false;
            }
        } else {
            pila.push(nome);
        }
    }
    pila.is_empty()
}

/// caratteri di controllo e di direzione del testo: mai in una traduzione
fn vietato(c: char) -> bool {
    matches!(c as u32, 0x00..=0x1f | 0x7f..=0x9f | 0x200b..=0x200f | 0x2028..=0x202e | 0x2066..=0x2069 | 0x061c | 0xfeff)
}

/// `repr` di Python di un elenco di segnaposto («['{f}']»).
fn repr_elenco(v: &[String]) -> String {
    let voci: Vec<String> = v.iter().map(|s| format!("'{s}'")).collect();
    format!("[{}]", voci.join(", "))
}

fn confronta(rif: &Value, tr: &Value, dove: &str, errori: &mut Vec<String>) {
    match rif {
        Value::Object(r) => {
            let stesse = match tr {
                Value::Object(t) => t.len() == r.len() && r.keys().all(|k| t.contains_key(k)),
                _ => false,
            };
            if !stesse {
                errori.push(format!("{dove}: chiavi diverse dal riferimento"));
                return;
            }
            for (k, v) in r {
                if let Some(t) = tr.get(k) {
                    confronta(v, t, &format!("{dove}.{k}"), errori);
                }
            }
        }
        Value::Array(r) => {
            let Value::Array(t) = tr else {
                errori.push(format!("{dove}: elenco di lunghezza diversa dal riferimento"));
                return;
            };
            if t.len() != r.len() {
                errori.push(format!("{dove}: elenco di lunghezza diversa dal riferimento"));
                return;
            }
            for (i, (a, b)) in r.iter().zip(t).enumerate() {
                confronta(a, b, &format!("{dove}[{i}]"), errori);
            }
        }
        _ => confronta_testo(rif.as_str().unwrap_or(""), tr, dove, errori),
    }
}

fn confronta_testo(rif: &str, tr: &Value, dove: &str, errori: &mut Vec<String>) {
    let Value::String(tr) = tr else {
        errori.push(format!("{dove}: non è un testo"));
        return;
    };
    let tr = tr.as_str();
    let senza_tag = togli(tr, tag_in);
    let entita = |s: &str| {
        let mut v: Vec<String> = tutte(s, entita_in).into_iter().filter(|e| e != "&amp;").collect();
        v.sort();
        v
    };
    let senza_segnaposto = togli(tr, segnaposto_in);
    if strip_py(tr).is_empty() {
        errori.push(format!("{dove}: vuoto"));
    } else if tr != strip_py(tr) && rif == strip_py(rif) {
        errori.push(format!("{dove}: spazi in testa o in coda"));
    } else if tr.chars().any(vietato) {
        errori.push(format!("{dove}: caratteri di controllo o di direzione"));
    } else if ordinate(tr, segnaposto_in) != ordinate(rif, segnaposto_in) {
        errori.push(format!("{dove}: segnaposto diversi ({})", repr_elenco(&ordinate(rif, segnaposto_in))));
    } else if ordinate(tr, tag_in) != ordinate(rif, tag_in) {
        errori.push(format!("{dove}: tag HTML diversi dal riferimento"));
    } else if annidati(rif) && !annidati(tr) {
        errori.push(format!("{dove}: tag HTML chiusi nell'ordine sbagliato"));
    } else if senza_tag.contains('<') || senza_tag.contains('>') {
        errori.push(format!("{dove}: «<» o «>» fuori da un tag"));
    // «&amp;» e' una «e» scritta come simbolo («Privacy &amp; Security»): una lingua puo' scriverla a parole
    } else if entita(tr) != entita(rif) || togli(tr, entita_in).contains('&') {
        errori.push(format!("{dove}: «&» o entità diverse dal riferimento"));
    } else if senza_segnaposto.contains('{') || senza_segnaposto.contains('}') {
        errori.push(format!("{dove}: graffe fuori da un segnaposto"));
    }
}

/// Errori certi di una traduzione rispetto al riferimento inglese ([] = si può usare).
pub fn controlla(rif: &Value, tr: &Value) -> Vec<String> {
    let mut errori = Vec::new();
    confronta(rif, tr, "", &mut errori);
    errori
}

/// Perche' un file di lingua non si legge: il nome dell'eccezione di Python.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NonSiLegge(pub &'static str);

/// Il file lingue/<codice>.json; `Ok(None)` se non c'e'.
/// utf-8-sig: un file salvato col BOM da un editor di Windows si legge lo stesso.
/// File rovinato: `Err`, chi chiama salta la lingua.
pub fn leggi(cartella: &Path, codice: &str) -> Result<Option<Value>, NonSiLegge> {
    let f = cartella.join(format!("{codice}.json"));
    if !f.exists() {
        return Ok(None);
    }
    let byte = fs::read(&f).map_err(|e| NonSiLegge(nome_errore_io(&e)))?;
    let byte = byte.strip_prefix(b"\xef\xbb\xbf".as_slice()).unwrap_or(&byte);
    let testo = std::str::from_utf8(byte).map_err(|_| NonSiLegge("UnicodeDecodeError"))?;
    // json.loads accetta spazi bianchi solo ASCII intorno al documento, come serde_json
    match serde_json::from_str::<Value>(testo) {
        Ok(v) => Ok(Some(v)),
        Err(e) if e.classify() == serde_json::error::Category::Io => Err(NonSiLegge("OSError")),
        Err(e) if e.to_string().contains("recursion limit") => Err(NonSiLegge("RecursionError")),
        Err(_) => Err(NonSiLegge("JSONDecodeError")),
    }
}

fn nome_errore_io(e: &std::io::Error) -> &'static str {
    match e.kind() {
        std::io::ErrorKind::PermissionDenied => "PermissionError",
        std::io::ErrorKind::NotFound => "FileNotFoundError",
        std::io::ErrorKind::IsADirectory => "IsADirectoryError",
        _ => "OSError",
    }
}

/// `json.dumps(dati, ensure_ascii=False, indent=1) + "\n"` di Python.
pub fn json_python(dati: &Value) -> String {
    use serde::Serialize;
    let mut out = Vec::new();
    let mut ser = serde_json::Serializer::with_formatter(&mut out, serde_json::ser::PrettyFormatter::with_indent(b" "));
    if dati.serialize(&mut ser).is_err() {
        return String::new();
    }
    let mut testo = String::from_utf8(out).unwrap_or_default();
    testo.push('\n');
    testo
}

/// Scrive lingue/<nome> (testo di Python: utf-8, a capo «\n»), con una sostituzione atomica.
pub fn scrivi(cartella: &Path, nome: &str, dati: &Value) -> std::io::Result<()> {
    fs::create_dir_all(cartella)?;
    crate::genera::scrivi_file(&cartella.join(nome), json_python(dati).as_bytes())
}
