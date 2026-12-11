// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Copertina incorporata nei file audio: mp3 (APIC), flac, ogg/opus (METADATA_BLOCK_PICTURE),
//! m4a/m4b (covr). Si tocca solo la copertina davanti: le altre immagini restano dove sono.
//! Una copertina letta e' una lista di (mime, byte): di solito vuota o con un elemento.
//!
//! Come si usa (da `tag`, sempre su una COPIA accanto all'originale, che poi prende il suo posto):
//! - [`carica_immagine`] controlla il file scelto da chi usa il programma (JPEG o PNG veri, al
//!   massimo 10 MB) e da' (mime, byte);
//! - [`leggi`] / [`scrivi`] leggono e sostituiscono la copertina davanti (lista vuota = la toglie);
//! - [`impronta`] confronta due copertine, [`descrivi`] le mostra nell'anteprima;
//! - [`opzioni_scrittura`] e' il `salva` di Python: chi riscrive un tag ID3 lo lascia nella sua
//!   versione (un mp3 in v2.3 resta v2.3).

use std::fs::File;
use std::path::Path;

use lofty::config::{ParseOptions, ParsingMode, WriteOptions};
use lofty::file::{AudioFile, FileType};
use lofty::flac::FlacFile;
use lofty::id3::v2::{Frame, Id3v2Tag, Id3v2Version};
use lofty::mp4::{AtomIdent, Ilst, Mp4File};
use lofty::mpeg::MpegFile;
use lofty::ogg::tag::VorbisComments;
use lofty::ogg::{OggPictureStorage, OpusFile, SpeexFile, VorbisFile};
use lofty::picture::{MimeType, Picture, PictureInformation, PictureType};
use lofty::probe::Probe;
use lofty::tag::TagExt;
use sha2::{Digest, Sha256};

use crate::base::suffisso_minuscolo;
use crate::lingua::{t, tf};
use crate::{Errore, Esito};

/// I file audio che possono avere una copertina (minuscole, col punto).
pub const ESTENSIONI: &[&str] = &[".mp3", ".flac", ".ogg", ".oga", ".opus", ".m4a", ".m4b"];
/// Dimensione massima dell'immagine scelta.
pub const TETTO: u64 = 10 * 1024 * 1024;
/// Tipo "front cover" di ID3 e FLAC.
pub const DAVANTI: u8 = 3;

/// Una copertina: (mime, byte) per ogni immagine davanti; vuota = nessuna.
pub type Copertina = Vec<(String, Vec<u8>)>;

/// (mime, byte) di un .jpg/.png vero. Errore se non lo e' o e' troppo grande.
pub fn carica_immagine(percorso: &Path) -> Esito<(String, Vec<u8>)> {
    let info = match std::fs::metadata(percorso) {
        Ok(m) if m.is_file() => m,
        _ => return Err(Errore::valore(t("Immagine non trovata."))),
    };
    if info.len() > TETTO {
        return Err(Errore::valore(t("Immagine troppo grande (massimo 10 MB).")));
    }
    crate::nuvola::permetti_lettura(percorso)?;
    let dati = std::fs::read(percorso)?;
    let illeggibile = || Errore::valore(t("Il file scelto non è un'immagine leggibile."));
    let lettore =
        image::ImageReader::new(std::io::Cursor::new(&dati)).with_guessed_format().map_err(|_| illeggibile())?;
    let formato = lettore.format().ok_or_else(illeggibile)?;
    // come im.verify() di Pillow: l'intestazione deve essere buona; per i PNG anche i blocchi (CRC)
    match formato {
        image::ImageFormat::Png => {
            lettore.decode().map_err(|_| illeggibile())?;
        }
        _ => {
            lettore.into_dimensions().map_err(|_| illeggibile())?;
        }
    }
    match formato {
        image::ImageFormat::Jpeg => Ok(("image/jpeg".to_string(), dati)),
        image::ImageFormat::Png => Ok(("image/png".to_string(), dati)),
        _ => Err(Errore::valore(t("La copertina deve essere JPEG o PNG."))),
    }
}

/// Stringa che identifica una copertina; `""` = nessuna.
pub fn impronta(lista: &[(String, Vec<u8>)]) -> String {
    lista
        .iter()
        .map(|(_, d)| Sha256::digest(d).iter().map(|b| format!("{b:02x}")).collect::<String>())
        .collect::<Vec<_>>()
        .join("+")
}

/// «12 KB» (la prima immagine; mai «0 KB»), oppure «nessuna».
pub fn descrivi(lista: &[(String, Vec<u8>)]) -> String {
    match lista.first() {
        Some((_, d)) => format!("{} KB", (d.len() / 1024).max(1)),
        None => t("nessuna"),
    }
}

/// Le famiglie di formati (`_famiglia` di Python).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Famiglia {
    Id3,
    Mp4,
    Flac,
    Ogg(FileType),
}

fn errore_lofty(e: impl std::fmt::Display) -> Errore {
    Errore::valore(e.to_string())
}

/// Controlla estensione e formato vero del file (`_apri` + `_famiglia` di Python).
fn apri(p: &Path) -> Esito<Famiglia> {
    let ext = suffisso_minuscolo(p);
    if !ESTENSIONI.contains(&ext.as_str()) {
        let cosa = if ext.is_empty() { t("questo file") } else { ext };
        return Err(Errore::valore(tf("copertina non prevista per {0}", &[&cosa])));
    }
    std::fs::metadata(p)?; // file che manca = errore di sistema, come in Python
    crate::nuvola::permetti_lettura(p)?; // solo cloud: leggerlo lo scarica
    let tipo = Probe::open(p)
        .map_err(errore_lofty)?
        .guess_file_type()?
        .file_type()
        .ok_or_else(|| Errore::valore(t("formato audio non supportato")))?;
    match tipo {
        FileType::Mpeg => Ok(Famiglia::Id3),
        FileType::Mp4 => Ok(Famiglia::Mp4),
        FileType::Flac => Ok(Famiglia::Flac),
        FileType::Vorbis | FileType::Opus | FileType::Speex => Ok(Famiglia::Ogg(tipo)),
        _ => Err(Errore::valore(t("copertina non prevista per questo formato"))),
    }
}

fn opzioni(modo: ParsingMode) -> ParseOptions {
    ParseOptions::new().parsing_mode(modo)
}

fn mpeg(p: &Path) -> Esito<MpegFile> {
    MpegFile::read_from(&mut File::open(p)?, opzioni(ParsingMode::BestAttempt)).map_err(errore_lofty)
}

fn mp4(p: &Path) -> Esito<Mp4File> {
    Mp4File::read_from(&mut File::open(p)?, opzioni(ParsingMode::BestAttempt)).map_err(errore_lofty)
}

fn flac(p: &Path, modo: ParsingMode) -> Esito<FlacFile> {
    FlacFile::read_from(&mut File::open(p)?, opzioni(modo)).map_err(errore_lofty)
}

/// I commenti Vorbis di un file Ogg (Vorbis, Opus, Speex).
fn commenti_ogg(p: &Path, tipo: FileType, modo: ParsingMode) -> Esito<VorbisComments> {
    let mut f = File::open(p)?;
    let o = opzioni(modo);
    Ok(match tipo {
        FileType::Opus => OpusFile::read_from(&mut f, o).map_err(errore_lofty)?.vorbis_comments().clone(),
        FileType::Speex => SpeexFile::read_from(&mut f, o).map_err(errore_lofty)?.vorbis_comments().clone(),
        _ => VorbisFile::read_from(&mut f, o).map_err(errore_lofty)?.vorbis_comments().clone(),
    })
}

fn mime_di(pic: &Picture) -> String {
    pic.mime_type().map(|m| m.as_str().to_string()).unwrap_or_default()
}

fn davanti(pic: &Picture) -> bool {
    pic.pic_type() == PictureType::CoverFront
}

/// La copertina davanti di un file audio. Formato non previsto o file rotto = errore.
pub fn leggi(p: &Path) -> Esito<Copertina> {
    Ok(match apri(p)? {
        Famiglia::Id3 => {
            let f = mpeg(p)?;
            f.id3v2()
                .map(|tag| {
                    tag.iter()
                        .filter_map(|fr| match fr {
                            Frame::Picture(a) if davanti(&a.picture) => {
                                Some((mime_di(&a.picture), a.picture.data().to_vec()))
                            }
                            _ => None,
                        })
                        .collect()
                })
                .unwrap_or_default()
        }
        Famiglia::Mp4 => {
            let f = mp4(p)?;
            f.ilst()
                .and_then(|ilst| ilst.pictures())
                .map(|immagini| {
                    immagini
                        .map(|pic| {
                            let mime = if pic.mime_type() == Some(&MimeType::Png) { "image/png" } else { "image/jpeg" };
                            (mime.to_string(), pic.data().to_vec())
                        })
                        .collect()
                })
                .unwrap_or_default()
        }
        Famiglia::Flac => {
            let f = flac(p, ParsingMode::BestAttempt)?;
            OggPictureStorage::pictures(&f)
                .iter()
                .filter(|(pic, _)| davanti(pic))
                .map(|(pic, _)| (mime_di(pic), pic.data().to_vec()))
                .collect()
        }
        Famiglia::Ogg(tipo) => commenti_ogg(p, tipo, ParsingMode::BestAttempt)?
            .pictures()
            .iter()
            .filter(|(pic, _)| davanti(pic))
            .map(|(pic, _)| (mime_di(pic), pic.data().to_vec()))
            .collect(),
    })
}

/// Le opzioni con cui riscrivere un file che ha questo tag ID3 (il `salva` di Python): un tag
/// letto in v2.3 si riscrive in v2.3 (lofty salverebbe in v2.4, che autoradio e lettori vecchi non
/// leggono, e l'annullamento non lo rimetterebbe).
pub fn opzioni_scrittura(id3: Option<&Id3v2Tag>) -> WriteOptions {
    let v23 = id3.is_some_and(|t| t.original_version() == Id3v2Version::V3);
    WriteOptions::default().use_id3v23(v23)
}

fn immagine(mime: &str, dati: &[u8], descrizione: Option<String>) -> Picture {
    let mut b = Picture::unchecked(dati.to_vec()).pic_type(PictureType::CoverFront).mime_type(MimeType::from_str(mime));
    if let Some(d) = descrizione {
        b = b.description(d);
    }
    b.build()
}

fn informazioni(pic: &Picture) -> PictureInformation {
    PictureInformation::from_picture(pic).unwrap_or_default()
}

/// Sostituisce la copertina davanti con `lista` (vuota = la toglie). Scrive sul file `p`:
/// si usa su una copia, mai sull'originale.
pub fn scrivi(p: &Path, lista: &[(String, Vec<u8>)]) -> Esito<()> {
    match apri(p)? {
        Famiglia::Id3 => {
            let f = mpeg(p)?;
            let mut tag = f.id3v2().cloned().unwrap_or_default();
            let opz = opzioni_scrittura(f.id3v2());
            tag.retain(|fr| !matches!(fr, Frame::Picture(a) if davanti(&a.picture)));
            for (mime, dati) in lista {
                let usate: Vec<String> = tag
                    .iter()
                    .filter_map(|fr| match fr {
                        Frame::Picture(a) => Some(a.picture.description().unwrap_or("").to_string()),
                        _ => None,
                    })
                    .collect();
                let mut desc = String::new();
                while usate.contains(&desc) {
                    desc.push(' '); // ID3 vuole descrizioni diverse
                }
                tag.insert_picture(immagine(mime, dati, (!desc.is_empty()).then_some(desc)));
            }
            tag.save_to_path(p, opz).map_err(errore_lofty)?;
        }
        Famiglia::Mp4 => {
            let f = mp4(p)?;
            let mut ilst: Ilst = f.ilst().cloned().unwrap_or_default();
            ilst.remove(&AtomIdent::Fourcc(*b"covr")).for_each(drop);
            for (mime, dati) in lista {
                let formato = if mime == "image/png" { MimeType::Png } else { MimeType::Jpeg };
                ilst.insert_picture(Picture::unchecked(dati.clone()).mime_type(formato).build());
            }
            ilst.save_to_path(p, WriteOptions::default()).map_err(errore_lofty)?;
        }
        Famiglia::Flac => {
            controlla_integro(p, None)?;
            let f = flac(p, ParsingMode::BestAttempt)?;
            let mut vc = f.vorbis_comments().cloned().unwrap_or_default();
            // le immagini dei blocchi PICTURE: le altre restano, quelle davanti si sostituiscono
            let altre: Vec<(Picture, PictureInformation)> =
                OggPictureStorage::pictures(&f).iter().filter(|(pic, _)| !davanti(pic)).cloned().collect();
            for (pic, info) in altre {
                vc.insert_picture(pic, Some(info)).map_err(errore_lofty)?;
            }
            for (mime, dati) in lista {
                let pic = immagine(mime, dati, None);
                let info = informazioni(&pic);
                vc.insert_picture(pic, Some(info)).map_err(errore_lofty)?;
            }
            vc.save_to_path(p, WriteOptions::default()).map_err(errore_lofty)?;
        }
        Famiglia::Ogg(tipo) => {
            controlla_integro(p, Some(tipo))?;
            let mut vc = commenti_ogg(p, tipo, ParsingMode::BestAttempt)?;
            let tenute: Vec<(Picture, PictureInformation)> =
                vc.remove_pictures().into_iter().filter(|(pic, _)| !davanti(pic)).collect();
            for (pic, info) in tenute {
                vc.insert_picture(pic, Some(info)).map_err(errore_lofty)?;
            }
            for (mime, dati) in lista {
                let pic = immagine(mime, dati, None);
                let info = informazioni(&pic);
                vc.insert_picture(pic, Some(info)).map_err(errore_lofty)?;
            }
            vc.save_to_path(p, WriteOptions::default()).map_err(errore_lofty)?;
        }
    }
    Ok(())
}

/// FLAC e Ogg: lofty, rileggendo, scarta in silenzio le immagini rotte (Python le conserva come
/// sono): riscrivere il file le perderebbe. Se una lettura rigorosa non riesce, il file non si tocca.
pub(crate) fn controlla_integro(p: &Path, ogg: Option<FileType>) -> Esito<()> {
    let esito = match ogg {
        Some(tipo) => commenti_ogg(p, tipo, ParsingMode::Strict).map(drop),
        None => flac(p, ParsingMode::Strict).map(drop),
    };
    esito.map_err(|_| Errore::valore(t("file con parti non leggibili: non lo riscrivo per non perderle")))
}

#[cfg(test)]
pub(crate) mod prove;
