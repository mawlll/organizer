// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Collaudi di `copertina`: mp3, flac e opus minimi costruiti qui, niente rete.
//! I collaudi Python (tests/test_tag.py::TestCopertina) passano da `tag`: qui si porta la parte
//! che tocca `copertina` (leggi, scrivi, carica_immagine, impronta); piano, applica e annullamento
//! sono collaudi di `tag`.

use std::path::{Path, PathBuf};

use lofty::TextEncoding;
use lofty::config::{ParseOptions, WriteOptions};
use lofty::id3::v2::{Frame, FrameId, Id3v2Tag, Id3v2Version, TextInformationFrame};
use lofty::mpeg::MpegFile;
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::tag::TagExt;

use super::*;
use crate::prova::Prova;

pub(crate) fn mp3_finto(p: &Path) -> PathBuf {
    let mut dati = Vec::new();
    for _ in 0..12 {
        dati.extend_from_slice(b"\xff\xfb\x90\x00"); // 12 frame da 128 kbps, 44,1 kHz
        dati.extend_from_slice(&[0u8; 413]);
    }
    std::fs::write(p, dati).unwrap();
    p.to_path_buf()
}

pub(crate) fn flac_finto(p: &Path) -> PathBuf {
    let mut streaminfo = Vec::new();
    streaminfo.extend_from_slice(&4096u16.to_be_bytes());
    streaminfo.extend_from_slice(&4096u16.to_be_bytes());
    streaminfo.extend_from_slice(&[0u8; 6]);
    let x: u64 = (44100u64 << 44) | (1 << 41) | (15 << 36) | 44100;
    streaminfo.extend_from_slice(&x.to_be_bytes());
    streaminfo.extend_from_slice(&[0u8; 16]);
    let mut dati = b"fLaC".to_vec();
    dati.extend_from_slice(&[0x80, 0, 0, 34]);
    dati.extend_from_slice(&streaminfo);
    std::fs::write(p, dati).unwrap();
    p.to_path_buf()
}

/// CRC delle pagine Ogg (polinomio 0x04c11db7, senza riflessione).
fn crc_ogg(dati: &[u8]) -> u32 {
    let mut crc = 0u32;
    for &b in dati {
        crc ^= u32::from(b) << 24;
        for _ in 0..8 {
            crc = if crc & 0x8000_0000 != 0 { (crc << 1) ^ 0x04c1_1db7 } else { crc << 1 };
        }
    }
    crc
}

fn pagina_ogg(tipo: u8, granulo: u64, sequenza: u32, pacchetto: &[u8]) -> Vec<u8> {
    let mut lacing = vec![255u8; pacchetto.len() / 255];
    lacing.push((pacchetto.len() % 255) as u8);
    let mut p = b"OggS".to_vec();
    p.push(0);
    p.push(tipo);
    p.extend_from_slice(&granulo.to_le_bytes());
    p.extend_from_slice(&1234u32.to_le_bytes());
    p.extend_from_slice(&sequenza.to_le_bytes());
    p.extend_from_slice(&[0u8; 4]);
    p.push(lacing.len() as u8);
    p.extend_from_slice(&lacing);
    p.extend_from_slice(pacchetto);
    let crc = crc_ogg(&p);
    p[22..26].copy_from_slice(&crc.to_le_bytes());
    p
}

/// Un opus minimo: OpusHead, OpusTags e un pacchetto audio.
pub(crate) fn opus_finto(p: &Path) -> PathBuf {
    let mut testa = b"OpusHead".to_vec();
    testa.extend_from_slice(&[1, 1]);
    testa.extend_from_slice(&312u16.to_le_bytes());
    testa.extend_from_slice(&48000u32.to_le_bytes());
    testa.extend_from_slice(&0i16.to_le_bytes());
    testa.push(0);
    let mut tag = b"OpusTags".to_vec();
    tag.extend_from_slice(&5u32.to_le_bytes());
    tag.extend_from_slice(b"prova");
    tag.extend_from_slice(&0u32.to_le_bytes());
    let mut dati = pagina_ogg(2, 0, 0, &testa);
    dati.extend(pagina_ogg(0, 0, 1, &tag));
    dati.extend(pagina_ogg(4, 960 + 312, 2, &[0xf8, 0xff, 0xfe]));
    std::fs::write(p, dati).unwrap();
    p.to_path_buf()
}

pub(crate) fn immagine_finta(p: &Path, colore: [u8; 3], formato: image::ImageFormat) -> PathBuf {
    let im = image::RgbImage::from_pixel(8, 8, image::Rgb(colore));
    im.save_with_format(p, formato).unwrap();
    p.to_path_buf()
}

pub(crate) fn id3(p: &Path) -> Id3v2Tag {
    let f = MpegFile::read_from(&mut std::fs::File::open(p).unwrap(), ParseOptions::new()).unwrap();
    f.id3v2().cloned().unwrap()
}

pub(crate) fn apic(tag: &Id3v2Tag) -> usize {
    tag.iter().filter(|f| matches!(f, Frame::Picture(_))).count()
}

// tests/test_tag.py::TestCopertina
#[test]
fn test_mette_cambia_toglie_e_annulla() {
    let p = Prova::nuova();
    let rosso = carica_immagine(&immagine_finta(&p.d.join("r.png"), [255, 0, 0], image::ImageFormat::Png)).unwrap();
    let blu = carica_immagine(&immagine_finta(&p.d.join("b.jpg"), [0, 0, 255], image::ImageFormat::Jpeg)).unwrap();
    assert_eq!((rosso.0.as_str(), blu.0.as_str()), ("image/png", "image/jpeg"));
    for nome in ["a.mp3", "b.flac", "c.opus"] {
        let f = match nome {
            "a.mp3" => mp3_finto(&p.d.join(nome)),
            "b.flac" => flac_finto(&p.d.join(nome)),
            _ => opus_finto(&p.d.join(nome)),
        };
        assert_eq!(leggi(&f).unwrap(), Vec::<(String, Vec<u8>)>::new(), "{nome}");
        scrivi(&f, std::slice::from_ref(&rosso)).unwrap();
        let primo = leggi(&f).unwrap();
        assert_eq!(primo.len(), 1, "{nome}");
        assert_eq!(primo[0].0, "image/png", "{nome}");
        assert_eq!(primo[0].1, rosso.1, "{nome}");
        scrivi(&f, std::slice::from_ref(&blu)).unwrap();
        let secondo = leggi(&f).unwrap();
        assert_eq!((secondo.len(), secondo[0].0.as_str()), (1, "image/jpeg"), "{nome}");
        // l'annullamento di `tag` rimette la copertina letta prima
        scrivi(&f, &primo).unwrap();
        assert_eq!(leggi(&f).unwrap(), primo, "{nome}");
        scrivi(&f, &[]).unwrap();
        assert_eq!(leggi(&f).unwrap(), Vec::<(String, Vec<u8>)>::new(), "{nome}");
    }
}

// tests/test_tag.py::TestCopertina
#[test]
fn test_stessa_copertina_nessun_piano() {
    let p = Prova::nuova();
    let f = mp3_finto(&p.d.join("a.mp3"));
    let img = carica_immagine(&immagine_finta(&p.d.join("r.png"), [255, 0, 0], image::ImageFormat::Png)).unwrap();
    scrivi(&f, std::slice::from_ref(&img)).unwrap();
    // `tag` non fa un piano se l'impronta e' la stessa
    assert_eq!(impronta(&leggi(&f).unwrap()), impronta(&[img]));
}

// tests/test_tag.py::TestCopertina
#[test]
fn test_immagine_non_valida_rifiutata() {
    let p = Prova::nuova();
    let finta = p.file("finta.png", "non e' un'immagine");
    let gif = immagine_finta(&p.d.join("g.gif"), [0, 255, 0], image::ImageFormat::Gif);
    let messaggio = |x: &Path| match carica_immagine(x) {
        Err(Errore::Valore(m)) => m,
        altro => panic!("{altro:?}"),
    };
    assert_eq!(messaggio(&finta), "Il file scelto non è un'immagine leggibile.");
    assert_eq!(messaggio(&gif), "La copertina deve essere JPEG o PNG.");
    assert_eq!(messaggio(&p.d.join("manca.jpg")), "Immagine non trovata.");
    assert_eq!(messaggio(&p.d), "Immagine non trovata.");
    // PNG con un blocco rovinato: Pillow lo scarta con verify(), anche qui
    let buona = std::fs::read(immagine_finta(&p.d.join("r.png"), [255, 0, 0], image::ImageFormat::Png)).unwrap();
    let mut rotta = buona.clone();
    let n = rotta.len();
    rotta[n - 20] ^= 0xff;
    assert_eq!(messaggio(&p.file_byte("rotta.png", &rotta)), "Il file scelto non è un'immagine leggibile.");
}

#[test]
fn test_immagine_troppo_grande() {
    let p = Prova::nuova();
    let f = p.d.join("enorme.jpg");
    std::fs::File::create(&f).unwrap().set_len(TETTO + 1).unwrap();
    assert!(matches!(carica_immagine(&f), Err(Errore::Valore(m)) if m == "Immagine troppo grande (massimo 10 MB)."));
}

// tests/test_tag.py::TestCopertina
#[test]
fn test_altre_immagini_restano() {
    let p = Prova::nuova();
    let f = mp3_finto(&p.d.join("a.mp3"));
    let mut tag = Id3v2Tag::new();
    tag.insert_picture(
        Picture::unchecked(b"retro".to_vec())
            .pic_type(PictureType::CoverBack)
            .mime_type(MimeType::Png)
            .description("retro")
            .build(),
    );
    tag.save_to_path(&f, WriteOptions::default()).unwrap();
    let img = carica_immagine(&immagine_finta(&p.d.join("r.png"), [255, 0, 0], image::ImageFormat::Png)).unwrap();
    scrivi(&f, &[img]).unwrap();
    assert_eq!(apic(&id3(&f)), 2);
    assert_eq!(leggi(&f).unwrap().len(), 1);
    // anche nel flac
    let fl = flac_finto(&p.d.join("b.flac"));
    let img = carica_immagine(&p.d.join("r.png")).unwrap();
    let mut vc = lofty::ogg::tag::VorbisComments::new();
    lofty::ogg::OggPictureStorage::insert_picture(
        &mut vc,
        Picture::unchecked(std::fs::read(p.d.join("r.png")).unwrap())
            .pic_type(PictureType::CoverBack)
            .mime_type(MimeType::Png)
            .build(),
        None,
    )
    .unwrap();
    vc.save_to_path(&fl, WriteOptions::default()).unwrap();
    scrivi(&fl, std::slice::from_ref(&img)).unwrap();
    scrivi(&fl, std::slice::from_ref(&img)).unwrap();
    let f2 = lofty::flac::FlacFile::read_from(&mut std::fs::File::open(&fl).unwrap(), ParseOptions::new()).unwrap();
    assert_eq!(lofty::ogg::OggPictureStorage::pictures(&f2).len(), 2);
    assert_eq!(leggi(&fl).unwrap().len(), 1);
}

// tests/test_tag.py::TestCopertina
#[test]
fn test_id3_v23_resta_v23_anche_dopo_annulla() {
    let p = Prova::nuova();
    let f = mp3_finto(&p.d.join("a.mp3"));
    let mut tag = Id3v2Tag::new();
    tag.insert(Frame::Text(TextInformationFrame::new(
        FrameId::new("TIT2").unwrap(),
        TextEncoding::UTF16,
        "Vecchio".to_string(),
    )));
    tag.save_to_path(&f, WriteOptions::default().use_id3v23(true)).unwrap();
    assert_eq!(id3(&f).original_version(), Id3v2Version::V3);
    let img = carica_immagine(&immagine_finta(&p.d.join("r.png"), [255, 0, 0], image::ImageFormat::Png)).unwrap();
    scrivi(&f, &[img]).unwrap();
    let dopo = id3(&f);
    assert_eq!(dopo.original_version(), Id3v2Version::V3);
    assert_eq!(dopo.get_text(&FrameId::new("TIT2").unwrap()), Some("Vecchio"));
    scrivi(&f, &[]).unwrap();
    assert_eq!(id3(&f).original_version(), Id3v2Version::V3);
    assert_eq!(opzioni_scrittura(None), WriteOptions::default().use_id3v23(false));
}

// --- collaudi nuovi (Rust) ---

#[test]
fn test_due_copertine_descrizioni_diverse() {
    let p = Prova::nuova();
    let f = mp3_finto(&p.d.join("a.mp3"));
    let lista = vec![("image/png".to_string(), b"uno".to_vec()), ("image/jpeg".to_string(), b"due".to_vec())];
    scrivi(&f, &lista).unwrap();
    assert_eq!(leggi(&f).unwrap(), lista);
    let descrizioni: Vec<String> = id3(&f)
        .iter()
        .filter_map(|fr| match fr {
            Frame::Picture(a) => Some(a.picture.description().unwrap_or("").to_string()),
            _ => None,
        })
        .collect();
    assert_eq!(descrizioni, ["", " "]);
}

#[test]
fn test_formati_non_previsti_e_file_rotti() {
    let p = Prova::nuova();
    let w = p.file("a.wav", "x");
    assert!(matches!(leggi(&w), Err(Errore::Valore(m)) if m == "copertina non prevista per .wav"));
    let s = p.file("senza", "x");
    assert!(matches!(scrivi(&s, &[]), Err(Errore::Valore(m)) if m == "copertina non prevista per questo file"));
    let pdf = p.file("d.pdf", "%PDF");
    assert!(matches!(leggi(&pdf), Err(Errore::Valore(m)) if m.contains("non prevista")));
    for (nome, dati) in
        [("r.mp3", &b"rotto"[..]), ("v.flac", b""), ("r.ogg", b"OggS rotto"), ("r.m4a", b"\0\0\0\x08ftyp")]
    {
        let f = p.file_byte(nome, dati);
        assert!(leggi(&f).is_err(), "{nome}");
        assert!(scrivi(&f, &[("image/png".to_string(), b"x".to_vec())]).is_err(), "{nome}");
        assert_eq!(std::fs::read(&f).unwrap(), dati, "{nome}");
    }
    assert_eq!(leggi(&p.d.join("manca.mp3")).unwrap_err().tipo_io(), Some(std::io::ErrorKind::NotFound));
    // un flac con dentro un mp3: il formato vero conta, non l'estensione
    let finto = mp3_finto(&p.d.join("x.flac"));
    assert!(leggi(&finto).is_ok());
}

#[test]
fn test_impronta_e_descrivi() {
    let _p = Prova::nuova();
    assert_eq!(impronta(&[]), "");
    let a = ("image/png".to_string(), b"abc".to_vec());
    assert_eq!(impronta(std::slice::from_ref(&a)), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    assert_eq!(impronta(&[a.clone(), a.clone()]).len(), 64 * 2 + 1);
    assert_eq!(descrivi(&[]), "nessuna");
    assert_eq!(descrivi(&[a]), "1 KB");
    assert_eq!(descrivi(&[("image/png".to_string(), vec![0; 5000])]), "4 KB");
}

/// Python conserva come sono i blocchi METADATA_BLOCK_PICTURE rotti; lofty li scarterebbe
/// riscrivendo: il file allora non si tocca.
#[test]
fn test_ogg_immagine_rotta_file_non_toccato() {
    let p = Prova::nuova();
    let f = opus_finto(&p.d.join("r.opus"));
    // OpusTags con un commento METADATA_BLOCK_PICTURE che non e' base64 valido
    let commento = b"METADATA_BLOCK_PICTURE=@@@non-base64@@@";
    let mut tag = b"OpusTags".to_vec();
    tag.extend_from_slice(&5u32.to_le_bytes());
    tag.extend_from_slice(b"prova");
    tag.extend_from_slice(&1u32.to_le_bytes());
    tag.extend_from_slice(&(commento.len() as u32).to_le_bytes());
    tag.extend_from_slice(commento);
    // la prima pagina (OpusHead, 19 byte in un segmento: 28 + 19) resta, il resto si rifa'
    let mut dati = std::fs::read(&f).unwrap()[..28 + 19].to_vec();
    dati.extend(pagina_ogg(0, 0, 1, &tag));
    dati.extend(pagina_ogg(4, 960 + 312, 2, &[0xf8, 0xff, 0xfe]));
    std::fs::write(&f, &dati).unwrap();
    assert_eq!(leggi(&f).unwrap(), Vec::<(String, Vec<u8>)>::new());
    let m = match scrivi(&f, &[("image/png".to_string(), b"x".to_vec())]) {
        Err(Errore::Valore(m)) => m,
        altro => panic!("{altro:?}"),
    };
    assert!(m.contains("non lo riscrivo"), "{m}");
    assert_eq!(std::fs::read(&f).unwrap(), dati);
}
