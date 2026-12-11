// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Foto simili: stessa immagine con risoluzione, compressione o formato diversi. Impronta
//! percettiva dHash a 64 bit (differenze fra pixel vicini, in grigio, 9x8), distanza di Hamming
//! sotto una soglia = simili. Si tiene la più grande (pixel, poi byte). Mai cancellazione
//! diretta: al Cestino, dopo l'anteprima affiancata. L'impronta si ricorda in un file
//! (percorso, dimensione, data), così la seconda volta non rilegge le foto.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::UNIX_EPOCH;

use image::imageops::FilterType;
use image::{DynamicImage, GrayImage, ImageDecoder, ImageReader};
use serde_json::{Map, Value};

use crate::ambiente::cartella_dati;
use crate::base::{Avanzamento, Ferma, suffisso_minuscolo};
use crate::duplicati::{Gruppi, Gruppo, Modo, minuscolo, scegli_massimo};
use crate::sicuro::tutti;

#[cfg(test)]
pub(crate) mod prove;

pub const ESTENSIONI: &[&str] = &[".jpg", ".jpeg", ".png", ".bmp", ".gif", ".webp", ".tif", ".tiff"];
/// Su 64 bit: 0 identiche, 6 simili, oltre = rischio errori.
pub const SOGLIA: u32 = 6;
/// Le impronte di Rust non sono quelle di Pillow: prefisso diverso, mai mescolate nella cache.
const VERSIONE: &str = "r1";

/// Contatore dei collaudi: quante impronte calcolate davvero (non prese dalla cache).
pub type ImprontaContata = Arc<AtomicUsize>;

/// (impronta 64 bit, larghezza, altezza). Errore = file illeggibile o non un'immagine.
pub fn dhash(p: &Path) -> Result<(u64, u32, u32), String> {
    // solo cloud: leggerla la scarica
    crate::nuvola::permetti_lettura(p).map_err(|e| e.to_string())?;
    if let Some(conta) = crate::innesto!("foto.dhash", ImprontaContata) {
        conta.fetch_add(1, Ordering::SeqCst);
    }
    let dati = fs::read(p).map_err(|e| e.to_string())?;
    let lettore = ImageReader::new(Cursor::new(&dati[..])).with_guessed_format().map_err(|e| e.to_string())?;
    let mut dec = lettore.into_decoder().map_err(|e| e.to_string())?;
    let (w, h) = dec.dimensions(); // misura vera, prima di ruotare
    let verso = dec.orientation().ok();
    let mut im = DynamicImage::from_decoder(dec).map_err(|e| e.to_string())?;
    if let Some(v) = verso {
        im.apply_orientation(v);
    }
    let g = image::imageops::resize(&grigio(&im), 9, 8, FilterType::Lanczos3);
    let mut bit: u64 = 0;
    for r in 0..8 {
        for c in 0..8 {
            let a = g.get_pixel(c, r).0[0];
            let b = g.get_pixel(c + 1, r).0[0];
            bit = (bit << 1) | u64::from(a > b);
        }
    }
    Ok((bit, w, h))
}

/// Una miniatura dritta (orientamento EXIF applicato) che sta in `lato` x `lato`: (larghezza,
/// altezza, pixel RGBA). Per le foto affiancate di Duplicati. Errore = non si legge.
pub fn miniatura(p: &Path, lato: u32) -> Result<(u32, u32, Vec<u8>), String> {
    crate::nuvola::permetti_lettura(p).map_err(|e| e.to_string())?;
    let dati = fs::read(p).map_err(|e| e.to_string())?;
    let lettore = ImageReader::new(Cursor::new(&dati[..])).with_guessed_format().map_err(|e| e.to_string())?;
    let mut dec = lettore.into_decoder().map_err(|e| e.to_string())?;
    let verso = dec.orientation().ok();
    let mut im = DynamicImage::from_decoder(dec).map_err(|e| e.to_string())?;
    if let Some(v) = verso {
        im.apply_orientation(v);
    }
    let lato = lato.max(1);
    // come thumbnail di Pillow: riduce, non ingrandisce mai
    let piccola =
        if im.width() <= lato && im.height() <= lato { im.to_rgba8() } else { im.thumbnail(lato, lato).to_rgba8() };
    Ok((piccola.width(), piccola.height(), piccola.into_raw()))
}

/// Grigio come `convert("L")` di Pillow (ITU-R 601-2): L = R*299/1000 + G*587/1000 + B*114/1000.
fn grigio(im: &DynamicImage) -> GrayImage {
    let rgb = im.to_rgb8();
    GrayImage::from_fn(rgb.width(), rgb.height(), |x, y| {
        let [r, g, b] = rgb.get_pixel(x, y).0;
        let l = (u32::from(r) * 19595 + u32::from(g) * 38470 + u32::from(b) * 7471 + 0x8000) >> 16;
        image::Luma([l.min(255) as u8])
    })
}

/// Bit diversi fra due impronte.
pub fn distanza(a: u64, b: u64) -> u32 {
    (a ^ b).count_ones()
}

fn file_cache() -> PathBuf {
    cartella_dati().join("photo_cache.json")
}

fn carica() -> Map<String, Value> {
    fs::read_to_string(file_cache())
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| match v {
            Value::Object(m) => Some(m),
            _ => None,
        })
        .unwrap_or_default()
}

fn salva(cache: &Map<String, Value>) {
    let f = file_cache();
    let tmp = f.with_extension("tmp");
    let Ok(testo) = serde_json::to_string(cache) else { return };
    // la cache e' solo una comodita': un errore non ferma niente
    if fs::write(&tmp, testo).is_ok() && fs::rename(&tmp, &f).is_err() {
        let _ = fs::remove_file(&tmp);
    }
}

fn chiave(p: &Path, md: &fs::Metadata) -> String {
    let ns = md.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
    format!("{VERSIONE}|{}|{}|{ns}", p.display(), md.len())
}

fn dalla_cache(v: &Value) -> Option<(u64, u32, u32)> {
    let a = v.as_array()?;
    Some((a.first()?.as_u64()?, u32::try_from(a.get(1)?.as_u64()?).ok()?, u32::try_from(a.get(2)?.as_u64()?).ok()?))
}

/// Impronta, larghezza, altezza e byte di una foto.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Info {
    pub impronta: u64,
    pub w: u32,
    pub h: u32,
    pub byte: u64,
}

/// Le foto leggibili, nell'ordine in cui si trovano, con la loro impronta.
pub fn impronte<S: AsRef<str>>(
    cartella: &Path,
    sottocartelle: bool,
    estensioni: &[S],
    ferma: Option<&Ferma>,
    avanzamento: Avanzamento,
) -> Vec<(PathBuf, Info)> {
    let mut est: HashSet<String> = estensioni
        .iter()
        .map(|e| e.as_ref())
        .filter(|e| !e.is_empty())
        .map(|e| if e.starts_with('.') { e.to_lowercase() } else { format!(".{}", e.to_lowercase()) })
        .collect();
    if est.is_empty() {
        est = ESTENSIONI.iter().map(|e| (*e).to_string()).collect();
    }
    let lista: Vec<PathBuf> =
        tutti(cartella, sottocartelle, None).filter(|p| p.is_file() && est.contains(&suffisso_minuscolo(p))).collect();
    let mut cache = carica();
    let mut nuova = Map::new();
    let mut out = Vec::new();
    for (i, p) in lista.iter().enumerate() {
        if ferma.is_some_and(Ferma::richiesto) {
            break;
        }
        if let Ok(md) = fs::metadata(p) {
            let k = chiave(p, &md);
            let v = cache.get(&k).and_then(dalla_cache).map_or_else(|| dhash(p), Ok);
            if let Ok((imp, w, h)) = v {
                nuova.insert(k, Value::from(vec![Value::from(imp), Value::from(w), Value::from(h)]));
                out.push((p.clone(), Info { impronta: imp, w, h, byte: md.len() }));
            }
        }
        if let Some(av) = avanzamento {
            av(i + 1, lista.len());
        }
    }
    if !nuova.is_empty() {
        cache.extend(nuova);
        salva(&cache);
    }
    out
}

/// Si tiene la foto con più pixel, poi più byte, poi il nome più corto.
fn scegli_tenuta(el: &[PathBuf], info: &HashMap<PathBuf, Info>) -> Option<PathBuf> {
    scegli_massimo(el.iter(), |p| {
        let i = info.get(*p).copied().unwrap_or(Info { impronta: 0, w: 0, h: 0, byte: 0 });
        (u64::from(i.w) * u64::from(i.h), i.byte, -(crate::base::nome(p).chars().count() as i64))
    })
    .cloned()
}

fn radice(padre: &mut [usize], mut i: usize) -> usize {
    while padre[i] != i {
        padre[i] = padre[padre[i]];
        i = padre[i];
    }
    i
}

/// Gruppi di foto simili (distanza fra le impronte <= `soglia`, limitata a 0..12).
pub fn simili<S: AsRef<str>>(
    cartella: &Path,
    sottocartelle: bool,
    estensioni: &[S],
    soglia: u32,
    ferma: Option<&Ferma>,
    avanzamento: Avanzamento,
) -> Vec<Gruppo> {
    let soglia = soglia.min(12);
    let elenco = impronte(cartella, sottocartelle, estensioni, ferma, avanzamento);
    if ferma.is_some_and(Ferma::richiesto) {
        return Vec::new();
    }
    let percorsi: Vec<PathBuf> = elenco.iter().map(|(p, _)| p.clone()).collect();
    let info: HashMap<PathBuf, Info> = elenco.into_iter().collect();
    let imp: Vec<u64> = percorsi.iter().map(|p| info.get(p).map_or(0, |i| i.impronta)).collect();
    let mut padre: Vec<usize> = (0..percorsi.len()).collect();
    // soglia+1 pezzi: due impronte a distanza <= soglia hanno almeno un pezzo uguale
    let n_pezzi = soglia as u64 + 1;
    let taglio: Vec<u64> = (0..=n_pezzi).map(|k| (128 * k + n_pezzi) / (2 * n_pezzi)).collect();
    for k in 0..n_pezzi as usize {
        let sec = taglio[k];
        let larghezza = taglio[k + 1] - taglio[k];
        let maschera = if larghezza >= 64 { u64::MAX } else { (1u64 << larghezza) - 1 };
        let mut secchi: Gruppi<u64, usize> = Gruppi::nuovo();
        for (i, x) in imp.iter().enumerate() {
            secchi.metti((x >> sec) & maschera, i);
        }
        for (_, membri) in &secchi.voci {
            if ferma.is_some_and(Ferma::richiesto) {
                return Vec::new();
            }
            for a in 0..membri.len() {
                for b in a + 1..membri.len() {
                    let (i, j) = (membri[a], membri[b]);
                    let (ri, rj) = (radice(&mut padre, i), radice(&mut padre, j));
                    if ri != rj && distanza(imp[i], imp[j]) <= soglia {
                        padre[ri] = rj;
                    }
                }
            }
        }
    }
    let mut per_radice: Gruppi<usize, PathBuf> = Gruppi::nuovo();
    for (i, p) in percorsi.iter().enumerate() {
        let r = radice(&mut padre, i);
        per_radice.metti(r, p.clone());
    }
    let mut gruppi = Vec::new();
    for (_, mut el) in per_radice.voci {
        if el.len() < 2 {
            continue;
        }
        el.sort_by_key(|p| minuscolo(p));
        let Some(tieni) = scegli_tenuta(&el, &info) else { continue };
        el.sort_by_key(|p| (*p != tieni, minuscolo(p)));
        let i_tieni = info.get(&tieni).copied().unwrap_or(Info { impronta: 0, w: 0, h: 0, byte: 0 });
        let dim = el.iter().map(|p| (p.clone(), info.get(p).map_or(0, |i| i.byte))).collect();
        let mut g = Gruppo::nuovo(
            format!("{:016x}", i_tieni.impronta).chars().take(12).collect(),
            el.clone(),
            tieni,
            dim,
            Modo::Foto,
        );
        g.note = el.iter().filter_map(|p| info.get(p).map(|i| (p.clone(), format!("{}x{}", i.w, i.h)))).collect();
        g.soglia = soglia;
        gruppi.push(g);
    }
    gruppi.sort_by_key(|g| minuscolo(&g.tieni));
    gruppi
}
