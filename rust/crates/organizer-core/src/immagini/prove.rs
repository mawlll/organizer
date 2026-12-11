// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
use image::ImageEncoder;

use super::exif::{GPS, ORIENTAMENTO, Tiff, Voce as VoceExif};
use super::*;
use crate::prova::Prova;

fn ascii(tag: u16, s: &str) -> VoceExif {
    let mut d = s.as_bytes().to_vec();
    d.push(0);
    VoceExif { tag, tipo: 2, conta: d.len() as u32, dati: d, sotto: None }
}

fn razionali(tag: u16, v: &[u32]) -> VoceExif {
    let dati: Vec<u8> = v.iter().flat_map(|x| [x.to_le_bytes(), 1u32.to_le_bytes()]).flatten().collect();
    VoceExif { tag, tipo: 5, conta: v.len() as u32, dati, sotto: None }
}

fn exif_di_prova(gps: bool) -> Vec<u8> {
    let mut voci = vec![
        ascii(0x010F, "Marca"),
        VoceExif { tag: ORIENTAMENTO, tipo: 3, conta: 1, dati: 6u16.to_le_bytes().to_vec(), sotto: None },
    ];
    if gps {
        let sotto = vec![ascii(1, "N"), razionali(2, &[45, 28, 0]), ascii(3, "E"), razionali(4, &[9, 11, 0])];
        voci.push(VoceExif { tag: GPS, tipo: 4, conta: 1, dati: vec![0; 4], sotto: Some(sotto) });
    }
    Tiff { grande: false, voci }.in_byte()
}

fn jpg(p: &Prova, nome: &str, (w, h): (u32, u32), gps: bool) -> PathBuf {
    let img = image::RgbImage::from_pixel(w, h, image::Rgb([200, 30, 30]));
    let mut out = Vec::new();
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90);
    enc.set_exif_metadata(exif_di_prova(gps)).unwrap();
    enc.write_image(img.as_raw(), w, h, image::ExtendedColorType::Rgb8).unwrap();
    p.file_byte(nome, &out)
}

fn png(p: &Prova, nome: &str, img: DynamicImage) -> PathBuf {
    let dest = p.d.join(nome);
    img.save_with_format(&dest, ImageFormat::Png).unwrap();
    dest
}

fn exif_di(f: &Path) -> Option<Tiff> {
    let d = fs::read(f).unwrap();
    leggi_info(&d).unwrap().exif.and_then(|e| exif::leggi(&e))
}

fn pixel(f: &Path) -> Vec<u8> {
    image::open(f).unwrap().into_bytes()
}

fn contiene(f: &Path, cosa: &[u8]) -> bool {
    fs::read(f).unwrap().windows(cosa.len()).any(|w| w == cosa)
}

fn nomi(c: &Path) -> Vec<String> {
    let mut v: Vec<String> =
        fs::read_dir(c).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    v
}

// tests/test_nuove_010.py::TestImmagini
#[test]
fn test_via_la_posizione_senza_ricomprimere() {
    let p = Prova::nuova();
    let f = jpg(&p, "foto.jpg", (400, 200), true);
    assert!(ha_gps(&f));
    let voci: Vec<Voce> =
        piano(&p.d, true, None, 0, Dati::Gps, false).unwrap().into_iter().filter(|v| v.salta.is_empty()).collect();
    let riassunto: Vec<_> = voci
        .iter()
        .map(|v| {
            (
                v.cosa.clone(),
                v.senza_perdita,
                v.dest.as_ref().unwrap().file_name().unwrap().to_string_lossy().into_owned(),
            )
        })
        .collect();
    assert_eq!(riassunto, [("via la posizione".to_string(), true, "foto_nuova.jpg".to_string())]);
    let r = esegui(&voci, Dati::Gps, 90, false, None, None);
    assert!(r.errori.is_empty(), "{:?}", r.errori);
    let nuovo = p.d.join("foto_nuova.jpg");
    assert!(!ha_gps(&nuovo));
    assert_eq!(pixel(&f), pixel(&nuovo)); // immagine identica, pixel per pixel
    let t = exif_di(&nuovo).unwrap();
    assert_eq!(t.testo(0x010F).as_deref(), Some("Marca")); // il resto dei dati resta
    assert_eq!(t.orientamento(), 6);
    assert!(ha_gps(&f)); // originale mai toccato
    assert!(!contiene(&nuovo, &28u32.to_le_bytes().iter().chain(&1u32.to_le_bytes()).copied().collect::<Vec<_>>()));
}

// tests/test_nuove_010.py::TestImmagini
#[test]
fn test_via_tutti_i_dati_resta_solo_l_orientamento() {
    let p = Prova::nuova();
    let f = jpg(&p, "foto.jpg", (400, 200), true);
    let voci: Vec<Voce> =
        piano(&p.d, true, None, 0, Dati::Tutti, false).unwrap().into_iter().filter(|v| v.salta.is_empty()).collect();
    let r = esegui(&voci, Dati::Tutti, 90, false, None, None);
    assert!(r.errori.is_empty());
    let nuovo = p.d.join("foto_nuova.jpg");
    let t = exif_di(&nuovo).unwrap();
    assert_eq!((t.voci.len(), t.orientamento()), (1, 6));
    assert!(!contiene(&nuovo, b"Marca"));
    assert!(contiene(&f, b"Marca"));
}

// tests/test_nuove_010.py::TestImmagini
#[test]
fn test_riduce_e_cambia_formato_mai_ingrandisce() {
    let p = Prova::nuova();
    jpg(&p, "grande.jpg", (400, 200), false);
    jpg(&p, "piccola.jpg", (100, 50), false);
    let voci = piano(&p.d, true, Some(Formato::WebP), 200, Dati::Tieni, false).unwrap();
    let di = |n: &str| voci.iter().find(|v| v.p.ends_with(n)).map(|v| (v.nw, v.nh)).unwrap();
    assert_eq!(di("grande.jpg"), (200, 100));
    assert_eq!(di("piccola.jpg"), (100, 50));
    let r = esegui(&voci, Dati::Tieni, 90, false, None, None);
    assert!(r.errori.is_empty(), "{:?}", r.errori);
    let w = p.d.join("grande.webp");
    let l = leggi_info(&fs::read(&w).unwrap()).unwrap();
    assert_eq!((l.w, l.h), (200, 100));
    assert_eq!(image::ImageReader::open(&w).unwrap().with_guessed_format().unwrap().format(), Some(ImageFormat::WebP));
    assert_eq!(exif_di(&w).unwrap().testo(0x010F).as_deref(), Some("Marca")); // i dati passano anche nel WebP
    assert!(p.d.join("grande.jpg").exists());
    assert_eq!(misura_nuova(100, 50, 0), (100, 50));
    assert_eq!(misura_nuova(5, 2, 4), (4, 2)); // 1,6 -> 2: come round() di Python
}

// tests/test_nuove_010.py::TestImmagini
#[test]
fn test_sostituisci_manda_l_originale_nel_cestino() {
    let p = Prova::nuova();
    jpg(&p, "a.jpg", (400, 200), true);
    png(&p, "b.png", DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(64, 64, image::Rgba([0, 0, 255, 0]))));
    let voci: Vec<Voce> = piano(&p.d, true, Some(Formato::Jpg), 100, Dati::Tieni, true)
        .unwrap()
        .into_iter()
        .filter(|v| v.salta.is_empty())
        .collect();
    let mut dest: Vec<String> =
        voci.iter().map(|v| v.dest.as_ref().unwrap().file_name().unwrap().to_string_lossy().into_owned()).collect();
    dest.sort();
    assert_eq!(dest, ["a.jpg", "b.jpg"]);
    let r = esegui(&voci, Dati::Tieni, 90, true, None, None);
    assert!(r.errori.is_empty(), "{:?}", r.errori);
    assert_eq!(nomi(&p.d), ["a.jpg", "b.jpg"]);
    let a = image::open(p.d.join("a.jpg")).unwrap();
    assert_eq!((a.width(), a.height()), (100, 50));
    let b = image::open(p.d.join("b.jpg")).unwrap().to_rgb8();
    assert!(b.get_pixel(5, 5).0.iter().all(|&c| c >= 250), "{:?}", b.get_pixel(5, 5)); // trasparente = bianco
    let mut cestinati: Vec<String> = tutti(&p.cestino, true, None)
        .filter(|x| x.is_file() && LEGGE.contains(&est(x).as_str()))
        .map(|x| x.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    cestinati.sort();
    assert_eq!(cestinati, ["a.jpg", "b.png"]);
    let registri = sicuro::elenco_registri();
    assert_eq!(registri.iter().filter(|x| x.get("tipo").and_then(|v| v.as_str()) == Some("cestino")).count(), 1);
}

// tests/test_nuove_010.py::TestImmagini
#[test]
fn test_gia_a_posto_animata_e_rotta_si_saltano() {
    let p = Prova::nuova();
    jpg(&p, "ok.jpg", (400, 200), false);
    p.file_byte("rotta.png", b"non sono una immagine");
    let mut gif = Vec::new();
    {
        let mut enc = image::codecs::gif::GifEncoder::new(&mut gif);
        for i in 0..3u8 {
            let f = image::RgbaImage::from_pixel(10, 10, image::Rgba([i * 90, 0, 0, 255]));
            enc.encode_frame(image::Frame::new(f)).unwrap();
        }
    }
    p.file_byte("anim.gif", &gif);
    let voci = piano(&p.d, true, None, 0, Dati::Gps, false).unwrap();
    let salta = |n: &str| voci.iter().find(|v| v.p.ends_with(n)).unwrap().salta.clone();
    assert_eq!(salta("ok.jpg"), "gia' a posto");
    assert!(salta("rotta.png").starts_with("non si apre"));
    assert_eq!(salta("anim.gif"), "animata: non si tocca");
    assert!(Formato::da_nome("BMP").is_err());
    assert!(Dati::da_nome("forse").is_err());
    assert!(piano(&p.d, true, None, 8, Dati::Gps, false).is_err());
}

// tests/test_nuove_010.py::TestImmagini
#[test]
fn test_jpg_rovinato_non_si_scrive() {
    assert!(jpeg_senza_dati(b"\xff\xd8\xff\xe1\xff\xff", b"", true).is_err());
    assert!(jpeg_senza_dati(b"PNG", b"", true).is_err());
}

// tests/test_revisione_d.py::TestImmagini
#[test]
fn test_sedici_bit_non_si_converte() {
    let p = Prova::nuova();
    png(&p, "raggi.png", DynamicImage::ImageLuma16(image::ImageBuffer::from_pixel(40, 20, image::Luma([40000u16]))));
    let v = piano(&p.d, true, Some(Formato::Jpg), 0, Dati::Tieni, false).unwrap();
    assert!(v[0].salta.contains("16 bit"), "{}", v[0].salta);
    let v = piano(&p.d, true, None, 16, Dati::Tieni, false).unwrap();
    assert!(v[0].salta.contains("16 bit"), "{}", v[0].salta);
}

// nuovo: i colori a 16 bit passano a 8 senza danni (in Python li apriva già a 8 bit)
#[test]
fn test_colori_a_sedici_bit_si_convertono() {
    let p = Prova::nuova();
    png(
        &p,
        "c.png",
        DynamicImage::ImageRgb16(image::ImageBuffer::from_pixel(40, 20, image::Rgb([65535u16, 0, 32768]))),
    );
    let voci = piano(&p.d, true, Some(Formato::Jpg), 0, Dati::Tieni, false).unwrap();
    assert!(voci[0].salta.is_empty(), "{}", voci[0].salta);
    let r = esegui(&voci, Dati::Tieni, 95, false, None, None);
    assert!(r.errori.is_empty(), "{:?}", r.errori);
    let px = image::open(p.d.join("c.jpg")).unwrap().to_rgb8().get_pixel(5, 5).0;
    assert!(px[0] > 240 && px[1] < 20 && (110..=145).contains(&px[2]), "{px:?}");
}

// tests/test_revisione_d.py::TestImmagini
#[test]
fn test_via_i_dati_toglie_anche_il_commento() {
    let p = Prova::nuova();
    for (nome, lato) in [("fermo.jpg", 0), ("ridotto.jpg", 32)] {
        let base = fs::read(jpg(&p, "x.jpg", (64, 48), false)).unwrap();
        fs::remove_file(p.d.join("x.jpg")).unwrap();
        // commento subito dopo l'inizio
        let testo = b"segreto di famiglia";
        let mut dati = base[..2].to_vec();
        dati.extend_from_slice(b"\xff\xfe");
        dati.extend_from_slice(&((testo.len() + 2) as u16).to_be_bytes());
        dati.extend_from_slice(testo);
        dati.extend_from_slice(&base[2..]);
        let f = p.file_byte(nome, &dati);
        assert!(contiene(&f, testo));
        let voci = piano(&p.d, true, None, lato, Dati::Tutti, false).unwrap();
        let v = voci.iter().find(|v| v.p == f).unwrap();
        assert_eq!(v.salta, "", "{nome}");
        let r = esegui(std::slice::from_ref(v), Dati::Tutti, 90, false, None, None);
        assert!(r.errori.is_empty());
        let dest = v.dest.clone().unwrap();
        assert!(!contiene(&dest, testo), "{nome}");
        fs::remove_file(&f).unwrap();
        fs::remove_file(&dest).unwrap();
    }
}

fn con_xmp(base: &[u8], xmp: &[u8]) -> Vec<u8> {
    let mut corpo = b"http://ns.adobe.com/xap/1.0/\x00".to_vec();
    corpo.extend_from_slice(xmp);
    let mut dati = base[..2].to_vec();
    dati.extend_from_slice(b"\xff\xe1");
    dati.extend_from_slice(&((corpo.len() + 2) as u16).to_be_bytes());
    dati.extend_from_slice(&corpo);
    dati.extend_from_slice(&base[2..]);
    dati
}

const XMP_GPS: &[u8] =
    b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\
<rdf:Description xmlns:exif=\"http://ns.adobe.com/exif/1.0/\" exif:GPSLatitude=\"45,28.0N\" \
exif:GPSLongitude=\"9,11.0E\"/></rdf:RDF></x:xmpmeta>";

// tests/test_revisione_d.py::TestImmagini
#[test]
fn test_posizione_solo_nell_xmp_si_vede_e_si_toglie() {
    let p = Prova::nuova();
    let base = fs::read(jpg(&p, "x.jpg", (64, 48), false)).unwrap();
    fs::remove_file(p.d.join("x.jpg")).unwrap();
    p.file_byte("gita.jpg", &con_xmp(&base, XMP_GPS));
    let voci = piano(&p.d, true, None, 0, Dati::Gps, false).unwrap();
    assert!(voci[0].cosa.contains("via la posizione"), "{:?}", voci[0]);
    let r = esegui(&voci, Dati::Gps, 90, false, None, None);
    assert!(r.errori.is_empty());
    assert!(!contiene(voci[0].dest.as_ref().unwrap(), b"GPSLatitude"));
}

// nuovo: tenendo i dati, l'XMP passa anche quando il JPG si ricomprime
#[test]
fn test_tieni_ricopia_l_xmp() {
    let p = Prova::nuova();
    let base = fs::read(jpg(&p, "x.jpg", (64, 48), false)).unwrap();
    fs::remove_file(p.d.join("x.jpg")).unwrap();
    p.file_byte("g.jpg", &con_xmp(&base, b"<x:xmpmeta>titolo</x:xmpmeta>"));
    let voci = piano(&p.d, true, None, 32, Dati::Tieni, false).unwrap();
    let r = esegui(&voci, Dati::Tieni, 90, false, None, None);
    assert!(r.errori.is_empty());
    assert!(contiene(voci[0].dest.as_ref().unwrap(), b"titolo"));
}

// tests/test_revisione_d.py::TestImmagini
#[test]
fn test_jpg_con_due_immagini_ha_il_suo_motivo() {
    let p = Prova::nuova();
    let base = fs::read(jpg(&p, "x.jpg", (40, 30), false)).unwrap();
    fs::remove_file(p.d.join("x.jpg")).unwrap();
    let corpo = b"MPF\0II*\0\x08\0\0\0\0\0\0\0\0\0";
    let mut dati = base[..2].to_vec();
    dati.extend_from_slice(b"\xff\xe2");
    dati.extend_from_slice(&((corpo.len() + 2) as u16).to_be_bytes());
    dati.extend_from_slice(corpo);
    dati.extend_from_slice(&base[2..]);
    p.file_byte("doppia.jpg", &dati);
    let v = piano(&p.d, true, None, 0, Dati::Tutti, false).unwrap();
    assert_eq!(v[0].salta, "piu' immagini nello stesso file: non si tocca");
}

// nuovo: il blocco EXIF riscritto si rilegge uguale, anche in ordine «grande»
#[test]
fn test_exif_andata_e_ritorno() {
    let grezzo = exif_di_prova(true);
    let t = exif::leggi(&grezzo).unwrap();
    assert!(t.ha_gps());
    assert_eq!(exif::leggi(&t.in_byte()).unwrap(), t);
    let grande =
        Tiff { grande: true, voci: vec![VoceExif { tag: 0x0112, tipo: 3, conta: 1, dati: vec![0, 3], sotto: None }] };
    assert_eq!(exif::leggi(&grande.in_byte()).unwrap().orientamento(), 3);
    assert!(exif::senza_gps(b"spazzatura").is_empty());
    assert!(exif::leggi(&[b'I', b'I', 42, 0, 255, 255, 255, 255]).is_none()); // indirizzo nel vuoto
    assert!(exif::solo_orientamento(1).is_empty());
}

// nuovo: un PNG trasparente in WebP tiene la trasparenza
#[test]
fn test_webp_con_trasparenza() {
    let p = Prova::nuova();
    png(&p, "t.png", DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(32, 32, image::Rgba([0, 200, 0, 10]))));
    let voci = piano(&p.d, true, Some(Formato::WebP), 0, Dati::Tieni, false).unwrap();
    let r = esegui(&voci, Dati::Tieni, 90, false, None, None);
    assert!(r.errori.is_empty(), "{:?}", r.errori);
    let px = image::open(p.d.join("t.webp")).unwrap().to_rgba8().get_pixel(3, 3).0;
    assert!(px[3] < 40, "{px:?}");
}

// file solo cloud: fuori dal piano (leggerlo lo scaricherebbe), contato; GPS non letto
#[test]
fn solo_cloud_non_si_legge_e_si_conta() {
    let p = Prova::nuova();
    let nube = jpg(&p, "nube.jpg", (400, 200), true);
    jpg(&p, "qui.jpg", (400, 200), true);
    p.innesta("nuvola.solo_cloud", vec![nube.clone()]);
    crate::nuvola::azzera_saltati();
    let voci = piano(&p.d, true, None, 0, Dati::Gps, false).unwrap();
    assert_eq!(voci.iter().map(|v| nomi_file(&v.p)).collect::<Vec<_>>(), vec!["qui.jpg".to_string()]);
    assert_eq!(crate::nuvola::saltati(), 1);
    assert!(!ha_gps(&nube));
    p.innesta("nuvola.saltare", false);
    assert!(ha_gps(&nube));
    assert_eq!(piano(&p.d, true, None, 0, Dati::Gps, false).unwrap().len(), 2);
}

fn nomi_file(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}
