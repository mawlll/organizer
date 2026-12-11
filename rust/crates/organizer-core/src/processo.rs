// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Comandi esterni (winget, apt, schtasks, launchctl, 7z...): il `subprocess.run` di Python.
//!
//! Sempre senza finestra di console su Windows, con l'uscita raccolta e un tempo massimo.
//! Nei collaudi nessun comando vero: `Prova::innesta("processo.esegui", finto)` e
//! `Prova::innesta("processo.trova", finto)` mettono al loro posto due funzioni finte.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use crate::ambiente;

/// Com'e' finito un comando.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Uscita {
    /// Codice di uscita; `None` se il processo e' stato chiuso da un segnale.
    pub codice: Option<i32>,
    pub out: String,
    pub err: String,
}

impl Uscita {
    /// True se il comando e' finito con codice 0.
    pub fn riuscito(&self) -> bool {
        self.codice == Some(0)
    }
}

/// Come lanciare un comando.
#[derive(Debug, Clone, Default)]
pub struct Opzioni {
    /// Tempo massimo; scaduto, il processo viene chiuso e l'errore e' `TimedOut`.
    pub attesa: Option<Duration>,
    /// Cartella di lavoro.
    pub cartella: Option<PathBuf>,
    /// Variabili d'ambiente da aggiungere (`Some`) o togliere (`None`).
    pub ambiente: Vec<(String, Option<String>)>,
    /// Testo da passare sull'ingresso del comando.
    pub ingresso: Option<Vec<u8>>,
}

/// Il comando finto dei collaudi.
pub type EseguiFinto = Arc<dyn Fn(&[String], &Opzioni) -> io::Result<Uscita> + Send + Sync>;
/// Il `shutil.which` finto dei collaudi.
pub type TrovaFinto = Arc<dyn Fn(&str) -> Option<PathBuf> + Send + Sync>;

/// L'`apri` finto dei collaudi: riceve il percorso invece di aprirlo.
pub type ApriFinto = Arc<dyn Fn(&Path) -> io::Result<()> + Send + Sync>;

/// Apre un file o una cartella col programma predefinito del sistema (`apri` di Python:
/// `os.startfile`, `open`, `xdg-open`). Non aspetta: il programma resta aperto da solo.
pub fn apri(percorso: &Path) -> io::Result<()> {
    if let Some(finto) = crate::innesto!("processo.apri", ApriFinto) {
        return finto(percorso);
    }
    let programma = match ambiente::sistema() {
        ambiente::Sistema::Windows => "explorer",
        ambiente::Sistema::Mac => "open",
        _ => "xdg-open",
    };
    let mut c = Command::new(programma);
    c.arg(percorso).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    let mut figlio = c.spawn()?;
    // raccolto in un filo a parte: niente processi morti appesi, e la finestra non aspetta
    std::thread::spawn(move || figlio.wait());
    Ok(())
}

/// Il lancio finto in una finestra nera dei collaudi: riceve il comando.
pub type ConsoleFinto = Arc<dyn Fn(&[String]) -> io::Result<()> + Send + Sync>;

/// Lancia `comando` in una finestra di console nuova e non aspetta (`CREATE_NEW_CONSOLE` di
/// Python): winget e lo script d'installazione mostrano li' il loro avanzamento.
pub fn avvia_in_console(comando: &[String]) -> io::Result<()> {
    if let Some(finto) = crate::innesto!("processo.console", ConsoleFinto) {
        return finto(comando);
    }
    let Some((programma, argomenti)) = comando.split_first() else {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "comando vuoto"));
    };
    let mut c = Command::new(programma);
    c.args(argomenti);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
        c.creation_flags(CREATE_NEW_CONSOLE);
    }
    let mut figlio = c.spawn()?;
    std::thread::spawn(move || figlio.wait());
    Ok(())
}

/// Lancia `comando` (programma + argomenti), aspetta al massimo `attesa` e ne raccoglie l'uscita.
/// Errori: programma che non c'e' = `NotFound`, tempo scaduto = `TimedOut`.
pub fn esegui(comando: &[&str], attesa: Option<Duration>) -> io::Result<Uscita> {
    let comando: Vec<String> = comando.iter().map(|s| s.to_string()).collect();
    esegui_con(&comando, &Opzioni { attesa, ..Opzioni::default() })
}

/// Come [`esegui`], con tutte le opzioni.
pub fn esegui_con(comando: &[String], opzioni: &Opzioni) -> io::Result<Uscita> {
    if let Some(finto) = crate::innesto!("processo.esegui", EseguiFinto) {
        return finto(comando, opzioni);
    }
    let Some((programma, argomenti)) = comando.split_first() else {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "comando vuoto"));
    };
    let mut c = Command::new(programma);
    c.args(argomenti);
    c.stdout(Stdio::piped()).stderr(Stdio::piped());
    c.stdin(if opzioni.ingresso.is_some() { Stdio::piped() } else { Stdio::null() });
    if let Some(cartella) = &opzioni.cartella {
        c.current_dir(cartella);
    }
    for (nome, valore) in &opzioni.ambiente {
        match valore {
            Some(v) => c.env(nome, v),
            None => c.env_remove(nome),
        };
    }
    senza_finestra(&mut c);
    let mut figlio = c.spawn()?;

    if let (Some(dati), Some(mut ingresso)) = (opzioni.ingresso.clone(), figlio.stdin.take()) {
        // in un filo a parte: un comando che non legge l'ingresso non deve bloccare la raccolta
        std::thread::spawn(move || {
            let _ = ingresso.write_all(&dati);
        });
    }
    let out = raccogli(figlio.stdout.take());
    let err = raccogli(figlio.stderr.take());

    let scadenza = opzioni.attesa.map(|a| Instant::now() + a);
    let stato = loop {
        match figlio.try_wait()? {
            Some(stato) => break stato,
            None => {
                if scadenza.is_some_and(|s| Instant::now() >= s) {
                    let _ = figlio.kill();
                    let _ = figlio.wait();
                    return Err(io::Error::new(io::ErrorKind::TimedOut, format!("tempo scaduto: {programma}")));
                }
                std::thread::sleep(Duration::from_millis(15));
            }
        }
    };
    // il processo e' finito: l'uscita arriva subito; il tetto serve solo se un nipote tiene aperto il tubo
    let tetto = Duration::from_secs(5);
    let out = out.recv_timeout(tetto).unwrap_or_default();
    let err = err.recv_timeout(tetto).unwrap_or_default();
    Ok(Uscita { codice: stato.code(), out: decodifica(&out), err: decodifica(&err) })
}

fn raccogli<R: Read + Send + 'static>(flusso: Option<R>) -> mpsc::Receiver<Vec<u8>> {
    let (manda, ricevi) = mpsc::channel();
    std::thread::spawn(move || {
        let mut dati = Vec::new();
        if let Some(mut f) = flusso {
            let _ = f.read_to_end(&mut dati);
        }
        let _ = manda.send(dati);
    });
    ricevi
}

#[cfg(windows)]
fn senza_finestra(c: &mut Command) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    c.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn senza_finestra(_c: &mut Command) {}

/// UTF-8 se lo e'; altrimenti, su Windows, la codifica del sistema (come `text=True` di Python).
fn decodifica(dati: &[u8]) -> String {
    match std::str::from_utf8(dati) {
        Ok(s) => s.to_string(),
        Err(_) => dalla_codifica_di_sistema(dati).unwrap_or_else(|| String::from_utf8_lossy(dati).into_owned()),
    }
}

#[cfg(windows)]
fn dalla_codifica_di_sistema(dati: &[u8]) -> Option<String> {
    use windows_sys::Win32::Globalization::{CP_ACP, MultiByteToWideChar};
    let lunghezza = i32::try_from(dati.len()).ok()?;
    if lunghezza == 0 {
        return Some(String::new());
    }
    // SAFETY: `dati` e' valido per `lunghezza` byte; con uscita nulla e 0 la funzione conta soltanto.
    let serve = unsafe { MultiByteToWideChar(CP_ACP, 0, dati.as_ptr(), lunghezza, std::ptr::null_mut(), 0) };
    if serve <= 0 {
        return None;
    }
    let mut larghi = vec![0u16; usize::try_from(serve).ok()?];
    // SAFETY: `larghi` ha esattamente `serve` posti, quelli chiesti dalla chiamata precedente.
    let scritti = unsafe { MultiByteToWideChar(CP_ACP, 0, dati.as_ptr(), lunghezza, larghi.as_mut_ptr(), serve) };
    if scritti <= 0 {
        return None;
    }
    larghi.truncate(usize::try_from(scritti).ok()?);
    Some(String::from_utf16_lossy(&larghi))
}

#[cfg(not(windows))]
fn dalla_codifica_di_sistema(_dati: &[u8]) -> Option<String> {
    None
}

/// Il percorso di un programma cercato nel PATH (`shutil.which`); `None` se non c'e'.
pub fn trova(nome: &str) -> Option<PathBuf> {
    if let Some(finto) = crate::innesto!("processo.trova", TrovaFinto) {
        return finto(nome);
    }
    if nome.is_empty() {
        return None;
    }
    let diretto = Path::new(nome);
    if diretto.components().count() > 1 {
        return candidati(diretto).into_iter().find(|p| eseguibile(p));
    }
    let percorsi = ambiente::variabile("PATH")?;
    let separatore = if cfg!(windows) { ';' } else { ':' };
    percorsi
        .split(separatore)
        .filter(|c| !c.is_empty())
        .flat_map(|cartella| candidati(&Path::new(cartella.trim_matches('"')).join(nome)))
        .find(|p| eseguibile(p))
}

/// Su Windows un nome senza estensione si prova con quelle di PATHEXT (.exe, .cmd...).
fn candidati(p: &Path) -> Vec<PathBuf> {
    if !cfg!(windows) {
        return vec![p.to_path_buf()];
    }
    let estensioni = ambiente::variabile_piena("PATHEXT").unwrap_or_else(|| ".COM;.EXE;.BAT;.CMD".to_string());
    let nome = p.to_string_lossy().to_lowercase();
    let mut tutti = Vec::new();
    if estensioni.split(';').any(|e| !e.is_empty() && nome.ends_with(&e.to_lowercase())) {
        tutti.push(p.to_path_buf());
    }
    for e in estensioni.split(';').filter(|e| !e.is_empty()) {
        let mut con = p.as_os_str().to_os_string();
        con.push(e);
        tutti.push(PathBuf::from(con));
    }
    tutti
}

#[cfg(unix)]
fn eseguibile(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p).map(|m| m.is_file() && m.permissions().mode() & 0o111 != 0).unwrap_or(false)
}

#[cfg(not(unix))]
fn eseguibile(p: &Path) -> bool {
    p.is_file()
}

#[cfg(test)]
mod prove {
    use super::*;
    use crate::prova::Prova;

    #[test]
    fn comando_finto_al_posto_di_quello_vero() {
        let p = Prova::nuova();
        let finto: EseguiFinto =
            Arc::new(|comando, _| Ok(Uscita { codice: Some(3), out: comando.join(" "), err: String::new() }));
        p.innesta("processo.esegui", finto);
        let u = esegui(&["winget", "--version"], None).unwrap();
        assert_eq!(u.codice, Some(3));
        assert_eq!(u.out, "winget --version");
        assert!(!u.riuscito());
    }

    #[test]
    fn trova_finto() {
        let p = Prova::nuova();
        let finto: TrovaFinto = Arc::new(|nome| (nome == "apt").then(|| PathBuf::from("/usr/bin/apt")));
        p.innesta("processo.trova", finto);
        assert_eq!(trova("apt"), Some(PathBuf::from("/usr/bin/apt")));
        assert_eq!(trova("pacman"), None);
    }

    #[test]
    fn programma_che_non_esiste() {
        let _p = Prova::nuova();
        let e = esegui(&["organizer-comando-che-non-esiste-7f3a"], None).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::NotFound);
        assert_eq!(trova("organizer-comando-che-non-esiste-7f3a"), None);
        assert!(esegui(&[], None).is_err());
    }

    #[test]
    fn comando_vero_con_uscita_e_codice() {
        let _p = Prova::nuova();
        let (comando, atteso): (Vec<&str>, &str) = if cfg!(windows) {
            (vec!["cmd", "/c", "echo ciao& exit 4"], "ciao")
        } else {
            (vec!["sh", "-c", "echo ciao; exit 4"], "ciao")
        };
        let u = esegui(&comando, Some(Duration::from_secs(30))).unwrap();
        assert_eq!(u.codice, Some(4));
        assert_eq!(u.out.trim(), atteso);
        assert!(trova(comando[0]).is_some());
    }

    #[test]
    fn tempo_scaduto_chiude_il_processo() {
        let _p = Prova::nuova();
        let comando: Vec<&str> = if cfg!(windows) {
            vec!["powershell", "-NoProfile", "-Command", "Start-Sleep -Seconds 20"]
        } else {
            vec!["sh", "-c", "sleep 20"]
        };
        let inizio = Instant::now();
        let e = esegui(&comando, Some(Duration::from_millis(400))).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::TimedOut);
        assert!(inizio.elapsed() < Duration::from_secs(15));
    }

    #[test]
    fn decodifica_utf8_e_non() {
        assert_eq!(decodifica("città".as_bytes()), "città");
        assert!(!decodifica(&[b'a', 0xE8, b'b']).is_empty());
    }
}
