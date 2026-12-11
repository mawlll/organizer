// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Collaudi dei caratteri: file che mancano o rotti si saltano; sul sistema vero (solo lettura)
//! ci sono i caratteri per tutte le lingue che abbiamo.

use organizer_core::ambiente::Sistema;
use organizer_core::prova::Prova;

use super::*;

#[test]
fn senza_caratteri_del_sistema_restano_quelli_di_egui() {
    let p = Prova::nuova();
    let vuota = p.t.join("vuota");
    for s in [Sistema::Windows, Sistema::Mac, Sistema::Linux] {
        let d = definizioni(s, std::slice::from_ref(&vuota));
        let base = FontDefinitions::default();
        assert_eq!(d.families.get(&FontFamily::Proportional), base.families.get(&FontFamily::Proportional));
        assert!(d.families.contains_key(&forte()), "{s:?}: manca la famiglia in grassetto");
        assert!(Riserve::nuove(s, vec![vuota.clone()]).per('文').is_none());
    }
}

#[test]
fn file_rotti_o_vuoti_si_saltano() {
    let p = Prova::nuova();
    let cartella = p.d.join("Fonts");
    std::fs::create_dir_all(&cartella).unwrap();
    std::fs::write(cartella.join("segoeui.ttf"), b"non sono un carattere").unwrap();
    std::fs::write(cartella.join("segoeuib.ttf"), b"").unwrap();
    std::fs::write(cartella.join("msyh.ttc"), vec![0u8; 4096]).unwrap();
    assert!(leggi(&cartella.join("segoeui.ttf"), 0).is_none());
    assert!(leggi(&cartella.join("segoeuib.ttf"), 0).is_none());
    assert!(leggi(&cartella.join("manca.ttf"), 0).is_none());
    let d = definizioni(Sistema::Windows, std::slice::from_ref(&cartella));
    assert!(!d.font_data.keys().any(|k| k.starts_with("sistema:")));
    assert!(Riserve::nuove(Sistema::Windows, vec![cartella]).per('文').is_none());
}

#[test]
fn ricerca_nelle_sottocartelle_come_su_linux() {
    let p = Prova::nuova();
    let f = p.file("fonts/truetype/dejavu/DejaVuSans.ttf", "x");
    assert_eq!(trova("DejaVuSans.ttf", &[p.d.join("fonts")]), Some(f));
    assert_eq!(trova("NotoSans-Regular.ttf", &[p.d.join("fonts")]), None);
    assert_eq!(trova("x.ttf", &[p.d.join("non_esiste")]), None);
}

#[test]
fn le_cartelle_si_possono_finte() {
    let p = Prova::nuova();
    p.innesta("caratteri.cartelle", vec![p.d.clone()]);
    assert_eq!(cartelle(), vec![p.d.clone()]);
    p.togli_innesto("caratteri.cartelle");
    p.sistema(Sistema::Linux);
    p.casa(&p.t);
    assert!(cartelle().contains(&p.t.join(".fonts")));
    p.sistema(Sistema::Mac);
    assert!(cartelle().contains(&PathBuf::from("/System/Library/Fonts")));
}

/// Sul sistema vero (sola lettura dei file dei caratteri): ogni lingua che abbiamo si disegna.
/// Su Windows con Segoe UI e Microsoft YaHei; altrove almeno con i caratteri di egui piu' le riserve.
#[test]
fn ogni_lingua_ha_i_suoi_caratteri_sul_sistema_vero() {
    let _p = Prova::nuova();
    let sistema = ambiente::Sistema::VERO;
    let cartelle = cartelle();
    let d = definizioni(sistema, &cartelle);
    let riserve = Riserve::nuove(sistema, cartelle);
    let mut tutti: Vec<Arc<Vec<u8>>> = Vec::new();
    for (nome, dati) in &d.font_data {
        if d.families.get(&FontFamily::Proportional).is_some_and(|f| f.contains(nome)) {
            tutti.push(Arc::new(dati.bytes().to_vec()));
        }
    }
    let copre = |c: char| tutti.iter().any(|f| ha_il_carattere(f, 0, c)) || riserve.per(c).is_some();
    // un carattere tipico per ogni alfabeto delle 27 lingue
    for c in ['à', 'ő', 'ł', 'ș', 'ž', 'ø', 'ą', 'ė', 'ā', 'Ω', 'λ', 'Ж', 'ї', 'ђ', '文', '件', '夹'] {
        if c == '文' || c == '件' || c == '夹' {
            if sistema == Sistema::Windows {
                assert!(copre(c), "nessun carattere per {c:?}");
            }
        } else {
            assert!(copre(c), "nessun carattere per {c:?}");
        }
    }
    if sistema == Sistema::Windows {
        assert!(d.font_data.contains_key("sistema:segoeui.ttf"), "Segoe UI non trovato");
        assert!(riserve.per('文').is_some_and(|f| f.name.contains("msyh")), "Microsoft YaHei non trovato");
    }
}
