// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Collaudi del modulo rete. Mai la rete vera: la funzione finta (`rete.scarica`) oppure un
//! piccolo server su 127.0.0.1 dentro il collaudo stesso (niente esce dal computer).

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::thread;

use super::*;
use crate::prova::Prova;

// --- parti senza rete ---------------------------------------------------------------------------

#[test]
fn senza_rete_nessuna_richiesta() {
    let _p = Prova::nuova();
    assert_eq!(scarica(&Richiesta::get("https://192.0.2.1/x")), Err(ErroreRete::SenzaRete));
}

#[test]
fn solo_http_e_https() {
    let p = Prova::nuova();
    p.ambiente("ORGANIZER_SENZA_RETE", None);
    for cattivo in ["ftp://192.0.2.1/x", "file:///c:/x", "javascript:alert(1)", "192.0.2.1/x", ""] {
        assert_eq!(scarica(&Richiesta::get(cattivo)), Err(ErroreRete::IndirizzoNonValido), "{cattivo}");
    }
    assert_eq!(schema("HTTPS://x"), Some("https"));
    assert_eq!(schema("http://x"), Some("http"));
    assert_eq!(schema("httpx://x"), None);
}

#[test]
fn la_funzione_finta_risponde_e_il_tetto_vale_anche_per_lei() {
    let p = Prova::nuova();
    let viste: Arc<Mutex<Vec<String>>> = Arc::default();
    let v = viste.clone();
    let finto: ScaricaFinto = Arc::new(move |r: &Richiesta| {
        v.lock().unwrap().push(format!("{} {}", r.url, r.valore("user-agent").unwrap_or("")));
        Ok(vec![b'x'; 10])
    });
    p.innesta("rete.scarica", finto);
    let r = Richiesta::get("https://192.0.2.1/a").intestazione("User-Agent", "Organizer/1");
    assert_eq!(scarica(&r).unwrap().len(), 10);
    assert_eq!(scarica(&r.clone().tetto(10)).unwrap().len(), 10);
    assert_eq!(scarica(&r.tetto(9)), Err(ErroreRete::TroppoGrande));
    assert_eq!(viste.lock().unwrap()[0], "https://192.0.2.1/a Organizer/1");
    let errore: ScaricaFinto = Arc::new(|_r: &Richiesta| Err(ErroreRete::Http(401)));
    p.innesta("rete.scarica", errore);
    assert_eq!(scarica(&Richiesta::get("https://192.0.2.1/a")), Err(ErroreRete::Http(401)));
}

#[test]
fn richiesta_di_partenza() {
    let r = Richiesta::get("https://x/y");
    assert_eq!((r.tempo_massimo, r.tetto, r.corpo.is_none()), (Duration::from_secs(30), 25 * 1024 * 1024, true));
    assert!(matches!(r.rimandi, Rimandi::Tutti));
    let r = Richiesta::post("https://x/y", b"{}".to_vec()).intestazione("Content-Type", "application/json");
    assert_eq!(r.corpo.as_deref(), Some(&b"{}"[..]));
    assert_eq!(r.valore("CONTENT-TYPE"), Some("application/json"));
    assert_eq!(r.valore("accept"), None);
}

#[test]
fn host_come_urlsplit() {
    assert_eq!(nome_host("https://MusicBrainz.org/ws/2?x=1").as_deref(), Some("musicbrainz.org"));
    assert_eq!(nome_host("https://utente:pw@api.example.org:8443/a").as_deref(), Some("api.example.org"));
    assert_eq!(nome_host("http://[2001:DB8::1]:80/").as_deref(), Some("2001:db8::1"));
    assert_eq!(nome_host("https://x.org?q").as_deref(), Some("x.org"));
    assert_eq!(nome_host("https:///senza"), None);
    assert_eq!(nome_host("senza schema"), None);
}

#[test]
fn query_come_urlencode() {
    // urllib.parse.urlencode({"query": "Dune parte 2", "fmt": "json", "x": "è&=/"})
    assert_eq!(
        codifica_query(&[("query", "Dune parte 2"), ("fmt", "json"), ("x", "\u{e8}&=/~_.-")]),
        "query=Dune+parte+2&fmt=json&x=%C3%A8%26%3D%2F~_.-"
    );
    assert_eq!(codifica_query(&[]), "");
}

#[test]
fn unisci_come_urljoin() {
    let b = "https://a.org/uno/due/tre?q=1#f";
    assert_eq!(unisci(b, "https://b.org/x"), "https://b.org/x");
    assert_eq!(unisci(b, "//c.org/y"), "https://c.org/y");
    assert_eq!(unisci(b, "/assoluto"), "https://a.org/assoluto");
    assert_eq!(unisci(b, "vicino"), "https://a.org/uno/due/vicino");
    assert_eq!(unisci(b, "../su?z=2"), "https://a.org/uno/su?z=2");
    assert_eq!(unisci(b, "./qui/"), "https://a.org/uno/due/qui/");
    assert_eq!(unisci(b, "?nuova"), "https://a.org/uno/due/tre?nuova");
    assert_eq!(unisci("https://a.org", "x"), "https://a.org/x");
    assert_eq!(unisci(b, "../../../../oltre"), "https://a.org/oltre");
    assert_eq!(cita("https://a.org/con spazio/\u{e8}"), "https://a.org/con%20spazio/%C3%A8");
}

// --- con un server finto su 127.0.0.1 -------------------------------------------------------------

/// Una richiesta ricevuta dal server finto: (metodo, percorso, intestazioni in minuscolo, corpo).
type Ricevuta = (String, String, Vec<(String, String)>, Vec<u8>);

/// Un server HTTP minimo su 127.0.0.1 che risponde con `risposte(percorso)` (testo grezzo dopo la
/// riga di stato compresa) per `quante` connessioni; restituisce l'indirizzo e le richieste viste.
fn server(quante: usize, risposte: impl Fn(&str) -> Vec<u8> + Send + 'static) -> (String, Arc<Mutex<Vec<Ricevuta>>>) {
    let ascolta = TcpListener::bind("127.0.0.1:0").unwrap();
    let indirizzo = format!("http://{}", ascolta.local_addr().unwrap());
    let viste: Arc<Mutex<Vec<Ricevuta>>> = Arc::default();
    let v = viste.clone();
    thread::spawn(move || {
        for _ in 0..quante {
            let Ok((flusso, _)) = ascolta.accept() else { return };
            let mut lettore = BufReader::new(flusso.try_clone().unwrap());
            let mut prima = String::new();
            lettore.read_line(&mut prima).unwrap();
            let mut parti = prima.split_whitespace();
            let metodo = parti.next().unwrap_or("").to_string();
            let percorso = parti.next().unwrap_or("").to_string();
            let mut intestazioni = Vec::new();
            loop {
                let mut riga = String::new();
                if lettore.read_line(&mut riga).unwrap() == 0 || riga.trim().is_empty() {
                    break;
                }
                if let Some((n, val)) = riga.trim_end().split_once(':') {
                    intestazioni.push((n.trim().to_lowercase(), val.trim().to_string()));
                }
            }
            let lunghezza: usize = intestazioni
                .iter()
                .find(|(n, _)| n == "content-length")
                .and_then(|(_, val)| val.parse().ok())
                .unwrap_or(0);
            let mut corpo = vec![0u8; lunghezza];
            lettore.read_exact(&mut corpo).unwrap();
            let risposta = risposte(&percorso);
            v.lock().unwrap().push((metodo, percorso, intestazioni, corpo));
            let mut flusso = flusso;
            let _ = flusso.write_all(&risposta);
            let _ = flusso.flush();
        }
    });
    (indirizzo, viste)
}

fn ok(corpo: &[u8]) -> Vec<u8> {
    let mut r = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", corpo.len()).into_bytes();
    r.extend_from_slice(corpo);
    r
}

fn rimanda(codice: u16, dove: &str) -> Vec<u8> {
    format!("HTTP/1.1 {codice} Spostato\r\nLocation: {dove}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
        .into_bytes()
}

fn codice(c: u16) -> Vec<u8> {
    format!("HTTP/1.1 {c} No\r\nContent-Length: 2\r\nConnection: close\r\n\r\nno").into_bytes()
}

fn con_rete() -> Prova {
    let p = Prova::nuova();
    p.ambiente("ORGANIZER_SENZA_RETE", None);
    for nome in ["HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "http_proxy", "https_proxy", "all_proxy"] {
        p.ambiente(nome, None);
    }
    p
}

#[test]
fn get_con_intestazioni_e_codici() {
    let _p = con_rete();
    let (base, viste) = server(2, |percorso| if percorso == "/buono" { ok(b"ciao") } else { codice(404) });
    let r = Richiesta::get(&format!("{base}/buono"))
        .intestazione("User-Agent", "Organizer/0.11.0")
        .intestazione("Accept", "application/json");
    assert_eq!(scarica(&r).unwrap(), b"ciao");
    assert_eq!(scarica(&Richiesta::get(&format!("{base}/manca"))), Err(ErroreRete::Http(404)));
    let viste = viste.lock().unwrap();
    let (metodo, percorso, intestazioni, _) = &viste[0];
    assert_eq!((metodo.as_str(), percorso.as_str()), ("GET", "/buono"));
    assert!(intestazioni.contains(&("user-agent".into(), "Organizer/0.11.0".into())), "{intestazioni:?}");
    assert!(intestazioni.contains(&("accept".into(), "application/json".into())));
}

#[test]
fn tetto_letto_a_flusso() {
    let _p = con_rete();
    let (base, _) = server(2, |_| ok(&[b'a'; 5000]));
    assert_eq!(scarica(&Richiesta::get(&base).tetto(5000)).unwrap().len(), 5000);
    assert_eq!(scarica(&Richiesta::get(&base).tetto(4096)), Err(ErroreRete::TroppoGrande));
}

#[test]
fn rimandi_nessuno_tutti_filtrati() {
    let _p = con_rete();
    let (base, viste) = server(6, |percorso| match percorso {
        "/vecchio" => rimanda(302, "/nuovo"),
        "/nuovo" => ok(b"arrivato"),
        _ => codice(500),
    });
    let url = format!("{base}/vecchio");
    // versione: nessun rimando, il file sta li' o non c'e'
    assert_eq!(scarica(&Richiesta::get(&url).rimandi(Rimandi::Nessuno)), Err(ErroreRete::Http(302)));
    // tmdb: tutti
    assert_eq!(scarica(&Richiesta::get(&url)).unwrap(), b"arrivato");
    // online: solo quelli che il filtro accetta
    let no: Filtro = Arc::new(|_n: &str| None);
    assert_eq!(scarica(&Richiesta::get(&url).rimandi(Rimandi::Filtrati(no))), Err(ErroreRete::Http(302)));
    let visto: Arc<Mutex<String>> = Arc::default();
    let v = visto.clone();
    let si: Filtro = Arc::new(move |n: &str| {
        *v.lock().unwrap() = n.to_string();
        Some(n.to_string())
    });
    assert_eq!(scarica(&Richiesta::get(&url).rimandi(Rimandi::Filtrati(si))).unwrap(), b"arrivato");
    assert_eq!(*visto.lock().unwrap(), format!("{base}/nuovo")); // il filtro vede l'indirizzo assoluto
    assert_eq!(viste.lock().unwrap().len(), 6);
}

#[test]
fn post_rimandato_diventa_get_e_la_chiave_non_cambia_host() {
    let _p = con_rete();
    let (altro, viste_altro) = server(1, |_| ok(b"fine"));
    let altro_host = altro.replace("127.0.0.1", "localhost");
    let dove = format!("{altro_host}/qui");
    let (base, viste) = server(2, move |percorso| match percorso {
        "/post303" => rimanda(303, &dove),
        _ => rimanda(307, "/ancora"),
    });
    let r = Richiesta::post(&format!("{base}/post303"), b"{\"q\": 1}".to_vec())
        .intestazione("Content-Type", "application/json")
        .intestazione("Authorization", "Bearer segreta");
    assert_eq!(scarica(&r).unwrap(), b"fine");
    let (metodo, _, intestazioni, corpo) = viste_altro.lock().unwrap()[0].clone();
    assert_eq!(metodo, "GET");
    assert!(corpo.is_empty());
    assert!(!intestazioni.iter().any(|(n, _)| n == "authorization" || n == "content-type"), "{intestazioni:?}");
    assert_eq!(viste.lock().unwrap()[0].3, b"{\"q\": 1}");
    // 307 su un POST: urllib si ferma
    let r = Richiesta::post(&format!("{base}/altro"), b"x".to_vec());
    assert_eq!(scarica(&r), Err(ErroreRete::Http(307)));
}

#[test]
fn troppi_rimandi_e_rimando_fuori_da_http() {
    let _p = con_rete();
    let (base, viste) = server(RIMANDI_MAX + 3, |percorso| match percorso {
        "/ftp" => rimanda(301, "ftp://192.0.2.1/x"),
        _ => rimanda(302, "/giro"),
    });
    assert_eq!(scarica(&Richiesta::get(&format!("{base}/giro"))), Err(ErroreRete::Http(302)));
    assert_eq!(viste.lock().unwrap().len(), RIMANDI_MAX + 1);
    assert_eq!(scarica(&Richiesta::get(&format!("{base}/ftp"))), Err(ErroreRete::Http(301)));
}

#[test]
fn host_che_non_risponde() {
    let _p = con_rete();
    // una porta appena chiusa su 127.0.0.1: connessione rifiutata
    let porta = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let r = Richiesta::get(&format!("http://127.0.0.1:{porta}/")).tempo(Duration::from_secs(3));
    assert_eq!(scarica(&r), Err(ErroreRete::NonRaggiungibile));
}
