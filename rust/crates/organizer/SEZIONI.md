<!-- SPDX-License-Identifier: GPL-3.0-or-later -->
# Come si scrive una sezione della finestra

Una sezione (Rinomina, Duplicati, ...) è un tipo che implementa il trait `Scheda`
(`src/scheda.rs`). L'ossatura (`App`, `src/app.rs`) disegna menu, titolo, preimpostazioni, barra
di stato, dialoghi e lavori in fondo; la sezione disegna solo il suo contenuto e chiede alla
`Finestra` quello che le serve.

Prima di scrivere: `rust/PORTING.md` vale anche qui (niente unwrap/expect/panic, testi con
`t/tf/tn` e le stesse chiavi italiane di Python, ambiente solo da `organizer_core::ambiente`,
comandi solo da `processo`, collaudi con gli stessi nomi di Python e `Prova::nuova()`).
Tutte le sezioni di Python sono già scritte: le più complete da copiare sono `sezioni/duplicati.rs`
(campi, tabella, lavoro in fondo, azione sui file scelti) e `sezioni/osserva.rs` (lavoro a tempo
con `tic`).

## 1. Il file

`src/sezioni/<nome>.rs`, con l'intestazione SPDX. La forma usata da tutte le sezioni:

```rust
use egui::Ui;
use organizer_core::t;
use crate::campi::Campi;
use crate::scheda::{Finestra, Scheda};
use crate::tabella::{Come, Tabella};

pub struct Esempio {
    campi: Campi,
    tab: Tabella<std::path::PathBuf>,
}

impl Default for Esempio {
    fn default() -> Self {
        Self {
            campi: Campi::nuovi().con_testo("cartella", "").con_spunta("sotto", true),
            tab: Tabella::new(&["File", "Dimensione"], &[420.0, 90.0]),
        }
    }
}

impl Scheda for Esempio {
    fn titolo(&self) -> &'static str { "Esempio" }   // chiave italiana del catalogo
    fn sezione(&self) -> &'static str { "Esempio" }  // nome delle impostazioni, non si traduce
    crate::usa_campi!();                              // valori, metti_valori e firma dai campi
    fn disegna(&mut self, ui: &mut Ui, f: &mut Finestra) {
        let p = f.palette();
        self.campi.cartella(ui, p, "cartella", &t("Cartella"));
        self.campi.casella(ui, "sotto", &t("Anche le sottocartelle"));
        self.tab.disegna(ui, p, f);
    }
}
```

- `titolo()` è la chiave del catalogo e di `GRUPPI_MENU` (`src/app.rs`): icona e gruppo del
  menu si trovano da soli. Una sezione fuori da `GRUPPI_MENU` dà `gruppo()` e `icona()` propri.
- `sezione()` = nome della classe Python senza «Scheda» (es. `SchedaSposta` → «Sposta»): è la
  chiave degli ultimi valori e delle preimpostazioni, deve restare quella di Python.

## 2. Registrarla

In `src/sezioni/mod.rs`: `pub mod esempio;` e una riga in `vera()`
(`"Esempio" => Box::new(esempio::Esempio::default())`). L'ordine del menu resta quello di
`elenco_python()` (l'ordine delle schede di Python): il collaudo `test_finestra_e_schede` lo
controlla. Una sezione che cambia col sistema (Programmi: winget su Windows, apt/pacman/brew
altrove) ha due nomi in `elenco_python()` e un costruttore per ciascuno.

## 3. I campi (`src/campi.rs`)

`Campi` tiene i valori dei controlli per nome, con le stesse chiavi JSON di Python:

| Bisogno | Chiamata |
|---|---|
| dichiarare | `Campi::nuovi().con_testo(n, v)`, `.con_spunta(n, b)`, `.con_scelta(n, &voci)`, `.con_libera(n, &voci, testo)` |
| non salvare negli ultimi valori | `.non_ricordare(&[n])` (es. password) |
| non contare per «anteprima scaduta» | `.fuori_firma(&[n])` |
| disegnare | `campo`, `segreto`, `cartella`, `casella`, `tendina` (ognuno col suo nome accessibile) |
| leggere | `testo(n)` (ripulito), `grezzo(n)`, `spunta(n)`, `scelta(n)` (chiave italiana), `indice(n)` |
| scrivere | `metti_testo`, `metti_spunta`, `metti_indice`, `metti_voci` |
| tendina fuori da `Campi` | `campi::menu_voci(ui, id, accessibile, &voci, &mut scelta, larghezza)` |
| aiuti | `campi::lista_est(testo)` (estensioni), `campi::data_it(s)` (gg/mm/aaaa) |

`crate::usa_campi!()` dentro `impl Scheda` collega i campi a salvataggio, preimpostazioni e firma.

## 4. La tabella (`src/tabella.rs`)

`Tabella<T>` mostra righe con spunte e tiene accanto a ognuna l'oggetto vero (`T`):

- `svuota(f, firma)` prima di riempire (ricorda la firma dei campi del giro);
  `aggiungi(ogg, colonne, Come::default().tag(Tag::Problema).attivo(false))`.
- `scelti(f, &firma_ora)` / `indici_scelti(...)`: gli oggetti spuntati, oppure niente (con avviso)
  se i campi sono cambiati dopo l'anteprima: un'azione non lavora mai su un elenco scaduto.
- `metti_firma(firma)` per righe aggiunte da un lavoro a tempo; `togli(|ogg| ...)` per toglierne.
- `disegna(ui, p, f)`: elenco con barra sotto (Esporta CSV, Spunta tutto, Togli spunte); clic
  sceglie le righe (Maiuscolo e Ctrl come in Esplora risorse), doppio clic e Spazio invertono la
  spunta. Poi `esporta_csv(f)`,
  `Tabella::pulsanti(ui, p, &voci, attivi)` per una fila di pulsanti sotto.

## 5. Cosa offre la Finestra

| Bisogno | Chiamata |
|---|---|
| lavoro lungo in un filo, con barra e «Ferma» | `f.in_fondo::<Self, R>(nome, fermabile, lavoro, fine)` |
| avanzamento dal lavoro | `av.av(fatto, totale)` / `av.con_unita(fatto, totale, "file")` |
| fermata chiesta | `ferma.richiesto()` (il `Ferma` del nucleo) |
| messaggi | `f.avviso`, `f.attenzione`, `f.errore` (titolo, testo) |
| domanda Sì/No | `f.chiedi::<Self>(titolo, testo, \|s, f\| ...)`: il richiamo gira solo su «Sì» |
| domanda per un'altra sezione | `f.chiedi_per(indice, ...)` (con `f.attiva()`) |
| chiedere un testo | `f.chiedi_testo::<Self>(titolo, testo, iniziale, \|s, testo, f\| ...)`, `chiedi_testo_per` |
| errore di un lavoro | `f.mostra_errore(titolo, problema)` (come `_mostra_errore` di Python) |
| testo di stato | `f.stato(testo)` |
| chiedere qualcosa all'App | `f.all_app(Richiesta::...)`: profili, ultimi valori dimenticati, controllo versione, preimpostazioni |
| scegli cartella | `scheda::scegli_cartella(iniziale)` (finestra del sistema; innesto nei collaudi) |
| pulsanti nei 3 stili | `ui.add(Pulsante::new(testo, p).stile(Stile::Accento))` |
| colori | `f.palette()` (stessi nomi di `tema.py`) |

`in_fondo`: `lavoro(&Ferma, &Avanza) -> Esito<R>` gira in un altro filo dentro
`catch_unwind`; quando finisce, `fine(&mut Self, R, &mut Finestra)` gira nel filo della
finestra sulla sezione che l'ha lanciato. Errori e panic diventano un messaggio, la finestra
resta aperta. Se un lavoro è già in corso, risponde `false` e avvisa l'utente.

Un panic nel `disegna` della sezione non chiude niente: la sezione mostra «{0}: errore» e
il messaggio, finché l'utente non la riapre dal menu.

## 6. Metodi facoltativi

- `mostrata(f)`: la sezione è appena stata scelta (Registro e Pianifica si rileggono,
  Programmi carica l'elenco la prima volta).
- `tic(f)`: gira a ogni passaggio della finestra per OGNI sezione, anche nascosta (come
  `self.after` di Python): lavori a tempo come Osserva. Per farsi richiamare più tardi:
  `f.ctx().request_repaint_after(...)`.
- `colora(p)`: il tema è cambiato (solo se la sezione tiene colori suoi).
- `apri_cartella(c)`: «Apri con Organizer» su una cartella.
- `valori(ricordo)` / `metti_valori(d, ricordo)` / `firma()`: li dà `usa_campi!()`; scriverli a
  mano solo se la sezione tiene valori fuori da `Campi`. `f.firma_al_via(i)` dà la firma presa al
  via dell'ultimo lavoro.

## 7. Collaudi

`src/sezioni/prove/<nome>.rs`, incluso con `#[cfg(test)] #[path = "prove/<nome>.rs"] mod prove;`.
Il banco (`src/prove/banco.rs`) apre la `App` intera con `egui_kittest` su una sezione:
`apri("Esempio")`, `sezione::<Esempio>(&mut h)`, `usa::<Esempio, _>(&mut h, |s, f| ...)`,
`premi(&mut h, "Anteprima")`, `aspetta(&mut h)` (fine dei lavori in fondo), `messaggio`, `si`,
`ok`, `scrivi(&mut h, testo)` (dialogo di testo), `stato`. Dati e Cestino solo in cartelle
temporanee (`ORGANIZER_DATI`, `ORGANIZER_CESTINO_PROVA`); registro, pianificazioni e programmi
installati solo tramite innesti finti.

Ogni campo di testo deve avere un nome (etichetta o `labelled_by`): kittest fallisce sui widget
senza nome accessibile e sui glifi mancanti. Ogni testo nuovo va nei 26 cataloghi
(`cargo run -p xtask -- lingue controlla`): il collaudo `parte_in` apre tutte le sezioni e
fallisce su un testo che manca. La sezione `sezioni/prova.rs` è un esempio di tutto quanto sopra.
