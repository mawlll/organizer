// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
use std::collections::HashSet;

use image::codecs::jpeg::JpegEncoder;
use image::{Rgb, RgbImage};

use super::*;
use crate::prova::Prova;

const NESSUNA: &[&str] = &[];

/// Numeri casuali ripetibili (LCG): due semi = due foto diverse.
struct Caso(u64);

impl Caso {
    fn fino(&mut self, n: u32) -> u32 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) % u64::from(n)) as u32
    }
}

/// Immagine con macchie di forma e luminosità casuali.
pub(crate) fn scena(seme: u64, lato: u32) -> RgbImage {
    let mut r = Caso(seme.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let fondo = r.fino(256) as u8;
    let mut im = RgbImage::from_pixel(lato, lato, Rgb([fondo; 3]));
    for _ in 0..14 {
        let (x0, y0) = (r.fino(lato) as i64, r.fino(lato) as i64);
        let (w, h) = (i64::from(30 + r.fino(90)), i64::from(30 + r.fino(90)));
        let colore = Rgb([r.fino(256) as u8, r.fino(256) as u8, r.fino(256) as u8]);
        let (cx, cy, rx, ry) = (x0 + w / 2, y0 + h / 2, (w / 2).max(1), (h / 2).max(1));
        for y in y0.max(0)..(y0 + h).min(i64::from(lato)) {
            for x in x0.max(0)..(x0 + w).min(i64::from(lato)) {
                let (dx, dy) = ((x - cx) as f64 / rx as f64, (y - cy) as f64 / ry as f64);
                if dx * dx + dy * dy <= 1.0 {
                    im.put_pixel(x as u32, y as u32, colore);
                }
            }
        }
    }
    im
}

pub(crate) fn ridotta(im: &RgbImage, lato: u32) -> RgbImage {
    image::imageops::resize(im, lato, lato, FilterType::Lanczos3)
}

pub(crate) fn salva(p: &Prova, rel: &str, im: &RgbImage) -> PathBuf {
    let f = p.d.join(rel);
    im.save(&f).unwrap();
    f
}

fn salva_jpg(p: &Prova, rel: &str, im: &RgbImage, qualita: u8) -> PathBuf {
    let f = p.d.join(rel);
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, qualita).encode_image(im).unwrap();
    fs::write(&f, out).unwrap();
    f
}

fn tutte(p: &Prova) -> Vec<Gruppo> {
    simili(&p.d, true, NESSUNA, SOGLIA, None, None)
}

// tests/test_foto.py::TestFoto
#[test]
fn test_gruppo_tiene_la_piu_grande() {
    let p = Prova::nuova();
    let a = scena(1, 240);
    let grande = salva(&p, "grande.png", &ridotta(&a, 300));
    let piccola = salva(&p, "piccola.png", &ridotta(&a, 120));
    let jpg = salva_jpg(&p, "compressa.jpg", &a, 40);
    let altra = salva(&p, "altra.png", &scena(2, 240));
    let g = tutte(&p);
    assert_eq!(g.len(), 1);
    let el: HashSet<_> = g[0].elementi.iter().cloned().collect();
    assert_eq!(el, [grande.clone(), piccola.clone(), jpg].into_iter().collect());
    assert_eq!(g[0].tieni, grande);
    assert!(!g[0].elementi.contains(&altra));
    assert_eq!(g[0].note.get(&piccola).map(String::as_str), Some("120x120"));
}

#[test]
fn test_soglia_zero_solo_identiche() {
    let p = Prova::nuova();
    let a = scena(3, 240);
    salva(&p, "a.png", &a);
    salva(&p, "b.png", &a);
    salva_jpg(&p, "c.jpg", &a, 30);
    let g = simili(&p.d, true, NESSUNA, 0, None, None);
    for gr in &g {
        assert!(gr.elementi.len() >= 2); // il jpg puo' scostarsi: a e b restano insieme
    }
    assert!(g.iter().any(|gr| {
        let n: HashSet<String> = gr.elementi.iter().map(|p| crate::base::nome(p)).collect();
        n.contains("a.png") && n.contains("b.png")
    }));
}

#[test]
fn test_risoluzione_vera_dei_jpeg_grandi() {
    let p = Prova::nuova();
    let a = scena(9, 400);
    salva_jpg(&p, "grande.jpg", &a, 90);
    salva_jpg(&p, "media.jpg", &ridotta(&a, 200), 90);
    let g = tutte(&p);
    assert_eq!(crate::base::nome(&g[0].tieni), "grande.jpg");
    assert_eq!(g[0].note.get(&g[0].tieni).map(String::as_str), Some("400x400"));
}

#[test]
fn test_togli_manda_al_cestino_solo_le_piccole() {
    let p = Prova::nuova();
    let a = scena(4, 240);
    let grande = salva(&p, "g.png", &a);
    let piccola = salva(&p, "p.png", &ridotta(&a, 100));
    let g = tutte(&p);
    assert_eq!(crate::duplicati::togli(&g, &HashSet::new(), None, None), (1, vec![]));
    assert!(grande.exists() && !piccola.exists());
}

#[test]
fn test_ricontrollo_se_la_foto_cambia() {
    let p = Prova::nuova();
    let a = scena(5, 240);
    salva(&p, "g.png", &a);
    let piccola = salva(&p, "p.png", &ridotta(&a, 100));
    let g = tutte(&p);
    salva(&p, "p.png", &scena(6, 100)); // sostituita da un'altra foto
    let (n, err) = crate::duplicati::togli(&g, &HashSet::new(), None, None);
    assert_eq!((n, err.len()), (0, 1));
    assert!(piccola.exists());
}

#[test]
fn test_file_rotti_saltati_e_cache() {
    let p = Prova::nuova();
    let a = scena(7, 240);
    salva(&p, "g.png", &a);
    salva(&p, "p.png", &ridotta(&a, 90));
    p.file("rotta.jpg", "non e' una foto");
    assert_eq!(tutte(&p).len(), 1);
    let conta: ImprontaContata = Arc::new(AtomicUsize::new(0));
    p.innesta("foto.dhash", Arc::clone(&conta));
    assert_eq!(tutte(&p).len(), 1); // seconda volta: tutto dalla cache
    assert_eq!(conta.load(Ordering::SeqCst), 1); // solo la rotta, che non entra in cache
}

#[test]
fn test_foto_ruotata_stessa_impronta() {
    let p = Prova::nuova();
    let a = scena(8, 200);
    let f = salva_jpg(&p, "dritta.jpg", &a, 95);
    let (h, w, alt) = dhash(&f).unwrap();
    assert_eq!((w, alt), (200, 200));
    assert_eq!(distanza(h, h), 0);
    assert!(distanza(h, dhash(&salva(&p, "altra.png", &scena(10, 200))).unwrap().0) > SOGLIA);
}

// la miniatura delle foto affiancate: riduce come thumbnail di Pillow, non ingrandisce mai
#[test]
fn test_miniatura_non_ingrandisce() {
    let p = Prova::nuova();
    let grande = salva(&p, "grande.png", &scena(3, 600));
    let (w, h, px) = miniatura(&grande, 300).unwrap();
    assert_eq!((w, h, px.len()), (300, 300, 300 * 300 * 4));
    let piccola = salva(&p, "piccola.png", &ridotta(&scena(3, 600), 64));
    assert_eq!(miniatura(&piccola, 300).map(|m| (m.0, m.1)), Ok((64, 64)));
    p.file("rotta.png", "no");
    assert!(miniatura(&p.d.join("rotta.png"), 300).is_err());
}

// file solo cloud: nessuna impronta (leggerli li scaricherebbe), contati
#[test]
fn solo_cloud_non_si_legge_e_si_conta() {
    let p = Prova::nuova();
    let nube = salva(&p, "nube.png", &scena(1, 200));
    salva(&p, "qui.png", &scena(2, 200));
    p.innesta("nuvola.solo_cloud", vec![nube.clone()]);
    let conta: ImprontaContata = Arc::new(AtomicUsize::new(0));
    p.innesta("foto.dhash", conta.clone());
    crate::nuvola::azzera_saltati();
    let lista = impronte(&p.d, true, NESSUNA, None, None);
    assert_eq!(lista.len(), 1);
    assert_eq!(conta.load(Ordering::SeqCst), 1); // solo «qui.png»
    assert_eq!(crate::nuvola::saltati(), 1);
    assert!(dhash(&nube).is_err());
    assert!(miniatura(&nube, 64).is_err());
    p.innesta("nuvola.saltare", false);
    assert!(dhash(&nube).is_ok());
    assert!(miniatura(&nube, 64).is_ok());
}
