// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! L'anteprima di un video (un fotogramma al 10% della durata) o la copertina di un file audio,
//! fatta da ffmpeg come PNG piccolo in un file temporaneo, letta e cancellata subito.

use std::fs;
use std::path::Path;
use std::time::Duration;

use crate::base::nome_provvisorio;
use crate::processo;

/// Tetto del PNG letto.
const TETTO: u64 = 8 * 1024 * 1024;

/// Il comando che scrive l'anteprima di `entrata` in `uscita` (PNG largo al massimo 480).
pub fn comando(ffmpeg: &Path, entrata: &Path, secondo: Option<f64>, uscita: &Path) -> Vec<String> {
    let mut c = vec![ffmpeg.display().to_string()];
    c.extend(["-hide_banner", "-nostdin", "-loglevel", "error", "-y"].map(String::from));
    if let Some(s) = secondo.filter(|s| s.is_finite() && *s > 0.0) {
        c.extend(["-ss".to_string(), format!("{s:.2}")]);
    }
    c.extend(["-i".to_string(), entrata.display().to_string()]);
    // dentro 480x480 anche per video verticali e copertine strette
    let vf = "scale=w='min(480,iw)':h='min(480,ih)':force_original_aspect_ratio=decrease";
    c.extend(["-map", "0:v:0", "-frames:v", "1", "-vf", vf, "-c:v", "png", "-f", "image2"].map(String::from));
    c.push(uscita.display().to_string());
    c
}

/// I byte del PNG; None se non c'e' immagine (audio senza copertina) o ffmpeg non riesce.
pub fn png(ffmpeg: &Path, ffprobe: Option<&Path>, entrata: &Path) -> Option<Vec<u8>> {
    let secondo = if super::e_audio(entrata) {
        None
    } else {
        ffprobe.and_then(|f| super::durata(f, entrata)).map(|d| d * 0.1)
    };
    let uscita = nome_provvisorio(&std::env::temp_dir(), ".png");
    let esito = processo::esegui_con(
        &comando(ffmpeg, entrata, secondo, &uscita),
        &processo::Opzioni { attesa: Some(Duration::from_secs(30)), ..Default::default() },
    );
    let dati = match esito {
        Ok(u) if u.riuscito() && fs::metadata(&uscita).is_ok_and(|m| m.len() > 0 && m.len() <= TETTO) => {
            fs::read(&uscita).ok()
        }
        _ => None,
    };
    let _ = fs::remove_file(&uscita);
    dati
}
