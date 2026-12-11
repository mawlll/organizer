// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Immagini in blocco: cambia formato (JPG, PNG, WebP), riduce il lato lungo, toglie la
//! posizione GPS o tutti i dati nascosti (EXIF, XMP, IPTC, commenti).
//!
//! Regole: il risultato nasce accanto all'originale con un nome libero; «sostituisci» manda
//! l'originale nel Cestino solo dopo che il file nuovo è scritto e riletto. Mai ingrandire.
//! Un JPG a cui si tolgono solo i dati NON viene ricompresso: si tagliano i blocchi dei dati e
//! l'immagine resta identica, pixel per pixel.
//! Le foto HEIC degli iPhone non si leggono (in Python servivano librerie in C a parte).

pub use crate::exif;

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Cursor, Write};
use std::path::{Path, PathBuf};

use image::{ColorType, DynamicImage, ImageDecoder, ImageFormat, ImageReader};

use crate::base::{Avanzamento, Errore, Esito, Ferma};
use crate::lingua::{t, tf};
use crate::sicuro::{self, tutti};

#[cfg(test)]
mod prove;

/// Formato di arrivo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Formato {
    Jpg,
    Png,
    WebP,
}

impl Formato {
    pub const TUTTI: [Formato; 3] = [Formato::Jpg, Formato::Png, Formato::WebP];

    pub fn nome(self) -> &'static str {
        match self {
            Formato::Jpg => "JPG",
            Formato::Png => "PNG",
            Formato::WebP => "WebP",
        }
    }

    pub fn estensione(self) -> &'static str {
        match self {
            Formato::Jpg => ".jpg",
            Formato::Png => ".png",
            Formato::WebP => ".webp",
        }
    }

    /// Dal nome scritto dall'utente («JPG», «PNG», «WebP»).
    pub fn da_nome(nome: &str) -> Esito<Formato> {
        Self::TUTTI
            .into_iter()
            .find(|f| f.nome() == nome)
            .ok_or_else(|| Errore::valore(tf("formato sconosciuto: {0}", &[&nome])))
    }
}

/// Dati nascosti: tenerli, togliere la posizione, toglierli tutti.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dati {
    Tieni,
    Gps,
    Tutti,
}

impl Dati {
    pub const TUTTI: [Dati; 3] = [Dati::Tieni, Dati::Gps, Dati::Tutti];

    pub fn nome(self) -> &'static str {
        match self {
            Dati::Tieni => "tieni",
            Dati::Gps => "gps",
            Dati::Tutti => "tutti",
        }
    }

    pub fn da_nome(nome: &str) -> Esito<Dati> {
        Self::TUTTI
            .into_iter()
            .find(|d| d.nome() == nome)
            .ok_or_else(|| Errore::valore(tf("scelta sconosciuta: {0}", &[&nome])))
    }
}

/// Estensioni lette.
pub const LEGGE: &[&str] = &[".jpg", ".jpeg", ".png", ".webp", ".bmp", ".tif", ".tiff", ".gif"];

/// Le foto HEIC non si leggono in questa versione.
pub fn legge_heic() -> bool {
    false
}

pub fn estensioni() -> &'static [&'static str] {
    LEGGE
}

use crate::base::{con_suffisso as con_estensione, radice as radice_nome, suffisso as est};

fn formato_di(p: &Path) -> Option<Formato> {
    match est(p).to_lowercase().as_str() {
        ".jpg" | ".jpeg" => Some(Formato::Jpg),
        ".png" => Some(Formato::Png),
        ".webp" => Some(Formato::WebP),
        _ => None,
    }
}

// --- blocchi del JPG ------------------------------------------------------------------------

const XMP: [&[u8]; 2] = [b"http://ns.adobe.com/xap/1.0/\x00", b"http://ns.adobe.com/xmp/extension/\x00"];

/// I blocchi iniziali di un JPG fino all'inizio dell'immagine: (segno, inizio, fine) e dove
/// comincia il resto. None se non è un JPG o se un blocco è rovinato.
/// Un blocco del JPG: (segno, inizio, fine).
type Blocco = (u8, usize, usize);

fn blocchi_jpeg(dati: &[u8]) -> Option<(Vec<Blocco>, usize)> {
    if dati.get(..2)? != b"\xff\xd8" {
        return None;
    }
    let mut out = Vec::new();
    let mut i = 2usize;
    while i + 4 <= dati.len() && dati[i] == 0xFF {
        let segno = dati[i + 1];
        if segno == 0xDA || (0xD0..=0xD9).contains(&segno) {
            break; // inizio dell'immagine: il resto si copia com'è
        }
        let lung = usize::from(u16::from_be_bytes([dati[i + 2], dati[i + 3]]));
        if lung < 2 || i + 2 + lung > dati.len() {
            return None;
        }
        out.push((segno, i, i + 2 + lung));
        i += 2 + lung;
    }
    Some((out, i))
}

/// Riscrive i blocchi iniziali di un JPG senza toccare l'immagine: via EXIF e XMP (e con
/// `tutto` anche IPTC e commenti), dentro l'EXIF nuovo (può essere vuoto).
pub fn jpeg_senza_dati(dati: &[u8], exif_nuovo: &[u8], tutto: bool) -> Esito<Vec<u8>> {
    if dati.get(..2) != Some(b"\xff\xd8") {
        return Err(Errore::valore(t("non e' un JPG")));
    }
    let Some((blocchi, resto)) = blocchi_jpeg(dati) else {
        return Err(Errore::valore(t("JPG rovinato")));
    };
    let mut tenuti: Vec<&[u8]> = Vec::new();
    for (segno, a, b) in blocchi {
        let corpo = &dati[a + 4..b];
        let mut via = segno == 0xE1 && (corpo.starts_with(b"Exif\x00\x00") || XMP.iter().any(|x| corpo.starts_with(x)));
        if tutto && (segno == 0xED || segno == 0xFE) {
            via = true; // IPTC di Photoshop, commento
        }
        if !via {
            tenuti.push(&dati[a..b]);
        }
    }
    let mut nuovo = Vec::new();
    if !exif_nuovo.is_empty() {
        let mut corpo = b"Exif\x00\x00".to_vec();
        corpo.extend_from_slice(exif_nuovo.strip_prefix(b"Exif\x00\x00").unwrap_or(exif_nuovo));
        if corpo.len() + 2 > 0xFFFF {
            return Err(Errore::valore(t("EXIF troppo grande")));
        }
        nuovo.extend_from_slice(b"\xff\xe1");
        nuovo.extend_from_slice(&((corpo.len() + 2) as u16).to_be_bytes());
        nuovo.extend_from_slice(&corpo);
    }
    let mut out = b"\xff\xd8".to_vec();
    // l'EXIF va subito dopo il blocco JFIF, se c'è
    let mut altri = tenuti.as_slice();
    if let Some((primo, dopo)) = tenuti.split_first()
        && primo[1] == 0xE0
    {
        out.extend_from_slice(primo);
        altri = dopo;
    }
    out.extend_from_slice(&nuovo);
    for b in altri {
        out.extend_from_slice(b);
    }
    out.extend_from_slice(&dati[resto..]);
    Ok(out)
}

/// Aggiunge blocchi (XMP, commento) dopo i blocchi APPn iniziali di un JPG appena scritto.
fn jpeg_aggiungi(dati: Vec<u8>, blocchi: &[Vec<u8>]) -> Vec<u8> {
    if blocchi.is_empty() {
        return dati;
    }
    let Some((presenti, _)) = blocchi_jpeg(&dati) else { return dati };
    let dove = presenti.iter().take_while(|(s, _, _)| (0xE0..=0xEF).contains(s)).last().map(|x| x.2).unwrap_or(2);
    let mut out = dati[..dove].to_vec();
    for b in blocchi {
        out.extend_from_slice(b);
    }
    out.extend_from_slice(&dati[dove..]);
    out
}

// --- lettura ---------------------------------------------------------------------------------

/// Quello che serve sapere di un'immagine prima di toccarla.
struct Letta {
    w: u32,
    h: u32,
    colore: ColorType,
    exif: Option<Vec<u8>>,
    xmp: Option<Vec<u8>>,
    icc: Option<Vec<u8>>,
    /// blocchi da ricopiare in un JPG nuovo quando i dati si tengono (XMP, commenti)
    extra_jpeg: Vec<Vec<u8>>,
    commento: bool,
    animata: bool,
    piu_immagini: bool,
}

fn nome_errore<E: std::fmt::Debug>(e: &E) -> String {
    let s = format!("{e:?}");
    let fine = s.find(|c: char| !(c.is_alphanumeric() || c == '_')).unwrap_or(s.len());
    if fine == 0 { "Error".to_string() } else { s[..fine].to_string() }
}

fn lettore(dati: &[u8]) -> io::Result<ImageReader<Cursor<&[u8]>>> {
    ImageReader::new(Cursor::new(dati)).with_guessed_format()
}

fn leggi_info(dati: &[u8]) -> image::ImageResult<Letta> {
    let r = lettore(dati)?;
    let formato = r.format();
    let mut dec = r.into_decoder()?;
    let (w, h) = dec.dimensions();
    let colore = dec.color_type();
    let exif = dec.exif_metadata().ok().flatten().filter(|e| !e.is_empty());
    let xmp = dec.xmp_metadata().ok().flatten().filter(|x| !x.is_empty());
    let icc = dec.icc_profile().ok().flatten().filter(|x| !x.is_empty());
    drop(dec);
    let mut commento = false;
    let mut piu_immagini = false;
    let mut extra_jpeg = Vec::new();
    let mut animata = false;
    match formato {
        Some(ImageFormat::Jpeg) => {
            if let Some((blocchi, _)) = blocchi_jpeg(dati) {
                for (segno, a, b) in blocchi {
                    let corpo = &dati[a + 4..b];
                    if segno == 0xFE {
                        commento = true;
                        extra_jpeg.push(dati[a..b].to_vec());
                    } else if segno == 0xE1 && XMP.iter().any(|x| corpo.starts_with(x)) {
                        extra_jpeg.push(dati[a..b].to_vec());
                    } else if segno == 0xE2 && corpo.starts_with(b"MPF\0") {
                        piu_immagini = true; // JPG con una seconda immagine dentro
                    }
                }
            }
            animata = piu_immagini;
        }
        Some(ImageFormat::Gif) => {
            use image::AnimationDecoder;
            let d = image::codecs::gif::GifDecoder::new(Cursor::new(dati))?;
            animata = d.into_frames().take(2).filter(Result::is_ok).count() > 1;
        }
        Some(ImageFormat::Png) => {
            animata = image::codecs::png::PngDecoder::new(Cursor::new(dati))?.is_apng()?;
        }
        Some(ImageFormat::WebP) => {
            animata = image::codecs::webp::WebPDecoder::new(Cursor::new(dati))?.has_animation();
        }
        Some(ImageFormat::Tiff) => animata = exif::piu_pagine(dati),
        _ => {}
    }
    Ok(Letta { w, h, colore, exif, xmp, icc, extra_jpeg, commento, animata, piu_immagini })
}

/// True se la foto ha la posizione nell'EXIF.
pub fn ha_gps(p: &Path) -> bool {
    if crate::nuvola::da_saltare(p) {
        return false; // solo cloud: leggerla la scarica
    }
    fs::read(p)
        .ok()
        .and_then(|d| leggi_info(&d).ok())
        .and_then(|l| l.exif)
        .and_then(|e| exif::leggi(&e))
        .is_some_and(|t| t.ha_gps())
}

/// Lato lungo portato a `lato_max`, proporzioni tenute; mai ingrandire.
pub fn misura_nuova(w: u32, h: u32, lato_max: u32) -> (u32, u32) {
    if lato_max == 0 || w.max(h) <= lato_max {
        return (w, h);
    }
    let k = f64::from(lato_max) / f64::from(w.max(h));
    // round() di Python: a metà va al pari
    let r = |x: u32| ((f64::from(x) * k).round_ties_even() as u32).max(1);
    (r(w), r(h))
}

// --- piano -----------------------------------------------------------------------------------

/// Una voce del piano. `salta` = motivo per cui non si tocca (già a posto, animata, non si apre).
#[derive(Debug, Clone, Default)]
pub struct Voce {
    pub p: PathBuf,
    pub dest: Option<PathBuf>,
    pub w: u32,
    pub h: u32,
    pub nw: u32,
    pub nh: u32,
    pub cosa: String,
    pub salta: String,
    pub verso: Option<Formato>,
    pub senza_perdita: bool,
    pub gps_xmp: bool,
}

fn virgola_mobile(c: ColorType) -> bool {
    matches!(c, ColorType::Rgb32F | ColorType::Rgba32F)
}

/// Il piano delle immagini della cartella.
pub fn piano(
    cartella: &Path,
    sottocartelle: bool,
    formato: Option<Formato>,
    lato_max: u32,
    dati: Dati,
    sostituisci: bool,
) -> Esito<Vec<Voce>> {
    if 0 < lato_max && lato_max < 16 {
        return Err(Errore::valore(t("lato lungo: almeno 16 pixel (0 = non ridurre)")));
    }
    let mut occupati: HashSet<String> = HashSet::new();
    let mut lista: Vec<PathBuf> = tutti(cartella, sottocartelle, None).collect();
    crate::base::ordina_percorsi(&mut lista);
    let mut out = Vec::new();
    for p in lista {
        if !p.is_file() || !LEGGE.contains(&est(&p).to_lowercase().as_str()) {
            continue;
        }
        // solo cloud: leggerla la scarica, quindi fuori dal piano (e contata)
        if crate::nuvola::da_saltare(&p) {
            continue;
        }
        let mut v = Voce { p: p.clone(), ..Default::default() };
        let letta = match fs::read(&p) {
            Ok(d) => leggi_info(&d).map_err(|e| nome_errore(&e)),
            Err(e) => Err(format!("{:?}", e.kind())),
        };
        let l = match letta {
            Ok(l) => l,
            Err(nome) => {
                v.salta = tf("non si apre: {0}", &[&nome]);
                out.push(v);
                continue;
            }
        };
        (v.w, v.h) = (l.w, l.h);
        if l.piu_immagini {
            v.salta = t("piu' immagini nello stesso file: non si tocca");
            out.push(v);
            continue;
        }
        if l.animata {
            v.salta = t("animata: non si tocca");
            out.push(v);
            continue;
        }
        let di = formato_di(&p);
        let Some(verso) = formato.or(di) else {
            v.salta = t("scegli un formato di arrivo");
            out.push(v);
            continue;
        };
        (v.nw, v.nh) = misura_nuova(v.w, v.h, lato_max);
        let ridotta = (v.nw, v.nh) != (v.w, v.h);
        // grigi a 16 bit o numeri con la virgola: convertirli rovinerebbe i toni; si
        // riscrivono solo in PNG, tali e quali. I colori a 16 bit passano a 8 senza danni.
        let grigio_profondo = matches!(l.colore, ColorType::L16 | ColorType::La16);
        if virgola_mobile(l.colore) || (grigio_profondo && (verso != Formato::Png || ridotta)) {
            v.salta = t("a 16 bit: convertirla la rovinerebbe");
            out.push(v);
            continue;
        }
        let tiff = l.exif.as_deref().and_then(exif::leggi);
        let xmp = l.xmp.as_deref().unwrap_or_default();
        let cerca = |x: &[u8]| xmp.windows(x.len()).any(|w| w == x);
        v.gps_xmp = cerca(b"GPSLatitude") || cerca(b"GPSLongitude");
        let con_dati = tiff.as_ref().is_some_and(|t| !t.voci.is_empty()) || !xmp.is_empty() || l.commento;
        let con_gps = tiff.as_ref().is_some_and(exif::Tiff::ha_gps) || v.gps_xmp;
        let mut cose = Vec::new();
        if Some(verso) != di {
            cose.push(tf("in {0}", &[&verso.nome()]));
        }
        if ridotta {
            cose.push(tf("ridotta a {0}×{1}", &[&v.nw, &v.nh]));
        }
        if dati == Dati::Gps && con_gps {
            cose.push(t("via la posizione"));
        } else if dati == Dati::Tutti && con_dati {
            cose.push(t("via i dati"));
        }
        if cose.is_empty() {
            v.salta = t("gia' a posto");
            out.push(v);
            continue;
        }
        v.cosa = cose.join(", ");
        v.verso = Some(verso);
        v.senza_perdita = verso == Formato::Jpg && di == Some(Formato::Jpg) && !ridotta;
        let e = if Some(verso) == di { est(&p) } else { verso.estensione().to_string() };
        v.dest = Some(if sostituisci {
            let cand = con_estensione(&p, &e);
            // stesso nome dell'originale: lo prende quando l'originale è nel Cestino
            if cand == p { cand } else { sicuro::nome_libero(&cand, Some(&mut occupati)) }
        } else if Some(verso) == di {
            sicuro::nome_libero(&p.with_file_name(format!("{}_nuova{e}", radice_nome(&p))), Some(&mut occupati))
        } else {
            sicuro::nome_libero(&con_estensione(&p, &e), Some(&mut occupati))
        });
        out.push(v);
    }
    Ok(out)
}

// --- scrittura -------------------------------------------------------------------------------

/// Toglie la trasparenza su fondo bianco (il JPG non ha trasparenza).
fn su_bianco(img: &DynamicImage) -> DynamicImage {
    let rgba = img.to_rgba8();
    let mut out = image::RgbImage::new(rgba.width(), rgba.height());
    for (d, s) in out.pixels_mut().zip(rgba.pixels()) {
        let a = u32::from(s[3]);
        for c in 0..3 {
            d[c] = ((u32::from(s[c]) * a + 255 * (255 - a) + 127) / 255) as u8;
        }
    }
    DynamicImage::ImageRgb8(out)
}

/// Mette ICC ed EXIF in un WebP scritto da libwebp (contenitore VP8X).
fn webp_con_dati(webp: &[u8], w: u32, h: u32, icc: Option<&[u8]>, exif: &[u8]) -> Option<Vec<u8>> {
    if icc.is_none() && exif.is_empty() {
        return Some(webp.to_vec());
    }
    if webp.get(..4)? != b"RIFF" || webp.get(8..12)? != b"WEBP" {
        return None;
    }
    let mut pezzi: Vec<(&[u8], &[u8])> = Vec::new();
    let mut i = 12usize;
    let mut alfa = false;
    while i + 8 <= webp.len() {
        let nome = &webp[i..i + 4];
        let lung = u32::from_le_bytes([webp[i + 4], webp[i + 5], webp[i + 6], webp[i + 7]]) as usize;
        let corpo = webp.get(i + 8..i + 8 + lung)?;
        if nome == b"VP8X" {
            alfa = corpo.first().is_some_and(|f| f & 0x10 != 0);
        } else {
            alfa |= nome == b"ALPH";
            pezzi.push((nome, corpo));
        }
        i += 8 + lung + (lung & 1);
    }
    let mut bandiere = 0u8;
    if icc.is_some() {
        bandiere |= 0x20;
    }
    if alfa {
        bandiere |= 0x10;
    }
    if !exif.is_empty() {
        bandiere |= 0x08;
    }
    let mut vp8x = vec![bandiere, 0, 0, 0];
    vp8x.extend_from_slice(&(w - 1).to_le_bytes()[..3]);
    vp8x.extend_from_slice(&(h - 1).to_le_bytes()[..3]);
    let mut corpo = b"WEBP".to_vec();
    let mut metti = |nome: &[u8], dati: &[u8]| {
        corpo.extend_from_slice(nome);
        corpo.extend_from_slice(&(dati.len() as u32).to_le_bytes());
        corpo.extend_from_slice(dati);
        if dati.len() % 2 == 1 {
            corpo.push(0);
        }
    };
    metti(b"VP8X", &vp8x);
    if let Some(p) = icc {
        metti(b"ICCP", p);
    }
    for (nome, dati) in &pezzi {
        metti(nome, dati);
    }
    if !exif.is_empty() {
        metti(b"EXIF", exif);
    }
    let mut out = b"RIFF".to_vec();
    out.extend_from_slice(&(corpo.len() as u32).to_le_bytes());
    out.extend_from_slice(&corpo);
    Some(out)
}

fn errore_immagine(e: image::ImageError) -> Errore {
    match e {
        image::ImageError::IoError(io) => Errore::Io(io),
        altro => Errore::Io(io::Error::other(altro.to_string())),
    }
}

/// Codifica l'immagine nel formato scelto, con i dati da tenere.
fn codifica(
    img: &DynamicImage,
    verso: Formato,
    exif_dati: &[u8],
    icc: Option<&[u8]>,
    extra_jpeg: &[Vec<u8>],
    qualita: u8,
) -> Esito<Vec<u8>> {
    use image::ImageEncoder;
    let mut out = Vec::new();
    match verso {
        Formato::Jpg => {
            let pronta = if img.color().has_alpha() {
                su_bianco(img)
            } else if matches!(img, DynamicImage::ImageLuma8(_)) {
                img.clone()
            } else {
                DynamicImage::ImageRgb8(img.to_rgb8())
            };
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, qualita.clamp(1, 100));
            if let Some(p) = icc {
                let _ = enc.set_icc_profile(p.to_vec());
            }
            if !exif_dati.is_empty() {
                let _ = enc.set_exif_metadata(exif_dati.to_vec());
            }
            enc.write_image(pronta.as_bytes(), pronta.width(), pronta.height(), pronta.color().into())
                .map_err(errore_immagine)?;
            out = jpeg_aggiungi(out, extra_jpeg);
        }
        Formato::Png => {
            let pronta = match img.color() {
                ColorType::L8 | ColorType::La8 | ColorType::Rgb8 | ColorType::Rgba8 => img.clone(),
                ColorType::L16 | ColorType::La16 | ColorType::Rgb16 | ColorType::Rgba16 => img.clone(),
                c if c.has_alpha() => DynamicImage::ImageRgba8(img.to_rgba8()),
                _ => DynamicImage::ImageRgb8(img.to_rgb8()),
            };
            let mut enc = image::codecs::png::PngEncoder::new_with_quality(
                &mut out,
                image::codecs::png::CompressionType::Best,
                image::codecs::png::FilterType::Adaptive,
            );
            if let Some(p) = icc {
                let _ = enc.set_icc_profile(p.to_vec());
            }
            if !exif_dati.is_empty() {
                let _ = enc.set_exif_metadata(exif_dati.to_vec());
            }
            enc.write_image(pronta.as_bytes(), pronta.width(), pronta.height(), pronta.color().into())
                .map_err(errore_immagine)?;
        }
        Formato::WebP => {
            let (w, h) = (img.width(), img.height());
            let alfa = img.color().has_alpha();
            let pixel = if alfa { img.to_rgba8().into_raw() } else { img.to_rgb8().into_raw() };
            let enc = if alfa { webp::Encoder::from_rgba(&pixel, w, h) } else { webp::Encoder::from_rgb(&pixel, w, h) };
            let mut conf = webp::WebPConfig::new().map_err(|_| Errore::Io(io::Error::other("WebP")))?;
            conf.lossless = 0;
            conf.alpha_compression = 1;
            conf.quality = f32::from(qualita.clamp(1, 100));
            conf.method = 4;
            let fatto = enc.encode_advanced(&conf).map_err(|e| Errore::Io(io::Error::other(format!("WebP: {e:?}"))))?;
            out = webp_con_dati(&fatto, w, h, icc, exif_dati).ok_or_else(|| Errore::Io(io::Error::other("WebP")))?;
        }
    }
    Ok(out)
}

/// Esegue una voce del piano. Scrive in un provvisorio accanto, lo rilegge, poi gli dà il nome
/// vero; ritorna il file nuovo. L'originale non si tocca qui. Se la destinazione è l'originale
/// (sostituisci con lo stesso nome) ritorna il provvisorio: il chiamante cestina e rinomina.
pub fn converti(v: &Voce, dati: Dati, qualita: u8) -> Esito<PathBuf> {
    let (Some(dest), Some(verso)) = (v.dest.as_ref(), v.verso) else {
        return Err(Errore::valore(t("gia' a posto")));
    };
    let su = dest.parent().filter(|c| !c.as_os_str().is_empty()).unwrap_or(Path::new("."));
    crate::nuvola::permetti_lettura(&v.p)?;
    let originale = fs::read(&v.p)?;
    let l = leggi_info(&originale).map_err(errore_immagine)?;
    let exif_nuovo = match dati {
        Dati::Tieni => Vec::new(),
        Dati::Gps => l.exif.as_deref().map(exif::senza_gps).unwrap_or_default(),
        Dati::Tutti => exif::solo_orientamento(l.exif.as_deref().and_then(exif::leggi).map_or(1, |t| t.orientamento())),
    };
    let nuovo = if v.senza_perdita {
        jpeg_senza_dati(&originale, &exif_nuovo, dati == Dati::Tutti)?
    } else {
        let img = lettore(&originale)?.decode().map_err(errore_immagine)?;
        let img = if (v.nw, v.nh) != (img.width(), img.height()) {
            img.resize_exact(v.nw, v.nh, image::imageops::FilterType::Lanczos3)
        } else {
            img
        };
        let (exif_dati, extra): (Vec<u8>, &[Vec<u8>]) = match dati {
            // i dati passano al file nuovo (XMP e commenti solo da JPG a JPG)
            Dati::Tieni => (l.exif.clone().unwrap_or_default(), &l.extra_jpeg),
            _ => (exif_nuovo, &[]),
        };
        let exif_dati = exif_dati.strip_prefix(b"Exif\x00\x00").map(<[u8]>::to_vec).unwrap_or(exif_dati);
        codifica(&img, verso, &exif_dati, l.icc.as_deref(), extra, qualita)?
    };
    let coda = est(dest);
    let mut tmp = crate::base::nome_provvisorio(su, &coda);
    let mut prove = 0;
    let mut f = loop {
        match File::options().write(true).create_new(true).open(&tmp) {
            Ok(f) => break f,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && prove < 100 => {
                prove += 1;
                tmp = crate::base::nome_provvisorio(su, &coda);
            }
            Err(e) => return Err(Errore::Io(e)),
        }
    };
    let esito = (|| -> Esito<PathBuf> {
        f.write_all(&nuovo)?;
        f.sync_all()?;
        drop(f);
        // riletto: si apre ed è della misura giusta
        let riletta = lettore(&fs::read(&tmp)?)?.decode().map_err(errore_immagine)?;
        if (riletta.width(), riletta.height()) != (v.nw, v.nh) {
            return Err(Errore::Io(io::Error::other(t("il file nuovo non ha la misura attesa"))));
        }
        if *dest == v.p {
            return Ok(tmp.clone());
        }
        sicuro::rinomina_esclusiva(&tmp, dest)?;
        Ok(dest.clone())
    })();
    if esito.is_err() && fs::symlink_metadata(&tmp).is_ok() {
        let _ = sicuro::togli_nostro(&tmp);
    }
    esito
}

/// Esito di `esegui`: (originale, nuovo), errori, byte prima e dopo.
#[derive(Debug, Default)]
pub struct Esiti {
    pub fatti: Vec<(PathBuf, PathBuf)>,
    pub errori: Vec<String>,
    pub prima: u64,
    pub dopo: u64,
}

pub fn esegui(
    voci: &[Voce],
    dati: Dati,
    qualita: u8,
    sostituisci: bool,
    ferma: Option<&Ferma>,
    avanzamento: Avanzamento,
) -> Esiti {
    sicuro::giro_cestino(&t("immagini: originali sostituiti"), || {
        let mut r = Esiti::default();
        for (i, v) in voci.iter().enumerate() {
            if ferma.is_some_and(Ferma::richiesto) {
                break;
            }
            let esito = (|| -> Esito<(PathBuf, u64)> {
                let Some(dest) = v.dest.clone() else {
                    return Err(Errore::valore(t("gia' a posto")));
                };
                let peso = fs::metadata(&v.p)?.len();
                let nuovo = converti(v, dati, qualita)?;
                if sostituisci {
                    let fatto = (|| -> Esito<()> {
                        sicuro::cestino(&v.p, true)?;
                        if nuovo != dest {
                            sicuro::rinomina_esclusiva(&nuovo, &dest)?;
                        }
                        Ok(())
                    })();
                    if let Err(e) = fatto {
                        if nuovo != dest && fs::symlink_metadata(&nuovo).is_ok() {
                            let _ = sicuro::togli_nostro(&nuovo);
                        }
                        return Err(e);
                    }
                }
                Ok((dest, peso))
            })();
            let nome = v.p.file_name().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default();
            match esito {
                Ok((dest, peso)) => {
                    r.prima += peso;
                    r.dopo += fs::metadata(&dest).map(|m| m.len()).unwrap_or(0);
                    r.fatti.push((v.p.clone(), dest));
                }
                Err(e) => r.errori.push(format!("{nome}: {e}")),
            }
            if let Some(a) = avanzamento {
                a(i + 1, voci.len());
            }
        }
        r
    })
}
