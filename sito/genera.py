# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Genera pubblico/index.html (italiano) e pubblico/<codice>/index.html (le altre lingue) da un solo modello.
Italiano e inglese sono scritti qui e in legale.py; le altre lingue stanno in lingue/<codice>.json
(traduzioni dell'inglese, vedi lingue_sito.py) e si usano solo se passano il controllo.
Scrive anche pubblico/versione.json, che il programma legge per l'avviso di versione nuova.
Versione nuova: aggiungere una riga in cima a VERSIONI (peso e SHA-256 letti dal .sha256 in
pubblico/download), poi: python genera.py && docker compose up -d --build
"""
import json
import sys
from html import escape
from pathlib import Path

import legale
import lingue_sito

QUI = Path(__file__).resolve().parent
PUB = QUI / "pubblico"
SITO = "https://organizer.multiutility.space"

# (versione, data ISO, novita' it, novita' en)  - la prima e' l'attuale
VERSIONI = [
    ("0.10.0", "2026-12-10",
     ["27 lingue: l'interfaccia segue la lingua del sistema, o quella scelta nelle Impostazioni.",
      "Linux: AppImage, un file solo che parte anche sulle distribuzioni meno recenti. Windows: oltre al file unico c'è un installatore, che non chiede permessi da amministratore.",
      "Specchio: nel Confronto, rende la seconda cartella uguale alla prima. Copia i mancanti, aggiorna i diversi (la versione vecchia va nel Cestino) e, solo se lo spunti, toglie quello che nella prima non c'è.",
      "Archivi: estrae in blocco zip, tar, 7z e rar, ognuno in una cartella col suo nome, o chiude ogni cartella in uno zip. Prima controlla l'archivio; nessun file può uscire dalla cartella di destinazione.",
      "Immagini: cambia formato (JPG, PNG, WebP, legge HEIC), riduce il lato lungo, toglie la posizione GPS o tutti i dati nascosti. Togliere i dati da un JPG non lo ricomprime.",
      "Nomi problematici: trova percorsi troppo lunghi, nomi che finiscono con punto o spazio, caratteri e nomi che Windows non accetta, file vuoti e collegamenti rotti, e li sistema.",
      "Impronte: salva l'impronta SHA-256 di ogni file di una cartella e più avanti scopre quelli rovinati dal disco.",
      "Programmi: cerca gli aggiornamenti e aggiorna solo quelli che spunti. Foto: smistamento in cartelle Anno/Mese dalla data di scatto.",
      "Impostazioni salvate: preimpostazioni con un nome per ogni sezione, profili con i valori di tutte le sezioni, ultimi valori ricordati alla chiusura.",
      "Comodità: trascina una cartella su un campo, «Apri con Organizer» dal tasto destro delle cartelle, «Esporta CSV» in ogni elenco, avviso quando esce una versione nuova (si spegne dalle Impostazioni).",
      "Nuovo aspetto: menu a sinistra diviso in sezioni, pulsanti arrotondati, tema chiaro e scuro. Il menu scorre con la rotella e si usa anche da tastiera (frecce, Invio).",
      "Più sicuro: i nomi che finiscono con punto o spazio (creati da Linux o dalla rete) non vengono mai toccati, perché Windows li confonderebbe con il file senza punto. Il programma dice quanti ne ha saltati.",
      "Integrità: un file bloccato da un altro programma o senza permesso di lettura non è più segnato come rotto.",
      "Tag: si possono scrivere i campi dopo aver letto la cartella; gli mp3 in ID3 v2.3 restano v2.3; nei PDF si aggiornano anche i metadati XMP.",
      "Corretti: cartella osservata che rinominava all'infinito lo stesso file, spostamento fra dischi dei file in sola lettura, ripristino dal Cestino della versione giusta, nomi con % nella compressione PDF, maiuscole nel confronto su Linux, uscita della riga di comando in un file."],
     ["27 languages: the interface follows the system language, or the one picked in Settings.",
      "Linux: AppImage, a single file that also runs on older distributions. Windows: besides the single file there is an installer, which needs no administrator rights.",
      "Mirror: in Compare, makes the second folder equal to the first. It copies what is missing, updates what differs (the old version goes to the Recycle Bin) and, only if you tick it, removes what the first folder does not have.",
      "Archives: bulk-extracts zip, tar, 7z and rar, each into a folder with its own name, or packs every folder into a zip. The archive is checked first; no file can land outside the destination folder.",
      "Images: change format (JPG, PNG, WebP, reads HEIC), shrink the long side, remove the GPS location or all hidden data. Removing data from a JPG does not recompress it.",
      "Problem names: finds paths that are too long, names ending with a dot or a space, characters and names Windows does not accept, empty files and broken links, and fixes them.",
      "Checksums: stores the SHA-256 checksum of every file in a folder and later finds the ones the disk has damaged.",
      "Apps: looks for updates and updates only the ones you tick. Photos: sorting into Year/Month folders by the date they were shot.",
      "Saved settings: named presets for each section, profiles holding the values of all sections, last values remembered on exit.",
      "Handy: drag a folder onto a field, \"Open with Organizer\" in the folder right-click menu, \"Export CSV\" in every list, a notice when a new version is out (can be turned off in Settings).",
      "New look: sidebar menu split into sections, rounded buttons, light and dark theme. The menu scrolls with the mouse wheel and works from the keyboard (arrows, Enter).",
      "Safer: names ending with a dot or a space (made by Linux or network shares) are never touched, because Windows would mistake them for the file without the dot. The app tells you how many it skipped.",
      "Integrity: a file locked by another program or without read permission is no longer marked as broken.",
      "Tags: fields can be filled in after reading the folder; ID3 v2.3 mp3 files stay v2.3; PDF XMP metadata is updated too.",
      "Fixed: watched folder renaming the same file over and over, moving read-only files between drives, restoring the right version from the Recycle Bin, % in folder names when compressing PDFs, letter case in folder comparison on Linux, command line output redirected to a file."]),
    ("0.9.0", "2026-12-10",
     ["Riga di comando: le stesse funzioni senza finestra (duplicati, integrita, pulizia, sposta, analisi, confronta, spazio, osserva, storico, annulla). Senza --applica mostra solo l'anteprima; --json per gli script.",
      "Scheda Integrità: trova PDF, EPUB, CBZ/ZIP, MOBI/AZW e immagini rotti o troncati. Controllo veloce di default, a fondo se vuoi. Niente è spuntato: decidi tu.",
      "Duplicati, nuovi modi: stesso libro in formati diversi (tieni il preferito, solo se integro), doppioni della seconda cartella già presenti nella prima (la prima non si tocca mai), foto simili con anteprima affiancata (tieni la più grande).",
      "Nuove schede: Confronto fra cartelle (solo di qua, solo di là, diversi, copia i mancanti senza sovrascrivere), Spazio (mappa a riquadri delle cartelle e file più grandi), Osserva (smista da solo, o ti avvisa, i file nuovi di una cartella) e Pianifica (controlli ogni giorno, solo anteprima).",
      "Registro: anche i file mandati al Cestino si rimettono dove erano, tutti o solo alcuni.",
      "Corretto: la pulizia delle cartelle vuote rifiutava i rami di cartelle vuote dentro altre cartelle vuote."],
     ["Command line: the same functions without the window (duplicates, integrity, cleanup, move, analysis, compare, space, watch, history, undo). Without --applica it only shows the preview; --json for scripts.",
      "Integrity tab: finds broken or truncated PDF, EPUB, CBZ/ZIP, MOBI/AZW and images. Quick check by default, deep check on request. Nothing is ticked: you decide.",
      "Duplicates, new modes: the same book in different formats (keeps the preferred one, only if intact), duplicates of the second folder already in the first (the first is never touched), similar photos with side-by-side preview (keeps the largest).",
      "New tabs: Compare folders (only here, only there, different, copy the missing without overwriting), Space (tile map of folders and largest files), Watch (moves new files in a folder by itself, or just tells you) and Schedule (daily checks, preview only).",
      "History: files sent to the Recycle Bin can be put back where they were, all or just some.",
      "Fixed: empty-folder cleanup refused branches of empty folders nested inside other empty folders."]),
    ("0.5.3", "2026-12-08",
     ["Doppioni per nome: scegli se tenere l'originale (predefinito) o la versione x_compressed. Prima vinceva sempre il file più piccolo."],
     ["Duplicates by name: choose whether to keep the original (default) or the x_compressed version. Before, the smallest file always won."]),
    ("0.5.2", "2026-12-08",
     ["Cartelle-collegamento (giunzioni e link) mai seguite: un file non sembra più il doppione di se stesso e la pulizia non esce dalla cartella scelta.",
      "Ricerca dei doppioni: avanzamento in MB anche sui file grandi, Ferma subito anche a metà file. Per nome si tiene sempre una copia identica, mai un file diverso.",
      "Se cambi le opzioni dopo l'anteprima, Esegui chiede di rifarla. Un lavoro fermato lo dice.",
      "Finestra più leggibile: barre di scorrimento, bordi e pulsanti più visibili, gruppi a fasce alterne, dimensioni allineate, Cestina in rosso."],
     ["Folder links (junctions and symlinks) are never followed: a file no longer looks like a duplicate of itself and cleanup never leaves the chosen folder.",
      "Duplicate search: progress in MB on large files too, Stop works even mid-file. By name, the kept file is always an identical copy, never a different one.",
      "If you change options after the preview, Run asks you to redo it. A stopped job says so.",
      "Easier to read window: visible scrollbars, borders and buttons, alternating group bands, aligned sizes, Recycle in red."]),
    ("0.5.1", "2026-12-07",
     ["Dischi senza Cestino (rete, chiavette, schede): il programma non cancella niente e lo dice, invece di rischiare una cancellazione definitiva.",
      "Spostamenti fra dischi: copia temporanea, l'originale si toglie solo a copia finita. Niente file a metà.",
      "Linux aggiornato: dati e locandine, controllo libreria e scheda Tag anche su Debian, Ubuntu e Arch."],
     ["Drives without a Recycle Bin (network, USB sticks, cards): nothing is deleted and you are told, instead of risking a permanent deletion.",
      "Moves between drives: temporary copy first, the original is removed only once the copy is complete. No half files.",
      "Linux updated: online data and artwork, library check and the Tags tab now on Debian, Ubuntu and Arch."]),
    ("0.5.0", "2026-12-07",
     ["Copertine incorporate in mp3, flac, ogg, opus, m4a e m4b: aggiungere, cambiare, togliere.",
      "Metadati di PDF ed EPUB nella stessa scheda Tag. L'originale intero resta conservato e l'annullamento lo rimette identico.",
      "Ogni file si modifica su una copia e si sostituisce solo se la rilettura torna.",
      "Corretto: il compositore nei file m4a e m4b."],
     ["Embedded cover art in mp3, flac, ogg, opus, m4a and m4b: add, replace, remove.",
      "PDF and EPUB metadata in the same Tags tab. The whole original is kept and undo restores it byte for byte.",
      "Every file is edited on a copy and replaced only if reading it back matches.",
      "Fixed: composer on m4a and m4b files."]),
    ("0.4.0", "2026-12-06",
     ["Scheda Tag audio: titolo, artista, album, anno, traccia, disco, genere, compositore e commento in blocco su mp3, m4a, m4b, flac, ogg, opus, wv, mpc, tta.",
      "Tre modi: stessi campi su tutti i file, campi letti dal nome del file, numerazione delle tracce. Prima l'anteprima, poi si scrive.",
      "Ogni file è riletto dopo il salvataggio e ogni modifica va nel Registro: si annulla finché i tag non sono cambiati dopo."],
     ["Audio tags tab: title, artist, album, year, track, disc, genre, composer and comment in bulk on mp3, m4a, m4b, flac, ogg, opus, wv, mpc, tta.",
      "Three ways: same fields on every file, fields read from the file name, track numbering. Preview first, then write.",
      "Every file is re-read after saving and every change goes in the History: undo works as long as the tags have not been changed since."]),
    ("0.3.0", "2026-12-03",
     ["Scheda Media: film, serie, musica, audiolibri, libri, fumetti e manga, foto. Riordino in cartelle, controllo di cosa manca, informazioni tecniche.",
      "Dati e copertine da TMDB (con la tua chiave), MusicBrainz, Open Library e AniList.",
      "Organizer è open source con licenza GPL-3.0, scritto con Claude."],
     ["Media tab: movies, TV shows, music, audiobooks, books, comics and manga, photos. Folder tidying, missing-item check, technical info.",
      "Details and artwork from TMDB (with your own key), MusicBrainz, Open Library and AniList.",
      "Organizer is open source under the GPL-3.0 license, written with Claude."]),
    ("0.2.1", "2026-12-03",
     ["Duplicati per nome più prudenti: «Dune (1984)» e «Dune (2021)» non sono copie, le copie con contenuto diverso restano non spuntate.",
      "Cartelle uguali confrontate anche nel contenuto, e ogni file ricontrollato subito prima del Cestino.",
      "Annullamento affidabile anche per scambi e catene di nomi; se qualcosa resta indietro si può riprovare.",
      "PDF compresso tenuto solo se leggibile e con le stesse pagine; mai un file sovrascritto.",
      "Installatore: codici d'uscita veri e nessun arresto sui messaggi di winget."],
     ["Safer duplicates by name: “Dune (1984)” and “Dune (2021)” are not copies, copies with different content stay unticked.",
      "Identical folders compared by content too, and every file rechecked right before the Recycle Bin.",
      "Undo works for swaps and rename chains; anything left behind can be retried.",
      "Compressed PDF kept only if readable with the same page count; no file is ever overwritten.",
      "Installer: real exit codes and no stop on winget messages."]),
    ("0.2.0", "2026-12-03",
     ["Tema chiaro e scuro nella finestra, con la palette del sito; segue il tema di Windows al primo avvio.",
      "Pulsanti d'azione in evidenza, tabelle più leggibili, barra del titolo scura in tema scuro."],
     ["Light and dark theme in the window, with the site's palette; follows the Windows theme on first launch.",
      "Highlighted action buttons, more readable tables, dark title bar in dark theme."]),
    ("0.1.0", "2026-12-03",
     ["Prima versione: installatore dei programmi e le sette schede per i file in un unico exe."],
     ["First release: the app installer and the seven file tabs in a single exe."]),
]

MESI = {"it": ["gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto",
               "settembre", "ottobre", "novembre", "dicembre"],
        "en": ["January", "February", "March", "April", "May", "June", "July", "August",
               "September", "October", "November", "December"]}

T = {
 "it": dict(
  dir="", casa="/",
  titolo="Organizer: programmi e file in ordine",
  descr="Organizer installa in un colpo i programmi che usi e mette ordine nei file: "
        "rinomina in blocco, duplicati, smistamento, pulizia, PDF e fumetti. Un solo file, niente da installare.",
  nav=("Funzioni", "Sicurezza", "Download"), tema="Passa al tema scuro",
  h1="I tuoi programmi installati in un colpo, e i file <em>finalmente in ordine</em>",
  intro="Organizer installa in un colpo i programmi che usi sempre e raccoglie in una sola finestra gli "
        "strumenti per rinominare, trovare i doppioni, smistare e ripulire le cartelle.",
  scarica="Scarica Organizer {v}", nota="Windows 10 e 11 a 64 bit · {p} · un solo file, niente installazione",
  nota_linux="Linux a 64 bit · {p} · AppImage, un solo file", nota_mac="macOS 12 o successivo · Apple Silicon e Intel",
  anche="Anche per",
  fin_titolo="Rinomina", fin_schede=("Programmi", "Rinomina", "Duplicati"),
  col=("Nome attuale", "Nome nuovo"), fin_piede="Anteprima: 6 file, 6 da rinominare", fin_bottone="Rinomina gli spuntati",
  fin_alt="Anteprima della rinomina: sei foto con nomi diversi diventano Vacanze 2026 001, 002, 003",
  f_h2="Una sezione per ogni lavoro", f_sotto="Ogni sezione mostra prima cosa farà. Si esegue solo quello che lasci spuntato.",
  prog=("Programmi", "Scrivi una volta l'elenco dei tuoi programmi; su ogni PC nuovo li installa tutti (winget su Windows, "
        "apt o pacman su Linux, Homebrew sul Mac), "
        "in silenzio, saltando quelli già presenti. L'elenco resta accanto all'exe e vale per tutti i PC successivi. "
        "Poi cerca gli aggiornamenti e aggiorna quelli che spunti."),
  schede=[
   ("Rinomina in blocco", "Trova e sostituisci (anche con espressioni regolari), numerazione, maiuscole, accenti, prefissi. "
    "Nomi presi dalla data di scatto delle foto, dai tag delle canzoni, da autore e titolo di epub e PDF."),
   ("Duplicati", "File identici byte per byte, copie del tipo <span class=\"file\">file (1).pdf</span> o "
    "<span class=\"file\">file_compressed.pdf</span>, cartelle uguali fra due dischi, lo stesso libro in formati diversi. Scegli tu quale copia tenere."),
   ("Sposta e smista", "Raccogli tutti i PDF (o gli epub, o gli archivi) sparsi nelle sottocartelle, smista in cartelle "
    "dalla A alla Z, per tipo di file o per data di scatto delle foto."),
   ("Pulizia", "Tieni solo certi tipi di file, togli quelli di un certo periodo, elimina le cartelle rimaste vuote."),
   ("Integrità", "Trova PDF, EPUB, fumetti, libri Kindle e immagini rotti o troncati, prima che servano. Decidi tu cosa cestinare."),
   ("Impronte", "Salva l'impronta SHA-256 di ogni file e più avanti scopre quelli che il disco ha rovinato in silenzio."),
   ("Archivi", "Estrae in blocco zip, tar, 7z e rar, ognuno nella sua cartella, o chiude ogni cartella in uno zip. "
    "Prima controlla l'archivio; niente esce dalla cartella di destinazione."),
   ("Nomi problematici", "Percorsi troppo lunghi, nomi che finiscono con punto o spazio, caratteri che Windows non accetta, file vuoti: li trova e li sistema."),
   ("Confronto e spazio", "Confronta due cartelle (solo di qua, solo di là, diversi), copia i mancanti o rende la seconda uguale alla prima. Mappa a riquadri di cosa riempie il disco."),
   ("Osserva e pianifica", "Smista da solo i file nuovi di una cartella, o ti avvisa. Controlli ogni giorno, sempre solo in anteprima. Tutto si annulla dal Registro."),
   ("PDF e fumetti", "Comprime i PDF con Ghostscript e tiene il risultato solo se pesa davvero meno. Trasforma cartelle "
    "di immagini in fumetti <span class=\"file\">.cbz</span>."),
   ("Media", "Film, serie, musica, audiolibri, libri, fumetti, manga e foto: riordino in cartelle da server "
    "multimediale, dati e copertine da fonti aperte, cosa manca e numeri saltati."),
   ("Tag", "Tag e copertine di mp3, m4a, flac, ogg e opus, metadati di PDF ed EPUB, in blocco: stessi valori, dal nome del file o numerando. Si annulla dal Registro."),
   ("Immagini", "Cambia formato (JPG, PNG, WebP, legge HEIC), riduce le dimensioni, toglie la posizione GPS o tutti i dati nascosti. "
    "Togliere i dati da un JPG non lo ricomprime."),
   ("Analisi", "Quanto pesa ogni tipo di file in una cartella e quali sono i file più grandi, esportabile in CSV."),
   ("Registro", "Ogni rinomina, spostamento e modifica di tag resta scritto. Un clic e i file tornano com'erano."),
   ("Impostazioni e lingue", "27 lingue. Preimpostazioni con un nome per ogni sezione, profili, ultimi valori ricordati. "
    "Trascina una cartella sulla finestra o aprila dal tasto destro."),
  ],
  s_h2="Fatto per non perdere niente",
  s_sotto="Lavorare su migliaia di file in un colpo è comodo finché qualcosa va storto. Per questo ci sono "
          "quattro regole che valgono in ogni scheda.",
  regole=[("Prima l'anteprima", "Vedi ogni file, il nome nuovo e dove andrà, prima di toccare qualcosa."),
          ("Solo nel Cestino", "Niente viene cancellato per sempre: quello che togli lo ritrovi nel Cestino del sistema."),
          ("Mai sovrascrivere", "Se un nome è già preso, il file diventa <span class=\"file\">nome (2).pdf</span>. "
           "Nessun file ne copre un altro."),
          ("Tutto si annulla", "Rinomine, spostamenti e tag si riportano indietro dalla scheda Registro.")],
  v_h2="La finestra vera", v_sotto="Così appare Organizer su Windows, nel tema chiaro e in quello scuro.",
  v_alt="La finestra di Organizer sulla scheda Rinomina con otto foto in anteprima",
  sezioni="Sezioni della pagina",
  d_h2="Download", d_sotto="Un solo file: si scarica e si apre, anche da una chiavetta USB.",
  d_col=("Versione", "Data", "File", "Peso", "SHA-256"), d_attuale="attuale",
  l_h3="Linux", l_sotto="La stessa finestra su Ubuntu, Debian e Arch. La scheda Programmi installa con apt o pacman.",
  l_col=("File", "Per", "Peso", "SHA-256"),
  m_sotto="La stessa finestra sul Mac. La scheda Programmi installa con Homebrew.",
  m_per={"arm": "Mac con chip Apple (M1 e successivi)", "intel": "Mac con processore Intel"},
  m_req="Serve macOS 12 Monterey o successivo. Apri il file .dmg e trascina Organizer nella cartella Applicazioni.",
  m_avv_t="Al primo avvio macOS potrebbe dire che non può verificare lo sviluppatore.",
  m_avv="Succede con le app senza firma di Apple. Controlla che l'impronta SHA-256 sia quella qui sopra (nel Terminale: "
        "<code>shasum -a 256 {f}</code>), poi apri Impostazioni di Sistema, Privacy e sicurezza, e scegli «Apri comunque».",
  d_inst="Con installazione (menu Start, si toglie dalle app di Windows, senza permessi da amministratore):",
  l_per={"appimage": "AppImage: quasi ogni distribuzione, anche non recente", "deb": "Ubuntu, Debian, Mint",
         "arch": "Arch, Manjaro, EndeavourOS", "bin": "un solo file, distribuzioni recenti"},
  l_cmd_t="Installazione dal terminale, nella cartella del file scaricato:",
  l_req="L'AppImage è un file solo che parte su quasi ogni distribuzione a 64 bit, anche non recente: basta glibc 2.28 "
        "(Debian 10, Ubuntu 20.04, RHEL 8, openSUSE Leap 15 o successive). I pacchetti chiedono glibc 2.35 "
        "(Ubuntu 22.04, Debian 12, Arch o successive) e aggiungono Organizer al menu delle applicazioni.",
  req="Serve Windows 10 (versione 1809 o successiva) o Windows 11, a 64 bit. La compressione dei PDF usa "
      "Ghostscript, che si installa a parte: <code>winget install ArtifexSoftware.GhostScript</code>.",
  avv_t="Al primo avvio Windows potrebbe dire «Windows ha protetto il PC».",
  avv="Succede con i programmi nuovi senza firma digitale. Controlla che l'impronta SHA-256 del file scaricato "
      "sia quella qui sopra (in PowerShell: <code>Get-FileHash .\\{f}</code>), poi scegli «Ulteriori informazioni» "
      "e «Esegui comunque».",
  u_h2="Come si usa", u_sotto="Per preparare un PC appena installato:",
  passi=["Apri <span class=\"file\">{f}</span> e vai sulla scheda <strong>Programmi</strong>.",
         "Premi <strong>Apri elenco</strong> e scrivi i programmi che vuoi. L'id di ognuno si trova con "
         "<code>winget search nome</code>.",
         "Premi <strong>Prova</strong> per vedere cosa farà, poi <strong>Installa gli spuntati</strong>. Windows "
         "chiede i permessi di amministratore una volta sola."],
  u_dopo="Per mettere in ordine i file: scegli la scheda, la cartella, premi <strong>Anteprima</strong>, togli la "
         "spunta a quello che non vuoi toccare, poi esegui.",
  n_h2="Novità", piede="Organizer {v} · open source (GPL-3.0) · fatto con Claude, di Anthropic",
  os_h2="Open source", os_nav="Open source",
  os_p=["Organizer è software libero con licenza <a href=\"/download/LICENSE.txt\">GPL-3.0</a>: puoi usarlo, studiarlo, modificarlo e ridistribuirlo alle stesse condizioni. Il codice sorgente sarà pubblicato su GitHub.",
        "È stato scritto con <strong>Claude</strong>, il modello di intelligenza artificiale di Anthropic.",
        "Dati per la scheda Media: TMDB, MusicBrainz, Cover Art Archive, Open Library, AniList. This product uses the TMDB API but is not endorsed or certified by TMDB."],
  l_vecchia="Per Linux è disponibile la versione {v}: la scheda Media arriverà in seguito.", peso_fmt=lambda mb: f"{mb:.1f}".replace(".", ",") + " MB",
 ),
 "en": dict(
  dir="en/", casa="/en/",
  titolo="Organizer: apps and files in order",
  descr="Organizer installs the apps you use in one go and tidies up your files: bulk "
        "rename, duplicates, sorting, cleanup, PDFs and comics. A single file, nothing to install.",
  nav=("Features", "Safety", "Download"), tema="Switch to dark theme",
  h1="Your apps installed in one go, and your files <em>in order at last</em>",
  intro="Organizer installs the apps you always use in one go, and gathers in a single window the tools to "
        "rename, find duplicates, sort and clean up your folders.",
  scarica="Download Organizer {v}", nota="Windows 10 and 11, 64-bit · {p} · a single file, no installation",
  nota_linux="64-bit Linux · {p} · AppImage, a single file", nota_mac="macOS 12 or later · Apple Silicon and Intel",
  anche="Also for",
  fin_titolo="Rename", fin_schede=("Programs", "Rename", "Duplicates"),
  col=("Current name", "New name"), fin_piede="Preview: 6 files, 6 to rename", fin_bottone="Rename checked",
  fin_alt="Rename preview: six photos with different names become Vacanze 2026 001, 002, 003",
  f_h2="One section for each job", f_sotto="Every section shows what it will do first. Only what you leave ticked gets done.",
  prog=("Apps", "Write your list of apps once; on every new PC it installs them all (winget on Windows, apt or pacman on Linux, Homebrew on a Mac), silently, skipping "
        "the ones already there. The list stays next to the exe and works for every later PC. "
        "Later it looks for updates and updates the ones you tick."),
  schede=[
   ("Bulk rename", "Find and replace (regular expressions too), numbering, letter case, accents, prefixes. Names taken "
    "from the date a photo was shot, from song tags, from the author and title of epubs and PDFs."),
   ("Duplicates", "Byte-identical files, copies like <span class=\"file\">file (1).pdf</span> or "
    "<span class=\"file\">file_compressed.pdf</span>, identical folders across two drives, the same book in different formats. You choose which copy to keep."),
   ("Move and sort", "Gather every PDF (or epub, or archive) scattered across subfolders, sort into folders from A to Z, "
    "by file type or by the date a photo was shot."),
   ("Cleanup", "Keep only certain file types, remove those from a given period, delete folders left empty."),
   ("Integrity", "Finds broken or truncated PDFs, EPUBs, comics, Kindle books and images before you need them. You decide what goes to the Recycle Bin."),
   ("Checksums", "Stores the SHA-256 checksum of every file and later finds the ones the disk has silently damaged."),
   ("Archives", "Bulk-extracts zip, tar, 7z and rar, each into its own folder, or packs every folder into a zip. "
    "The archive is checked first; nothing lands outside the destination folder."),
   ("Problem names", "Paths that are too long, names ending with a dot or a space, characters Windows does not accept, empty files: it finds and fixes them."),
   ("Compare and space", "Compare two folders (only here, only there, different), copy what is missing or make the second equal to the first. Tile map of what fills the disk."),
   ("Watch and schedule", "Sorts new files of a folder by itself, or just tells you. Daily checks, always preview only. Everything can be undone from the History."),
   ("PDFs and comics", "Compresses PDFs with Ghostscript and keeps the result only if it really is smaller. Turns "
    "folders of images into <span class=\"file\">.cbz</span> comics."),
   ("Media", "Movies, TV shows, music, audiobooks, books, comics, manga and photos: media-server folder layout, "
    "details and artwork from open sources, missing items and skipped numbers."),
   ("Tags", "Tags and cover art of mp3, m4a, flac, ogg and opus, PDF and EPUB metadata, in bulk: same values, from the file name or by numbering. Undo from the History."),
   ("Images", "Change format (JPG, PNG, WebP, reads HEIC), shrink the size, remove the GPS location or all hidden data. "
    "Removing data from a JPG does not recompress it."),
   ("Analysis", "How much space each file type takes in a folder and which files are the largest, exportable to CSV."),
   ("History", "Every rename, move and tag change is recorded. One click and the files are back as they were."),
   ("Settings and languages", "27 languages. Named presets for each section, profiles, last values remembered. "
    "Drag a folder onto the window or open it from the right-click menu."),
  ],
  s_h2="Built so you lose nothing",
  s_sotto="Working on thousands of files at once is handy until something goes wrong. That is why four rules "
          "apply on every tab.",
  regole=[("Preview first", "See every file, its new name and where it will go, before anything is touched."),
          ("Recycle Bin only", "Nothing is deleted for good: whatever you remove is waiting in the system's Recycle Bin (Trash on a Mac)."),
          ("Never overwrite", "If a name is taken, the file becomes <span class=\"file\">name (2).pdf</span>. "
           "No file ever replaces another."),
          ("Everything can be undone", "Renames and moves can be rolled back from the History tab.")],
  v_h2="The real window", v_sotto="This is Organizer on Windows, in light and dark theme. The picture shows the Italian interface.",
  v_alt="The Organizer window on the Rename tab with eight photos in the preview",
  sezioni="Page sections",
  d_h2="Download", d_sotto="One file: download it and open it, even from a USB stick.",
  d_col=("Version", "Date", "File", "Size", "SHA-256"), d_attuale="current",
  l_h3="Linux", l_sotto="The same window on Ubuntu, Debian and Arch. The Programs tab installs with apt or pacman.",
  l_col=("File", "For", "Size", "SHA-256"),
  m_sotto="The same window on a Mac. The Programs tab installs with Homebrew.",
  m_per={"arm": "Macs with Apple chip (M1 and later)", "intel": "Macs with Intel processor"},
  m_req="Requires macOS 12 Monterey or later. Open the .dmg file and drag Organizer to the Applications folder.",
  m_avv_t="On first launch macOS may say it cannot verify the developer.",
  m_avv="This happens with apps not signed by Apple. Check that the SHA-256 fingerprint matches the one above (in Terminal: "
        "<code>shasum -a 256 {f}</code>), then open System Settings, Privacy &amp; Security, and choose \"Open Anyway\".",
  d_inst="With installation (Start menu, removed from Windows apps, no administrator rights):",
  l_per={"appimage": "AppImage: almost any distribution, older ones too", "deb": "Ubuntu, Debian, Mint",
         "arch": "Arch, Manjaro, EndeavourOS", "bin": "single file, recent distributions"},
  l_cmd_t="Install from the terminal, in the folder of the downloaded file:",
  l_req="The AppImage is a single file that runs on almost any 64-bit distribution, older ones too: it only needs "
        "glibc 2.28 (Debian 10, Ubuntu 20.04, RHEL 8, openSUSE Leap 15 or later). The packages need glibc 2.35 "
        "(Ubuntu 22.04, Debian 12, Arch or later) and add Organizer to the applications menu.",
  req="Requires Windows 10 (version 1809 or later) or Windows 11, 64-bit. The interface comes in 27 languages, chosen in Settings. "
      "PDF compression uses Ghostscript, installed separately: <code>winget install ArtifexSoftware.GhostScript</code>.",
  avv_t="On first launch Windows may say \"Windows protected your PC\".",
  avv="This happens with new programs that have no digital signature. Check that the SHA-256 fingerprint of the "
      "downloaded file matches the one above (in PowerShell: <code>Get-FileHash .\\{f}</code>), then choose "
      "\"More info\" and \"Run anyway\".",
  u_h2="How to use it", u_sotto="To set up a freshly installed PC:",
  passi=["Open <span class=\"file\">{f}</span> and go to the <strong>Programs</strong> tab.",
         "Press <strong>Open list</strong> and write the apps you want. Each one's id is found with "
         "<code>winget search name</code>.",
         "Press <strong>Test (does not install)</strong> to see what it will do, then "
         "<strong>Install checked</strong>. Windows asks for administrator rights once."],
  u_dopo="To tidy up files: pick the tab and the folder, press <strong>Preview</strong>, untick anything "
         "you don't want touched, then run it.",
  n_h2="What's new", piede="Organizer {v} · open source (GPL-3.0) · made with Claude by Anthropic",
  os_h2="Open source", os_nav="Open source",
  os_p=["Organizer is free software under the <a href=\"/download/LICENSE.txt\">GPL-3.0</a> license: use, study, change and share it under the same terms. The source code will be published on GitHub.",
        "It was written with <strong>Claude</strong>, Anthropic's AI model.",
        "Media tab data: TMDB, MusicBrainz, Cover Art Archive, Open Library, AniList. This product uses the TMDB API but is not endorsed or certified by TMDB."],
  l_vecchia="Linux is currently at version {v}: the Media tab will follow.", peso_fmt=lambda mb: f"{mb:.1f} MB",
 ),
}

# novità per lingua: {lingua: {versione: [righe]}}
NOVITA = {"it": {v[0]: v[2] for v in VERSIONI}, "en": {v[0]: v[3] for v in VERSIONI}}
SALTATE = {}                           # {codice: motivo} delle lingue senza file o con un file sbagliato


def _peso(lingua):
    if lingua in lingue_sito.PUNTO_DECIMALE:
        return lambda mb: f"{mb:.1f} MB"
    return lambda mb: f"{mb:.1f}".replace(".", ",") + " MB"


def carica_lingue():
    """Aggiunge a T, NOVITA e ai testi legali le lingue tradotte: solo i file presenti e senza errori."""
    rif = lingue_sito.raccogli(sys.modules[__name__], legale, "en")

    def titolare(x):
        if isinstance(x, str):
            return x.replace(lingue_sito.SEGNA_TITOLARE, legale.TITOLARE).replace(lingue_sito.SEGNA_CONTATTO,
                                                                                   legale.CONTATTO)
        return [titolare(v) for v in x]

    for codice in lingue_sito.LINGUE:
        if codice in T:
            continue
        try:
            d = lingue_sito.leggi(codice)
        except (OSError, ValueError, RecursionError) as e:   # file rovinato: la lingua salta, il sito si genera
            SALTATE[codice] = f"lingue/{codice}.json non si legge ({type(e).__name__})"
            continue
        if d is None:
            SALTATE[codice] = "manca lingue/" + codice + ".json"
            continue
        errori = lingue_sito.controlla(rif, d)
        if errori:
            SALTATE[codice] = f"{len(errori)} errori, il primo: {errori[0]}"
            continue
        T[codice] = dict(d["pagina"], dir=codice + "/", casa=f"/{codice}/", peso_fmt=_peso(codice))
        NOVITA[codice] = d["novita"]
        g = d["legale"]
        legale.NOMI[codice] = {"privacy": ("privacy.html", g["privacy_titolo"]), "note": ("legal.html", g["note_titolo"])}
        legale.AVVISO_PIEDE[codice] = g["avviso_piede"]
        legale.ETICHETTA_AGGIORNATO[codice] = g["aggiornato"]
        legale.FA_FEDE[codice] = g["fa_fede"]
        legale.PRIVACY[codice] = titolare(g["privacy"])
        legale.NOTE[codice] = titolare(g["note"])


carica_lingue()

RIGHE = [("IMG_20260712_101530.JPG", "Vacanze 2026 001.jpg"), ("IMG_20260712_114402.JPG", "Vacanze 2026 002.jpg"),
         ("DSC_0042 copia.jpg", "Vacanze 2026 003.jpg"), ("foto mare (1).jpg", "Vacanze 2026 004.jpg"),
         ("Foto_Mare.jpeg", "Vacanze 2026 005.jpeg"), ("WhatsApp Image 2026-07-15.jpeg", "Vacanze 2026 006.jpeg")]

LUNA = ('<svg class="luna" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" '
        'stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M20.5 14.5A8.5 8.5 0 0 1 9.5 3.5 '
        '8.5 8.5 0 1 0 20.5 14.5z"/></svg>')
SOLE = ('<svg class="sole" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" '
        'stroke-linecap="round" aria-hidden="true"><circle cx="12" cy="12" r="4"/><path d="M12 2v2M12 20v2M4.9 4.9l1.4 '
        '1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4"/></svg>')


def dati_file(v):
    f = PUB / "download" / f"Organizer-{v}.exe"
    sha = (PUB / "download" / f"Organizer-{v}.exe.sha256").read_text(encoding="ascii").split()[0]
    return f.name, f.stat().st_size / 1048576, sha


def blocco_setup(t, v):
    """Riga dell'installatore di Windows, se c'e' il file della versione."""
    nome = f"Organizer-{v}-setup.exe"
    f = PUB / "download" / nome
    if not f.exists():
        return ""
    sha = (PUB / "download" / f"{nome}.sha256").read_text(encoding="ascii").split()[0]
    return (f'      <p class="requisiti">{t["d_inst"]} <a href="/download/{nome}" download><span class="file">{nome}</span></a>'
            f' · {t["peso_fmt"](f.stat().st_size / 1048576)} · SHA-256 <span class="impronta">{sha}</span></p>' + chr(10))


def file_linux(v):
    """(tipo, nome, MB, sha) dei file Linux della versione, solo quelli presenti in download/."""
    out = []
    for tipo, nome in (("appimage", f"Organizer-{v}-x86_64.AppImage"), ("deb", f"organizer_{v}_amd64.deb"),
                       ("arch", f"organizer-{v}-1-x86_64.pkg.tar.zst"), ("bin", f"Organizer-{v}-linux-x86_64")):
        f = PUB / "download" / nome
        if f.exists():
            sha = (PUB / "download" / f"{nome}.sha256").read_text(encoding="ascii").split()[0]
            out.append((tipo, nome, f.stat().st_size / 1048576, sha))
    return out


def file_mac(v):
    """(tipo, nome, MB, sha) dei .dmg della versione, solo quelli presenti in download/."""
    out = []
    for tipo, nome in (("arm", f"Organizer-{v}-macos-arm64.dmg"), ("intel", f"Organizer-{v}-macos-x86_64.dmg")):
        f = PUB / "download" / nome
        if f.exists():
            sha = (PUB / "download" / f"{nome}.sha256").read_text(encoding="ascii").split()[0]
            out.append((tipo, nome, f.stat().st_size / 1048576, sha))
    return out


def blocco_mac(t, v):
    fm = file_mac(v)
    if not fm:
        return ""
    righe = "".join(f'            <tr><td><a href="/download/{n}" download><span class="file">{n}</span></a></td>'
                    f'<td>{t["m_per"][tipo]}</td><td>{t["peso_fmt"](mb)}</td><td class="impronta">{sha}</td></tr>' + chr(10)
                    for tipo, n, mb, sha in fm)
    return f"""      <h3 class="linux" id="macos">macOS</h3>
      <p class="sotto">{t["m_sotto"]}</p>
      <div class="scarica">
        <table class="versioni">
          <thead>
            <tr>{"".join(f"<th>{c}</th>" for c in t["l_col"])}</tr>
          </thead>
          <tbody>
{righe}          </tbody>
        </table>
      </div>
      <p class="requisiti">{t["m_req"]}</p>
      <div class="avviso">
        <strong>{t["m_avv_t"]}</strong>
        {t["m_avv"].format(f=fm[0][1])}
      </div>
"""


def azioni(t, v, f, peso):
    """Pulsante di download: Windows senza JavaScript; anima.js lo gira sul file del sistema di chi
    visita (Linux: AppImage; Mac: la sezione macOS, perche' i .dmg sono due). Sotto, gli altri sistemi."""
    fl = {tipo: (n, mb) for tipo, n, mb, _ in file_linux(v)}
    fm = file_mac(v)
    dati, note, altri = "", [f'<span class="nota" data-os="win">{t["nota"].format(p=peso)}</span>'], []
    if "appimage" in fl:
        n, mb = fl["appimage"]
        dati += f' data-linux="/download/{n}"'
        note.append(f'<span class="nota" data-os="linux" hidden>{t["nota_linux"].format(p=t["peso_fmt"](mb))}</span>')
        altri.append('<a href="#linux">Linux</a>')
    if fm:
        dati += ' data-mac="#macos"'
        note.append(f'<span class="nota" data-os="mac" hidden>{t["nota_mac"]}</span>')
        altri.append('<a href="#macos">macOS</a>')
    anche = f'<span class="nota anche">{t["anche"]} ' + " · ".join(altri) + "</span>" if altri else ""
    return (f'<a class="bottone" href="/download/{f}" download{dati}>{t["scarica"].format(v=v)}</a>' + chr(10)
            + chr(10).join("          " + x for x in note + ([anche] if anche else [])))


def blocco_linux(t, v):
    # l'ultima versione che ha i file Linux: Windows puo' essere piu' avanti
    vl = next((x[0] for x in VERSIONI if file_linux(x[0])), None)
    if not vl:
        return ""
    fl = file_linux(vl)
    vecchia = f'      <p class="requisiti">{t["l_vecchia"].format(v=vl)}</p>\n' if vl != v else ""
    righe = "".join(f'            <tr><td><a href="/download/{n}" download><span class="file">{n}</span></a></td>'
                    f'<td>{t["l_per"][tipo]}</td><td>{t["peso_fmt"](mb)}</td><td class="impronta">{sha}</td></tr>' + chr(10)
                    for tipo, n, mb, sha in fl)
    nomi = {tipo: n for tipo, n, _, _ in fl}
    cmd = []
    if "appimage" in nomi:
        cmd.append(f"chmod +x {nomi['appimage']} &amp;&amp; ./{nomi['appimage']}")
    if "deb" in nomi:
        cmd.append(f"sudo apt install ./{nomi['deb']}")
    if "arch" in nomi:
        cmd.append(f"sudo pacman -U {nomi['arch']}")
    if "bin" in nomi:
        cmd.append(f"chmod +x {nomi['bin']} &amp;&amp; ./{nomi['bin']}")
    comandi = "".join(f"        <li><code>{c}</code></li>" + chr(10) for c in cmd)
    return f"""      <h3 class="linux" id="linux">{t["l_h3"]}</h3>
      <p class="sotto">{t["l_sotto"]}</p>
{vecchia}      <div class="scarica">
        <table class="versioni">
          <thead>
            <tr>{"".join(f"<th>{c}</th>" for c in t["l_col"])}</tr>
          </thead>
          <tbody>
{righe}          </tbody>
        </table>
      </div>
      <p class="requisiti">{t["l_cmd_t"]}</p>
      <ul class="comandi">
{comandi}      </ul>
      <p class="requisiti">{t["l_req"]}</p>
"""


def data(iso, lingua):
    if lingua not in MESI:             # le lingue tradotte: data ISO, uguale per tutte
        return iso
    a, m, g = iso.split("-")
    return f"{int(g)} {MESI[lingua][int(m) - 1]} {a}"


def menu_lingue(lingua, quale=None):
    """Menu delle lingue senza JavaScript (<details>). `quale`: la pagina legale, senno' la pagina principale."""
    voci = []
    for c in T:
        nome, attr = lingue_sito.LINGUE[c]
        href = "/" + T[c]["dir"] + (legale.NOMI[c][quale][0] if quale else "")
        qui = ' aria-current="page"' if c == lingua else ""
        voci.append(f'          <li><a href="{href}" hreflang="{attr}" lang="{attr}"{qui}>{nome}</a></li>')
    nome, attr = lingue_sito.LINGUE[lingua]
    return (f'<details class="lingue">\n        <summary lang="{attr}">{nome}</summary>\n        <ul>\n'
            + "\n".join(voci) + "\n        </ul>\n      </details>")


def piede(lingua, v):
    base = "/" + T[lingua]["dir"]
    legali = " · ".join(f'<a href="{base}{f}">{n}</a>' for f, n in legale.NOMI[lingua].values())
    return "\n".join(["<footer>", '  <div class="giro">' + T[lingua]["piede"].format(v=v),
                      f"    <p>{legale.AVVISO_PIEDE[lingua]}</p>", f"    <p>{legali}</p>", "  </div>", "</footer>"])


def pagina_legale(lingua, quale):
    t = T[lingua]
    file, titolo = legale.NOMI[lingua][quale]
    corpo = []
    for h, parti in (legale.PRIVACY if quale == "privacy" else legale.NOTE)[lingua]:
        corpo.append(f"      <h2>{h}</h2>")
        for p in parti:
            corpo.append("      <ul>" + "".join(f"<li>{x}</li>" for x in p) + "</ul>" if isinstance(p, list)
                         else f"      <p>{p}</p>")
    agg = legale.ETICHETTA_AGGIORNATO[lingua]
    quando = legale.AGGIORNATO.get(lingua, legale.AGGIORNATO_ISO)
    # la pagina tradotta rimanda alla stessa pagina in italiano, non sempre alla privacy
    fede = legale.FA_FEDE[lingua].replace('"/privacy.html"', f'"/{legale.NOMI["it"][quale][0]}"')
    fede = f'\n      <p class="requisiti">{fede}</p>' if fede else ""
    return f"""<!DOCTYPE html>
<html lang="{lingue_sito.LINGUE[lingua][1]}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{escape(titolo)} · Organizer</title>
<link rel="stylesheet" href="/stile.css">
<script src="/anima.js"></script>
<link rel="icon" href="/favicon.ico" sizes="any">
</head>
<body>

<header>
  <div class="giro">
    <a class="marchio" href="{t["casa"]}"><img src="/icona.png" alt="" width="24" height="24">Organizer</a>
    <nav>
      {menu_lingue(lingua, quale)}
      <button class="tema" type="button" hidden aria-label="{escape(t["tema"])}" title="{escape(t["tema"])}">{LUNA}{SOLE}</button>
    </nav>
  </div>
</header>

<main>
  <article class="giro legale">
      <h1>{titolo}</h1>
      <p class="requisiti">{agg} {quando}</p>{fede}
{chr(10).join(corpo)}
  </article>
</main>

{piede(lingua, VERSIONI[0][0])}
</body>
</html>
"""


def pagina(lingua):
    t = T[lingua]
    v = VERSIONI[0][0]
    f, mb, _ = dati_file(v)
    peso = t["peso_fmt"](mb)
    righe = "\n".join(
        f'              <tr><td><span class="spunta"></span></td><td><span class="file">{escape(a)}</span></td>'
        f'<td><span class="file nuovo">{escape(b)}</span></td></tr>' for a, b in RIGHE)
    schede = "\n".join(f'        <div class="scheda">\n          <h3>{h}</h3>\n          <p>{p}</p>\n        </div>'
                       for h, p in t["schede"])
    regole = "\n".join(f"        <li><strong>{h}</strong><span>{p}</span></li>" for h, p in t["regole"])
    versioni = []
    for i, (ver, iso, _, _) in enumerate(VERSIONI):
        fn, mbv, sha = dati_file(ver)
        segno = f'<span class="attuale">{t["d_attuale"]}</span>' if i == 0 else ""
        versioni.append(f'            <tr><td><strong>{ver}</strong>{segno}</td><td>{data(iso, lingua)}</td>'
                        f'<td><a href="/download/{fn}" download><span class="file">{fn}</span></a></td>'
                        f'<td>{t["peso_fmt"](mbv)}</td><td class="impronta">{sha}</td></tr>')
    novita = "\n".join(
        f'      <h3>{ver} · {data(iso, lingua)}</h3>\n      <ul>\n'
        + "\n".join(f"        <li>{escape(x)}</li>" for x in NOVITA[lingua][ver]) + "\n      </ul>"
        for ver, iso, _, _ in VERSIONI)
    passi = "\n".join(f"        <li>{p.format(f=f)}</li>" for p in t["passi"])
    n1, n2, n3 = t["nav"]
    alternate = "\n".join(f'<link rel="alternate" hreflang="{lingue_sito.LINGUE[c][1]}" href="{SITO}/{T[c]["dir"]}">'
                          for c in T)
    return f"""<!DOCTYPE html>
<html lang="{lingue_sito.LINGUE[lingua][1]}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{escape(t["titolo"])}</title>
<meta name="description" content="{escape(t["descr"])}">
<meta name="theme-color" content="#f4f6f7" media="(prefers-color-scheme: light)">
<meta name="theme-color" content="#0e1114" media="(prefers-color-scheme: dark)">
<link rel="stylesheet" href="/stile.css">
<script src="/anima.js"></script>
<link rel="icon" href="/favicon.ico" sizes="any">
<link rel="apple-touch-icon" href="/apple-touch-icon.png">
{alternate}
<link rel="alternate" hreflang="x-default" href="{SITO}/">
</head>
<body>

<header>
  <div class="giro">
    <a class="marchio" href="{t["casa"]}"><img src="/icona.png" alt="" width="24" height="24">Organizer</a>
    <nav>
      {menu_lingue(lingua)}
      <button class="tema" type="button" hidden aria-label="{escape(t["tema"])}" title="{escape(t["tema"])}">{LUNA}{SOLE}</button>
    </nav>
  </div>
  <nav class="sezioni" aria-label="{escape(t["sezioni"])}">
    <div class="giro">
      <a href="#funzioni">{n1}</a>
      <a href="#sicurezza">{n2}</a>
      <a href="#finestra">{t["v_h2"]}</a>
      <a href="#download">{n3}</a>
      <a href="#uso">{t["u_h2"]}</a>
      <a href="#novita">{t["n_h2"]}</a>
      <a href="#opensource">{t["os_nav"]}</a>
    </div>
  </nav>
</header>

<main>
  <div class="giro">
    <div class="apertura">
      <div>
        <h1>{t["h1"]}</h1>
        <p>{t["intro"]}</p>
        <div class="azioni">
          {azioni(t, v, f, peso)}
        </div>
      </div>
      <div class="anteprima" role="img" aria-label="{escape(t["fin_alt"])}">
        <div class="finestra">
          <div class="barra-titolo"><img src="/icona.png" alt="" width="16" height="16">Organizer {v} · {t["fin_titolo"]}
            <span class="schede-finte"><span>{t["fin_schede"][0]}</span><span class="attiva">{t["fin_schede"][1]}</span><span>{t["fin_schede"][2]}</span></span>
          </div>
          <table>
            <thead><tr><th></th><th>{t["col"][0]}</th><th>{t["col"][1]}</th></tr></thead>
            <tbody>
{righe}
            </tbody>
          </table>
          <div class="piede-finestra"><span>{t["fin_piede"]}</span><span class="finto-bottone">{t["fin_bottone"]}</span></div>
        </div>
      </div>
    </div>
  </div>

  <section id="funzioni">
    <div class="giro">
      <h2>{t["f_h2"]}</h2>
      <p class="sotto">{t["f_sotto"]}</p>
      <div class="schede">
        <div class="scheda larga">
          <div>
            <h3>{t["prog"][0]}</h3>
            <p>{t["prog"][1]}</p>
          </div>
<pre class="codice">{{ <span class="chiave">"programmi"</span>: [
  {{ <span class="chiave">"id"</span>: <span class="valore">"7zip.7zip"</span> }},
  {{ <span class="chiave">"id"</span>: <span class="valore">"VideoLAN.VLC"</span> }},
  {{ <span class="chiave">"id"</span>: <span class="valore">"Mozilla.Firefox"</span> }}
] }}</pre>
        </div>
{schede}
      </div>
    </div>
  </section>

  <section id="sicurezza">
    <div class="giro">
      <h2>{t["s_h2"]}</h2>
      <p class="sotto">{t["s_sotto"]}</p>
      <ul class="regole">
{regole}
      </ul>
    </div>
  </section>

  <section id="finestra">
    <div class="giro">
      <h2>{t["v_h2"]}</h2>
      <p class="sotto">{t["v_sotto"]}</p>
      <div class="vera">
        <img class="solo-chiaro" src="/img/rinomina-chiaro.png" width="1180" height="620" alt="{escape(t["v_alt"])}" loading="lazy">
        <img class="solo-scuro" src="/img/rinomina-scuro.png" width="1180" height="620" alt="{escape(t["v_alt"])}" loading="lazy">
      </div>
    </div>
  </section>

  <section id="download">
    <div class="giro">
      <h2>{t["d_h2"]}</h2>
      <p class="sotto">{t["d_sotto"]}</p>
      <div class="scarica">
        <table class="versioni">
          <thead>
            <tr>{"".join(f"<th>{c}</th>" for c in t["d_col"])}</tr>
          </thead>
          <tbody>
{chr(10).join(versioni)}
          </tbody>
        </table>
      </div>
{blocco_setup(t, v)}      <p class="requisiti">{t["req"]}</p>
      <div class="avviso">
        <strong>{t["avv_t"]}</strong>
        {t["avv"].format(f=f)}
      </div>
{blocco_linux(t, v)}{blocco_mac(t, v)}    </div>
  </section>

  <section id="uso">
    <div class="giro">
      <h2>{t["u_h2"]}</h2>
      <p class="sotto">{t["u_sotto"]}</p>
      <ol class="passi">
{passi}
      </ol>
      <p class="sotto dopo">{t["u_dopo"]}</p>
    </div>
  </section>

  <section id="novita" class="novita">
    <div class="giro">
      <h2>{t["n_h2"]}</h2>
{novita}
    </div>
  </section>
  <section id="opensource" class="novita">
    <div class="giro">
      <h2>{t["os_h2"]}</h2>
      {"".join(f'<p class="sotto">{x}</p>' for x in t["os_p"])}
    </div>
  </section>

</main>

{piede(lingua, v)}

</body>
</html>
"""


def versione_json():
    """Quello che il programma legge per l'avviso: l'ultima versione e le impronte dei file da scaricare."""
    v = VERSIONI[0][0]
    sha = {"windows": dati_file(v)[2]}
    sha.update({"linux": s for tipo, _, _, s in file_linux(v) if tipo == "bin"})
    sha.update({{"arm": "mac-arm64", "intel": "mac-x86_64"}[tipo]: s for tipo, _, _, s in file_mac(v)})
    return json.dumps({"versione": v, "sha256": sha}, indent=1) + "\n"


if __name__ == "__main__":
    (PUB / "versione.json").write_text(versione_json(), encoding="ascii", newline="\n")
    print("scritto", (PUB / "versione.json").relative_to(QUI))
    for codice, motivo in SALTATE.items():
        print(f"LINGUA SALTATA {codice}: {motivo}")
    for lingua, t in T.items():
        dest = PUB / t["dir"] / "index.html"
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_text(pagina(lingua), encoding="utf-8", newline="\n")
        print("scritto", dest.relative_to(QUI))
        for quale, (file, _) in legale.NOMI[lingua].items():
            d = PUB / t["dir"] / file
            d.write_text(pagina_legale(lingua, quale), encoding="utf-8", newline="\n")
            print("scritto", d.relative_to(QUI))
