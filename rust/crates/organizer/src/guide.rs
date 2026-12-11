// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Il mini tutorial di due righe sotto il titolo di ogni sezione, e le stesse righe nelle
//! tessere della Home. Le chiavi sono i titoli delle sezioni; i testi si traducono a video.

use organizer_core::lingua::segna;

const GUIDE: &[(&str, &str)] = &[
    ("Rinomina", segna("Cambia il nome di tanti file in un colpo: sostituisci testo, numera, cambia maiuscole. Prima vedi l'anteprima.")),
    ("Duplicati", segna("Trova i file identici (anche con nomi diversi) e lascia solo una copia. Quello in verde è quello che resta.")),
    ("Sposta e smista", segna("Mette i file nelle cartelle giuste, per tipo, data o nome. Prima vedi dove andrebbe ogni file.")),
    ("Pulizia", segna("Cerca cartelle vuote, file temporanei e rimasugli. Spunta quello che vuoi togliere: va nel Cestino.")),
    ("Integrità", segna("Controlla che i file non siano rovinati o troncati, e ti dice quali non si aprono più.")),
    ("Impronte", segna("Calcola l'impronta (SHA-256 e simili) dei file, per controllare che una copia sia identica all'originale.")),
    ("Archivi", segna("Apre e crea archivi ZIP, 7z e simili, e controlla che dentro sia tutto a posto.")),
    ("Nomi problematici", segna("Trova nomi che danno guai: caratteri vietati, percorsi troppo lunghi, spazi in fondo.")),
    ("Confronto", segna("Mette due cartelle una accanto all'altra e mostra cosa manca, cosa è nuovo e cosa è cambiato.")),
    ("Spazio", segna("Mostra DOVE va lo spazio: una mappa a blocchi delle cartelle più pesanti, con il Cestino a portata di mano.")),
    ("Analisi", segna("Mostra COSA occupa spazio: totali per tipo di file, i file più grandi, e un CSV da salvare.")),
    ("Osserva", segna("Tiene d'occhio una cartella e smista da solo i file nuovi che arrivano, con le regole che scegli.")),
    ("Pianifica", segna("Fa partire un lavoro a un'ora che scegli, ogni giorno o ogni settimana, anche a programma chiuso.")),
    ("Media", segna("Cerca titoli, copertine e dati di film, serie, musica e libri, e rinomina i file di conseguenza.")),
    ("Tag", segna("Legge e scrive i tag dei file audio (titolo, artista, album, copertina), anche su molti file insieme.")),
    ("Immagini", segna("Ridimensiona, converte e ordina le foto, anche per data di scatto. Gli originali non si toccano.")),
    ("Converti video", segna("Cambia formato o peso ai video con ffmpeg, con profili pronti per telefono, TV o web.")),
    ("Converti audio", segna("Cambia formato o qualità alla musica con ffmpeg, anche per una cartella intera.")),
    ("PDF e fumetti", segna("Unisce, divide e comprime PDF, e converte fumetti tra CBZ e PDF.")),
    ("Programmi", segna("Installa e aggiorna i programmi di uso comune con un clic, scegliendoli da un elenco.")),
    ("Programmi installati", segna("Mostra i programmi che hai sul computer e quelli che hanno un aggiornamento pronto.")),
    ("Registro", segna("L'elenco di tutto quello che Organizer ha fatto sui tuoi file, con la possibilità di annullare.")),
    ("Impostazioni", segna("Lingua, aspetto, profili e avvisi. Qui scegli anche la grafica: vetro liquido, colori e chiaro o scuro.")),
];

/// Le due righe di aiuto della sezione con questo titolo, se ne ha.
pub fn guida_di(titolo: &str) -> Option<&'static str> {
    GUIDE.iter().find(|(t, _)| *t == titolo).map(|(_, g)| *g)
}

#[cfg(test)]
mod prove {
    use super::*;

    #[test]
    fn ogni_sezione_del_menu_ha_la_sua_guida() {
        for (_, voci) in crate::app::GRUPPI_MENU {
            for (titolo, _) in *voci {
                if *titolo != "Inizio" {
                    assert!(guida_di(titolo).is_some(), "manca la guida di «{titolo}»");
                }
            }
        }
    }
}
