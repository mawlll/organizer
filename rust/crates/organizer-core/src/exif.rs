// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! EXIF minimo: il blocco TIFF dei dati di una foto, letto in voci e riscritto da capo.
//! Riscrivere da capo (invece di togliere solo il puntatore) fa sparire davvero i byte della
//! posizione: un blocco GPS rimasto orfano dentro il file si leggerebbe ancora.
//! Le sottocartelle seguite sono Exif (0x8769), GPS (0x8825) e Interop (0xA005); la miniatura
//! (IFD1) non si riscrive.

/// Puntatore alla parte GPS.
pub const GPS: u16 = 0x8825;
/// Orientamento della foto.
pub const ORIENTAMENTO: u16 = 0x0112;
const SOTTO: [u16; 3] = [0x8769, GPS, 0xA005];
const PROFONDITA: usize = 4;

/// Una voce del blocco: valore grezzo nell'ordine dei byte del blocco, oppure una sottocartella.
#[derive(Debug, Clone, PartialEq)]
pub struct Voce {
    pub tag: u16,
    pub tipo: u16,
    pub conta: u32,
    pub dati: Vec<u8>,
    pub sotto: Option<Vec<Voce>>,
}

/// Il blocco EXIF letto: ordine dei byte e voci della prima cartella (IFD0).
#[derive(Debug, Clone, PartialEq)]
pub struct Tiff {
    pub grande: bool,
    pub voci: Vec<Voce>,
}

fn misura_tipo(tipo: u16) -> Option<usize> {
    Some(match tipo {
        1 | 2 | 6 | 7 => 1,
        3 | 8 => 2,
        4 | 9 | 11 | 13 => 4,
        5 | 10 | 12 => 8,
        _ => return None,
    })
}

struct Lettore<'a> {
    b: &'a [u8],
    grande: bool,
}

impl Lettore<'_> {
    fn u16(&self, i: usize) -> Option<u16> {
        let x = self.b.get(i..i.checked_add(2)?)?;
        Some(if self.grande { u16::from_be_bytes([x[0], x[1]]) } else { u16::from_le_bytes([x[0], x[1]]) })
    }

    fn u32(&self, i: usize) -> Option<u32> {
        let x = self.b.get(i..i.checked_add(4)?)?;
        let a = [x[0], x[1], x[2], x[3]];
        Some(if self.grande { u32::from_be_bytes(a) } else { u32::from_le_bytes(a) })
    }

    fn cartella(&self, inizio: usize, profondita: usize, visti: &mut Vec<usize>) -> Option<Vec<Voce>> {
        if profondita > PROFONDITA || visti.contains(&inizio) {
            return None;
        }
        visti.push(inizio);
        let n = usize::from(self.u16(inizio)?);
        let mut voci = Vec::with_capacity(n);
        for k in 0..n {
            let e = inizio + 2 + 12 * k;
            let (Some(tag), Some(tipo), Some(conta)) = (self.u16(e), self.u16(e + 2), self.u32(e + 4)) else {
                break; // cartella tagliata: si tiene quello che c'è
            };
            let Some(misura) = misura_tipo(tipo).and_then(|m| m.checked_mul(conta as usize)) else {
                continue;
            };
            let posto = if misura <= 4 { Some(e + 8) } else { self.u32(e + 8).map(|o| o as usize) };
            let Some(dati) = posto.and_then(|p| self.b.get(p..p.checked_add(misura)?)) else {
                continue; // valore fuori dal blocco: voce rovinata, saltata
            };
            let sotto = if SOTTO.contains(&tag) && (tipo == 4 || tipo == 13) && conta == 1 {
                let o = self.u32(e + 8)? as usize;
                Some(self.cartella(o, profondita + 1, visti).unwrap_or_default())
            } else {
                None
            };
            voci.push(Voce { tag, tipo, conta, dati: dati.to_vec(), sotto });
        }
        Some(voci)
    }
}

/// Legge il blocco (con o senza «Exif\0\0» davanti); None se non è un TIFF.
pub fn leggi(grezzo: &[u8]) -> Option<Tiff> {
    let b = grezzo.strip_prefix(b"Exif\0\0").unwrap_or(grezzo);
    let grande = match b.get(..4)? {
        [b'I', b'I', 42, 0] => false,
        [b'M', b'M', 0, 42] => true,
        _ => return None,
    };
    let l = Lettore { b, grande };
    let inizio = l.u32(4)? as usize;
    let voci = l.cartella(inizio, 0, &mut Vec::new())?;
    Some(Tiff { grande, voci })
}

impl Tiff {
    fn metti16(&self, v: u16) -> [u8; 2] {
        if self.grande { v.to_be_bytes() } else { v.to_le_bytes() }
    }

    fn metti32(&self, v: u32) -> [u8; 4] {
        if self.grande { v.to_be_bytes() } else { v.to_le_bytes() }
    }

    /// Scrive una cartella in fondo a `out`; ritorna dove comincia.
    fn scrivi_cartella(&self, voci: &[Voce], out: &mut Vec<u8>) -> usize {
        let mut voci: Vec<&Voce> = voci.iter().collect();
        voci.sort_by_key(|v| v.tag);
        if out.len() % 2 == 1 {
            out.push(0);
        }
        let inizio = out.len();
        out.extend_from_slice(&self.metti16(voci.len() as u16));
        let tabella = out.len();
        out.resize(tabella + 12 * voci.len() + 4, 0); // ultima: niente cartella dopo
        for (k, v) in voci.iter().enumerate() {
            let e = tabella + 12 * k;
            let valore: [u8; 4] = if let Some(sotto) = &v.sotto {
                let o = self.scrivi_cartella(sotto, out);
                self.metti32(o as u32)
            } else if v.dati.len() <= 4 {
                let mut x = [0u8; 4];
                x[..v.dati.len()].copy_from_slice(&v.dati);
                x
            } else {
                if out.len() % 2 == 1 {
                    out.push(0);
                }
                let o = out.len();
                out.extend_from_slice(&v.dati);
                self.metti32(o as u32)
            };
            let (tipo, conta) = if v.sotto.is_some() { (4u16, 1u32) } else { (v.tipo, v.conta) };
            out[e..e + 2].copy_from_slice(&self.metti16(v.tag));
            out[e + 2..e + 4].copy_from_slice(&self.metti16(tipo));
            out[e + 4..e + 8].copy_from_slice(&self.metti32(conta));
            out[e + 8..e + 12].copy_from_slice(&valore);
        }
        inizio
    }

    /// Il blocco riscritto da capo (senza «Exif\0\0»); vuoto se non resta nessuna voce.
    pub fn in_byte(&self) -> Vec<u8> {
        if self.voci.is_empty() {
            return Vec::new();
        }
        let mut out = if self.grande { b"MM\0\x2a".to_vec() } else { b"II\x2a\0".to_vec() };
        out.extend_from_slice(&self.metti32(8));
        self.scrivi_cartella(&self.voci, &mut out);
        out
    }

    fn voce(&self, tag: u16) -> Option<&Voce> {
        self.voci.iter().find(|v| v.tag == tag)
    }

    /// Orientamento scritto (1 = dritta).
    pub fn orientamento(&self) -> u16 {
        self.voce(ORIENTAMENTO)
            .filter(|v| v.tipo == 3 && v.dati.len() >= 2)
            .map(|v| {
                if self.grande {
                    u16::from_be_bytes([v.dati[0], v.dati[1]])
                } else {
                    u16::from_le_bytes([v.dati[0], v.dati[1]])
                }
            })
            .unwrap_or(1)
    }

    /// True se la parte GPS c'è e non è vuota.
    pub fn ha_gps(&self) -> bool {
        self.voce(GPS).is_some_and(|v| v.sotto.as_ref().is_some_and(|s| !s.is_empty()))
    }

    /// Testo ASCII di una voce della prima cartella.
    pub fn testo(&self, tag: u16) -> Option<String> {
        testo_di(self.voce(tag)?)
    }

    /// Data di scatto come scritta nel blocco («2021:07:15 10:00:00»): DateTimeOriginal della
    /// parte Exif, altrimenti DateTime (come `get_ifd(0x8769).get(36867) or get(306)`).
    pub fn data_scatto(&self) -> Option<String> {
        let originale = self
            .voce(EXIF)
            .and_then(|v| v.sotto.as_ref())
            .and_then(|s| s.iter().find(|v| v.tag == DATA_ORIGINALE))
            .and_then(testo_di)
            .filter(|t| !t.trim().is_empty());
        originale.or_else(|| self.testo(DATA).filter(|t| !t.trim().is_empty()))
    }
}

/// Puntatore alla parte Exif.
pub const EXIF: u16 = 0x8769;
/// DateTimeOriginal (nella parte Exif).
pub const DATA_ORIGINALE: u16 = 0x9003;
/// DateTime (nella cartella principale).
pub const DATA: u16 = 0x0132;

fn testo_di(v: &Voce) -> Option<String> {
    if v.tipo != 2 {
        return None;
    }
    let fine = v.dati.iter().position(|&b| b == 0).unwrap_or(v.dati.len());
    Some(String::from_utf8_lossy(&v.dati[..fine]).into_owned())
}

/// Il blocco senza la posizione (tutto il resto resta); vuoto se non resta niente.
pub fn senza_gps(grezzo: &[u8]) -> Vec<u8> {
    match leggi(grezzo) {
        Some(mut t) => {
            t.voci.retain(|v| v.tag != GPS);
            t.in_byte()
        }
        None => Vec::new(),
    }
}

/// Un blocco con il solo orientamento (se la foto non è dritta), così non appare girata.
pub fn solo_orientamento(orientamento: u16) -> Vec<u8> {
    if orientamento == 1 {
        return Vec::new();
    }
    let t = Tiff {
        grande: false,
        voci: vec![Voce {
            tag: ORIENTAMENTO,
            tipo: 3,
            conta: 1,
            dati: orientamento.to_le_bytes().to_vec(),
            sotto: None,
        }],
    };
    t.in_byte()
}

/// True se un TIFF ha più pagine (la prima cartella ne indica un'altra dopo).
pub fn piu_pagine(file: &[u8]) -> bool {
    let grande = match file.get(..4) {
        Some([b'I', b'I', 42, 0]) => false,
        Some([b'M', b'M', 0, 42]) => true,
        _ => return false,
    };
    let l = Lettore { b: file, grande };
    let Some(inizio) = l.u32(4).map(|o| o as usize) else { return false };
    let Some(n) = l.u16(inizio) else { return false };
    l.u32(inizio + 2 + 12 * usize::from(n)).is_some_and(|dopo| dopo != 0)
}
