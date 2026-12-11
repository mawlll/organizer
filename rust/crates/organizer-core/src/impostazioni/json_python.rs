// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! `json.dumps(dati)` di Python, byte per byte: separatori «, » e «: », niente rientri, e gli
//! stessi caratteri protetti con `\`. Cosi' `impostazioni.json` scritto da Rust e' identico a
//! quello scritto da Python 0.10 (e i due si leggono a vicenda).

use serde_json::{Number, Value};

/// `json.dumps(valore, ensure_ascii=solo_ascii)`.
pub fn dumps(valore: &Value, solo_ascii: bool) -> String {
    let mut out = String::new();
    scrivi(&mut out, valore, solo_ascii);
    out
}

fn scrivi(out: &mut String, valore: &Value, solo_ascii: bool) {
    match valore {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(n) => out.push_str(&numero(n)),
        Value::String(s) => testo(out, s, solo_ascii),
        Value::Array(a) => {
            out.push('[');
            for (i, v) in a.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                scrivi(out, v, solo_ascii);
            }
            out.push(']');
        }
        Value::Object(m) => {
            out.push('{');
            for (i, (k, v)) in m.iter().enumerate() {
                if i > 0 {
                    out.push_str(", ");
                }
                testo(out, k, solo_ascii);
                out.push_str(": ");
                scrivi(out, v, solo_ascii);
            }
            out.push('}');
        }
    }
}

/// Un numero come lo scrive Python: interi com'erano, decimali come `repr(float)`
/// (`1e+16`, `1e-07`, `2.5`).
pub fn numero(n: &Number) -> String {
    if let Some(i) = n.as_i64() {
        return i.to_string();
    }
    if let Some(u) = n.as_u64() {
        return u.to_string();
    }
    let Some(f) = n.as_f64() else {
        return n.to_string();
    };
    decimale(f)
}

fn decimale(f: f64) -> String {
    if !f.is_finite() {
        // serde_json non legge NaN/Infinity: qui non ci si arriva
        return if f.is_nan() {
            "NaN".to_string()
        } else if f > 0.0 {
            "Infinity".to_string()
        } else {
            "-Infinity".to_string()
        };
    }
    // `repr` di Python: le cifre piu' corte che tornano allo stesso numero (come `{:e}` di Rust),
    // in notazione esponenziale se l'esponente e' < -4 o >= 16
    let sci = format!("{f:e}"); // «1.5e16», «-2e-7», «0e0»
    let Some((mantissa, esp)) = sci.split_once('e') else {
        return sci;
    };
    let Ok(esp) = esp.parse::<i32>() else {
        return sci;
    };
    if !(-4..16).contains(&esp) {
        let segno = if esp < 0 { '-' } else { '+' };
        return format!("{mantissa}e{segno}{:02}", esp.unsigned_abs());
    }
    let s = format!("{f}"); // Rust: «1.5», «100», «0.0001»
    if s.contains('.') { s } else { format!("{s}.0") }
}

/// Un testo fra virgolette con le protezioni di `json.dumps`.
fn testo(out: &mut String, s: &str, solo_ascii: bool) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if u32::from(c) < 0x20 => unicode(out, u32::from(c)),
            c if solo_ascii && u32::from(c) >= 0x7f => {
                let mut buf = [0u16; 2];
                for unita in c.encode_utf16(&mut buf) {
                    unicode(out, u32::from(*unita));
                }
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn unicode(out: &mut String, codice: u32) {
    out.push_str(&format!("\\u{codice:04x}"));
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn come_json_dumps() {
        // python: json.dumps({"a": "<e9><1f600><01><7f><2028>", "b": [1, 2.5, 1e16, 1e-7, True, None], "c": {}})
        let v = serde_json::json!({"a": "\u{e9}\u{1f600}\u{1}\u{7f}\u{2028}", "b": [1, 2.5, 1e16, 1e-7, true, null], "c": {}});
        assert_eq!(
            dumps(&v, true),
            "{\"a\": \"\x5cu00e9\x5cud83d\x5cude00\x5cu0001\x5cu007f\x5cu2028\", \"b\": [1, 2.5, 1e+16, 1e-07, true, null], \"c\": {}}"
        );
        // ensure_ascii=False: solo virgolette, barre e caratteri di controllo
        let v = serde_json::json!({"a": "\u{e9} \"q\" \\ \n \t \u{1} \u{7f}"});
        assert_eq!(dumps(&v, false), "{\"a\": \"\u{e9} \x5c\"q\x5c\" \x5c\x5c \x5cn \x5ct \x5cu0001 \u{7f}\"}");
    }

    #[test]
    fn decimali_come_repr() {
        for (f, atteso) in [
            (0.0, "0.0"),
            (1.0, "1.0"),
            (2.5, "2.5"),
            (-0.5, "-0.5"),
            (0.0001, "0.0001"),
            (0.00001, "1e-05"),
            (1e15, "1000000000000000.0"),
            (1e16, "1e+16"),
            (1.5e300, "1.5e+300"),
            (123456.789, "123456.789"),
            (0.1 + 0.2, "0.30000000000000004"),
        ] {
            assert_eq!(decimale(f), atteso, "{f}");
        }
    }
}
