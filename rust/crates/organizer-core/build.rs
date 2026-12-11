// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Mette i cataloghi delle lingue (rust/lingue/<codice>.json) dentro il programma:
//! genera `cataloghi.rs` con una tabella (codice, testo JSON).
#![allow(clippy::disallowed_methods)] // qui le variabili sono quelle di cargo

use std::fmt::Write as _;
use std::path::PathBuf;
use std::{env, fs};

fn main() {
    let qui = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let lingue = qui.join("..").join("..").join("lingue");
    println!("cargo:rerun-if-changed={}", lingue.display());
    let mut codici: Vec<(String, PathBuf)> = Vec::new();
    if let Ok(voci) = fs::read_dir(&lingue) {
        for voce in voci.flatten() {
            let p = voce.path();
            let nome = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
            if let Some(codice) = nome.strip_suffix(".json")
                && !codice.starts_with('_')
                && !codice.is_empty()
            {
                println!("cargo:rerun-if-changed={}", p.display());
                codici.push((codice.to_string(), p));
            }
        }
    }
    codici.sort();
    let mut testo = String::from("/// (codice, catalogo JSON {italiano: tradotto}), in ordine di codice.\n");
    testo.push_str("pub(crate) static CATALOGHI: &[(&str, &str)] = &[\n");
    for (codice, p) in &codici {
        let assoluto = fs::canonicalize(p).unwrap_or_else(|_| p.clone());
        // su Windows canonicalize mette il prefisso \\?\ davanti: include_str! vuole il percorso normale
        let pulito = assoluto.display().to_string();
        let pulito = pulito.strip_prefix(r"\\?\").unwrap_or(&pulito).to_string();
        let _ = writeln!(testo, "    ({codice:?}, include_str!({pulito:?})),");
    }
    testo.push_str("];\n");
    let uscita = PathBuf::from(env::var("OUT_DIR").unwrap_or_default()).join("cataloghi.rs");
    if let Err(e) = fs::write(&uscita, testo) {
        println!("cargo:warning=cataloghi delle lingue non scritti: {e}");
    }
}
