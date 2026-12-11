// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! I pezzi di Python che servono al controllo dei cataloghi, rifatti con lo stesso risultato:
//! `string.Formatter().parse` (i segnaposto), `str.lstrip`/`rstrip` (i bordi), e la scrittura di
//! `json.dumps(..., ensure_ascii=False, indent=0)` (il formato dei cataloghi su disco).

use serde_json::{Map, Value};

/// I campi {0}, {1:>8}, {nome!r}... di un testo, come «nome!conversione:formato», ordinati;
/// errore se le graffe sono sbagliate. E' `segnaposto()` di lingue_strumento.py, che usa
/// `string.Formatter().parse` (stesso algoritmo di CPython: `MarkupIterator_next` + `parse_field`).
pub fn segnaposto(s: &str) -> Result<Vec<String>, String> {
    let c: Vec<char> = s.chars().collect();
    let mut i = 0usize;
    let mut campi = Vec::new();
    while i < c.len() {
        // testo semplice fino a una graffa
        let mut graffa = None;
        while let Some(&x) = c.get(i) {
            i += 1;
            if x == '{' || x == '}' {
                graffa = Some(x);
                break;
            }
        }
        let Some(g) = graffa else { break };
        let doppia = c.get(i) == Some(&g);
        if g == '}' && !doppia {
            return Err("Single '}' encountered in format string".into());
        }
        if g == '{' && i >= c.len() {
            return Err("Single '{' encountered in format string".into());
        }
        if doppia {
            i += 1;
            continue;
        }
        campi.push(campo(&c, &mut i)?);
    }
    campi.sort();
    Ok(campi)
}

/// `parse_field` di CPython; `i` e' subito dopo la `{`.
fn campo(c: &[char], i: &mut usize) -> Result<String, String> {
    let inizio = *i;
    let mut fine_nome = None;
    let mut chiusura = None;
    while let Some(&x) = c.get(*i) {
        *i += 1;
        match x {
            '{' => return Err("unexpected '{' in field name".into()),
            '[' => {
                while c.get(*i).is_some_and(|y| *y != ']') {
                    *i += 1;
                }
            }
            '}' | ':' | '!' => {
                fine_nome = Some(*i - 1);
                chiusura = Some(x);
                break;
            }
            _ => {}
        }
    }
    let nome: String = c.get(inizio..fine_nome.unwrap_or(*i)).unwrap_or(&[]).iter().collect();
    let mut conversione = String::new();
    match chiusura {
        Some('}') => return Ok(format!("{nome}!:")),
        Some('!') => {
            let Some(&conv) = c.get(*i) else {
                return Err("end of string while looking for conversion specifier".into());
            };
            *i += 1;
            conversione.push(conv);
            if let Some(&dopo) = c.get(*i) {
                *i += 1;
                if dopo == '}' {
                    return Ok(format!("{nome}!{conversione}:"));
                }
                if dopo != ':' {
                    return Err("expected ':' after conversion specifier".into());
                }
            }
        }
        Some(_) => {} // ':'
        None => return Err("expected '}' before end of string".into()),
    }
    let inizio_formato = *i;
    let mut livello = 1usize;
    while let Some(&x) = c.get(*i) {
        *i += 1;
        match x {
            '{' => livello += 1,
            '}' => {
                livello -= 1;
                if livello == 0 {
                    let formato: String = c.get(inizio_formato..*i - 1).unwrap_or(&[]).iter().collect();
                    return Ok(format!("{nome}!{conversione}:{formato}"));
                }
            }
            _ => {}
        }
    }
    Err("unmatched '{' in format spec".into())
}

/// `str.isspace` di Python: gli spazi Unicode piu' i separatori U+001C..U+001F.
pub fn spazio(c: char) -> bool {
    c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// Gli spazi iniziali e finali di un testo (`bordi()` di lingue_strumento.py).
pub fn bordi(s: &str) -> (&str, &str) {
    let senza_inizio = s.trim_start_matches(spazio);
    let inizio = s.get(..s.len() - senza_inizio.len()).unwrap_or("");
    let senza_fine = s.trim_end_matches(spazio);
    let fine = s.get(senza_fine.len()..).unwrap_or("");
    (inizio, fine)
}

/// Caratteri di controllo e di direzione del testo (bidi): `CONTROLLO` di lingue_strumento.py.
pub fn invisibile(c: char) -> bool {
    matches!(c as u32,
        0x00..=0x08 | 0x0B..=0x0C | 0x0E..=0x1F | 0x7F..=0x9F | 0x061C | 0x200B..=0x200F
        | 0x2028..=0x202E | 0x2066..=0x2069 | 0xFEFF)
}

/// Un testo JSON come lo scrive Python con `ensure_ascii=False`.
fn stringa_json(s: &str, uscita: &mut String) {
    uscita.push('"');
    for c in s.chars() {
        match c {
            '"' => uscita.push_str("\\\""),
            '\\' => uscita.push_str("\\\\"),
            '\n' => uscita.push_str("\\n"),
            '\r' => uscita.push_str("\\r"),
            '\t' => uscita.push_str("\\t"),
            '\u{8}' => uscita.push_str("\\b"),
            '\u{c}' => uscita.push_str("\\f"),
            c if (c as u32) < 0x20 => uscita.push_str(&format!("\\u{:04x}", c as u32)),
            c => uscita.push(c),
        }
    }
    uscita.push('"');
}

fn valore_json(v: &Value, uscita: &mut String) {
    match v {
        Value::String(s) => stringa_json(s, uscita),
        // nei cataloghi ci sono solo testi; il resto (sbagliato) si scrive compatto e lo segnala il controllo
        altro => uscita.push_str(&altro.to_string()),
    }
}

/// `json.dumps(voci, ensure_ascii=False, indent=0) + "\n"`, con l'a-capo scelto (`"\n"` o
/// `"\r\n"`, come scrive Python su Windows in modo testo).
pub fn json_oggetto(voci: &Map<String, Value>, a_capo: &str) -> String {
    let mut uscita = String::new();
    if voci.is_empty() {
        uscita.push_str("{}");
    } else {
        uscita.push('{');
        for (k, (chiave, valore)) in voci.iter().enumerate() {
            uscita.push_str(if k == 0 { "" } else { "," });
            uscita.push_str(a_capo);
            stringa_json(chiave, &mut uscita);
            uscita.push_str(": ");
            valore_json(valore, &mut uscita);
        }
        uscita.push_str(a_capo);
        uscita.push('}');
    }
    uscita.push_str(a_capo);
    uscita
}

/// `json.dumps(testi, ensure_ascii=False, indent=0) + "\n"` per un elenco di testi.
pub fn json_elenco(testi: &[String], a_capo: &str) -> String {
    let mut uscita = String::new();
    if testi.is_empty() {
        uscita.push_str("[]");
    } else {
        uscita.push('[');
        for (k, t) in testi.iter().enumerate() {
            uscita.push_str(if k == 0 { "" } else { "," });
            uscita.push_str(a_capo);
            stringa_json(t, &mut uscita);
        }
        uscita.push_str(a_capo);
        uscita.push(']');
    }
    uscita.push_str(a_capo);
    uscita
}
