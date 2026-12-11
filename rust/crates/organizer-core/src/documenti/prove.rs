// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Collaudi di `documenti`: PDF ed EPUB minimi costruiti qui, niente rete.
//! I collaudi Python di questi moduli passano da `tag` (piano, applica, annulla): qui si porta la
//! parte che tocca `documenti` (prepara, leggi); scambio e annullamento sono collaudi di `tag`.

use std::io::Write;
use std::path::{Path, PathBuf};

use lopdf::{Document, Object, Stream, dictionary};

use super::*;
use crate::prova::Prova;

fn v(coppie: &[(&str, Option<&str>)]) -> Vec<(String, Option<String>)> {
    coppie.iter().map(|(k, v)| (k.to_string(), v.map(str::to_string))).collect()
}

fn messaggio<T: std::fmt::Debug>(e: Esito<T>) -> String {
    match e {
        Err(e) => e.to_string(),
        Ok(x) => panic!("doveva fallire: {x:?}"),
    }
}

/// Un PDF di due pagine vuote, con i metadati dati (`pdf_finto` di Python). `extra` aggiunge voci
/// al catalogo; `cifrato` mette un dizionario /Encrypt finto nel trailer.
pub(crate) fn pdf_con(p: &Path, meta: &[(&str, &str)], xmp: Option<&[u8]>, perms: bool, cifrato: bool) -> PathBuf {
    let mut doc = Document::with_version("1.5");
    let pagine = doc.new_object_id();
    let mut figli: Vec<Object> = Vec::new();
    for _ in 0..2 {
        let pagina = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pagine,
            "MediaBox" => vec![0.into(), 0.into(), 72.into(), 72.into()],
        });
        figli.push(pagina.into());
    }
    doc.objects.insert(pagine, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => figli, "Count" => 2 }));
    let mut catalogo = dictionary! { "Type" => "Catalog", "Pages" => pagine };
    if let Some(x) = xmp {
        let mut s = Stream::new(dictionary! { "Type" => "Metadata", "Subtype" => "XML" }, x.to_vec());
        s.allows_compression = false;
        catalogo.set("Metadata", doc.add_object(s));
    }
    if perms {
        catalogo.set("Perms", dictionary! { "DocMDP" => Object::Null });
    }
    let radice = doc.add_object(catalogo);
    doc.trailer.set("Root", radice);
    if !meta.is_empty() {
        let mut info = lopdf::Dictionary::new();
        for (k, val) in meta {
            info.set(k.trim_start_matches('/'), lopdf::text_string(val));
        }
        let id = doc.add_object(info);
        doc.trailer.set("Info", id);
    }
    if cifrato {
        let enc = doc.add_object(dictionary! {
            "Filter" => "Standard", "V" => 2, "R" => 3, "Length" => 128, "P" => -4,
            "O" => Object::string_literal(vec![7u8; 32]), "U" => Object::string_literal(vec![9u8; 32]),
        });
        doc.trailer.set("Encrypt", enc);
        doc.trailer.set("ID", vec![Object::string_literal(vec![1u8; 16]), Object::string_literal(vec![1u8; 16])]);
    }
    let mut dati = Vec::new();
    doc.save_to(&mut dati).unwrap();
    std::fs::write(p, dati).unwrap();
    p.to_path_buf()
}

pub(crate) fn pdf_finto(p: &Path, meta: &[(&str, &str)]) -> PathBuf {
    pdf_con(p, meta, None, false, false)
}

pub(crate) fn pagine(p: &Path) -> usize {
    Document::load(p).unwrap().get_pages().len()
}

pub(crate) const OPF: &str = concat!(
    r#"<?xml version="1.0" encoding="utf-8"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0">"#,
    r#"<metadata xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:opf="http://www.idpf.org/2007/opf">"#,
    r#"<dc:title>Vecchio</dc:title><dc:creator opf:role="aut">Uno</dc:creator></metadata></package>"#
);

/// Un EPUB minimo (`epub_finto` di Python), voci non compresse come `zipfile` per difetto.
pub(crate) fn epub_finto(p: &Path, opf: &str, extra: &[(&str, &str)]) -> PathBuf {
    let f = std::fs::File::create(p).unwrap();
    let mut z = zip::ZipWriter::new(f);
    let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let mut voci: Vec<(&str, &str)> = vec![
        ("mimetype", "application/epub+zip"),
        (
            "META-INF/container.xml",
            concat!(
                r#"<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container">"#,
                r#"<rootfiles><rootfile full-path="c.opf"/></rootfiles></container>"#
            ),
        ),
        ("c.opf", opf),
        ("testo.html", "<p>ciao</p>"),
    ];
    voci.extend_from_slice(extra);
    for (nome, dati) in voci {
        z.start_file(nome, o).unwrap();
        z.write_all(dati.as_bytes()).unwrap();
    }
    z.finish().unwrap();
    p.to_path_buf()
}

fn voce_zip(p: &Path, nome: &str) -> Vec<u8> {
    let mut z = zip::ZipArchive::new(std::fs::File::open(p).unwrap()).unwrap();
    let mut out = Vec::new();
    std::io::Read::read_to_end(&mut z.by_name(nome).unwrap(), &mut out).unwrap();
    out
}

// tests/test_tag.py::TestDocumenti
#[test]
fn test_pdf_scrive_e_annulla_byte_per_byte() {
    let p = Prova::nuova();
    let f = pdf_finto(&p.d.join("d.pdf"), &[("/Title", "Vecchio"), ("/Producer", "prova")]);
    let originale = std::fs::read(&f).unwrap();
    let tmp = p.d.join(".orgtmp_1.pdf");
    prepara(&f, &tmp, &v(&[("title", Some("Nuovo")), ("artist", Some("Io")), ("genre", Some("a, b"))])).unwrap();
    assert_eq!(pagine(&tmp), 2);
    let letti = leggi(&tmp).unwrap();
    assert_eq!((letti["title"].as_str(), letti["artist"].as_str()), ("Nuovo", "Io"));
    assert_eq!(letti["genre"], "a, b");
    // l'originale non si tocca mai (la copia e l'annullamento sono di `tag`)
    assert_eq!(std::fs::read(&f).unwrap(), originale);
    assert_eq!(leggi(&f).unwrap()["title"], "Vecchio");
    // le altre voci del dizionario Info restano
    let doc = Document::load(&tmp).unwrap();
    let info = doc.trailer.get(b"Info").unwrap().as_reference().unwrap();
    let info = doc.get_dictionary(info).unwrap();
    assert_eq!(info.get(b"Producer").unwrap().as_str().unwrap(), b"prova");
}

// tests/test_tag.py::TestDocumenti
#[test]
fn test_epub_scrive_e_conserva_il_resto() {
    let p = Prova::nuova();
    let f = epub_finto(&p.d.join("l.epub"), OPF, &[]);
    let tmp = p.d.join(".orgtmp_2.epub");
    prepara(&f, &tmp, &v(&[("title", Some("Nuovo & <bello>")), ("genre", Some("giallo"))])).unwrap();
    let t = leggi(&tmp).unwrap();
    assert_eq!((t["title"].as_str(), t["genre"].as_str(), t["artist"].as_str()), ("Nuovo & <bello>", "giallo", "Uno"));
    let mut z = zip::ZipArchive::new(std::fs::File::open(&tmp).unwrap()).unwrap();
    assert_eq!(z.by_index(0).unwrap().name().unwrap(), "mimetype");
    assert_eq!(z.by_name("mimetype").unwrap().compression(), zip::CompressionMethod::Stored);
    drop(z);
    assert_eq!(voce_zip(&tmp, "testo.html"), b"<p>ciao</p>");
    let opf = String::from_utf8(voce_zip(&tmp, "c.opf")).unwrap();
    assert!(opf.contains(r#"opf:role="aut""#), "{opf}");
    assert!(opf.contains("Nuovo &amp; &lt;bello&gt;"), "{opf}");
}

// tests/test_tag.py::TestDocumenti
#[test]
fn test_campi_non_previsti_e_file_rifiutati() {
    let p = Prova::nuova();
    let f = pdf_finto(&p.d.join("d.pdf"), &[]);
    let tmp = p.d.join(".orgtmp_3.pdf");
    let m = messaggio(prepara(&f, &tmp, &v(&[("album", Some("x"))])));
    assert!(m.contains("non previsto"), "{m}");
    assert_eq!(m, "campo non previsto per .pdf");
    // "date" c'e' solo negli EPUB
    assert!(messaggio(prepara(&f, &tmp, &v(&[("date", Some("2020"))]))).contains("non previsto"));
    assert!(!tmp.exists());
    let opf = OPF.split_once("?>").unwrap().1;
    let cattivo = epub_finto(&p.d.join("x.epub"), &format!(r#"<!DOCTYPE p [<!ENTITY a "b">]>{opf}"#), &[]);
    assert!(messaggio(leggi(&cattivo)).contains("non ammesso"));
    let m = messaggio(prepara(&cattivo, &p.d.join(".orgtmp_4.epub"), &v(&[("title", Some("x"))])));
    assert!(m.contains("non ammesso"), "{m}");
}

// tests/test_tag.py::TestDocumenti
#[test]
fn test_pdf_cifrato_e_epub_firmato_non_toccati() {
    let p = Prova::nuova();
    let c = pdf_con(&p.d.join("c.pdf"), &[("/Title", "x")], None, false, true);
    assert!(messaggio(leggi(&c)).contains("protetto"));
    let tmp = p.d.join(".orgtmp_5.pdf");
    assert!(messaggio(prepara(&c, &tmp, &v(&[("title", Some("x"))]))).contains("protetto"));
    assert!(!tmp.exists());
    let e = epub_finto(&p.d.join("f.epub"), OPF, &[("META-INF/signatures.xml", "<s/>")]);
    let prima = std::fs::read(&e).unwrap();
    let tmp = p.d.join(".orgtmp_6.epub");
    let m = messaggio(prepara(&e, &tmp, &v(&[("title", Some("x"))])));
    assert!(m.contains("firmato"), "{m}");
    assert_eq!(std::fs::read(&e).unwrap(), prima);
    assert!(!tmp.exists());
}

// tests/test_tag.py::TestDocumenti
#[test]
fn test_annulla_rimette_file_identico_anche_senza_titolo() {
    let p = Prova::nuova();
    let senza = OPF
        .replace("<dc:title>Vecchio</dc:title>", "")
        .replace("</metadata>", "<dc:subject>a</dc:subject><dc:subject>b</dc:subject></metadata>");
    let f = epub_finto(&p.d.join("s.epub"), &senza, &[]);
    assert_eq!((leggi(&f).unwrap()["title"].as_str(), leggi(&f).unwrap()["genre"].as_str()), ("", "a; b"));
    let prima = std::fs::read(&f).unwrap();
    let tmp = p.d.join(".orgtmp_7.epub");
    prepara(&f, &tmp, &v(&[("title", Some("Nuovo")), ("genre", Some("c"))])).unwrap();
    let t = leggi(&tmp).unwrap();
    assert_eq!((t["title"].as_str(), t["genre"].as_str(), t["artist"].as_str()), ("Nuovo", "c", "Uno"));
    let opf = String::from_utf8(voce_zip(&tmp, "c.opf")).unwrap();
    assert!(
        opf.contains(r#"<dc:title xmlns:dc="http://purl.org/dc/elements/1.1/">Nuovo</dc:title></metadata>"#),
        "{opf}"
    );
    assert_eq!(std::fs::read(&f).unwrap(), prima);
}

// tests/test_debug_091.py
#[test]
fn test_pdf_xmp_aggiornato_con_il_dizionario_info() {
    let p = Prova::nuova();
    let xmp = concat!(
        r#"<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?><x:xmpmeta xmlns:x="adobe:ns:meta/">"#,
        r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" "#,
        r#"xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:pdf="http://ns.adobe.com/pdf/1.3/" "#,
        r#"pdf:Keywords="vecchie"><dc:title><rdf:Alt><rdf:li xml:lang="x-default">Vecchio</rdf:li></rdf:Alt>"#,
        r#"</dc:title><dc:creator><rdf:Seq><rdf:li>A</rdf:li><rdf:li>B</rdf:li></rdf:Seq></dc:creator>"#,
        r#"</rdf:Description></rdf:RDF></x:xmpmeta><?xpacket end="w"?>"#
    );
    let f = pdf_con(&p.d.join("x.pdf"), &[], Some(xmp.as_bytes()), false, false);
    let tmp = p.d.join("y.pdf");
    pdf::scrivi(&f, &tmp, &v(&[("title", Some("Nuovo")), ("artist", Some("Tizio")), ("genre", Some("nuove"))]))
        .unwrap();
    let doc = Document::load(&tmp).unwrap();
    let id = doc.catalog().unwrap().get(b"Metadata").unwrap().as_reference().unwrap();
    let dati = doc.get_object(id).unwrap().as_stream().unwrap().get_plain_content().unwrap();
    let (testo, a) = xml(&dati).unwrap();
    let rdf = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
    let titolo = a.cerca(Some(DC), "title")[0];
    let li: Vec<String> =
        a.cerca_sotto(titolo, Some(rdf), "li").iter().map(|&i| a.get(i).unwrap().testo_diretto.clone()).collect();
    assert_eq!(li, ["Nuovo"]);
    let lang = a.attributo(a.cerca_sotto(titolo, Some(rdf), "li")[0], Some(xml::NS_XML), "lang").unwrap();
    assert_eq!(lang.valore, "x-default");
    let autore = a.cerca(Some(DC), "creator")[0];
    let li: Vec<String> =
        a.cerca_sotto(autore, Some(rdf), "li").iter().map(|&i| a.get(i).unwrap().testo_diretto.clone()).collect();
    assert_eq!(li, ["Tizio"]);
    let desc = a.cerca(Some(rdf), "Description")[0];
    assert_eq!(a.attributo(desc, Some("http://ns.adobe.com/pdf/1.3/"), "Keywords").unwrap().valore, "nuove");
    // l'involucro <?xpacket?> resta, senza una dichiarazione <?xml?> in piu'
    assert!(testo.starts_with("<?xpacket begin="), "{testo}");
    assert!(testo.ends_with(r#"<?xpacket end="w"?>"#), "{testo}");
}

// --- collaudi nuovi (Rust) ---

#[test]
fn test_cancellare_un_campo_pdf_e_tenere_gli_altri() {
    let p = Prova::nuova();
    let f = pdf_finto(&p.d.join("d.pdf"), &[("/Title", "T"), ("/Author", "A")]);
    let tmp = p.d.join(".orgtmp_8.pdf");
    prepara(&f, &tmp, &v(&[("artist", None)])).unwrap();
    let t = leggi(&tmp).unwrap();
    assert_eq!((t["title"].as_str(), t["artist"].as_str()), ("T", ""));
    // tutti i campi via: niente dizionario Info
    let tmp2 = p.d.join(".orgtmp_9.pdf");
    prepara(&f, &tmp2, &v(&[("artist", None), ("title", None)])).unwrap();
    assert!(Document::load(&tmp2).unwrap().trailer.get(b"Info").is_err());
}

#[test]
fn test_pdf_testo_non_ascii_e_spazi() {
    let p = Prova::nuova();
    let f = pdf_finto(&p.d.join("d.pdf"), &[("/Title", "  con spazi  ")]);
    assert_eq!(leggi(&f).unwrap()["title"], "con spazi");
    let tmp = p.d.join(".orgtmp_a.pdf");
    prepara(&f, &tmp, &v(&[("title", Some("Città: 東京 \u{e9}"))])).unwrap();
    assert_eq!(leggi(&tmp).unwrap()["title"], "Città: 東京 \u{e9}");
    // spazi ai lati: la rilettura non torna, copia rifiutata e cancellata
    let tmp = p.d.join(".orgtmp_b.pdf");
    let m = messaggio(prepara(&f, &tmp, &v(&[("title", Some(" x "))])));
    assert!(m.contains("valori richiesti"), "{m}");
    assert!(!tmp.exists());
}

#[test]
fn test_pdf_firmato_rifiutato() {
    let p = Prova::nuova();
    let f = pdf_con(&p.d.join("s.pdf"), &[], None, true, false);
    assert_eq!(leggi(&f).unwrap()["title"], "");
    let tmp = p.d.join(".orgtmp_c.pdf");
    assert!(messaggio(prepara(&f, &tmp, &v(&[("title", Some("x"))]))).contains("firmato"));
    assert!(!tmp.exists());
}

#[test]
fn test_file_rotti_sono_errori_non_arresti() {
    let p = Prova::nuova();
    for (nome, dati) in
        [("r.pdf", &b"%PDF-1.4 rotto"[..]), ("v.pdf", b""), ("r.epub", b"PK\x03\x04 rotto"), ("v.epub", b"")]
    {
        let f = p.file_byte(nome, dati);
        assert!(leggi(&f).is_err(), "{nome}");
        let tmp = p.d.join(format!(".orgtmp_{nome}"));
        assert!(prepara(&f, &tmp, &v(&[("title", Some("x"))])).is_err(), "{nome}");
        assert!(!tmp.exists(), "{nome}");
    }
    assert_eq!(leggi(&p.d.join("manca.pdf")).unwrap_err().tipo_io(), Some(std::io::ErrorKind::NotFound));
}

#[test]
fn test_temporaneo_esistente_mai_sovrascritto() {
    let p = Prova::nuova();
    let f = pdf_finto(&p.d.join("d.pdf"), &[]);
    let e = epub_finto(&p.d.join("l.epub"), OPF, &[]);
    for (sorgente, nome) in [(&f, "occupato.pdf"), (&e, "occupato.epub")] {
        let tmp = p.file(nome, "mio");
        let err = prepara(sorgente, &tmp, &v(&[("title", Some("x"))])).unwrap_err();
        assert_eq!(err.tipo_io(), Some(std::io::ErrorKind::AlreadyExists));
        assert_eq!(std::fs::read_to_string(&tmp).unwrap(), "mio");
    }
}

#[test]
fn test_epub_rifiuti() {
    let p = Prova::nuova();
    let e = epub_finto(&p.d.join("l.epub"), OPF, &[]);
    let tmp = p.d.join(".orgtmp_d.epub");
    assert!(messaggio(prepara(&e, &tmp, &v(&[("title", None)]))).contains("deve avere un titolo"));
    assert!(!tmp.exists());
    // senza metadata, senza rootfile, OPF che manca
    let senza = epub_finto(&p.d.join("s.epub"), "<package/>", &[]);
    assert_eq!(messaggio(leggi(&senza)), "EPUB senza metadati");
    let f = p.d.join("i.epub");
    {
        let mut z = zip::ZipWriter::new(std::fs::File::create(&f).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        z.start_file("META-INF/container.xml", o).unwrap();
        z.write_all(b"<container><rootfiles/></container>").unwrap();
        z.finish().unwrap();
    }
    assert_eq!(messaggio(leggi(&f)), "EPUB senza indice");
    let f = p.d.join("m.epub");
    {
        let mut z = zip::ZipWriter::new(std::fs::File::create(&f).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        z.start_file("META-INF/container.xml", o).unwrap();
        z.write_all(br#"<container><rootfiles><rootfile full-path="x.opf"/></rootfiles></container>"#).unwrap();
        z.finish().unwrap();
    }
    assert_eq!(messaggio(leggi(&f)), "EPUB incompleto");
    // XML malformato e prefisso non dichiarato: errori, mai arresti
    let rotto = epub_finto(&p.d.join("r.epub"), "<package><metadata></package>", &[]);
    assert!(leggi(&rotto).is_err());
    let rotto = epub_finto(&p.d.join("q.epub"), "<package><metadata><x:a/></metadata></package>", &[]);
    assert!(leggi(&rotto).is_err());
}

#[test]
fn test_epub_metadati_troppo_grandi() {
    let p = Prova::nuova();
    let grande = format!("<package><metadata/>{}</package>", " ".repeat(TETTO_OPF as usize));
    let e = epub_finto(&p.d.join("g.epub"), &grande, &[]);
    assert_eq!(messaggio(leggi(&e)), "EPUB con metadati troppo grandi");
    assert!(matches!(xml(&vec![b' '; TETTO_OPF as usize + 1]), Err(Errore::Valore(_))));
    assert!(matches!(xml(b"<a>\0</a>"), Err(Errore::Valore(m)) if m == "EPUB con XML non ammesso"));
    assert!(matches!(xml(b"<!doctype a><a/>"), Err(Errore::Valore(m)) if m == "EPUB con XML non ammesso"));
}

#[test]
fn test_epub_metadata_vuoto_e_campi_nuovi() {
    let p = Prova::nuova();
    let opf = r#"<package xmlns="http://www.idpf.org/2007/opf"><metadata/></package>"#;
    let e = epub_finto(&p.d.join("v.epub"), opf, &[]);
    let tmp = p.d.join(".orgtmp_e.epub");
    prepara(&e, &tmp, &v(&[("title", Some("T")), ("date", Some("2020")), ("comment", Some("c"))])).unwrap();
    let t = leggi(&tmp).unwrap();
    assert_eq!((t["title"].as_str(), t["date"].as_str(), t["comment"].as_str()), ("T", "2020", "c"));
}

#[test]
fn test_xml_albero_e_tagli() {
    let testo = "<a xmlns:d=\"u\"><d:b x='1'>t&amp;<![CDATA[<c>]]></d:b><d:b/><e/></a>";
    let a = Albero::nuovo(testo).unwrap();
    let b = a.cerca(Some("u"), "b");
    assert_eq!(b.len(), 2);
    assert_eq!(a.get(b[0]).unwrap().testo_diretto, "t&<c>");
    assert_eq!(a.attributo(b[0], None, "x").unwrap().valore, "1");
    let mut m = Modifiche::nuove();
    m.contenuto(&a, b[1], "x<y");
    m.togli(&a, b[0]);
    m.in_fondo(&a, a.cerca(None, "e")[0], "<f/>");
    m.in_fondo(&a, a.cerca(None, "e")[0], "<g/>");
    let nuovo = m.applica(&a, testo).unwrap();
    assert_eq!(nuovo, "<a xmlns:d=\"u\"><d:b>x&lt;y</d:b><e><f/><g/></e></a>");
    Albero::nuovo(&nuovo).unwrap();
    // tagli dentro un pezzo tolto: scartati
    let mut m = Modifiche::nuove();
    m.togli(&a, 0);
    m.contenuto(&a, b[1], "z");
    assert_eq!(m.applica(&a, testo).unwrap(), "");
    for cattivo in ["", "<a>", "<a></b>", "<a/><b/>", "x<a/>", "<a>&nope;</a>", "<a b='1' b='2'/>", "<p:a/>"] {
        assert!(Albero::nuovo(cattivo).is_err(), "{cattivo}");
    }
}
