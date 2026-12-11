# Organizer in Rust: regole della riscrittura

Guida comune per chi porta un pezzo di Organizer da Python a Rust. Leggila tutta prima di scrivere.

## Obiettivo

Riscrivere TUTTO Organizer in Rust con **lo stesso comportamento** della versione Python 0.10.0
(`strumenti/`), dando la priorita' alla **stabilita' delle funzioni**: un file di chi usa il
programma non deve mai andare perso, sovrascritto o spostato dove non si puo' riprendere.

- La versione Python e' il riferimento e **non si tocca** (ne' `strumenti/`, ne' `sito/`, ne' i collaudi).
- Parita' prima di tutto: stessi risultati, stessi messaggi, stessi formati su disco, stessi casi limite.
  Niente funzioni nuove, niente «miglioramenti» di comportamento. Un difetto vero trovato in Python
  si corregge in Rust **e si scrive nel rapporto finale**.
- Nel dubbio su cosa fa Python, **chiedilo a Python** (vedi «Python come oracolo»), non indovinare.

## Dove sta cosa

```
rust/
  Cargo.toml                 workspace (non toccarlo)
  PORTING.md                 questa guida
  lingue/<codice>.json       cataloghi delle 26 lingue {italiano: tradotto} (non toccarli)
  crates/organizer-core/     il nucleo: un modulo per ogni file di strumenti/core
    Cargo.toml               un feature per modulo (tocca solo la TUA riga, vedi sotto)
    src/lib.rs               elenco dei moduli (gia' completo: non toccarlo)
    src/ambiente.rs base.rs lingua/ processo.rs prova.rs     fondamenta (non toccarle)
    src/<modulo>/mod.rs      il tuo modulo (puoi dividerlo in altri file nella sua cartella)
    src/<modulo>/prove.rs    i suoi collaudi  (`#[cfg(test)] mod prove;` in fondo a mod.rs)
  crates/organizer/          il programma (finestra + riga di comando)
  crates/organizer-sito/     generatore del sito
  xtask/                     attrezzi di sviluppo (lingue, rilascio)
```

Un modulo Python `strumenti/core/x.py` diventa `crates/organizer-core/src/x/mod.rs`, con gli stessi
nomi di funzioni, costanti e tipi (in italiano, `snake_case`; una funzione privata `_nome` di Python
diventa `nome` senza `pub`, o `pub(crate)`/`pub` se la usano altri moduli o la finestra).
I commenti e i docstring si portano (in italiano, spiegano il perche').
Ogni file comincia con le due righe:

```rust
// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
```

## Compilare e collaudare (ognuno per conto suo)

Piu' persone lavorano insieme sullo stesso crate: ogni modulo e' dietro un **feature** col suo nome,
cosi' il codice a meta' degli altri non ti blocca. Usa SEMPRE i tuoi feature e una cartella `target`
tua (niente attese sul lucchetto di cargo):

```bash
export PATH="$HOME/.cargo/bin:$PATH"
cd /c/_docker/_Windows/organizer/rust
export CARGO_TARGET_DIR=C:/_docker/_Windows/organizer/rust/target-<tuo-gruppo>
cargo test   -p organizer-core --no-default-features --features <tuoi,feature> 2>&1 | tail -40
cargo clippy -p organizer-core --no-default-features --features <tuoi,feature> --all-targets 2>&1 | grep -E "^(warning|error)" -A6
rustfmt --edition 2024 crates/organizer-core/src/<modulo>/*.rs      # SOLO i tuoi file (mai `cargo fmt`)
```

- La prima compilazione delle librerie dura qualche minuto: dai al comando un tempo massimo di 600000 ms.
- Finito = collaudi verdi **due volte di fila**, clippy senza avvisi nei tuoi file, file formattati.
  Gli avvisi «unused dependency» del manifest non contano.
- Non lanciare mai `cargo` senza `--no-default-features` finche' la riscrittura non e' finita
  (il default accende tutti i moduli, anche quelli che non esistono ancora).

### Cargo.toml del nucleo

- La riga del tuo feature dice da quali altri moduli dipendi: correggila se serve (una sola modifica,
  solo quella riga).
- Una libreria nuova: una riga sotto il commento `# [aggiunte dei moduli: sotto questa riga]`,
  `optional = true`, e `"dep:nome"` nel tuo feature. Preferisci librerie **in Rust puro**, senza
  C da compilare e senza DLL accanto (il programma resta un solo file). Guarda l'ultima versione con
  `cargo search <nome> --limit 1` e leggi la documentazione nei sorgenti scaricati
  (`~/.cargo/registry/src/*/<nome>-<versione>/`): le API cambiano, non fidarti della memoria.
- Rileggi il file subito prima di modificarlo: lo toccano anche gli altri.

## Regole del codice

1. **Niente arresti improvvisi.** `unwrap`, `expect`, `panic!`, `todo!`, `unimplemented!` sono vietati
   da clippy fuori dai collaudi. Usa `?`, `match`, `unwrap_or`, `let ... else`. Niente indici che
   possono uscire dai limiti (`get()`), niente divisioni per zero, niente sottrazioni fra `usize` che
   possono andare sotto zero (`saturating_sub`/`checked_sub`). Un file strano o rotto produce un
   messaggio nell'elenco degli errori, mai un arresto.
1b. **Mai sovrascrivere: attenzione alle trappole di Rust.** `std::fs::rename` SOSTITUISCE la
   destinazione se esiste (anche su Windows, al contrario di `os.rename` di Python), `std::fs::copy`
   la sovrascrive, `File::create` la azzera. Per spostare, rinominare o creare un file di chi usa il
   programma si usano solo le funzioni di `sicuro` (`rinomina_esclusiva`, `metti_senza_sovrascrivere`,
   `sposta_file`, `sposta_a_due_fasi`, `nome_libero`) oppure `OpenOptions::new().write(true)
   .create_new(true)`. `fs::rename` resta solo dove Python usa `os.replace` apposta (scrittura
   atomica di un file NOSTRO: impostazioni, registro). Cancellare = `sicuro::cestino`, mai
   `fs::remove_file` su un file di chi usa il programma (va bene solo sui nostri file temporanei).
2. **Errori.** `organizer_core::{Errore, Esito}` (`base.rs`): `OSError` = `Errore::Io`, `ValueError` =
   `Errore::Valore(messaggio tradotto)`, `RuntimeError` = `Errore::Esecuzione(messaggio tradotto)`.
   Dove Python raccoglie i problemi in una lista `errori` di stringhe, in Rust e' `&mut Vec<String>`
   con gli stessi testi. Un'eccezione tutta tua (es. `RipristinoIncompleto`) e' un tipo tuo nel tuo modulo.
3. **`unsafe` solo per chiamare il sistema** (Windows API, Objective-C), in funzioni piccole dietro
   `#[cfg(...)]`, ognuna con un commento `// SAFETY:`. Per Windows c'e' `windows-sys` (e `winreg`).
4. **Ambiente solo da `ambiente`.** Mai `std::env::var`/`set_var` (clippy lo segnala):
   `ambiente::variabile`, `variabile_piena`, `casa()`, `cartella_dati()`, `senza_rete()`.
   I rami «che sistema e'» si scelgono con `ambiente::sistema()` / `windows()` / `mac()` / `linux()`
   (nei collaudi si puo' forzare); solo le chiamate vere al sistema stanno dietro `#[cfg]`.
   Cosi' i collaudi Python che fanno `patch.object(sys, "platform", "darwin")` si portano tali e quali
   (`p.sistema(Sistema::Mac)`) e girano anche su Windows.
5. **Comandi esterni solo da `processo`** (`esegui`, `esegui_con`, `trova` = `shutil.which`): senza
   finestra di console, con tempo massimo, finti nei collaudi (`processo.esegui`, `processo.trova`).
6. **Rete solo dal modulo `rete`** (feature `rete`); con `ambiente::senza_rete()` nessuna richiesta.
7. **Percorsi.** `Path`/`PathBuf`; per fare come `pathlib` usa `base::{testo, nome, radice, suffisso,
   suffisso_minuscolo, con_nome, con_suffisso}`. Un nome che non e' Unicode valido non si tocca.
   I collegamenti (symlink, giunzioni) non si seguono mai. Dove Python ordina, ordina allo stesso
   modo (stessa chiave); dove Python usa l'ordine del sistema, lascia quello di `read_dir`.
8. **Formati su disco identici** (registro `<dati>/registro/*.json`, `impostazioni.json`, lavori
   pianificati, file di impronte, CSV): i file scritti da Python 0.10 devono restare leggibili da Rust
   e viceversa. Stesse chiavi JSON, stessi nomi di file, stesse scritture atomiche (file temporaneo +
   sostituzione). `serde_json` e' compilato con `preserve_order`.
9. **Lavori lunghi.** `annulla_evento` di Python = `&Ferma` (`ferma.richiesto()`); `avanzamento` =
   `Avanzamento` (`Option<&(dyn Fn(usize, usize) + Sync)>`) o una firma tua se Python passa altro.
10. **Niente dati di chi usa il programma fuori dal computer** e niente testo scelto da altri (nomi di
    file, risposte di rete) mostrato senza togliere a-capo, caratteri di controllo e di direzione.
11. Niente caratteri invisibili nei sorgenti: scrivi `\u{202e}`, mai il carattere vero.

## Testi e lingue

- I testi per chi usa il programma sono **in italiano nel codice** e passano da `lingua::t("...")`,
  `tf("... {0} ...", &[&a])` (segnaposto per posizione), `tn("... {nome} ...", &[("nome", &a)])`.
  I segnaposto sono quelli di `str.format` di Python; `lingua::formatta` li capisce.
- **La stringa italiana e' la chiave del catalogo: copiala da Python carattere per carattere**
  (apostrofi, virgolette «», spazi, maiuscole, segnaposto). Una chiave diversa = testo non tradotto.
- Un testo usato piu' tardi (tabelle di costanti) si segna con `lingua::segna("...")` e si traduce
  con `t(...)` al momento di mostrarlo.
- **Niente testi nuovi** per chi usa il programma. Se proprio ne serve uno che Python non ha,
  usalo con `t("...")` e scrivilo nel rapporto finale (andra' tradotto in 26 lingue).
- I numeri che Python formatta con `f"{x:.1f}"`, `{n:,}` ecc. si formattano in Rust con lo stesso
  risultato prima di passarli a `tf`.

## Collaudi: tutti quelli di Python, con gli stessi nomi

- Cerca in `strumenti/tests/*.py` **ogni** collaudo che riguarda i tuoi moduli (non solo il file col
  nome giusto: `test_nuove_010.py`, `test_revisione_d.py`, `test_debug_*.py`, `test_correzioni.py`,
  `test_mac.py`, `test_linux.py` ne hanno per tutti): `grep -n "<modulo>" strumenti/tests/*.py`.
- Ogni `def test_xxx` diventa `#[test] fn test_xxx()` in `src/<modulo>/prove.rs`, **stesso nome**
  (se due classi hanno lo stesso nome: `test_xxx_<classe>`), stesse situazioni, stesse verifiche.
  Un commento sopra dice da dove viene: `// tests/test_core.py::TestSicuro`.
- Un collaudo che non si puo' portare (prova un dettaglio di tkinter o di una libreria Python che non
  c'e' piu') si scrive nel rapporto col motivo; non si salta in silenzio.
- Aggiungi i collaudi che servono per i pezzi nuovi di Rust (analisi di formati, casi limite).
- **Attrezzo**: `use crate::prova::Prova;` e ogni collaudo che tocca file, variabili, lingua o testi
  tradotti comincia con `let p = Prova::nuova();` (e' la classe `Base` di Python: `p.t`, `p.d`,
  `p.cestino`, `p.dati`, `p.file(rel, testo)`, `p.file_byte`, `p.nomi(None)`, `p.ambiente(nome, valore)`,
  `p.sistema(Sistema::Mac)`, `p.casa(percorso)`, `p.innesta(nome, finto)`, `p.lingua("en")`).
  Tiene un lucchetto: quei collaudi girano uno alla volta, in italiano, senza rete.
- **Pezzi finti** (`mock.patch` di Python): nel codice vero metti un punto d'innesto
  `if let Some(finto) = crate::innesto!("modulo.nome", Tipo) { ... }` e nel collaudo
  `p.innesta("modulo.nome", valore)`. Fuori dai collaudi `innesto!` vale sempre `None` e non costa
  niente. Per le funzioni finte usa `Arc<dyn Fn(...) -> ... + Send + Sync>`.
- **Vietato nei collaudi**: il Cestino vero, il registro di Windows vero, attivita' pianificate vere,
  installare programmi, la rete, file fuori dalla cartella temporanea, le impostazioni vere di chi
  collauda. Indirizzi di prova: solo 192.0.2.x, 198.51.100.x, 203.0.113.x.
- I file di prova (immagini, PDF, zip, audio) si creano nel collaudo con le librerie o con byte scritti
  nel codice; niente file binari aggiunti al progetto se non indispensabili (allora in
  `src/<modulo>/dati_prova/`, piccoli).

## Python come oracolo

Per sapere esattamente cosa fa Python (un messaggio, un ordine, un caso limite) eseguilo:

```bash
cd /c/_docker/_Windows/organizer/strumenti
ORGANIZER_LINGUA=it ORGANIZER_SENZA_RETE=1 ORGANIZER_DATI=<cartella temporanea> ORGANIZER_CESTINO_PROVA=<cartella temporanea> \
  .venv/Scripts/python.exe -c "from core import x; print(x.funzione(...))"
.venv/Scripts/python.exe -m unittest tests.test_core -k test_nome -v     # un collaudo
```

Sempre con `ORGANIZER_DATI` e `ORGANIZER_CESTINO_PROVA` su cartelle temporanee tue (nello scratchpad),
mai su file veri. Non modificare niente dentro `strumenti/`.

## Rapporto finale

Chi porta un gruppo di moduli finisce con: funzioni pubbliche scritte; quanti collaudi Python
riguardavano i moduli e quanti sono portati; quelli non portati e perche'; differenze volute rispetto
a Python; difetti trovati in Python; librerie aggiunte; testi nuovi; esito dei due giri di collaudi.
