// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Collaudi di `tag` (tests/test_tag.py): mp3, flac, PDF ed EPUB minimi costruiti qui, niente rete.

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use lofty::TextEncoding;
use lofty::config::WriteOptions;
use lofty::id3::v2::{Frame, FrameId, Id3v2Tag, Id3v2Version, TextInformationFrame};
use lofty::tag::TagExt;

use super::*;
use crate::copertina::prove::{apic, flac_finto, id3, immagine_finta, mp3_finto, opus_finto};
use crate::documenti::prove::{OPF, epub_finto, pagine, pdf_con, pdf_finto};
use crate::prova::Prova;
use crate::sicuro::annulla_registro;

fn audio(p: &Prova, nome: &str) -> PathBuf {
    let f = p.d.join(nome);
    if nome.ends_with(".flac") { flac_finto(&f) } else { mp3_finto(&f) }
}

fn campi(c: &[(&str, &str)]) -> Vec<(String, String)> {
    c.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

/// `tag.piano_campi(files, valori, immagine)[0]` di Python.
fn piano_di(files: &[PathBuf], c: &[(&str, &str)], immagine: &str) -> Vec<Modifica> {
    piano_campi(files, &campi(c), immagine).unwrap().0
}

fn fai(files: &[PathBuf], c: &[(&str, &str)], immagine: &str) -> (usize, Vec<String>, Option<PathBuf>) {
    applica(&piano_di(files, c, immagine), None, None).unwrap()
}

fn campo(p: &Path, k: &str) -> String {
    leggi(p).unwrap()[k].clone()
}

fn annullato(reg: &Path) -> bool {
    let d: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(reg).unwrap()).unwrap();
    d["annullato"].as_bool().unwrap()
}

fn temporanei(p: &Prova) -> Vec<String> {
    p.nomi(None).into_iter().filter(|n| n.starts_with(".orgtmp_")).collect()
}

fn salva_id3(f: &Path, tag: &Id3v2Tag, v23: bool) {
    tag.save_to_path(f, WriteOptions::default().use_id3v23(v23)).unwrap();
}

fn testo_id3(codice: &'static str, valore: &str) -> Frame<'static> {
    Frame::Text(TextInformationFrame::new(
        FrameId::Valid(Cow::Borrowed(codice)),
        TextEncoding::UTF16,
        valore.to_string(),
    ))
}

// --- TestTag -------------------------------------------------------------------------------------

#[test]
fn test_scrive_legge_e_annulla_mp3_e_flac() {
    let p = Prova::nuova();
    for nome in ["a.mp3", "b.flac", "c.opus"] {
        let f = if nome.ends_with(".opus") { opus_finto(&p.d.join(nome)) } else { audio(&p, nome) };
        let (piano, prob) = piano_campi(
            std::slice::from_ref(&f),
            &campi(&[
                ("title", "Canzone"),
                ("artist", "Io"),
                ("tracknumber", "03"),
                ("date", "2021-05-03"),
                ("comment", "ciao"),
            ]),
            "",
        )
        .unwrap();
        assert!(prob.is_empty(), "{nome}: {prob:?}");
        let (n, err, reg) = applica(&piano, None, None).unwrap();
        assert_eq!((n, err), (1, vec![]), "{nome}");
        let t = leggi(&f).unwrap();
        assert_eq!(
            (
                t["title"].as_str(),
                t["artist"].as_str(),
                t["tracknumber"].as_str(),
                t["date"].as_str(),
                t["comment"].as_str()
            ),
            ("Canzone", "Io", "3", "2021-05-03", "ciao"),
            "{nome}"
        );
        assert_eq!(campo(&f, "album"), "", "{nome}");
        let reg = reg.unwrap();
        assert_eq!(annulla_registro(&reg).unwrap(), (1, vec![]), "{nome}");
        assert_eq!(campo(&f, "title"), "", "{nome}");
        assert!(annullato(&reg), "{nome}");
    }
}

#[test]
fn test_cancella_con_vuoto_e_non_tocca_il_resto() {
    let p = Prova::nuova();
    let f = audio(&p, "a.mp3");
    fai(std::slice::from_ref(&f), &[("title", "T"), ("album", "A")], "");
    let piano = piano_di(std::slice::from_ref(&f), &[("album", VUOTO)], "");
    assert_eq!(piano[0].cambi, vec![("album".to_string(), None)]);
    applica(&piano, None, None).unwrap();
    assert_eq!((campo(&f, "title"), campo(&f, "album")), ("T".to_string(), String::new()));
}

#[test]
fn test_nessun_cambio_nessun_piano() {
    let p = Prova::nuova();
    let f = audio(&p, "a.mp3");
    fai(std::slice::from_ref(&f), &[("title", "T")], "");
    let (piano, prob) = piano_campi(std::slice::from_ref(&f), &campi(&[("title", "T")]), "").unwrap();
    assert!(piano.is_empty() && prob.is_empty());
}

#[test]
fn test_valori_non_validi_rifiutati_prima_di_toccare() {
    let p = Prova::nuova();
    let f = audio(&p, "a.mp3");
    let lungo = "x".repeat(501);
    for (k, v) in [("tracknumber", "tre"), ("date", "ieri"), ("date", "2021-13-01"), ("title", lungo.as_str())] {
        assert!(piano_campi(std::slice::from_ref(&f), &campi(&[(k, v)]), "").is_err(), "{k}={v}");
    }
    assert!(piano_campi(std::slice::from_ref(&f), &campi(&[]), "").is_err());
    assert_eq!(campo(&f, "title"), "");
}

#[test]
fn test_testo_pulito_da_a_capo_e_bidi() {
    let sporco = format!("ab\ncd{}ef", '\u{202e}');
    assert_eq!(pulisci("title", &sporco).unwrap().as_deref(), Some("abcdef"));
    let buono = format!("Ciao{}mondo {}{}{}", '\u{a0}', '\u{1f468}', '\u{200d}', '\u{1f469}');
    assert_eq!(pulisci("title", &buono).unwrap(), Some(buono.clone()));
    assert_eq!(pulisci("date", "2021.5.3").unwrap().as_deref(), Some("2021-05-03"));
    assert_eq!(pulisci("tracknumber", "03/12").unwrap().as_deref(), Some("03/12"));
    assert_eq!(pulisci("title", VUOTO).unwrap(), None);
}

#[test]
fn test_da_nome_file() {
    let p = Prova::nuova();
    let a = audio(&p, "Queen - Radio Ga Ga.mp3");
    let b = audio(&p, "senza trattino.mp3");
    let (piano, prob) = piano_da_nome(&[a.clone(), b], "{artist} - {title}").unwrap();
    assert_eq!(
        piano[0].cambi,
        vec![("artist".to_string(), Some("Queen".to_string())), ("title".to_string(), Some("Radio Ga Ga".to_string()))]
    );
    assert_eq!(prob.len(), 1);
    assert!(prob[0].1.contains("modello"), "{prob:?}");
    for cattivo in ["niente campi", "{artist} {artist}", "{nome}"] {
        assert!(piano_da_nome(std::slice::from_ref(&a), cattivo).is_err(), "{cattivo}");
    }
}

#[test]
fn test_numera_per_cartella_in_ordine_naturale() {
    let p = Prova::nuova();
    let mut f: Vec<PathBuf> = ["t10.mp3", "t2.mp3", "t1.mp3"].iter().map(|n| audio(&p, n)).collect();
    std::fs::create_dir(p.d.join("altra")).unwrap();
    f.push(mp3_finto(&p.d.join("altra").join("x.mp3")));
    let (piano, _) = piano_numera(&f, 1, true).unwrap();
    let mut num: Vec<(String, String)> = piano.iter().map(|m| (nome(&m.file), m.cambi[0].1.clone().unwrap())).collect();
    num.sort();
    let atteso = [("t1.mp3", "1/3"), ("t10.mp3", "3/3"), ("t2.mp3", "2/3"), ("x.mp3", "1/1")];
    assert_eq!(num, atteso.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect::<Vec<_>>());
    assert!(piano_numera(&f, 10_000, false).is_err());
    assert!(piano_numera(&f, 9998, false).is_err()); // 10000 non entra
}

#[test]
fn test_file_cambiato_dopo_anteprima_saltato() {
    let p = Prova::nuova();
    let f = audio(&p, "a.mp3");
    let piano = piano_di(std::slice::from_ref(&f), &[("title", "Nuovo")], "");
    fai(std::slice::from_ref(&f), &[("title", "Altro")], ""); // qualcuno lo cambia
    let (n, err, _) = applica(&piano, None, None).unwrap();
    assert_eq!(n, 0);
    assert!(err[0].contains("cambiato dopo l'anteprima"), "{err:?}");
    assert_eq!(campo(&f, "title"), "Altro");
}

#[test]
fn test_annulla_non_tocca_file_cambiato_dopo() {
    let p = Prova::nuova();
    let f = audio(&p, "a.mp3");
    let (_, _, reg) = fai(std::slice::from_ref(&f), &[("title", "Uno")], "");
    fai(std::slice::from_ref(&f), &[("title", "Due")], "");
    let reg = reg.unwrap();
    let (n, prob) = annulla_registro(&reg).unwrap();
    assert_eq!(n, 0);
    assert!(prob[0].contains("cambiati dopo"), "{prob:?}");
    assert_eq!(campo(&f, "title"), "Due");
    assert!(!annullato(&reg));
}

#[test]
fn test_verifica_fallita_rimette_i_valori() {
    let p = Prova::nuova();
    let f = audio(&p, "a.mp3");
    fai(std::slice::from_ref(&f), &[("title", "Prima")], "");
    let piano = piano_di(std::slice::from_ref(&f), &[("title", "Dopo")], "");
    p.innesta("tag.uguali", false);
    let (n, err, reg) = applica(&piano, None, None).unwrap();
    assert_eq!(n, 0);
    assert!(err[0].contains("verifica"), "{err:?}");
    assert!(reg.is_none());
    assert_eq!(campo(&f, "title"), "Prima");
    assert!(temporanei(&p).is_empty());
}

#[test]
fn test_file_rotto_e_formato_sconosciuto_sono_problemi_non_crash() {
    let p = Prova::nuova();
    let rotto = p.file("rotto.mp3", "non e' audio");
    let wav = p.file("a.wav", "RIFF");
    let (piano, prob) = piano_campi(&[rotto, wav], &campi(&[("title", "x")]), "").unwrap();
    assert!(piano.is_empty());
    assert_eq!(prob.len(), 2);
}

#[test]
fn test_elenco_solo_audio() {
    let p = Prova::nuova();
    audio(&p, "a.mp3");
    p.file("b.txt", "x");
    p.file(".nascosto.mp3", "x");
    pdf_finto(&p.d.join("c.pdf"), &[]);
    let nomi: Vec<String> = elenco(&p.d, true).iter().map(|f| nome(f)).collect();
    assert_eq!(nomi, ["a.mp3", "c.pdf"]);
}

#[test]
fn test_descrizione_dell_anteprima() {
    let p = Prova::nuova();
    let f = audio(&p, "a.mp3");
    fai(std::slice::from_ref(&f), &[("title", "Vecchio")], "");
    let piano = piano_di(std::slice::from_ref(&f), &[("title", "Nuovo"), ("album", "A")], "");
    assert_eq!(piano[0].descrizione(), "Titolo: Vecchio -> Nuovo; Album: - -> A");
}

// --- TestCopertina -------------------------------------------------------------------------------

#[test]
fn test_mette_cambia_toglie_e_annulla() {
    let p = Prova::nuova();
    let rosso = immagine_finta(&p.d.join("r.png"), [255, 0, 0], image::ImageFormat::Png);
    let blu = immagine_finta(&p.d.join("b.jpg"), [0, 0, 255], image::ImageFormat::Jpeg);
    let (rosso, blu) = (testo(&rosso), testo(&blu));
    for nome in ["a.mp3", "b.flac"] {
        let f = audio(&p, nome);
        let uno = std::slice::from_ref(&f);
        let (n, err, _) = fai(uno, &[("title", "T")], &rosso);
        assert_eq!((n, err), (1, vec![]), "{nome}");
        let primo = copertina::leggi(&f).unwrap();
        assert_eq!(primo[0].0, "image/png", "{nome}");
        let (_, _, reg) = fai(uno, &[], &blu);
        assert_eq!(copertina::leggi(&f).unwrap()[0].0, "image/jpeg", "{nome}");
        assert_eq!(annulla_registro(&reg.unwrap()).unwrap(), (1, vec![]), "{nome}");
        assert_eq!(copertina::leggi(&f).unwrap(), primo, "{nome}");
        fai(uno, &[], VUOTO);
        assert!(copertina::leggi(&f).unwrap().is_empty(), "{nome}");
        assert_eq!(campo(&f, "title"), "T", "{nome}");
    }
}

#[test]
fn test_stessa_copertina_nessun_piano() {
    let p = Prova::nuova();
    let f = audio(&p, "a.mp3");
    let img = testo(&immagine_finta(&p.d.join("r.png"), [255, 0, 0], image::ImageFormat::Png));
    fai(std::slice::from_ref(&f), &[], &img);
    let (piano, prob) = piano_campi(std::slice::from_ref(&f), &campi(&[]), &img).unwrap();
    assert!(piano.is_empty() && prob.is_empty());
}

#[test]
fn test_immagine_non_valida_rifiutata() {
    let p = Prova::nuova();
    let f = audio(&p, "a.mp3");
    let finta = p.file("finta.png", "non e' un'immagine");
    let gif = immagine_finta(&p.d.join("g.gif"), [255, 0, 0], image::ImageFormat::Gif);
    for cattiva in [finta, gif, p.d.join("manca.jpg")] {
        assert!(piano_campi(std::slice::from_ref(&f), &campi(&[]), &testo(&cattiva)).is_err(), "{cattiva:?}");
    }
}

#[test]
fn test_altre_immagini_restano() {
    use lofty::id3::v2::AttachedPictureFrame;
    use lofty::picture::{MimeType, Picture, PictureType};
    let p = Prova::nuova();
    let f = audio(&p, "a.mp3");
    let mut tag = Id3v2Tag::default();
    let retro = Picture::unchecked(b"retro".to_vec()).pic_type(PictureType::CoverBack).mime_type(MimeType::Png).build();
    tag.insert(Frame::Picture(AttachedPictureFrame::new(TextEncoding::UTF8, retro)));
    salva_id3(&f, &tag, false);
    let img = testo(&immagine_finta(&p.d.join("r.png"), [255, 0, 0], image::ImageFormat::Png));
    fai(std::slice::from_ref(&f), &[], &img);
    assert_eq!(apic(&id3(&f)), 2);
    assert_eq!(copertina::leggi(&f).unwrap().len(), 1);
}

#[test]
fn test_scrittura_fallita_a_meta_originale_intatto() {
    let p = Prova::nuova();
    let f = audio(&p, "a.mp3");
    let img = testo(&immagine_finta(&p.d.join("r.png"), [255, 0, 0], image::ImageFormat::Png));
    let prima = std::fs::read(&f).unwrap();
    let piano = piano_di(std::slice::from_ref(&f), &[("title", "Nuovo")], &img);
    p.innesta("tag.scrivi_copertina", ScriviFinta::from("disco pieno"));
    let (n, err, reg) = applica(&piano, None, None).unwrap();
    assert_eq!((n, reg, std::fs::read(&f).unwrap() == prima), (0, None, true));
    assert!(err[0].contains("disco pieno"), "{err:?}");
    assert!(temporanei(&p).is_empty());
}

#[test]
fn test_annulla_rimette_i_valori_multipli() {
    let p = Prova::nuova();
    let f = audio(&p, "a.mp3");
    let mut tag = Id3v2Tag::default();
    tag.insert(testo_id3("TPE1", "Uno\0Due"));
    salva_id3(&f, &tag, false);
    assert_eq!(campo(&f, "artist"), "Uno; Due");
    let (_, _, reg) = fai(std::slice::from_ref(&f), &[("artist", "Tre")], "");
    assert_eq!(annulla_registro(&reg.unwrap()).unwrap(), (1, vec![]));
    let artisti: Vec<String> =
        id3(&f).get_texts(&FrameId::Valid(Cow::Borrowed("TPE1"))).unwrap().map(str::to_string).collect();
    assert_eq!(artisti, ["Uno", "Due"]);
}

#[test]
fn test_id3_v23_resta_v23_anche_dopo_annulla() {
    let p = Prova::nuova();
    let f = audio(&p, "a.mp3");
    let mut tag = Id3v2Tag::default();
    tag.insert(testo_id3("TIT2", "Vecchio"));
    salva_id3(&f, &tag, true);
    assert_eq!(id3(&f).original_version(), Id3v2Version::V3);
    let (_, _, reg) = fai(std::slice::from_ref(&f), &[("title", "Nuovo"), ("date", "2020")], "");
    assert_eq!((id3(&f).original_version(), campo(&f, "title")), (Id3v2Version::V3, "Nuovo".to_string()));
    assert_eq!(campo(&f, "date"), "2020");
    assert_eq!(annulla_registro(&reg.unwrap()).unwrap(), (1, vec![]));
    assert_eq!((id3(&f).original_version(), campo(&f, "title")), (Id3v2Version::V3, "Vecchio".to_string()));
    assert_eq!(campo(&f, "date"), "");
}

#[test]
fn test_flac_scritto_tiene_la_copertina() {
    let p = Prova::nuova();
    let f = audio(&p, "a.flac");
    let img = testo(&immagine_finta(&p.d.join("r.png"), [255, 0, 0], image::ImageFormat::Png));
    fai(std::slice::from_ref(&f), &[], &img);
    let (_, _, reg) = fai(std::slice::from_ref(&f), &[("title", "T"), ("genre", "Jazz")], "");
    assert_eq!(copertina::leggi(&f).unwrap().len(), 1);
    assert_eq!(annulla_registro(&reg.unwrap()).unwrap(), (1, vec![]));
    assert_eq!(copertina::leggi(&f).unwrap().len(), 1);
    assert_eq!(campo(&f, "genre"), "");
}

// --- TestDocumenti -------------------------------------------------------------------------------

#[test]
fn test_pdf_scrive_e_annulla_byte_per_byte() {
    let p = Prova::nuova();
    let f = pdf_finto(&p.d.join("d.pdf"), &[("/Title", "Vecchio"), ("/Producer", "prova")]);
    let originale = std::fs::read(&f).unwrap();
    let (piano, prob) =
        piano_campi(std::slice::from_ref(&f), &campi(&[("title", "Nuovo"), ("artist", "Io"), ("genre", "a, b")]), "")
            .unwrap();
    assert!(prob.is_empty(), "{prob:?}");
    let (n, err, reg) = applica(&piano, None, None).unwrap();
    assert_eq!((n, err), (1, vec![]));
    assert_eq!(pagine(&f), 2);
    assert_eq!((campo(&f, "title"), campo(&f, "artist")), ("Nuovo".to_string(), "Io".to_string()));
    assert_eq!(annulla_registro(&reg.unwrap()).unwrap(), (1, vec![]));
    assert_eq!(std::fs::read(&f).unwrap(), originale);
    assert!(temporanei(&p).is_empty());
}

#[test]
fn test_epub_scrive_e_conserva_il_resto() {
    let p = Prova::nuova();
    let f = epub_finto(&p.d.join("l.epub"), OPF, &[]);
    let (piano, prob) =
        piano_campi(std::slice::from_ref(&f), &campi(&[("title", "Nuovo & <bello>"), ("genre", "giallo")]), "")
            .unwrap();
    let (n, err, _) = applica(&piano, None, None).unwrap();
    assert_eq!((n, err, prob), (1, vec![], vec![]));
    let t = leggi(&f).unwrap();
    assert_eq!((t["title"].as_str(), t["genre"].as_str(), t["artist"].as_str()), ("Nuovo & <bello>", "giallo", "Uno"));
    let mut z = zip::ZipArchive::new(std::fs::File::open(&f).unwrap()).unwrap();
    assert_eq!(z.by_index(0).unwrap().name().unwrap(), "mimetype");
    assert_eq!(z.by_name("mimetype").unwrap().compression(), zip::CompressionMethod::Stored);
    let mut testo_html = String::new();
    std::io::Read::read_to_string(&mut z.by_name("testo.html").unwrap(), &mut testo_html).unwrap();
    assert_eq!(testo_html, "<p>ciao</p>");
    let mut opf = String::new();
    std::io::Read::read_to_string(&mut z.by_name("c.opf").unwrap(), &mut opf).unwrap();
    assert!(opf.contains(r#"opf:role="aut""#), "{opf}");
}

#[test]
fn test_campi_non_previsti_e_file_rifiutati() {
    let p = Prova::nuova();
    let f = pdf_finto(&p.d.join("d.pdf"), &[]);
    let uno = std::slice::from_ref(&f);
    let (piano, prob) = piano_campi(uno, &campi(&[("album", "x")]), "").unwrap();
    assert!(piano.is_empty());
    assert!(prob[0].1.contains("non previsto"), "{prob:?}");
    let (piano, prob) = piano_numera(uno, 1, false).unwrap();
    assert_eq!((piano.len(), prob.len()), (0, 1));
    let dopo_prologo = OPF.split_once("?>").unwrap().1;
    let cattivo = epub_finto(&p.d.join("x.epub"), &format!("<!DOCTYPE p [<!ENTITY a \"b\">]>{dopo_prologo}"), &[]);
    let (_, prob) = piano_campi(&[cattivo], &campi(&[("title", "x")]), "").unwrap();
    assert!(prob[0].1.contains("non ammesso"), "{prob:?}");
    let img = testo(&immagine_finta(&p.d.join("r.png"), [255, 0, 0], image::ImageFormat::Png));
    let (_, prob) = piano_campi(uno, &campi(&[]), &img).unwrap();
    assert!(prob[0].1.contains("non prevista"), "{prob:?}");
}

#[test]
fn test_pdf_cifrato_e_epub_firmato_non_toccati() {
    let p = Prova::nuova();
    let c = pdf_con(&p.d.join("c.pdf"), &[], None, false, true);
    let prima_c = std::fs::read(&c).unwrap();
    let esito = piano_campi(std::slice::from_ref(&c), &campi(&[("title", "x")]), "").unwrap();
    // cifrato: o non si legge (problema) o non si scrive (errore), ma non si tocca mai
    if let Some(piano) = (!esito.0.is_empty()).then_some(esito.0) {
        let (n, _, _) = applica(&piano, None, None).unwrap();
        assert_eq!(n, 0);
    } else {
        assert_eq!(esito.1.len(), 1);
    }
    assert_eq!(std::fs::read(&c).unwrap(), prima_c);
    let e = epub_finto(&p.d.join("f.epub"), OPF, &[("META-INF/signatures.xml", "<s/>")]);
    let prima = std::fs::read(&e).unwrap();
    let (n, err, _) = fai(std::slice::from_ref(&e), &[("title", "x")], "");
    assert_eq!((n, std::fs::read(&e).unwrap() == prima), (0, true));
    assert!(err[0].contains("firmato"), "{err:?}");
}

#[test]
fn test_scambio_fallito_originale_intatto_e_niente_temporanei() {
    let p = Prova::nuova();
    let f = pdf_finto(&p.d.join("d.pdf"), &[("/Title", "Vecchio")]);
    let prima = std::fs::read(&f).unwrap();
    let piano = piano_di(std::slice::from_ref(&f), &[("title", "Nuovo")], "");
    p.innesta("tag.sostituisci", String::from("in uso"));
    let (n, err, reg) = applica(&piano, None, None).unwrap();
    assert_eq!((n, reg, std::fs::read(&f).unwrap() == prima), (0, None, true));
    assert!(err[0].contains("in uso"), "{err:?}");
    assert!(temporanei(&p).is_empty());
}

#[test]
fn test_annulla_documento_cambiato_dopo_non_tocca() {
    let p = Prova::nuova();
    let f = pdf_finto(&p.d.join("d.pdf"), &[]);
    let (_, _, reg) = fai(std::slice::from_ref(&f), &[("title", "Uno")], "");
    fai(std::slice::from_ref(&f), &[("title", "Due")], "");
    let (n, prob) = annulla_registro(&reg.unwrap()).unwrap();
    assert_eq!((n, campo(&f, "title")), (0, "Due".to_string()));
    assert!(prob[0].contains("cambiato"), "{prob:?}");
}

#[test]
fn test_annulla_rimette_file_identico_anche_senza_titolo() {
    let p = Prova::nuova();
    let senza = OPF
        .replace("<dc:title>Vecchio</dc:title>", "")
        .replace("</metadata>", "<dc:subject>a</dc:subject><dc:subject>b</dc:subject></metadata>");
    let f = epub_finto(&p.d.join("s.epub"), &senza, &[]);
    let prima = std::fs::read(&f).unwrap();
    let (n, err, reg) = fai(std::slice::from_ref(&f), &[("title", "Nuovo"), ("genre", "c")], "");
    assert_eq!((n, err), (1, vec![]));
    assert_eq!(annulla_registro(&reg.unwrap()).unwrap(), (1, vec![]));
    assert_eq!(std::fs::read(&f).unwrap(), prima);
}

#[test]
fn test_registro_rovinato_non_tocca_niente() {
    let p = Prova::nuova();
    let f = pdf_finto(&p.d.join("d.pdf"), &[]);
    let (_, _, reg) = fai(std::slice::from_ref(&f), &[("title", "Uno")], "");
    let reg = reg.unwrap();
    let testo_reg = std::fs::read_to_string(&reg).unwrap();
    let mut d: serde_json::Value = serde_json::from_str(&testo_reg).unwrap();
    d["tag"][0]["originale"] = serde_json::json!("../../fuori");
    std::fs::write(&reg, serde_json::to_string(&d).unwrap()).unwrap();
    let (n, prob) = annulla_registro(&reg).unwrap();
    assert_eq!(n, 0);
    assert!(prob[0].contains("registro non valido"), "{prob:?}");
    assert_eq!(campo(&f, "title"), "Uno");
}

// file solo cloud: fuori dall'elenco e non letti (leggerne i tag lo scaricherebbe), contati
#[test]
fn solo_cloud_non_si_legge_e_si_conta() {
    let p = Prova::nuova();
    let nube = audio(&p, "nube.mp3");
    let qui = audio(&p, "qui.mp3");
    p.innesta("nuvola.solo_cloud", vec![nube.clone()]);
    crate::nuvola::azzera_saltati();
    assert_eq!(elenco(&p.d, true), vec![qui.clone()]);
    assert_eq!(crate::nuvola::saltati(), 1);
    assert!(leggi(&nube).is_err());
    assert!(leggi(&qui).is_ok());
    p.innesta("nuvola.saltare", false);
    assert_eq!(elenco(&p.d, true).len(), 2);
    assert!(leggi(&nube).is_ok());
}
