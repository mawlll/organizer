// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Codifica con la scheda video: NVIDIA (NVENC), Intel (Quick Sync), AMD (AMF), Apple
//! (VideoToolbox). Prima di un giro si prova davvero: un codificatore compilato in ffmpeg non
//! vuol dire che la scheda (o il suo driver) ci sia. Si prova con 5 fotogrammi neri; il primo
//! che riesce si usa per tutto il giro, altrimenti si resta sul processore.

use std::path::Path;
use std::time::Duration;

use crate::{ambiente, processo};

/// La scheda che codifica.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acceleratore {
    Nvidia,
    Intel,
    Amd,
    Apple,
}

/// Il codec video del formato di arrivo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codec {
    H264,
    Hevc,
    Av1,
}

impl Acceleratore {
    /// Il nome da mostrare (nomi di prodotto: non si traducono).
    pub fn nome(self) -> &'static str {
        match self {
            Acceleratore::Nvidia => "NVIDIA NVENC",
            Acceleratore::Intel => "Intel Quick Sync",
            Acceleratore::Amd => "AMD AMF",
            Acceleratore::Apple => "Apple VideoToolbox",
        }
    }

    fn suffisso(self) -> &'static str {
        match self {
            Acceleratore::Nvidia => "nvenc",
            Acceleratore::Intel => "qsv",
            Acceleratore::Amd => "amf",
            Acceleratore::Apple => "videotoolbox",
        }
    }

    /// True se questa scheda sa fare `codec` (AV1: AMF e VideoToolbox qui no).
    pub fn sa_fare(self, codec: Codec) -> bool {
        !(codec == Codec::Av1 && matches!(self, Acceleratore::Amd | Acceleratore::Apple))
    }
}

impl Codec {
    fn base(self) -> &'static str {
        match self {
            Codec::H264 => "h264",
            Codec::Hevc => "hevc",
            Codec::Av1 => "av1",
        }
    }
}

/// Il nome del codificatore di ffmpeg, es. `hevc_nvenc`.
pub fn codificatore(acc: Acceleratore, codec: Codec) -> String {
    format!("{}_{}", codec.base(), acc.suffisso())
}

/// Le schede da provare su questo sistema, nell'ordine.
pub fn candidati() -> &'static [Acceleratore] {
    if ambiente::mac() { &[Acceleratore::Apple] } else { &[Acceleratore::Nvidia, Acceleratore::Intel, Acceleratore::Amd] }
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

/// Gli argomenti video per la scheda: codificatore, qualita' costante (`q` 0 = alta, 2 = bassa)
/// e formato dei pixel che ogni lettore apre.
pub fn argomenti(acc: Acceleratore, codec: Codec, q: usize) -> Vec<String> {
    let q = q.min(2);
    let tre = |v: [&'static str; 3]| v.get(q).copied().unwrap_or(v[1]);
    let enc = codificatore(acc, codec);
    let mut a = vec!["-c:v".to_string(), enc];
    match acc {
        Acceleratore::Nvidia => {
            let cq = match codec {
                Codec::H264 => tre(["19", "23", "28"]),
                Codec::Hevc => tre(["21", "26", "30"]),
                Codec::Av1 => tre(["28", "34", "40"]),
            };
            a.extend(s(&["-preset", "p5", "-rc", "vbr", "-cq", cq, "-b:v", "0", "-pix_fmt", "yuv420p"]));
        }
        Acceleratore::Intel => {
            let gq = match codec {
                Codec::H264 => tre(["20", "24", "29"]),
                Codec::Hevc => tre(["21", "26", "30"]),
                Codec::Av1 => tre(["26", "32", "38"]),
            };
            a.extend(s(&["-preset", "medium", "-global_quality", gq, "-pix_fmt", "nv12"]));
        }
        Acceleratore::Amd => {
            let qp = match codec {
                Codec::Hevc => tre(["21", "26", "30"]),
                _ => tre(["20", "24", "29"]),
            };
            a.extend(s(&["-quality", "balanced", "-rc", "cqp", "-qp_i", qp, "-qp_p", qp]));
            if codec == Codec::H264 {
                a.extend(s(&["-qp_b", qp]));
            }
            a.extend(s(&["-pix_fmt", "yuv420p"]));
        }
        Acceleratore::Apple => {
            a.extend(s(&["-q:v", tre(["65", "55", "45"]), "-pix_fmt", "yuv420p"]));
        }
    }
    if codec == Codec::Hevc {
        // senza, QuickTime e i telefoni Apple non aprono l'HEVC nell'MP4
        a.extend(s(&["-tag:v", "hvc1"]));
    }
    a
}

/// I codificatori compilati in ffmpeg (`ffmpeg -encoders`); vuoto se non risponde.
pub fn codificatori(ffmpeg: &Path) -> String {
    let comando = [ffmpeg.display().to_string(), "-hide_banner".to_string(), "-encoders".to_string()];
    processo::esegui_con(&comando, &processo::Opzioni { attesa: Some(Duration::from_secs(15)), ..Default::default() })
        .map(|u| u.out)
        .unwrap_or_default()
}

/// True se l'elenco di `ffmpeg -encoders` contiene `nome` (una parola intera).
pub fn compilato(elenco: &str, nome: &str) -> bool {
    elenco.lines().any(|r| r.split_whitespace().nth(1) == Some(nome))
}

/// Il comando che prova la scheda: 5 fotogrammi neri codificati e buttati.
pub fn comando_prova(ffmpeg: &Path, acc: Acceleratore, codec: Codec) -> Vec<String> {
    let mut c = vec![ffmpeg.display().to_string()];
    c.extend(s(&["-hide_banner", "-nostdin", "-loglevel", "error", "-f", "lavfi", "-i", "color=c=black:s=320x240:r=25"]));
    c.extend(s(&["-frames:v", "5"]));
    c.extend(argomenti(acc, codec, 1));
    c.extend(s(&["-f", "null", "-"]));
    c
}

/// La prima scheda che codifica davvero `codec` con questo ffmpeg; None = il processore.
pub fn trova(ffmpeg: &Path, codec: Codec) -> Option<Acceleratore> {
    let elenco = codificatori(ffmpeg);
    candidati().iter().copied().find(|acc| {
        acc.sa_fare(codec)
            && compilato(&elenco, &codificatore(*acc, codec))
            && processo::esegui_con(
                &comando_prova(ffmpeg, *acc, codec),
                &processo::Opzioni { attesa: Some(Duration::from_secs(20)), ..Default::default() },
            )
            .is_ok_and(|u| u.riuscito())
    })
}
