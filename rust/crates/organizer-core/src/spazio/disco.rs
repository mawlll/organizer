// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Disco intero: l'albero di TUTTE le cartelle di un disco (o di una cartella) con il loro peso,
//! letto con piu' fili insieme, piu' il peso per estensione, i file piu' grandi e la mappa a
//! blocchi annidata. Solo lettura: cancellare lo decide la finestra, file per file.
//!
//! Per non riempire la memoria su un disco con milioni di file, di ogni cartella si tengono come
//! voci solo i [`FILE_PER_CARTELLA`] file piu' grandi; gli altri diventano una voce sola
//! («N altri file») con il loro peso totale. I pesi delle cartelle contano sempre tutto.
//!
//! Non si entra in collegamenti e giunzioni (si conterebbe due volte lo stesso spazio, o si
//! girerebbe in tondo) e, fuori da Windows, nemmeno in un altro disco montato dentro la cartella
//! (`/proc`, `/sys`, chiavette sotto `/media`...).

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::Duration;

use crate::base::{Avanzamento, Ferma};

/// Nessun nodo (il padre della radice).
pub const NESSUNO: u32 = u32::MAX;
/// Estensione sconosciuta o voce che non e' un file.
pub const SENZA_ESTENSIONE: u32 = u32::MAX;
/// Quanti file per cartella restano voci a se'.
pub const FILE_PER_CARTELLA: usize = 24;
/// Quanti file piu' grandi si ricordano in tutto.
pub const GRANDI: usize = 1000;

/// Che cosa e' un nodo dell'albero.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tipo {
    Cartella,
    File,
    /// I file piccoli di una cartella messi insieme (`file` = quanti sono).
    Altri,
}

/// Una voce dell'albero.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Nodo {
    pub nome: String,
    pub padre: u32,
    pub tipo: Tipo,
    /// Byte di tutto quello che sta sotto (per un file: la sua dimensione).
    pub byte: u64,
    /// File contati sotto (un file: 1; «altri file»: quanti sono).
    pub file: u64,
    /// I figli, dal piu' pesante.
    pub figli: Vec<u32>,
    /// Indice in [`Albero::estensioni`], o [`SENZA_ESTENSIONE`].
    pub estensione: u32,
    /// Mandato al Cestino o cancellato da qui: non si mostra piu'.
    pub tolto: bool,
    /// Solo per «altri file»: (estensione, byte, file) di quelli messi insieme.
    pub resto: Vec<(u32, u64, u64)>,
}

/// Il peso di un'estensione su tutto l'albero.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Estensione {
    /// Minuscola, senza punto; vuota per i file senza estensione.
    pub nome: String,
    pub byte: u64,
    pub file: u64,
}

/// Il risultato di [`scansiona`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Albero {
    pub radice: PathBuf,
    /// `nodi[0]` e' la radice; un figlio ha sempre un indice piu' alto del padre.
    pub nodi: Vec<Nodo>,
    /// Dalla piu' pesante.
    pub estensioni: Vec<Estensione>,
    /// (byte, percorso), dal piu' grande.
    pub grandi: Vec<(u64, PathBuf)>,
    /// Cartelle che non si sono potute leggere (permessi).
    pub illeggibili: usize,
    /// Altri dischi montati dentro la cartella, saltati (al massimo 50).
    pub altri_dischi: Vec<PathBuf>,
    /// Fermato a meta': i pesi contano solo quello letto.
    pub fermato: bool,
}

impl Albero {
    pub fn nodo(&self, i: u32) -> Option<&Nodo> {
        self.nodi.get(i as usize)
    }

    /// Il percorso vero del nodo `i` (per «altri file»: la loro cartella).
    pub fn percorso(&self, i: u32) -> PathBuf {
        let mut nomi = Vec::new();
        let mut j = i;
        while j != 0 && j != NESSUNO {
            let Some(n) = self.nodo(j) else { break };
            if n.tipo != Tipo::Altri {
                nomi.push(n.nome.as_str());
            }
            j = n.padre;
        }
        let mut p = self.radice.clone();
        for n in nomi.iter().rev() {
            p.push(n);
        }
        p
    }

    /// I figli ancora presenti di `i`, dal piu' pesante.
    pub fn figli(&self, i: u32) -> impl Iterator<Item = u32> + '_ {
        self.nodo(i).into_iter().flat_map(|n| n.figli.iter().copied()).filter(|&c| self.nodo(c).is_some_and(|n| !n.tolto))
    }

    /// La catena dalla radice a `i` compresa.
    pub fn catena(&self, i: u32) -> Vec<u32> {
        let mut c = Vec::new();
        let mut j = i;
        while j != NESSUNO {
            c.push(j);
            j = self.nodo(j).map_or(NESSUNO, |n| n.padre);
        }
        c.reverse();
        c
    }

    /// Il nodo che corrisponde a `p` (stessa radice), se c'e'.
    pub fn trova(&self, p: &Path) -> Option<u32> {
        let rel = p.strip_prefix(&self.radice).ok()?;
        let mut j = 0u32;
        for parte in rel.components() {
            let nome = parte.as_os_str().to_string_lossy();
            j = self.figli(j).find(|&c| self.nodo(c).is_some_and(|n| n.tipo != Tipo::Altri && n.nome == nome))?;
        }
        Some(j)
    }

    /// Toglie dall'albero il nodo `i` (andato al Cestino): i pesi sopra scendono, e quelli delle
    /// estensioni dei file che conteneva. La radice non si toglie.
    pub fn togli(&mut self, i: u32) {
        if i == 0 || self.nodo(i).is_none_or(|n| n.tolto) {
            return;
        }
        // le estensioni dei file sotto
        let mut pila = vec![i];
        while let Some(j) = pila.pop() {
            let Some(n) = self.nodi.get(j as usize) else { continue };
            if n.tolto {
                continue;
            }
            if let Some(e) = self.estensioni.get_mut(n.estensione as usize) {
                e.byte = e.byte.saturating_sub(n.byte);
                e.file = e.file.saturating_sub(n.file);
            }
            for &(id, byte, file) in &n.resto {
                if let Some(e) = self.estensioni.get_mut(id as usize) {
                    e.byte = e.byte.saturating_sub(byte);
                    e.file = e.file.saturating_sub(file);
                }
            }
            pila.extend(n.figli.iter().copied());
        }
        let (byte, file, padre) = {
            let n = &mut self.nodi[i as usize];
            n.tolto = true;
            (n.byte, n.file, n.padre)
        };
        let via = self.percorso(i);
        self.grandi.retain(|(_, p)| !p.starts_with(&via));
        if let Some(p) = self.nodi.get_mut(padre as usize) {
            p.figli.retain(|&c| c != i);
        }
        let mut j = padre;
        while let Some(n) = self.nodi.get_mut(j as usize) {
            n.byte = n.byte.saturating_sub(byte);
            n.file = n.file.saturating_sub(file);
            j = n.padre;
        }
    }
}

/// L'estensione di un nome come la conta il rapporto: minuscola, senza punto, al massimo 16
/// caratteri (una «estensione» piu' lunga e' parte del nome). `.bashrc` non ne ha.
pub fn estensione_di(nome: &str) -> String {
    match nome.rfind('.') {
        Some(i) if i > 0 && i + 1 < nome.len() && nome.len() - i - 1 <= 16 => nome[i + 1..].to_lowercase(),
        _ => String::new(),
    }
}

/// Lo stato condiviso dai fili: la coda delle cartelle da leggere e l'albero che cresce.
struct Comune {
    coda: Vec<(PathBuf, u32)>,
    attivi: usize,
    nodi: Vec<Nodo>,
    nomi_est: HashMap<String, u32>,
    illeggibili: usize,
    altri_dischi: Vec<PathBuf>,
}

/// Quello che un filo raccoglie per conto suo e consegna alla fine.
#[derive(Default)]
struct Raccolto {
    estensioni: HashMap<u32, (u64, u64)>,
    grandi: Vec<(u64, PathBuf)>,
}

/// Una voce letta da una cartella.
struct Voce {
    nome: String,
    byte: u64,
    cartella: bool,
}

/// Il disco di un percorso (solo fuori da Windows: le lettere di Windows sono gia' dischi diversi).
#[cfg(unix)]
fn disco_di(m: &std::fs::Metadata) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    Some(m.dev())
}

#[cfg(not(unix))]
fn disco_di(_: &std::fs::Metadata) -> Option<u64> {
    None
}

/// Legge una cartella: (voci, sottocartelle su un altro disco, letta?).
fn leggi(cartella: &Path, disco: Option<u64>) -> (Vec<Voce>, Vec<PathBuf>, bool) {
    let Ok(lettura) = std::fs::read_dir(cartella) else { return (Vec::new(), Vec::new(), false) };
    let mut voci = Vec::new();
    let mut altrove = Vec::new();
    for v in lettura {
        let Ok(v) = v else { continue };
        let Ok(tipo) = v.file_type() else { continue };
        if tipo.is_symlink() {
            continue; // collegamenti e giunzioni: lo spazio sta altrove
        }
        let nome = v.file_name().to_string_lossy().into_owned();
        // su Windows i dati di DirEntry arrivano gia' con la lettura della cartella
        let Ok(m) = v.metadata() else { continue };
        if tipo.is_dir() {
            if disco.is_some() && disco_di(&m) != disco {
                altrove.push(v.path());
                continue;
            }
            voci.push(Voce { nome, byte: 0, cartella: true });
        } else if tipo.is_file() {
            voci.push(Voce { nome, byte: m.len(), cartella: false });
        }
    }
    (voci, altrove, true)
}

/// Legge tutta la cartella `radice` (anche un disco intero: `C:\`, `/`). `avanzamento(file, 0)`
/// circa dieci volte al secondo.
pub fn scansiona(radice: &Path, ferma: Option<&Ferma>, avanzamento: Avanzamento) -> Albero {
    let radice = crate::sicuro::assoluto(radice);
    let disco = std::fs::metadata(&radice).ok().and_then(|m| disco_di(&m));
    let nome_radice = radice.display().to_string();
    let comune = Mutex::new(Comune {
        coda: vec![(radice.clone(), 0)],
        attivi: 0,
        nodi: vec![Nodo {
            nome: nome_radice,
            padre: NESSUNO,
            tipo: Tipo::Cartella,
            byte: 0,
            file: 0,
            figli: Vec::new(),
            estensione: SENZA_ESTENSIONE,
            tolto: false,
                    resto: Vec::new(),
        }],
        nomi_est: HashMap::new(),
        illeggibili: 0,
        altri_dischi: Vec::new(),
    });
    let sveglia = Condvar::new();
    let contati = AtomicUsize::new(0);
    let finiti = AtomicUsize::new(0);
    let fili = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(2, 8);
    let fermato = || ferma.is_some_and(Ferma::richiesto);

    let lavora = || -> Raccolto {
        let mut r = Raccolto::default();
        let mut cache_est: HashMap<String, u32> = HashMap::new();
        loop {
            let (cartella, indice) = {
                let Ok(mut c) = comune.lock() else { return r };
                loop {
                    if fermato() {
                        c.coda.clear();
                    }
                    if let Some(lavoro) = c.coda.pop() {
                        c.attivi += 1;
                        break lavoro;
                    }
                    if c.attivi == 0 {
                        sveglia.notify_all();
                        return r;
                    }
                    let Ok(c2) = sveglia.wait_timeout(c, Duration::from_millis(200)) else { return r };
                    c = c2.0;
                }
            };
            let (voci, altrove, letta) = leggi(&cartella, disco);
            // i file: i piu' grandi restano voci, gli altri insieme
            let mut file: Vec<&Voce> = voci.iter().filter(|v| !v.cartella).collect();
            file.sort_by_key(|v| std::cmp::Reverse(v.byte));
            let (tenuti, resto) = file.split_at(file.len().min(FILE_PER_CARTELLA));
            let resto_byte: u64 = resto.iter().map(|v| v.byte).sum();
            let resto_n = resto.len() as u64;
            contati.fetch_add(file.len(), Ordering::Relaxed);
            // estensioni (anche dei file messi insieme) e file grandi
            let mut est_tenuti = Vec::with_capacity(tenuti.len());
            let mut nuove: Vec<String> = Vec::new();
            for (k, v) in file.iter().enumerate() {
                let e = estensione_di(&v.nome);
                let id = cache_est.get(&e).copied();
                if id.is_none() && !nuove.contains(&e) {
                    nuove.push(e.clone());
                }
                if k < tenuti.len() {
                    est_tenuti.push(e);
                }
                r.grandi.push((v.byte, cartella.join(&v.nome)));
            }
            if r.grandi.len() > GRANDI * 4 {
                crate::analisi::tieni_grandi(&mut r.grandi, GRANDI);
            }
            let sottocartelle: Vec<String> = voci.iter().filter(|v| v.cartella).map(|v| v.nome.clone()).collect();
            let Ok(mut c) = comune.lock() else { return r };
            for e in nuove {
                let n = c.nomi_est.len() as u32;
                let id = *c.nomi_est.entry(e.clone()).or_insert(n);
                cache_est.insert(e, id);
            }
            for v in &file {
                let id = cache_est.get(&estensione_di(&v.nome)).copied().unwrap_or(SENZA_ESTENSIONE);
                let voce = r.estensioni.entry(id).or_default();
                voce.0 += v.byte;
                voce.1 += 1;
            }
            if !letta {
                c.illeggibili += 1;
            }
            for a in altrove {
                if c.altri_dischi.len() < 50 {
                    c.altri_dischi.push(a);
                }
            }
            let mut nuovi_figli = Vec::new();
            for (v, e) in tenuti.iter().zip(&est_tenuti) {
                let i = c.nodi.len() as u32;
                let estensione = cache_est.get(e).copied().unwrap_or(SENZA_ESTENSIONE);
                c.nodi.push(Nodo {
                    nome: v.nome.clone(),
                    padre: indice,
                    tipo: Tipo::File,
                    byte: v.byte,
                    file: 1,
                    figli: Vec::new(),
                    estensione,
                    tolto: false,
                    resto: Vec::new(),
                });
                nuovi_figli.push(i);
            }
            if resto_n > 0 {
                let i = c.nodi.len() as u32;
                c.nodi.push(Nodo {
                    nome: String::new(),
                    padre: indice,
                    tipo: Tipo::Altri,
                    byte: resto_byte,
                    file: resto_n,
                    figli: Vec::new(),
                    estensione: SENZA_ESTENSIONE,
                    tolto: false,
                    resto: {
                        let mut somme: BTreeMap<u32, (u64, u64)> = BTreeMap::new();
                        for v in resto {
                            let id = cache_est.get(&estensione_di(&v.nome)).copied().unwrap_or(SENZA_ESTENSIONE);
                            let x = somme.entry(id).or_default();
                            x.0 += v.byte;
                            x.1 += 1;
                        }
                        somme.into_iter().map(|(id, (b, n))| (id, b, n)).collect()
                    },
                });
                nuovi_figli.push(i);
            }
            for nome in sottocartelle {
                let i = c.nodi.len() as u32;
                let percorso = cartella.join(&nome);
                c.nodi.push(Nodo {
                    nome,
                    padre: indice,
                    tipo: Tipo::Cartella,
                    byte: 0,
                    file: 0,
                    figli: Vec::new(),
                    estensione: SENZA_ESTENSIONE,
                    tolto: false,
                    resto: Vec::new(),
                });
                nuovi_figli.push(i);
                c.coda.push((percorso, i));
            }
            if let Some(n) = c.nodi.get_mut(indice as usize) {
                n.figli = nuovi_figli;
            }
            c.attivi -= 1;
            drop(c);
            sveglia.notify_all();
        }
    };

    let raccolti: Vec<Raccolto> = std::thread::scope(|s| {
        let maniglie: Vec<_> = (0..fili)
            .map(|_| {
                s.spawn(|| {
                    let r = lavora();
                    finiti.fetch_add(1, Ordering::Relaxed);
                    r
                })
            })
            .collect();
        while finiti.load(Ordering::Relaxed) < fili {
            if let Some(a) = avanzamento {
                a(contati.load(Ordering::Relaxed), 0);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        maniglie.into_iter().filter_map(|m| m.join().ok()).collect()
    });
    if let Some(a) = avanzamento {
        a(contati.load(Ordering::Relaxed), 0);
    }

    let c = comune.into_inner().unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut nodi = c.nodi;
    // i pesi salgono dal fondo: i figli hanno sempre un indice piu' alto del padre
    for i in (1..nodi.len()).rev() {
        let (byte, file, padre) = (nodi[i].byte, nodi[i].file, nodi[i].padre);
        if let Some(p) = nodi.get_mut(padre as usize) {
            p.byte += byte;
            p.file += file;
        }
    }
    let pesi: Vec<u64> = nodi.iter().map(|n| n.byte).collect();
    for n in &mut nodi {
        n.figli.sort_by_key(|&f| std::cmp::Reverse(pesi.get(f as usize).copied().unwrap_or(0)));
    }
    // estensioni: dalla piu' pesante, e i nodi puntano al nuovo ordine
    let mut somma: HashMap<u32, (u64, u64)> = HashMap::new();
    let mut grandi = Vec::new();
    for r in raccolti {
        for (id, (b, n)) in r.estensioni {
            let v = somma.entry(id).or_default();
            v.0 += b;
            v.1 += n;
        }
        grandi.extend(r.grandi);
    }
    crate::analisi::tieni_grandi(&mut grandi, GRANDI);
    let mut nomi: Vec<(String, u32)> = c.nomi_est.into_iter().collect();
    nomi.sort_by_key(|(_, id)| *id);
    let mut estensioni: Vec<(u32, Estensione)> = nomi
        .into_iter()
        .map(|(nome, id)| {
            let (byte, file) = somma.get(&id).copied().unwrap_or_default();
            (id, Estensione { nome, byte, file })
        })
        .filter(|(_, e)| e.file > 0)
        .collect();
    estensioni.sort_by(|a, b| b.1.byte.cmp(&a.1.byte).then_with(|| a.1.nome.cmp(&b.1.nome)));
    let nuovo: HashMap<u32, u32> = estensioni.iter().enumerate().map(|(k, (id, _))| (*id, k as u32)).collect();
    for n in &mut nodi {
        n.estensione = nuovo.get(&n.estensione).copied().unwrap_or(SENZA_ESTENSIONE);
        for r in &mut n.resto {
            r.0 = nuovo.get(&r.0).copied().unwrap_or(SENZA_ESTENSIONE);
        }
    }
    Albero {
        radice,
        nodi,
        estensioni: estensioni.into_iter().map(|(_, e)| e).collect(),
        grandi,
        illeggibili: c.illeggibili,
        altri_dischi: c.altri_dischi,
        fermato: fermato(),
    }
}

// --- mappa a blocchi annidata ---------------------------------------------------------------

/// Un blocco della mappa: posizione, misure, il nodo e quanto e' in fondo (0 = figli diretti).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Blocco {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub nodo: u32,
    pub fondo: u8,
    /// True se dentro ci sono altri blocchi (cartella abbastanza grande da aprirsi).
    pub aperto: bool,
}

/// La mappa del nodo `da` in `larghezza` x `altezza`: ogni cartella abbastanza grande (lati di
/// almeno `minimo`) si apre nei suoi figli, prima le piu' grandi, fino a `tetto` blocchi.
pub fn mappa(albero: &Albero, da: u32, larghezza: f64, altezza: f64, minimo: f64, tetto: usize) -> Vec<Blocco> {
    let mut out: Vec<Blocco> = Vec::new();
    let mut coda = std::collections::VecDeque::new();
    coda.push_back((da, 0.0f64, 0.0f64, larghezza, altezza, 0u8));
    while let Some((nodo, x, y, w, h, fondo)) = coda.pop_front() {
        let figli: Vec<u32> = albero.figli(nodo).filter(|&c| albero.nodo(c).is_some_and(|n| n.byte > 0)).collect();
        let pesi: Vec<f64> = figli.iter().map(|&c| albero.nodo(c).map_or(0.0, |n| n.byte as f64)).collect();
        for r in super::treemap(&pesi, w, h) {
            let Some(&c) = figli.get(r.indice) else { continue };
            let cartella = albero.nodo(c).is_some_and(|n| n.tipo == Tipo::Cartella);
            let apri = cartella && r.w >= minimo && r.h >= minimo && out.len() + coda.len() < tetto && fondo < 60;
            out.push(Blocco { x: x + r.x, y: y + r.y, w: r.w, h: r.h, nodo: c, fondo, aperto: apri });
            if apri {
                // un filo di margine: si vede dove finisce la cartella
                let m = if r.w > 8.0 && r.h > 8.0 { 1.0 } else { 0.0 };
                coda.push_back((c, x + r.x + m, y + r.y + m, r.w - 2.0 * m, r.h - 2.0 * m, fondo + 1));
            }
        }
    }
    out
}

/// Il blocco piu' in fondo che contiene il punto (x, y).
pub fn blocco_in(blocchi: &[Blocco], x: f64, y: f64) -> Option<&Blocco> {
    blocchi.iter().filter(|b| x >= b.x && x < b.x + b.w && y >= b.y && y < b.y + b.h).max_by_key(|b| b.fondo)
}

// --- dischi ------------------------------------------------------------------------------------

/// Un disco del computer: dove comincia, quanto e' grande e quanto e' libero.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unita {
    pub percorso: PathBuf,
    pub totale: u64,
    pub libero: u64,
}

/// I dischi da mostrare: le lettere su Windows; `/`, `/Volumes/*` sul Mac; `/`, `/home`,
/// `/media/*/*`, `/run/media/*/*` e `/mnt/*` su Linux (uno per disco vero).
pub fn unita() -> Vec<Unita> {
    if let Some(finte) = crate::innesto!("spazio.unita", Vec<Unita>) {
        return finte;
    }
    unita_vere()
}

#[cfg(windows)]
fn unita_vere() -> Vec<Unita> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetLogicalDrives};
    // SAFETY: nessun argomento
    let maschera = unsafe { GetLogicalDrives() };
    let mut out = Vec::new();
    for k in 0..26u32 {
        if maschera & (1 << k) == 0 {
            continue;
        }
        let lettera = char::from(b'A' + k as u8);
        let percorso = PathBuf::from(format!("{lettera}:\\"));
        let largo: Vec<u16> = percorso.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
        let (mut libero, mut totale) = (0u64, 0u64);
        // SAFETY: stringa terminata da zero; i puntatori indicano variabili nostre, il terzo e' nullo
        let ok = unsafe { GetDiskFreeSpaceExW(largo.as_ptr(), &mut libero, &mut totale, std::ptr::null_mut()) };
        // un lettore vuoto (DVD, schede) risponde di no: si salta
        if ok != 0 && totale > 0 {
            out.push(Unita { percorso, totale, libero });
        }
    }
    out
}

#[cfg(unix)]
fn unita_vere() -> Vec<Unita> {
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::MetadataExt;
    let mut candidati: Vec<PathBuf> = vec![PathBuf::from("/")];
    let figli = |p: &str| -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> =
            std::fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).collect();
        v.sort();
        v
    };
    if cfg!(target_os = "macos") {
        candidati.extend(figli("/Volumes"));
    } else {
        candidati.push(PathBuf::from("/home"));
        for base in ["/media", "/run/media"] {
            for utente in figli(base) {
                candidati.extend(figli(&utente.display().to_string()));
            }
        }
        candidati.extend(figli("/mnt"));
    }
    let mut visti = std::collections::HashSet::new();
    let mut out = Vec::new();
    for p in candidati {
        // un collegamento (/Volumes/Macintosh HD) porta a un disco gia' in elenco
        let Ok(m) = std::fs::symlink_metadata(&p) else { continue };
        if !m.is_dir() || !visti.insert(m.dev()) {
            continue;
        }
        let Ok(c) = std::ffi::CString::new(p.as_os_str().as_bytes()) else { continue };
        // SAFETY: statvfs scrive solo nella struttura che gli passiamo
        let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
            continue;
        }
        #[allow(clippy::unnecessary_cast)] // i tipi cambiano da un sistema all'altro
        let (totale, libero) =
            ((s.f_blocks as u64).saturating_mul(s.f_frsize as u64), (s.f_bavail as u64).saturating_mul(s.f_frsize as u64));
        if totale > 0 {
            out.push(Unita { percorso: p, totale, libero });
        }
    }
    out
}

#[cfg(not(any(windows, unix)))]
fn unita_vere() -> Vec<Unita> {
    Vec::new()
}

/// True per le cartelle che non si mandano al Cestino da qui nemmeno se lo si chiede: la radice di
/// un disco, la cartella di Windows e dei programmi, la cartella utente intera, quelle del sistema
/// su Linux e Mac. Un errore qui costerebbe il computer, non un file.
pub fn intoccabile(p: &Path) -> bool {
    let p = crate::sicuro::assoluto(p);
    if p.parent().is_none() {
        return true; // C:\ o /
    }
    let pulito = |s: &str| s.trim_end_matches(['\\', '/']).to_lowercase();
    let testo = pulito(&p.display().to_string());
    let mut vietate: Vec<String> = Vec::new();
    for v in ["SystemRoot", "windir", "ProgramFiles", "ProgramFiles(x86)", "ProgramW6432", "ProgramData", "USERPROFILE", "HOME"] {
        if let Some(x) = crate::ambiente::variabile_piena(v) {
            vietate.push(pulito(&x));
        }
    }
    if cfg!(windows) {
        if let Some(sistema) = crate::ambiente::variabile_piena("SystemDrive") {
            let d = pulito(&sistema);
            for c in ["windows", "program files", "program files (x86)", "programdata", "users", "recovery", "boot"] {
                vietate.push(format!("{d}\\{c}"));
            }
        }
    } else {
        for c in [
            "/bin", "/boot", "/dev", "/etc", "/home", "/lib", "/lib32", "/lib64", "/opt", "/proc", "/root", "/run",
            "/sbin", "/srv", "/sys", "/usr", "/var", "/applications", "/library", "/system", "/users", "/private",
            "/volumes",
        ] {
            vietate.push(c.to_string());
        }
    }
    vietate.contains(&testo)
}

/// True per quello che sta DENTRO le cartelle del sistema (Windows, Programmi, /usr, /etc...):
/// lì «Elimina per sempre» non si fa da qui, nemmeno su un file solo.
pub fn dentro_sistema(p: &Path) -> bool {
    const BARRA: char = '\\';
    let p = crate::sicuro::assoluto(p);
    let uniforme = |s: &str| s.replace('/', "\\").trim_end_matches(BARRA).to_lowercase();
    let testo = uniforme(&p.display().to_string());
    let mut radici: Vec<String> = Vec::new();
    if cfg!(windows) {
        for v in ["SystemRoot", "windir", "ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"] {
            if let Some(x) = crate::ambiente::variabile_piena(v) {
                radici.push(uniforme(&x));
            }
        }
        if let Some(d) = crate::ambiente::variabile_piena("SystemDrive") {
            let d = uniforme(&d);
            radici.extend(["windows", "program files", "program files (x86)", "recovery", "boot"].iter().map(|c| format!("{d}{BARRA}{c}")));
        }
    } else {
        radici.extend(
            ["/bin", "/boot", "/dev", "/etc", "/lib", "/lib32", "/lib64", "/proc", "/sbin", "/sys", "/usr", "/system", "/library", "/private/etc", "/private/var/db"]
                .iter()
                .map(|c| uniforme(c)),
        );
    }
    radici.iter().any(|r| !r.is_empty() && (testo == *r || testo.starts_with(&format!("{r}{BARRA}"))))
}

#[cfg(test)]
#[path = "prove_disco.rs"]
mod prove;
