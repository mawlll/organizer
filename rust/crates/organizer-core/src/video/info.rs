// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Le informazioni di un file audio o video (come AVInaptic o MediaInfo): contenitore,
//! durata, bitrate, e per ogni traccia codec, profilo, risoluzione, rapporto d'aspetto,
//! fotogrammi al secondo, profondita' di colore, HDR, interlacciato, canali, frequenza,
//! lingua; piu' i capitoli. Letto da ffprobe in JSON; ogni testo letto dal file si pulisce
//! (caratteri di controllo e lunghezza) prima di mostrarlo.

use std::path::Path;
use std::time::Duration;

use serde_json::Value;

use crate::{processo, t, tf};

/// Una traccia.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Traccia {
    /// video, audio, subtitle, attachment, data
    pub tipo: String,
    pub codec: String,
    pub profilo: String,
    pub lingua: String,
    pub titolo: String,
    pub larghezza: u32,
    pub altezza: u32,
    /// rapporto d'aspetto mostrato, es. «16:9»
    pub aspetto: String,
    pub fps: Option<f64>,
    pub pixel: String,
    pub bit: Option<u32>,
    /// «HDR10 (PQ)», «HLG»; vuoto = SDR
    pub hdr: String,
    pub interlacciato: bool,
    pub canali: Option<u32>,
    pub disposizione: String,
    pub frequenza: Option<u32>,
    pub bitrate: Option<u64>,
    pub predefinita: bool,
    pub forzata: bool,
    /// copertina (immagine allegata) e non video vero
    pub copertina: bool,
}

/// Tutto il file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Info {
    pub contenitore: String,
    pub durata: Option<f64>,
    pub byte: Option<u64>,
    pub bitrate: Option<u64>,
    pub tracce: Vec<Traccia>,
    pub capitoli: usize,
    pub titolo: String,
}

impl Info {
    /// La prima traccia video vera (non la copertina).
    pub fn video(&self) -> Option<&Traccia> {
        self.tracce.iter().find(|t| t.tipo == "video" && !t.copertina)
    }

    pub fn audio(&self) -> impl Iterator<Item = &Traccia> {
        self.tracce.iter().filter(|t| t.tipo == "audio")
    }
}

/// Un testo letto dal file, pulito: niente caratteri di controllo o di direzione, al massimo `n`.
fn pulito(s: &str, n: usize) -> String {
    s.chars()
        .filter(|c| !c.is_control() && !matches!(*c as u32, 0x061C | 0x200B..=0x200F | 0x2028..=0x202E | 0x2066..=0x2069 | 0xFEFF))
        .take(n)
        .collect()
}

fn testo(v: &Value, k: &str) -> String {
    pulito(v.get(k).and_then(Value::as_str).unwrap_or_default(), 80)
}

fn numero<T: std::str::FromStr>(v: &Value, k: &str) -> Option<T> {
    match v.get(k)? {
        Value::String(s) => s.trim().parse().ok(),
        Value::Number(n) => n.to_string().parse().ok(),
        _ => None,
    }
}

/// «24000/1001» -> 23.976.
pub fn frazione(s: &str) -> Option<f64> {
    let (a, b) = s.split_once('/')?;
    let (a, b): (f64, f64) = (a.trim().parse().ok()?, b.trim().parse().ok()?);
    let r = a / b;
    (r.is_finite() && r > 0.0 && r < 1000.0).then_some(r)
}

/// Dal JSON di ffprobe.
pub fn leggi(json: &str) -> Option<Info> {
    let v: Value = serde_json::from_str(json).ok()?;
    let f = v.get("format")?;
    let mut info = Info {
        contenitore: testo(f, "format_long_name"),
        durata: numero::<f64>(f, "duration").filter(|d| d.is_finite() && *d > 0.0),
        byte: numero(f, "size"),
        bitrate: numero(f, "bit_rate"),
        capitoli: v.get("chapters").and_then(Value::as_array).map_or(0, Vec::len),
        titolo: f.get("tags").map(|t| testo(t, "title")).unwrap_or_default(),
        tracce: Vec::new(),
    };
    for s in v.get("streams").and_then(Value::as_array).into_iter().flatten().take(200) {
        let tags = s.get("tags").cloned().unwrap_or(Value::Null);
        let disp = s.get("disposition").cloned().unwrap_or(Value::Null);
        let flag = |k: &str| disp.get(k).and_then(Value::as_i64) == Some(1);
        let trasf = testo(s, "color_transfer");
        let hdr = match trasf.as_str() {
            "smpte2084" => "HDR10 (PQ)".to_string(),
            "arib-std-b67" => "HLG".to_string(),
            _ => String::new(),
        };
        let pixel = testo(s, "pix_fmt");
        let bit = numero::<u32>(s, "bits_per_raw_sample").or_else(|| {
            if pixel.contains("10") {
                Some(10)
            } else if pixel.contains("12") {
                Some(12)
            } else if pixel.starts_with("yuv") || pixel.starts_with("nv12") {
                Some(8)
            } else {
                None
            }
        });
        let campo = testo(s, "field_order");
        info.tracce.push(Traccia {
            tipo: testo(s, "codec_type"),
            codec: testo(s, "codec_name"),
            profilo: testo(s, "profile"),
            lingua: testo(&tags, "language"),
            titolo: testo(&tags, "title"),
            larghezza: numero(s, "width").unwrap_or(0),
            altezza: numero(s, "height").unwrap_or(0),
            // «0:1» = ffprobe non lo sa
            aspetto: Some(testo(s, "display_aspect_ratio")).filter(|a| a != "0:1" && a != "N/A").unwrap_or_default(),
            fps: s
                .get("avg_frame_rate")
                .and_then(Value::as_str)
                .and_then(frazione)
                .or_else(|| s.get("r_frame_rate").and_then(Value::as_str).and_then(frazione)),
            pixel,
            bit,
            hdr,
            interlacciato: matches!(campo.as_str(), "tt" | "bb" | "tb" | "bt"),
            canali: numero(s, "channels"),
            disposizione: testo(s, "channel_layout"),
            frequenza: numero(s, "sample_rate"),
            bitrate: numero(s, "bit_rate").or_else(|| numero(&tags, "BPS")),
            predefinita: flag("default"),
            forzata: flag("forced"),
            copertina: flag("attached_pic"),
        });
    }
    Some(info)
}

/// Il comando di ffprobe.
pub fn comando(ffprobe: &Path, file: &str) -> Vec<String> {
    [ffprobe.display().to_string()]
        .into_iter()
        .chain(
            ["-v", "error", "-print_format", "json", "-show_format", "-show_streams", "-show_chapters"]
                .iter()
                .map(|s| s.to_string()),
        )
        .chain([file.to_string()])
        .collect()
}

/// Le informazioni del file (o di un ingresso di ffmpeg come `concat:a|b`).
pub fn leggi_file(ffprobe: &Path, file: &str) -> Result<Info, String> {
    let u = processo::esegui_con(
        &comando(ffprobe, file),
        &processo::Opzioni { attesa: Some(Duration::from_secs(60)), ..Default::default() },
    )
    .map_err(|e| e.to_string())?;
    if !u.riuscito() {
        let riga = u.err.lines().rev().find(|r| !r.trim().is_empty()).unwrap_or_default();
        return Err(if riga.is_empty() { t("ffprobe non è riuscito") } else { pulito(riga, 300) });
    }
    leggi(&u.out).ok_or_else(|| t("risposta di ffprobe non valida"))
}

/// Durata come «1:32:05» o «4:07».
pub fn ore(s: f64) -> String {
    let s = s.max(0.0).round() as u64;
    let (h, m, s) = (s / 3600, (s / 60) % 60, s % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

fn kbps(b: u64) -> String {
    if b >= 10_000_000 { format!("{:.1} Mb/s", b as f64 / 1e6) } else { format!("{} kb/s", b / 1000) }
}

/// Il rapporto da leggere, una riga per voce.
pub fn rapporto(i: &Info) -> String {
    let mut r = Vec::new();
    if !i.titolo.is_empty() {
        r.push(tf("Titolo: {0}", &[&i.titolo]));
    }
    r.push(tf("Contenitore: {0}", &[&i.contenitore]));
    if let Some(d) = i.durata {
        r.push(tf("Durata: {0}", &[&ore(d)]));
    }
    if let Some(b) = i.byte {
        r.push(tf("Dimensione: {0}", &[&crate::analisi::misura(b as f64)]));
    }
    if let Some(b) = i.bitrate {
        r.push(tf("Bitrate totale: {0}", &[&kbps(b)]));
    }
    if i.capitoli > 0 {
        r.push(tf("Capitoli: {0}", &[&i.capitoli]));
    }
    for (n, tr) in i.tracce.iter().enumerate() {
        let mut parti: Vec<String> = Vec::new();
        let codec = if tr.profilo.is_empty() { tr.codec.clone() } else { format!("{} ({})", tr.codec, tr.profilo) };
        parti.push(codec);
        match tr.tipo.as_str() {
            "video" if tr.copertina => parti.push(t("copertina")),
            "video" => {
                parti.push(format!("{}x{}", tr.larghezza, tr.altezza));
                if !tr.aspetto.is_empty() && tr.aspetto != "N/A" {
                    parti.push(tr.aspetto.clone());
                }
                if let Some(f) = tr.fps {
                    parti.push(format!("{} fps", (f * 1000.0).round() / 1000.0));
                }
                if let Some(b) = tr.bit {
                    parti.push(format!("{b} bit"));
                }
                if !tr.pixel.is_empty() {
                    parti.push(tr.pixel.clone());
                }
                parti.push(if tr.hdr.is_empty() { "SDR".to_string() } else { tr.hdr.clone() });
                if tr.interlacciato {
                    parti.push(t("interlacciato"));
                }
            }
            "audio" => {
                if let Some(c) = tr.canali {
                    parti.push(if tr.disposizione.is_empty() { tf("{0} canali", &[&c]) } else { tr.disposizione.clone() });
                }
                if let Some(f) = tr.frequenza {
                    parti.push(format!("{} kHz", f as f64 / 1000.0));
                }
            }
            _ => {}
        }
        if let Some(b) = tr.bitrate {
            parti.push(kbps(b));
        }
        if !tr.lingua.is_empty() && tr.lingua != "und" {
            parti.push(tr.lingua.clone());
        }
        if !tr.titolo.is_empty() {
            parti.push(format!("«{}»", tr.titolo));
        }
        if tr.predefinita {
            parti.push(t("predefinita"));
        }
        if tr.forzata {
            parti.push(t("forzata"));
        }
        let tipo = match tr.tipo.as_str() {
            "video" => t("Video"),
            "audio" => t("Audio"),
            "subtitle" => t("Sottotitoli"),
            "attachment" => t("Allegato"),
            _ => t("Dati"),
        };
        r.push(format!("#{} {tipo}: {}", n + 1, parti.join(", ")));
    }
    r.join("\n")
}
