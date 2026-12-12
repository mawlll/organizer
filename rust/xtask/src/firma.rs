// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Firma dei file di un rilascio per l'aggiornamento dal programma (`versione::aggiorna`).
//!
//! La chiave privata NON sta nel progetto (che e' pubblico): sta in
//! `~/.organizer-firma/aggiornamenti.pk8`, o dove dice `ORGANIZER_CHIAVE_FIRMA`. Persa la
//! chiave, i programmi gia' installati non accettano piu' aggiornamenti: tenerne una copia.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use organizer_core::ambiente;
use organizer_core::versione::aggiorna::{self, Tipo};
use ring::rand::SystemRandom;
use ring::signature::{Ed25519KeyPair, KeyPair};
use sha2::{Digest, Sha256};

pub const USO: &str = "cargo run -p xtask -- firma <comando>\n\n  \
    chiave                      crea la chiave privata (fuori dal progetto) e scrive la pubblica\n  \
    pubblica                    scrive la chiave pubblica della privata\n  \
    file <cartella> <versione>  firma i file della versione in <cartella> (<nome>.firma accanto)\n  \
    prova <cartella> <versione> <binario>\n                              \
                                sito finto per gli ambienti di prova (rust/linux/desktop): versione.json,\n                              \
                                download/ e prova.env, firmati con la chiave DI PROVA (solo in locale)\n\n\
    La privata: ORGANIZER_CHIAVE_FIRMA, senno' ~/.organizer-firma/aggiornamenti.pk8\n";

fn percorso_chiave() -> PathBuf {
    if let Some(p) = ambiente::variabile_piena("ORGANIZER_CHIAVE_FIRMA") {
        return PathBuf::from(p);
    }
    let casa = ambiente::variabile_piena("USERPROFILE").or_else(|| ambiente::variabile_piena("HOME")).unwrap_or_default();
    PathBuf::from(casa).join(".organizer-firma").join("aggiornamenti.pk8")
}

fn leggi_chiave(p: &Path) -> Result<Ed25519KeyPair, String> {
    let dati = fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
    Ed25519KeyPair::from_pkcs8(&dati).map_err(|e| format!("{}: chiave non valida ({e})", p.display()))
}

/// Crea la privata; mai sopra una che esiste gia'.
fn chiave(p: &Path) -> Result<String, String> {
    if p.exists() {
        return Err(format!("{} esiste gia': non la sovrascrivo", p.display()));
    }
    let doc = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).map_err(|e| format!("chiave: {e}"))?;
    if let Some(cartella) = p.parent() {
        fs::create_dir_all(cartella).map_err(|e| format!("{}: {e}", cartella.display()))?;
    }
    let mut f = fs::OpenOptions::new().write(true).create_new(true).open(p).map_err(|e| format!("{}: {e}", p.display()))?;
    f.write_all(doc.as_ref()).map_err(|e| format!("{}: {e}", p.display()))?;
    pubblica(p)
}

fn pubblica(p: &Path) -> Result<String, String> {
    Ok(aggiorna::esadecimale(leggi_chiave(p)?.public_key().as_ref()))
}

/// Firma i file della versione presenti in `cartella`; i nomi dei file firmati.
pub fn firma_cartella(chiave: &Ed25519KeyPair, cartella: &Path, versione: &str) -> Result<Vec<String>, String> {
    let mut fatti = Vec::new();
    for tipo in Tipo::TUTTI {
        let nome = tipo.nome_file(versione);
        let file = cartella.join(&nome);
        if !file.is_file() {
            continue;
        }
        let dati = fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        let sha = aggiorna::esadecimale(&Sha256::digest(&dati));
        let testo = aggiorna::messaggio(versione, tipo, &sha);
        let firma = chiave.sign(testo.as_bytes());
        // controllo: la firma appena fatta deve tornare con la chiave di questa coppia
        if !aggiorna::firma_valida(chiave.public_key().as_ref(), &testo, firma.as_ref()) {
            return Err(format!("{nome}: firma che non torna"));
        }
        let uscita = cartella.join(format!("{nome}.firma"));
        fs::write(&uscita, format!("{}\n", aggiorna::esadecimale(firma.as_ref())))
            .map_err(|e| format!("{}: {e}", uscita.display()))?;
        fatti.push(nome);
    }
    Ok(fatti)
}

/// La chiave dei collaudi e degli ambienti di prova: nota a tutti, vale SOLO con un sito finto su
/// questo computer (`ORGANIZER_CHIAVE_PROVA` insieme a `ORGANIZER_VERSIONE_PROVA`).
const SEME_PROVA: [u8; 32] = [7; 32];

/// Un «sito» con una versione nuova di Linux (file unico) firmata con la chiave di prova.
pub fn sito_di_prova(cartella: &Path, versione: &str, binario: &Path) -> Result<(), String> {
    let k = Ed25519KeyPair::from_seed_unchecked(&SEME_PROVA).map_err(|e| format!("chiave di prova: {e}"))?;
    let _ = fs::remove_dir_all(cartella);
    let scarichi = cartella.join("download");
    fs::create_dir_all(&scarichi).map_err(|e| format!("{}: {e}", scarichi.display()))?;
    let tipo = Tipo::LinuxBinario;
    let dati = fs::read(binario).map_err(|e| format!("{}: {e}", binario.display()))?;
    fs::write(scarichi.join(tipo.nome_file(versione)), &dati).map_err(|e| format!("download: {e}"))?;
    let sha = aggiorna::esadecimale(&Sha256::digest(&dati));
    let firma = k.sign(aggiorna::messaggio(versione, tipo, &sha).as_bytes());
    let json = format!(
        "{{\n \"versione\": \"{versione}\",\n \"sha256\": {{\n  \"linux\": \"{sha}\"\n }},\n \"firme\": {{\n  \"{}\": \"{}\"\n }}\n}}\n",
        tipo.chiave(),
        aggiorna::esadecimale(firma.as_ref())
    );
    fs::write(cartella.join("versione.json"), json).map_err(|e| format!("versione.json: {e}"))?;
    let env = format!(
        "ORGANIZER_VERSIONE_PROVA=http://127.0.0.1:8099/versione.json\nORGANIZER_CHIAVE_PROVA={}\n",
        aggiorna::esadecimale(k.public_key().as_ref())
    );
    fs::write(cartella.join("prova.env"), env).map_err(|e| format!("prova.env: {e}"))
}

pub fn main(argomenti: &[String]) -> u8 {
    let p = percorso_chiave();
    let esito = match argomenti.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["chiave"] => chiave(&p).map(|pubblica| {
            println!("chiave privata: {}  (copiala in un posto sicuro, MAI nel progetto)", p.display());
            println!("chiave pubblica (va in versione/aggiorna.rs, CHIAVE_PUBBLICA):\n{pubblica}");
        }),
        ["pubblica"] => pubblica(&p).map(|k| println!("{k}")),
        ["file", cartella, versione] => (|| {
            let k = leggi_chiave(&p)?;
            if aggiorna::esadecimale(k.public_key().as_ref()) != aggiorna::CHIAVE_PUBBLICA {
                return Err("la chiave privata non e' quella di CHIAVE_PUBBLICA nel programma".to_string());
            }
            let fatti = firma_cartella(&k, Path::new(cartella), versione)?;
            if fatti.is_empty() {
                return Err(format!("nessun file della versione {versione} in {cartella}"));
            }
            for n in fatti {
                println!("firmato: {n}");
            }
            Ok(())
        })(),
        ["prova", cartella, versione, binario] => sito_di_prova(Path::new(cartella), versione, Path::new(binario)).map(|()| {
            println!("sito di prova in {cartella} (versione {versione})");
        }),
        _ => {
            print!("{USO}");
            return 2;
        }
    };
    match esito {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("errore: {e}");
            1
        }
    }
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn firma_i_file_presenti() {
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join("Master-Organizer-1.0.0-setup.exe"), b"setup").unwrap();
        fs::write(d.path().join("organizer_1.0.0_amd64.deb"), b"deb").unwrap();
        fs::write(d.path().join("Master-Organizer-0.9.0-setup.exe"), b"vecchio").unwrap();
        let k = Ed25519KeyPair::from_seed_unchecked(&[3u8; 32]).unwrap();
        let fatti = firma_cartella(&k, d.path(), "1.0.0").unwrap();
        assert_eq!(fatti, ["Master-Organizer-1.0.0-setup.exe", "organizer_1.0.0_amd64.deb"]);
        let firma = fs::read_to_string(d.path().join("organizer_1.0.0_amd64.deb.firma")).unwrap();
        let firma = aggiorna::da_esadecimale(firma.trim()).unwrap();
        let sha = aggiorna::esadecimale(&Sha256::digest(b"deb"));
        assert!(aggiorna::firma_valida(
            k.public_key().as_ref(),
            &aggiorna::messaggio("1.0.0", Tipo::Deb, &sha),
            &firma
        ));
    }

    #[test]
    fn sito_di_prova_firmato_con_la_chiave_di_prova() {
        let d = tempfile::tempdir().unwrap();
        let bin = d.path().join("organizer");
        fs::write(&bin, b"programma").unwrap();
        let sito = d.path().join("agg");
        sito_di_prova(&sito, "99.0.0", &bin).unwrap();
        let v: serde_json::Value = serde_json::from_str(&fs::read_to_string(sito.join("versione.json")).unwrap()).unwrap();
        assert_eq!(v["versione"], "99.0.0");
        let firma = aggiorna::da_esadecimale(v["firme"]["linux-binario"].as_str().unwrap()).unwrap();
        let k = Ed25519KeyPair::from_seed_unchecked(&SEME_PROVA).unwrap();
        let sha = aggiorna::esadecimale(&Sha256::digest(b"programma"));
        assert!(aggiorna::firma_valida(k.public_key().as_ref(), &aggiorna::messaggio("99.0.0", Tipo::LinuxBinario, &sha), &firma));
        assert_eq!(fs::read(sito.join("download/Master-Organizer-99.0.0-linux-x86_64")).unwrap(), b"programma");
        let env = fs::read_to_string(sito.join("prova.env")).unwrap();
        assert!(env.contains("ORGANIZER_VERSIONE_PROVA=http://127.0.0.1:8099/versione.json\n"));
        assert!(env.contains(&aggiorna::esadecimale(k.public_key().as_ref())));
        // la chiave di prova NON e' quella vera
        assert_ne!(aggiorna::esadecimale(k.public_key().as_ref()), aggiorna::CHIAVE_PUBBLICA);
    }

    #[test]
    fn non_sovrascrive_la_chiave() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("k/chiave.pk8");
        let pubblica = chiave(&p).unwrap();
        assert_eq!(pubblica.len(), 64);
        assert!(chiave(&p).is_err());
        assert_eq!(super::pubblica(&p).unwrap(), pubblica);
    }
}
