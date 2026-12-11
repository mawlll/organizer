// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Media (`SchedaMedia`): film e serie, musica, audiolibri, libri, fumetti, foto. Riordino da
//! server multimediale, dati e copertine da internet, controllo della raccolta, info tecniche.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::{RichText, Ui};
use organizer_core::media::{self, Spostamento};
use organizer_core::raccolte::{self, Elemento};
use organizer_core::{ambiente, nuvola, online, t, tf, tmdb};

use super::con_cloud;
use crate::campi::Campi;
use crate::scheda::{Finestra, Scheda};
use crate::tabella::{self, Come, Tabella, Tag};

pub const TIPI: [&str; 6] = ["film e serie", "musica", "audiolibri", "libri", "fumetti e manga", "foto"];
/// il tipo per il nucleo, nell'ordine di [`TIPI`]
pub const CHIAVI: [&str; 6] = ["video", "musica", "audiolibri", "libri", "fumetti", "foto"];
pub const AZIONI: [&str; 4] =
    ["riordina in cartelle", "dati e copertine da internet", "controllo raccolta", "info tecniche"];
pub const LINGUE: [&str; 2] = ["it-IT", "en-US"];

/// La fonte dei dati online di ogni tipo (`FONTI` di Python).
pub fn fonte(tipo: &str) -> String {
    t(match tipo {
        "video" => {
            "TMDB (serve la tua chiave gratuita). This product uses the TMDB API but is not endorsed or certified by TMDB."
        }
        "musica" => "MusicBrainz e Cover Art Archive: album.nfo e cover.jpg.",
        "audiolibri" => "Open Library: metadata.opf e cover.jpg.",
        "libri" => "Open Library: .opf e copertina.",
        "fumetti" => "AniList (manga): ComicInfo.xml nei .cbz (originale al Cestino) e cover.jpg.",
        _ => "Le foto si ordinano per data di scatto: niente internet.",
    })
}

/// Un elemento da cercare online: un video, o un album/audiolibro/libro/fumetto.
#[derive(Debug, Clone)]
pub enum Unita {
    Video(media::Info),
    Raccolta(Elemento),
}

impl Unita {
    fn file(&self) -> &Path {
        match self {
            Unita::Video(i) => &i.file,
            Unita::Raccolta(e) => &e.file,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Candidati {
    Tmdb(Vec<tmdb::Candidato>),
    Online(Vec<online::Candidato>),
}

impl Candidati {
    fn len(&self) -> usize {
        match self {
            Candidati::Tmdb(v) => v.len(),
            Candidati::Online(v) => v.len(),
        }
    }

    /// (autore, titolo, anno) del candidato `i`.
    fn voce(&self, i: usize) -> Option<(String, String, String)> {
        match self {
            Candidati::Tmdb(v) => v.get(i).map(|c| (String::new(), c.titolo.clone(), c.anno.clone())),
            Candidati::Online(v) => v.get(i).map(|c| (c.autore.clone(), c.titolo.clone(), c.anno.clone())),
        }
    }

    /// «autore - titolo (anno)» (`_etichetta` di Python).
    pub fn etichetta(&self, i: usize) -> String {
        let Some((autore, titolo, anno)) = self.voce(i) else { return String::new() };
        let testa: Vec<&str> = [autore.as_str(), titolo.as_str()].into_iter().filter(|x| !x.is_empty()).collect();
        let anno = if anno.is_empty() { String::new() } else { format!(" ({anno})") };
        testa.join(" - ") + &anno
    }
}

/// Una riga di «dati e copertine da internet».
#[derive(Debug, Clone)]
pub struct Online {
    pub e: Unita,
    pub solo: bool,
    pub candidati: Candidati,
    pub scelto: Option<usize>,
    pub sicura: bool,
}

/// Cosa c'e' dietro una riga.
#[derive(Debug, Clone)]
pub enum Ogg {
    Sposta(Spostamento),
    /// controllo e info tecniche: solo da leggere
    Riga,
    /// indice in `online`
    Online(usize),
}

/// Il risultato di un'anteprima.
pub enum Risultato {
    Piano(Vec<Spostamento>),
    Righe(Vec<(String, String, String)>),
    Online(Vec<Online>, Option<Arc<tmdb::Tmdb>>),
}

pub struct Media {
    pub campi: Campi,
    pub tab: Tabella<Ogg>,
    pub online: Vec<Online>,
    /// (tipo, azione, cartella) dell'anteprima mostrata
    pub fatta: Option<(usize, usize, PathBuf)>,
    api: Option<Arc<tmdb::Tmdb>>,
    /// la riga di cui si sta scegliendo l'abbinamento, e la voce evidenziata
    pub scegli: Option<(usize, Option<usize>)>,
}

impl Default for Media {
    fn default() -> Self {
        let chiave = crate::tema::leggi_valore(&ambiente::cartella_dati(), "tmdb");
        Media {
            campi: Campi::nuovi()
                .con_scelta("tipo", &TIPI)
                .con_scelta("azione", &AZIONI)
                .con_testo("cartella", "")
                .con_testo("dest", "")
                .con_testo("chiave", &chiave)
                .con_scelta("lingua", &LINGUE),
            tab: Tabella::new(&["file o cartella", "risultato", "nota"], &[420.0, 470.0, 230.0]),
            online: Vec::new(),
            fatta: None,
            api: None,
            scegli: None,
        }
    }
}

/// Minuscole, solo lettere e cifre (`semplice` di Python).
fn semplice(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Gli elementi da cercare (`_unita` di Python): (elemento, da_solo nella sua cartella).
pub fn unita(tipo: &str, c: &Path) -> Vec<(Unita, bool)> {
    if tipo == "video" {
        return media::video(c, true).iter().map(|p| (Unita::Video(media::info_con_nfo(p)), false)).collect();
    }
    let letti: Vec<Elemento> =
        raccolte::elenco(c, tipo, true).iter().map(|p| raccolte::leggi(p, tipo, Some(c))).collect();
    // le cartelle nell'ordine in cui compaiono
    let mut ordine: Vec<PathBuf> = Vec::new();
    let mut per_cartella: HashMap<PathBuf, Vec<&Elemento>> = HashMap::new();
    for e in &letti {
        let sopra = e.file.parent().map(Path::to_path_buf).unwrap_or_default();
        if !per_cartella.contains_key(&sopra) {
            ordine.push(sopra.clone());
        }
        per_cartella.entry(sopra).or_default().push(e);
    }
    if tipo == "musica" || tipo == "audiolibri" {
        return ordine
            .iter()
            .filter_map(|k| per_cartella.get(k)?.iter().find(|e| !e.album.is_empty()))
            .map(|e| (Unita::Raccolta((*e).clone()), true))
            .collect();
    }
    let chiave = |e: &Elemento| if tipo == "fumetti" { e.album.to_lowercase() } else { e.titolo.to_lowercase() };
    letti
        .iter()
        .map(|e| {
            let sopra = e.file.parent().map(Path::to_path_buf).unwrap_or_default();
            let diverse: std::collections::HashSet<String> =
                per_cartella.get(&sopra).map(|v| v.iter().map(|x| chiave(x)).collect()).unwrap_or_default();
            (Unita::Raccolta(e.clone()), diverse.len() == 1)
        })
        .collect()
}

impl Media {
    fn tipo(&self) -> &'static str {
        CHIAVI.get(self.campi.indice("tipo")).copied().unwrap_or("video")
    }

    /// La spiegazione sotto i campi, secondo l'azione (`_cambio` di Python).
    pub fn nota(&self) -> String {
        match self.campi.indice("azione") {
            0 => t(
                "Struttura da server multimediale (Jellyfin, Emby, Plex, Audiobookshelf, Komga). Annullabile dal Registro.",
            ),
            1 => fonte(self.tipo()) + &t(" Esce solo il titolo cercato; i file esistenti non si toccano."),
            2 => t("Cosa manca, numeri saltati, doppioni. Non cambia niente."),
            _ => t("Durata, formato, risoluzione, pagine. Non cambia niente."),
        }
    }

    /// Tipo o azione cambiati: l'anteprima vecchia non vale piu'.
    pub fn cambio(&mut self, f: &Finestra) {
        self.tab.svuota(f, self.campi.firma());
        self.online.clear();
        self.fatta = None;
        self.scegli = None;
    }

    fn cosa(e: &Unita) -> String {
        match e {
            Unita::Raccolta(el) if el.tipo == "musica" || el.tipo == "audiolibri" => {
                el.file.parent().map(|p| p.display().to_string()).unwrap_or_default()
            }
            _ => e.file().display().to_string(),
        }
    }

    pub fn anteprima(&mut self, f: &mut Finestra) {
        let Some(c) = self.campi.cartella_valida("cartella", f, "cartella") else { return };
        let (ti, a) = (self.campi.indice("tipo"), self.campi.indice("azione"));
        let tipo = self.tipo();
        let dest = self.campi.testo("dest");
        let dest = (!dest.trim_matches('"').is_empty()).then(|| PathBuf::from(dest.trim_matches('"')));
        let mut api = None;
        if a == 1 {
            if tipo == "foto" {
                f.avviso(&t("Media"), t("Per le foto non ci sono dati da internet."));
                return;
            }
            if tipo == "video" {
                let chiave = self.campi.testo("chiave");
                match tmdb::Tmdb::nuovo(&chiave, self.campi.scelta("lingua")) {
                    Ok(x) => api = Some(Arc::new(x)),
                    Err(e) => {
                        f.attenzione("TMDB", e.to_string());
                        return;
                    }
                }
                // la ricerca va lo stesso; la chiave si salva la prossima volta
                let _ = crate::tema::salva_valore(&ambiente::cartella_dati(), "tmdb", &chiave);
            }
        }
        let c2 = c.clone();
        let titolo = if a == 1 { t("Ricerca online") } else { t("Anteprima") };
        f.in_fondo::<Media, (Risultato, usize)>(
            &titolo,
            true,
            move |ferma, av| {
                let g = av.come_fn();
                let r = match a {
                    0 if tipo == "video" => {
                        Risultato::Piano(media::piano_riordino(&c2, dest.as_deref(), Some(ferma), Some(&g)))
                    }
                    0 => Risultato::Piano(raccolte::piano_riordino(&c2, tipo, dest.as_deref(), Some(ferma), Some(&g))),
                    1 => Risultato::Online(cerca_online(tipo, &c2, api.as_deref(), ferma, &g)?, api),
                    2 => {
                        let righe = if tipo == "video" {
                            media::controllo(&c2, Some(ferma), Some(&g))
                        } else {
                            raccolte::controllo(&c2, tipo, Some(ferma), Some(&g))
                        };
                        Risultato::Righe(righe.into_iter().map(|(a, b)| (a, b, String::new())).collect())
                    }
                    _ => Risultato::Righe(info(tipo, &c2, ferma, &g)),
                };
                Ok((r, nuvola::saltati()))
            },
            move |s, (r, cloud), f| {
                s.tab.svuota(f, s.campi.firma());
                s.online.clear();
                s.fatta = Some((ti, a, c));
                match r {
                    Risultato::Piano(piano) => {
                        let (mut buoni, mut storti) = (0usize, 0usize);
                        for sp in piano {
                            let extra = if sp.extra.is_empty() {
                                String::new()
                            } else {
                                tf("+ {0} file collegati", &[&sp.extra.len()])
                            };
                            let dove = if sp.a == sp.da { String::new() } else { sp.a.display().to_string() };
                            let problema = !sp.nota.is_empty();
                            if problema {
                                storti += 1
                            } else {
                                buoni += 1
                            }
                            let nota = if problema { sp.nota.clone() } else { extra };
                            let come = Come::default().bloccato(problema).tag(if problema {
                                Tag::Problema
                            } else {
                                Tag::Nessuno
                            });
                            let da = sp.da.display().to_string();
                            s.tab.aggiungi(Ogg::Sposta(sp), vec![da, dove, nota], come);
                        }
                        f.stato(con_cloud(tf("{0} da spostare, {1} da sistemare.", &[&buoni, &storti]), cloud));
                    }
                    Risultato::Righe(righe) => {
                        let n = righe.len();
                        for (cosa, testo, nota) in righe {
                            s.tab.aggiungi(Ogg::Riga, vec![cosa, testo, nota], Come::default().bloccato(true));
                        }
                        let testo = if n > 0 { tf("{0} righe.", &[&n]) } else { t("Niente da segnalare.") };
                        f.stato(con_cloud(testo, cloud));
                    }
                    Risultato::Online(voci, api) => {
                        s.api = api;
                        let n = voci.len();
                        for (i, r) in voci.iter().enumerate() {
                            s.riga_online(i, r);
                        }
                        s.online = voci;
                        f.stato(con_cloud(
                            tf(
                                "{0} trovati. Spuntati solo gli abbinamenti col titolo identico: controlla gli altri.",
                                &[&n],
                            ),
                            cloud,
                        ));
                    }
                }
            },
        );
    }

    fn riga_online(&mut self, i: usize, r: &Online) {
        let risultato = r.scelto.map(|k| r.candidati.etichetta(k)).unwrap_or_default();
        let nota = if r.sicura {
            String::new()
        } else if r.scelto.is_some() {
            t("da controllare")
        } else {
            t("non trovato")
        };
        let come = Come::default().attivo(r.sicura).bloccato(r.scelto.is_none()).tag(if r.sicura {
            Tag::Nessuno
        } else {
            Tag::Problema
        });
        self.tab.aggiungi(Ogg::Online(i), vec![Self::cosa(&r.e), risultato, nota], come);
    }

    /// «Cambia abbinamento»: apre la scelta fra i risultati della riga selezionata.
    pub fn cambia_abbinamento(&mut self, f: &mut Finestra) {
        let sel = self.tab.selezionate();
        let riga = match (sel.as_slice(), &self.fatta) {
            ([i], Some((_, 1, _))) => Some(*i),
            _ => None,
        };
        let buona = riga.and_then(|i| match self.tab.righe.get(i).map(|r| &r.ogg) {
            Some(Ogg::Online(k)) => self.online.get(*k).filter(|o| o.candidati.len() > 0).map(|_| i),
            _ => None,
        });
        match buona {
            Some(i) => self.scegli = Some((i, None)),
            None => f.avviso(&t("Media"), t("Seleziona una riga di 'dati e copertine da internet' con dei risultati.")),
        }
    }

    /// Usa il candidato `k` per la riga `i` (il «Usa questo» della finestra di scelta).
    pub fn usa_candidato(&mut self, i: usize, k: usize) {
        let Some(Ogg::Online(o)) = self.tab.righe.get(i).map(|r| r.ogg.clone()) else { return };
        let Some(r) = self.online.get_mut(o) else { return };
        if k >= r.candidati.len() {
            return;
        }
        r.scelto = Some(k);
        r.sicura = true;
        let etichetta = r.candidati.etichetta(k);
        if let Some(riga) = self.tab.righe.get_mut(i) {
            riga.valori[1] = etichetta;
            riga.valori[2] = t("scelto a mano");
            riga.tag = Tag::Nessuno;
            riga.bloccato = false;
            riga.attivo = true;
        }
        self.scegli = None;
    }

    pub fn esegui(&mut self, f: &mut Finestra) {
        let Some((ti, a, _)) = self.fatta.clone() else {
            f.avviso(&t("Media"), t("Prima l'anteprima."));
            return;
        };
        if a > 1 {
            f.avviso(&t("Media"), t("Questa azione mostra soltanto: non c'è niente da eseguire."));
            return;
        }
        if (ti, a) != (self.campi.indice("tipo"), self.campi.indice("azione")) {
            f.avviso(&t("Media"), t("Rifai l'anteprima."));
            return;
        }
        let firma = self.campi.firma();
        let scelti: Vec<Ogg> = self.tab.scelti(f, &firma).into_iter().cloned().collect();
        if scelti.is_empty() {
            return;
        }
        let domanda = if a == 0 {
            tf("Spostare {0} elementi?", &[&scelti.len()])
        } else {
            tf("Scaricare dati per {0} elementi?", &[&scelti.len()])
        };
        if a == 0 {
            let piano: Vec<Spostamento> = scelti
                .into_iter()
                .filter_map(|o| match o {
                    Ogg::Sposta(s) => Some(s),
                    _ => None,
                })
                .collect();
            f.chiedi::<Media>(&t("Media"), domanda, move |_, f| {
                f.in_fondo::<Media, usize>(
                    &t("Riordino"),
                    true,
                    move |ferma, av| {
                        let g = av.come_fn();
                        media::esegui_riordino(&piano, Some(ferma), Some(&g))
                    },
                    |s, n, f| {
                        s.tab.svuota(f, s.campi.firma());
                        s.fatta = None;
                        f.stato(tf("Spostati {0} file. Annullabile dal Registro.", &[&n]));
                    },
                );
            });
            return;
        }
        let lista: Vec<Online> = scelti
            .into_iter()
            .filter_map(|o| match o {
                Ogg::Online(k) => self.online.get(k).cloned(),
                _ => None,
            })
            .collect();
        let api = self.api.clone();
        f.chiedi::<Media>(&t("Media"), domanda, move |_, f| {
            f.in_fondo::<Media, (usize, Vec<String>)>(
                &t("Scarico"),
                true,
                move |ferma, av| {
                    let g = av.come_fn();
                    let (mut nuovi, mut errori) = (0usize, Vec::new());
                    for (i, r) in lista.iter().enumerate() {
                        if ferma.richiesto() {
                            break;
                        }
                        let esito = match (&r.e, &r.candidati, r.scelto, &api) {
                            (Unita::Video(info), Candidati::Tmdb(c), Some(k), Some(api)) => match c.get(k) {
                                Some(cand) => tmdb::scarica_dati(api, info, cand.id).map(|v| v.len()),
                                None => Ok(0),
                            },
                            (Unita::Raccolta(e), Candidati::Online(c), Some(k), _) => match c.get(k) {
                                Some(cand) => online::scarica_dati(e, cand, r.solo).map(|v| v.len()),
                                None => Ok(0),
                            },
                            _ => Ok(0),
                        };
                        match esito {
                            Ok(n) => nuovi += n,
                            Err(e) => errori.push(format!("{}: {e}", Self::cosa(&r.e))),
                        }
                        g(i + 1, lista.len());
                    }
                    Ok((nuovi, errori))
                },
                |_, (n, errori), f| {
                    let mut stato = tf("File scritti: {0}.", &[&n]);
                    if !errori.is_empty() {
                        stato.push_str(&tf(" Errori: {0}.", &[&errori.len()]));
                    }
                    f.stato(stato);
                    if !errori.is_empty() {
                        let primi: Vec<&str> = errori.iter().take(20).map(String::as_str).collect();
                        f.attenzione(&t("Media"), primi.join("\n"));
                    }
                },
            );
        });
    }

    /// «Salva elenco CSV»: l'elenco com'e', con le intestazioni italiane come in Python.
    pub fn csv(&mut self, f: &mut Finestra) {
        if self.tab.is_empty() {
            return;
        }
        let Some(dest) = tabella::salva_file("organizer.csv", "CSV", "csv") else { return };
        let righe: Vec<Vec<String>> = self.tab.righe.iter().map(|r| r.valori.clone()).collect();
        match media::esporta_csv(&righe, &self.tab.colonne, &dest) {
            Ok(p) => f.stato(tf("Salvato: {0}", &[&p.display()])),
            Err(e) => f.mostra_errore(&t("Salva elenco CSV"), e),
        }
    }

    fn disegna_scelta(&mut self, ui: &mut Ui, f: &Finestra) {
        let Some((i, evidenziata)) = self.scegli else { return };
        let Some(Ogg::Online(k)) = self.tab.righe.get(i).map(|r| r.ogg.clone()) else {
            self.scegli = None;
            return;
        };
        let Some(r) = self.online.get(k) else { return };
        let voci: Vec<String> = (0..r.candidati.len()).map(|c| r.candidati.etichetta(c)).collect();
        let p = f.palette();
        let mut aperta = true;
        let mut scelta = evidenziata;
        let mut usa = None;
        egui::Window::new(t("Scegli l'abbinamento")).open(&mut aperta).collapsible(false).show(ui.ctx(), |ui| {
            egui::ScrollArea::vertical().max_height(260.0).show(ui, |ui| {
                for (c, v) in voci.iter().enumerate() {
                    let r = ui.selectable_label(scelta == Some(c), v);
                    if r.clicked() {
                        scelta = Some(c);
                    }
                    if r.double_clicked() {
                        usa = Some(c);
                    }
                }
            });
            ui.add_space(6.0);
            if ui
                .add(crate::pulsanti::Pulsante::new(t("Usa questo"), p).stile(crate::pulsanti::Stile::Accento))
                .clicked()
            {
                usa = scelta;
            }
        });
        match (aperta, usa) {
            (_, Some(c)) => self.usa_candidato(i, c),
            (false, _) => self.scegli = None,
            _ => self.scegli = Some((i, scelta)),
        }
    }
}

/// La ricerca online, un elemento per volta, con la memoria delle ricerche uguali.
fn cerca_online(
    tipo: &str,
    c: &Path,
    api: Option<&tmdb::Tmdb>,
    ferma: &organizer_core::Ferma,
    g: &(dyn Fn(usize, usize) + Sync),
) -> organizer_core::Esito<Vec<Online>> {
    let elenco = unita(tipo, c);
    let mut memo: HashMap<(String, String, String, String), Candidati> = HashMap::new();
    let mut out = Vec::new();
    for (i, (e, solo)) in elenco.iter().enumerate() {
        if ferma.richiesto() {
            break;
        }
        let (tipo_e, titolo, anno, autore) = match e {
            Unita::Video(v) => (v.tipo.nome().to_string(), v.titolo.clone(), v.anno.clone(), String::new()),
            Unita::Raccolta(el) => {
                let titolo = if matches!(el.tipo.as_str(), "musica" | "audiolibri" | "fumetti") {
                    el.album.clone()
                } else {
                    el.titolo.clone()
                };
                (el.tipo.clone(), titolo, el.anno.clone(), el.autore.clone())
            }
        };
        let k = (tipo_e.clone(), titolo.clone(), anno.clone(), autore);
        let cand = match memo.get(&k) {
            Some(x) => x.clone(),
            None => {
                let x = match (e, api) {
                    (Unita::Video(v), Some(api)) => Candidati::Tmdb(api.cerca(v)?),
                    (Unita::Raccolta(el), _) => Candidati::Online(online::cerca(el)?),
                    (Unita::Video(_), None) => Candidati::Tmdb(Vec::new()),
                };
                memo.insert(k, x.clone());
                x
            }
        };
        let primo = cand.voce(0);
        let sicura = primo.as_ref().is_some_and(|(_, t0, a0)| {
            semplice(t0) == semplice(&titolo) && !(tipo_e == "film" && !anno.is_empty() && *a0 != anno)
        });
        let scelto = primo.map(|_| 0);
        out.push(Online { e: e.clone(), solo: *solo, candidati: cand, scelto, sicura });
        g(i + 1, elenco.len());
    }
    Ok(out)
}

/// «info tecniche»: (file, riassunto, nota) per ogni elemento.
fn info(
    tipo: &str,
    c: &Path,
    ferma: &organizer_core::Ferma,
    g: &(dyn Fn(usize, usize) + Sync),
) -> Vec<(String, String, String)> {
    let lista = if tipo == "video" { media::video(c, true) } else { raccolte::elenco(c, tipo, true) };
    let mut out = Vec::new();
    for (i, p) in lista.iter().enumerate() {
        if ferma.richiesto() {
            break;
        }
        let nome = p.display().to_string();
        if tipo == "video" {
            // solo cloud: leggerne l'intestazione lo scarica, quindi niente riga (contato)
            if nuvola::da_saltare(p) {
                g(i + 1, lista.len());
                continue;
            }
            match media::info_tecniche(p) {
                Ok(d) => {
                    let pezzi: Vec<&str> = [d.risoluzione.as_str(), d.video.as_str(), d.durata.as_str()]
                        .into_iter()
                        .filter(|x| !x.is_empty())
                        .collect();
                    let sub =
                        if d.sottotitoli.is_empty() { String::new() } else { format!(" | sub: {}", d.sottotitoli) };
                    out.push((nome, pezzi.join(" | "), format!("audio: {}{sub}", d.audio)));
                }
                Err(e) => out.push((nome, String::new(), tf("non leggibile ({0})", &[&e]))),
            }
        } else {
            out.push((nome, raccolte::info_tecniche(p, tipo), String::new()));
        }
        g(i + 1, lista.len());
    }
    out
}

impl Scheda for Media {
    fn titolo(&self) -> &'static str {
        "Media"
    }

    fn sezione(&self) -> &'static str {
        "Media"
    }

    fn apri_cartella(&mut self, cartella: &Path) {
        self.campi.metti_testo("cartella", &cartella.display().to_string());
    }

    crate::usa_campi!();

    fn disegna(&mut self, ui: &mut Ui, f: &mut Finestra) {
        let p = f.palette();
        let mut cambiato = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(t("Cosa"));
            cambiato |= self.campi.tendina(ui, "tipo", "", 150.0);
            cambiato |= self.campi.tendina(ui, "azione", &t("azione"), 230.0);
        });
        if cambiato {
            self.cambio(f);
        }
        self.campi.cartella(ui, p, "cartella", &t("Cartella"));
        self.campi.cartella(ui, p, "dest", &t("Riordina in (vuoto = qui)"));
        ui.horizontal_wrapped(|ui| {
            ui.label(t("Online"));
            self.campi.segreto(ui, "chiave", &t("chiave TMDB"), 260.0);
            self.campi.tendina(ui, "lingua", &t("lingua"), 70.0);
        });
        ui.label(RichText::new(self.nota()).color(p.muto));
        ui.add_space(6.0);
        let voci = ["Cambia abbinamento", "Salva elenco CSV", "Anteprima", "Esegui gli spuntati"];
        match Tabella::<()>::pulsanti(ui, p, &voci, true) {
            Some(0) => self.cambia_abbinamento(f),
            Some(1) => self.csv(f),
            Some(2) => self.anteprima(f),
            Some(3) => self.esegui(f),
            _ => {}
        }
        self.tab.disegna(ui, p, f);
        self.disegna_scelta(ui, f);
    }
}

#[cfg(test)]
#[path = "prove/media.rs"]
mod prove;
