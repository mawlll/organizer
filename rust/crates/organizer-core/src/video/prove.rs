// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Collaudi del convertitore: ffmpeg e ffprobe finti (innesti `processo.*`).

use std::sync::{Arc, Mutex};

use super::*;
use crate::processo::{EseguiFinto, RigheFinto, Uscita};
use crate::prova::Prova;

fn o(formato: Formato, qualita: usize, altezza: Option<u32>) -> Opzioni {
    Opzioni { formato, qualita, altezza, ..Default::default() }
}

fn dopo<'a>(a: &'a [String], chiave: &str) -> Option<&'a str> {
    a.iter().position(|x| x == chiave).and_then(|i| a.get(i + 1)).map(String::as_str)
}

#[test]
fn argomenti_per_formato_qualita_e_risoluzione() {
    let (e, u) = (Path::new("in.mov"), Path::new("out.mp4"));
    let a = argomenti(e, u, &o(Formato::Mp4H264, 0, None));
    assert_eq!(dopo(&a, "-i"), Some("in.mov"));
    assert_eq!(a.last().map(String::as_str), Some("out.mp4"));
    assert_eq!(dopo(&a, "-c:v"), Some("libx264"));
    assert_eq!(dopo(&a, "-crf"), Some("18"));
    assert_eq!(dopo(&a, "-progress"), Some("pipe:1"));
    // lati dispari (1366x767): yuv420p li rifiuta, quindi si arrotondano sempre a pari
    assert_eq!(dopo(&a, "-vf"), Some("scale='trunc(iw/2)*2':'trunc(ih/2)*2'"));
    assert!(a.contains(&"-sn".to_string()));
    let a = argomenti(e, u, &o(Formato::Mp4H264, 2, Some(720)));
    assert_eq!(dopo(&a, "-crf"), Some("28"));
    assert_eq!(dopo(&a, "-vf"), Some("scale=-2:'trunc(min(ih,720)/2)*2':flags=lanczos"));
    assert_eq!(dopo(&a, "-b:a"), Some("128k"));
    let a = argomenti(e, u, &o(Formato::Mp4H265, 1, None));
    assert_eq!(dopo(&a, "-c:v"), Some("libx265"));
    assert_eq!(dopo(&a, "-tag:v"), Some("hvc1"));
    let a = argomenti(e, u, &o(Formato::Webm, 1, Some(1080)));
    assert_eq!(dopo(&a, "-c:v"), Some("libvpx-vp9"));
    assert_eq!(dopo(&a, "-c:a"), Some("libopus"));
    assert!(a.contains(&"-vf".to_string()));
    // il 5.1(side) dell'AC3 non entra in libopus: si porta a una disposizione accettata
    assert_eq!(dopo(&a, "-af"), Some("aformat=channel_layouts=7.1|5.1|stereo|mono"));
    let a = argomenti(e, u, &o(Formato::MkvCopia, 0, Some(480)));
    assert_eq!(dopo(&a, "-c:v"), Some("copy"));
    assert_eq!(dopo(&a, "-c:a"), Some("copy"));
    assert!(!a.contains(&"-vf".to_string())); // copia: niente risoluzione
    // da MP4/MOV i sottotitoli mov_text diventano SRT (il Matroska non li accetta)
    assert_eq!(dopo(&a, "-c:s"), Some("srt"));
    assert!(!a.contains(&"-sn".to_string()));
    // tempi mancanti dei vecchi AVI: genpts prima dell'entrata
    let genpts = a.iter().position(|x| x == "+genpts").unwrap_or(usize::MAX);
    assert!(genpts < a.iter().position(|x| x == "-i").unwrap_or(0));
    // da un MKV: sottotitoli e allegati (i caratteri) copiati, mai persi
    let a = argomenti(Path::new("film.mkv"), Path::new("film (2).mkv"), &o(Formato::MkvCopia, 0, None));
    assert_eq!(dopo(&a, "-c:s"), Some("copy"));
    assert_eq!(dopo(&a, "-c:t"), Some("copy"));
    assert!(a.contains(&"0:s?".to_string()) && a.contains(&"0:t?".to_string()));
    let a = argomenti(Path::new("film.mkv"), Path::new("film.mkv"), &o(Formato::MkvH264, 1, None));
    assert_eq!(dopo(&a, "-c:s"), Some("copy"));
    assert_eq!(dopo(&a, "-c:v"), Some("libx264"));
    let a = argomenti(e, u, &o(Formato::Mp3, 0, Some(480)));
    assert_eq!(dopo(&a, "-c:a"), Some("libmp3lame"));
    assert!(a.contains(&"-vn".to_string()));
    assert!(!a.contains(&"-vf".to_string()));
    let a = argomenti(e, u, &o(Formato::Gif, 1, None));
    assert!(dopo(&a, "-filter_complex").unwrap().contains("fps=12,scale='min(iw,480)'"));
    assert!(dopo(&a, "-filter_complex").unwrap().contains("palettegen"));
    // qualita' fuori misura: la piu' bassa, mai un panic
    assert_eq!(dopo(&argomenti(e, u, &o(Formato::Mp4H264, 9, None)), "-crf"), Some("28"));
    for (f, _) in FORMATI {
        assert_eq!(argomenti(e, u, &o(f, 1, None)).iter().filter(|x| *x == "-i").count(), 1);
    }
}

#[test]
fn estensioni_e_avanzamento() {
    assert_eq!(Formato::Mp4H265.estensione(), "mp4");
    assert_eq!(Formato::MkvCopia.estensione(), "mkv");
    assert!(!Formato::MkvCopia.ricodifica());
    assert!(Formato::M4a.solo_audio());
    assert_eq!(secondi_da_riga("out_time_us=2500000"), Some(2.5));
    assert_eq!(secondi_da_riga("out_time_ms=1000000"), Some(1.0));
    assert_eq!(secondi_da_riga("out_time_us=N/A"), None);
    assert_eq!(secondi_da_riga("out_time_us=-5"), None);
    assert_eq!(secondi_da_riga("progress=end"), None);
}

/// ffmpeg finto: scrive il file d'uscita (l'ultimo argomento) se `riesce`.
fn ffmpeg_finto(p: &Prova, riesce: bool) -> Arc<Mutex<Vec<Vec<String>>>> {
    let visti = Arc::new(Mutex::new(Vec::new()));
    let v = visti.clone();
    let righe: RigheFinto = Arc::new(move |c| {
        v.lock().unwrap().push(c.to_vec());
        if !riesce {
            return Ok((vec![], Uscita { codice: Some(1), out: String::new(), err: "in.avi: Invalid data found\n".into() }));
        }
        std::fs::write(c.last().unwrap(), b"VIDEO NUOVO").unwrap();
        Ok((
            vec!["out_time_us=5000000".into(), "progress=continue".into(), "out_time_us=10000000".into(), "progress=end".into()],
            Uscita { codice: Some(0), ..Default::default() },
        ))
    });
    p.innesta("processo.righe", righe);
    let probe: EseguiFinto = Arc::new(|_, _| Ok(Uscita { codice: Some(0), out: "10.000000\n".into(), err: String::new() }));
    p.innesta("processo.esegui", probe);
    visti
}

fn prog() -> Programmi {
    Programmi { ffmpeg: PathBuf::from("ffmpeg"), ffprobe: Some(PathBuf::from("ffprobe")), ..Default::default() }
}

#[test]
fn converte_accanto_senza_toccare_l_originale() {
    let p = Prova::nuova();
    let visti = ffmpeg_finto(&p, true);
    let v = p.file("film.mp4", "ORIGINALE");
    let parti = Mutex::new(Vec::new());
    let u = converti(&prog(), &v, None, &o(Formato::Mp4H264, 1, None), &Ferma::nuovo(), &|x| parti.lock().unwrap().push(x))
        .unwrap();
    // stesso nome e stessa estensione: il nuovo non va mai sopra l'originale
    assert_eq!(u, p.d.join("film (2).mp4"));
    assert_eq!(fs::read(&v).unwrap(), b"ORIGINALE");
    assert_eq!(fs::read(&u).unwrap(), b"VIDEO NUOVO");
    assert_eq!(*parti.lock().unwrap(), [0.5, 1.0, 1.0]);
    // ffmpeg ha scritto su un provvisorio .orgtmp_ con l'estensione giusta, poi rinominato
    let c = visti.lock().unwrap()[0].clone();
    assert!(c.last().unwrap().contains(".orgtmp_") && c.last().unwrap().ends_with(".mp4"));
    assert_eq!(p.nomi(None), ["film (2).mp4", "film.mp4"]);
    // in un'altra cartella e in un altro formato
    let dest = p.d.join("convertiti");
    let u = converti(&prog(), &v, Some(&dest), &o(Formato::Webm, 0, Some(720)), &Ferma::nuovo(), &|_| {}).unwrap();
    assert_eq!(u, dest.join("film.webm"));
}

#[test]
fn errore_e_fermato_non_lasciano_niente() {
    let p = Prova::nuova();
    ffmpeg_finto(&p, false);
    let v = p.file("rotto.avi", "x");
    let e = converti(&prog(), &v, None, &o(Formato::Mp4H264, 1, None), &Ferma::nuovo(), &|_| {}).unwrap_err();
    assert_eq!(e, "in.avi: Invalid data found");
    assert_eq!(p.nomi(None), ["rotto.avi"]);
    ffmpeg_finto(&p, true);
    let f = Ferma::nuovo();
    f.ferma();
    assert_eq!(converti(&prog(), &v, None, &o(Formato::Mp4H264, 1, None), &f, &|_| {}).unwrap_err(), t("fermato dall'utente"));
    assert_eq!(p.nomi(None), ["rotto.avi"]);
    assert!(converti(&prog(), &p.d.join("manca.mp4"), None, &o(Formato::Mp3, 1, None), &Ferma::nuovo(), &|_| {}).is_err());
}

#[test]
fn giro_con_originali_al_cestino_solo_se_convertiti() {
    let p = Prova::nuova();
    ffmpeg_finto(&p, true);
    let a = p.file("a.avi", "A");
    let b = p.file("sotto/b.mov", "B");
    p.file("nota.txt", "non un video");
    assert_eq!(elenca(&p.d, true), [a.clone(), b.clone()]);
    assert_eq!(elenca(&p.d, false), std::slice::from_ref(&a));
    let av = Mutex::new(Vec::new());
    let r = converti_tutti(&prog(), &[a.clone(), b.clone()], None, &o(Formato::Mp4H264, 1, None), false, &Ferma::nuovo(), &|f, t| {
        av.lock().unwrap().push((f, t))
    });
    assert_eq!(r.fatti, [(a.clone(), p.d.join("a.mp4")), (b.clone(), p.d.join("sotto/b.mp4"))]);
    assert!(r.errori.is_empty() && r.cestinati == 0 && !r.fermato);
    assert!(a.exists() && b.exists()); // tenuti
    assert_eq!(av.lock().unwrap().last(), Some(&(2000, 2000)));
    // con «elimina gli originali»: al Cestino solo quelli convertiti bene
    let r = converti_tutti(&prog(), std::slice::from_ref(&a), None, &o(Formato::Webm, 1, None), true, &Ferma::nuovo(), &|_, _| {});
    assert_eq!(r.cestinati, 1);
    assert!(!a.exists());
    assert!(p.cestino.exists());
    ffmpeg_finto(&p, false);
    let r = converti_tutti(&prog(), std::slice::from_ref(&b), None, &o(Formato::Mp4H264, 1, None), true, &Ferma::nuovo(), &|_, _| {});
    assert_eq!(r.cestinati, 0);
    assert_eq!(r.errori.len(), 1);
    assert!(b.exists());
}

#[test]
fn argomenti_audio_con_tag_e_copertina() {
    let u = Path::new("out");
    // da un file audio: tag e copertina passano dove il formato li tiene
    let a = argomenti(Path::new("brano.flac"), u, &o(Formato::Mp3, 0, None));
    assert_eq!(dopo(&a, "-c:a"), Some("libmp3lame"));
    assert_eq!(dopo(&a, "-q:a"), Some("0"));
    assert_eq!(dopo(&a, "-map_metadata"), Some("0"));
    assert_eq!(dopo(&a, "-disposition:v:0"), Some("attached_pic"));
    assert_eq!(dopo(&a, "-id3v2_version"), Some("3"));
    assert!(!a.contains(&"-vn".to_string()));
    let a = argomenti(Path::new("brano.mp3"), u, &o(Formato::Flac, 2, None));
    assert_eq!(dopo(&a, "-c:a"), Some("flac"));
    assert!(a.contains(&"0:v:0?".to_string()));
    // da un video: solo l'audio, mai il film come «copertina»
    let a = argomenti(Path::new("film.mkv"), u, &o(Formato::M4a, 1, None));
    assert!(a.contains(&"-vn".to_string()));
    assert!(!a.contains(&"0:v:0?".to_string()));
    // Opus e OGG non tengono la copertina come traccia; Opus con il 5.1 dei film
    let a = argomenti(Path::new("brano.flac"), u, &o(Formato::Opus, 2, None));
    assert_eq!(dopo(&a, "-c:a"), Some("libopus"));
    assert_eq!(dopo(&a, "-b:a"), Some("96k"));
    assert!(a.contains(&"-vn".to_string()));
    assert_eq!(dopo(&a, "-af"), Some("aformat=channel_layouts=7.1|5.1|stereo|mono"));
    let a = argomenti(Path::new("brano.wma"), u, &o(Formato::Ogg, 0, None));
    assert_eq!(dopo(&a, "-c:a"), Some("libvorbis"));
    assert_eq!(dopo(&a, "-q:a"), Some("8"));
    let a = argomenti(Path::new("brano.flac"), u, &o(Formato::Wav, 0, None));
    assert_eq!(dopo(&a, "-c:a"), Some("pcm_s16le"));
    // senza perdita: la qualita' non conta; nessun formato audio ha la risoluzione
    assert!(!Formato::Flac.ricodifica() && !Formato::Wav.ricodifica() && Formato::Opus.ricodifica());
    for (f, _) in FORMATI_AUDIO {
        assert!(f.solo_audio());
        assert!(!argomenti(Path::new("x.mp3"), u, &o(f, 1, Some(720))).contains(&"-vf".to_string()));
    }
    // nel menu video l'audio c'e' solo come MP3/M4A (togliere l'audio da un video)
    let audio_nel_video: Vec<Formato> = FORMATI.iter().map(|(f, _)| *f).filter(|f| f.solo_audio()).collect();
    assert_eq!(audio_nel_video, [Formato::Mp3, Formato::M4a]);
    assert_eq!(Formato::Opus.estensione(), "opus");
    assert!(e_audio(Path::new("x/Brano.FLAC")) && !e_audio(Path::new("film.mp4")));
}

#[test]
fn audio_dal_video_non_cestina_mai_il_video() {
    let p = Prova::nuova();
    ffmpeg_finto(&p, true);
    let film = p.file("film.mkv", "FILM");
    let brano = p.file("brano.flac", "BRANO");
    p.file("nota.txt", "no");
    assert_eq!(elenca_audio(&p.d, true), std::slice::from_ref(&brano));
    let r = converti_tutti(&prog(), &[brano.clone(), film.clone()], None, &o(Formato::Mp3, 1, None), true, &Ferma::nuovo(), &|_, _| {});
    assert_eq!(r.fatti.len(), 2);
    // l'mp3 tolto dal film non sostituisce il film: resta dov'e'; il brano convertito va al Cestino
    assert_eq!(r.cestinati, 1);
    assert!(film.exists());
    assert!(!brano.exists());
    assert!(p.d.join("film.mp3").exists() && p.d.join("brano.mp3").exists());
}

// --- scheda video, AV1, volume, ab-av1, mkvmerge, anteprima --------------------------------------

#[test]
fn argomenti_con_scheda_av1_crf_e_volume() {
    let (e, u) = (Path::new("in.mov"), Path::new("out.mp4"));
    let x = Extra { scheda: Some(Acceleratore::Nvidia), ..Default::default() };
    let a = argomenti_con(e, u, &o(Formato::Mp4H264, 0, None), &x);
    assert_eq!(dopo(&a, "-c:v"), Some("h264_nvenc"));
    assert_eq!(dopo(&a, "-cq"), Some("19"));
    assert!(!a.contains(&"-crf".to_string()));
    let a = argomenti_con(e, u, &o(Formato::Mp4H265, 1, None), &Extra { scheda: Some(Acceleratore::Intel), ..Default::default() });
    assert_eq!(dopo(&a, "-c:v"), Some("hevc_qsv"));
    assert_eq!(dopo(&a, "-tag:v"), Some("hvc1"));
    // AV1: AMD qui non lo fa, si resta su SVT-AV1 col processore
    let a = argomenti_con(e, u, &o(Formato::Mp4Av1, 2, None), &Extra { scheda: Some(Acceleratore::Amd), ..Default::default() });
    assert_eq!(dopo(&a, "-c:v"), Some("libsvtav1"));
    assert_eq!(dopo(&a, "-crf"), Some("40"));
    assert_eq!(dopo(&a, "-movflags"), Some("+faststart"));
    // la scheda non tocca i formati che non sa fare
    let a = argomenti_con(e, Path::new("o.webm"), &o(Formato::Webm, 1, None), &x);
    assert_eq!(dopo(&a, "-c:v"), Some("libvpx-vp9"));
    // CRF di ab-av1
    let x = Extra { crf: Some(21.4), ..Default::default() };
    assert_eq!(dopo(&argomenti_con(e, u, &o(Formato::Mp4H264, 1, None), &x), "-crf"), Some("21.4"));
    let x = Extra { crf: Some(32.0), ..Default::default() };
    assert_eq!(dopo(&argomenti_con(e, Path::new("o.webm"), &o(Formato::Webm, 1, None), &x), "-crf"), Some("32"));
    // volume: un -af solo, prima il volume poi i canali per Opus
    let x = Extra { volume: Some("loudnorm=X,aresample=48000".into()), ..Default::default() };
    let a = argomenti_con(Path::new("a.flac"), Path::new("a.opus"), &o(Formato::Opus, 1, None), &x);
    assert_eq!(a.iter().filter(|v| *v == "-af").count(), 1);
    assert_eq!(dopo(&a, "-af"), Some("loudnorm=X,aresample=48000,aformat=channel_layouts=7.1|5.1|stereo|mono"));
    // nei video il volume va solo sulla prima traccia (misurata); le altre restano come sono
    let a = argomenti_con(e, u, &o(Formato::Mp4H264, 1, None), &x);
    assert_eq!(dopo(&a, "-filter:a:0"), Some("loudnorm=X,aresample=48000"));
    assert!(!a.contains(&"-af".to_string()));
    let a = argomenti_con(e, Path::new("o.webm"), &o(Formato::Webm, 1, None), &x);
    assert_eq!(dopo(&a, "-af"), Some("aformat=channel_layouts=7.1|5.1|stereo|mono"));
    assert_eq!(dopo(&a, "-filter:a:0"), Some("loudnorm=X,aresample=48000,aformat=channel_layouts=7.1|5.1|stereo|mono"));
    // CRF intero per VP9 e SVT-AV1 anche se ab-av1 ne desse uno decimale
    let x = Extra { crf: Some(31.4), ..Default::default() };
    assert_eq!(dopo(&argomenti_con(e, Path::new("o.webm"), &o(Formato::Webm, 1, None), &x), "-crf"), Some("31"));
    assert_eq!(dopo(&argomenti_con(e, u, &o(Formato::Mp4Av1, 1, None), &x), "-crf"), Some("31"));
    assert_eq!(dopo(&argomenti_con(e, u, &o(Formato::Mp4H265, 1, None), &x), "-crf"), Some("31.4"));
    assert!(errore_della_scheda("[h264_nvenc @ 0x1] OpenEncodeSessionEx failed"));
    assert!(!errore_della_scheda("in.avi: Invalid data found when processing input"));
    assert!(!errore_della_scheda("No space left on device"));
    assert!(!Formato::MkvCopia.volume_possibile() && !Formato::Gif.volume_possibile());
    assert!(FORMATI.iter().any(|(f, _)| *f == Formato::Mp4Av1));
}

#[test]
fn misura_del_volume_e_frequenza() {
    let testo = "[Parsed_loudnorm_0 @ 0x1]\n{\n\t\"input_i\" : \"-23.54\",\n\t\"input_tp\" : \"-7.96\",\n\t\"input_lra\" : \"0.00\",\n\t\"input_thresh\" : \"-33.54\",\n\t\"output_i\" : \"-16.0\",\n\t\"target_offset\" : \"0.06\"\n}\n";
    let m = volume::leggi(testo).unwrap();
    assert_eq!((m.i, m.tp, m.soglia, m.scarto), (-23.54, -7.96, -33.54, 0.06));
    let f = volume::filtro(&m, 44_100);
    assert!(f.starts_with("loudnorm=I=-16:TP=-1.5:LRA=11:measured_I=-23.54:measured_TP=-7.96"));
    assert!(f.ends_with(":linear=true,aresample=44100"));
    // silenzio, testo rotto, valori strani: niente
    assert_eq!(volume::leggi(&testo.replace("-23.54", "-inf")), None);
    assert_eq!(volume::leggi("nessun json"), None);
    assert_eq!(volume::leggi(&testo.replace("-23.54", "1e9")), None);
    assert_eq!(volume::frequenza_arrivo(Some(96_000), true, false), 48_000);
    assert_eq!(volume::frequenza_arrivo(Some(96_000), false, false), 96_000);
    assert_eq!(volume::frequenza_arrivo(Some(22_050), true, false), 22_050);
    assert_eq!(volume::frequenza_arrivo(None, false, false), 48_000);
    assert_eq!(volume::frequenza_arrivo(Some(44_100), true, true), 48_000);
}

#[test]
fn volume_in_due_passaggi() {
    let p = Prova::nuova();
    let visti = Arc::new(Mutex::new(Vec::<Vec<String>>::new()));
    let v = visti.clone();
    let righe: RigheFinto = Arc::new(move |c| {
        v.lock().unwrap().push(c.to_vec());
        if c.iter().any(|a| a.contains("print_format=json")) {
            let err = "{\n\"input_i\" : \"-20.00\",\n\"input_tp\" : \"-3.00\",\n\"input_lra\" : \"5.00\",\n\"input_thresh\" : \"-30.00\",\n\"target_offset\" : \"0.10\"\n}\n";
            return Ok((vec!["out_time_us=5000000".into()], Uscita { codice: Some(0), out: String::new(), err: err.into() }));
        }
        std::fs::write(c.last().unwrap(), b"AUDIO").unwrap();
        Ok((vec!["out_time_us=10000000".into()], Uscita { codice: Some(0), ..Default::default() }))
    });
    p.innesta("processo.righe", righe);
    let probe: EseguiFinto = Arc::new(|c, _| {
        let out = if c.iter().any(|a| a == "stream=sample_rate") { "44100\n" } else { "10.0\n" };
        Ok(Uscita { codice: Some(0), out: out.into(), err: String::new() })
    });
    p.innesta("processo.esegui", probe);
    let brano = p.file("brano.flac", "B");
    let parti = Arc::new(Mutex::new(Vec::new()));
    let pp = parti.clone();
    let op = Opzioni { volume: true, ..o(Formato::Mp3, 1, None) };
    let e = converti_con(&prog(), &brano, None, &op, None, &Ferma::nuovo(), &move |x| pp.lock().unwrap().push(x)).unwrap();
    assert!(e.volume);
    let c = visti.lock().unwrap();
    assert_eq!(c.len(), 2);
    let af = dopo(&c[1], "-af").unwrap();
    assert!(af.contains("measured_I=-20.00") && af.ends_with("aresample=44100"), "{af}");
    // misura nel primo 30% della barra, poi la conversione
    assert_eq!(*parti.lock().unwrap(), [0.15, 1.0, 1.0]);
    // silenzio: si converte senza toccare il volume
    drop(c);
    let righe: RigheFinto = Arc::new(move |c| {
        if c.iter().any(|a| a.contains("print_format=json")) {
            return Ok((vec![], Uscita { codice: Some(0), out: String::new(), err: "{\"input_i\" : \"-inf\"}".into() }));
        }
        std::fs::write(c.last().unwrap(), b"AUDIO").unwrap();
        Ok((vec![], Uscita { codice: Some(0), ..Default::default() }))
    });
    p.innesta("processo.righe", righe);
    let e = converti_con(&prog(), &brano, None, &op, None, &Ferma::nuovo(), &|_| {}).unwrap();
    assert!(!e.volume);
}

#[test]
fn scheda_video_provata_e_ripiego_sul_processore() {
    let p = Prova::nuova();
    let primo = scheda::candidati()[0];
    let enc = scheda::codificatore(primo, Codec::H264);
    let e2 = enc.clone();
    let probe: EseguiFinto = Arc::new(move |c, _| {
        if c.iter().any(|a| a == "-encoders") {
            return Ok(Uscita { codice: Some(0), out: format!(" V....D libx264  H.264\n V....D {e2}  H.264 hw\n"), err: String::new() });
        }
        if c.iter().any(|a| a == "lavfi") {
            return Ok(Uscita { codice: Some(0), ..Default::default() });
        }
        Ok(Uscita { codice: Some(0), out: "10.0\n".into(), err: String::new() })
    });
    p.innesta("processo.esegui", probe);
    assert!(scheda::compilato(&scheda::codificatori(Path::new("ffmpeg")), &enc));
    assert!(!scheda::compilato(" V....D h264_nvenc_x  x\n", "h264_nvenc"));
    assert_eq!(scheda::trova(Path::new("ffmpeg"), Codec::H264), Some(primo));
    // il primo file la scheda non lo sa fare: rifatto col processore
    let visti = Arc::new(Mutex::new(Vec::<Vec<String>>::new()));
    let v = visti.clone();
    let e3 = enc.clone();
    let righe: RigheFinto = Arc::new(move |c| {
        let mut v = v.lock().unwrap();
        v.push(c.to_vec());
        if c.contains(&e3) && v.len() == 1 {
            return Ok((vec![], Uscita { codice: Some(1), out: String::new(), err: "Error while opening encoder: 10 bit not supported\n".into() }));
        }
        std::fs::write(c.last().unwrap(), b"V").unwrap();
        Ok((vec![], Uscita { codice: Some(0), ..Default::default() }))
    });
    p.innesta("processo.righe", righe);
    let a = p.file("a.mkv", "A");
    let b = p.file("b.mkv", "B");
    let op = Opzioni { scheda: true, ..o(Formato::Mp4H264, 1, None) };
    let r = converti_tutti(&prog(), &[a, b], None, &op, false, &Ferma::nuovo(), &|_, _| {});
    assert_eq!((r.fatti.len(), r.ripieghi, r.scheda, r.senza_scheda), (2, 1, Some(primo), false));
    let c = visti.lock().unwrap();
    assert_eq!(dopo(&c[1], "-c:v"), Some("libx264"));
    assert_eq!(dopo(&c[2], "-c:v"), Some(enc.as_str()));
    drop(c);
    // nessuna scheda che funziona: tutto col processore, e si dice
    let probe: EseguiFinto = Arc::new(|c, _| {
        let codice = if c.iter().any(|a| a == "lavfi") { 1 } else { 0 };
        Ok(Uscita { codice: Some(codice), out: " V....D h264_nvenc x\n V....D h264_qsv x\n V....D h264_amf x\n V....D h264_videotoolbox x\n".into(), err: String::new() })
    });
    p.innesta("processo.esegui", probe);
    let r = converti_tutti(&prog(), &[p.d.join("a.mkv")], None, &op, false, &Ferma::nuovo(), &|_, _| {});
    assert!(r.senza_scheda && r.scheda.is_none() && r.ripieghi == 0);
    // senza la richiesta non si prova niente
    assert_eq!(scheda_per(&prog(), &o(Formato::Mp4H264, 1, None)), None);
    assert_eq!(scheda_per(&prog(), &Opzioni { scheda: true, ..o(Formato::Mp3, 1, None) }), None);
}

#[test]
fn qualita_automatica_con_ab_av1() {
    assert_eq!(abav1::leggi_crf(r#"{"crf":21.399999618530273,"type":"crf-search-done","vmaf":95.09}"#), Some(21.4));
    assert_eq!(abav1::leggi_crf(r#"{"crf":28.0,"type":"sample-encode-done"}"#), None);
    assert_eq!(abav1::leggi_crf(r#"{"crf":900,"type":"crf-search-done"}"#), None);
    assert_eq!(abav1::leggi_crf("crf 21 VMAF 95"), None);
    assert_eq!((abav1::testo_crf(21.4), abav1::testo_crf(32.0)), ("21.4".to_string(), "32".to_string()));
    let p = Prova::nuova();
    let visti = Arc::new(Mutex::new(Vec::<Vec<String>>::new()));
    let v = visti.clone();
    let righe: RigheFinto = Arc::new(move |c| {
        v.lock().unwrap().push(c.to_vec());
        if c.get(1).map(String::as_str) == Some("crf-search") {
            let righe = vec![
                r#"{"crf":28.0,"type":"sample-encode-done","vmaf":85.7}"#.to_string(),
                r#"{"crf":21.399999618530273,"type":"crf-search-done","vmaf":95.09}"#.to_string(),
            ];
            return Ok((righe, Uscita { codice: Some(0), ..Default::default() }));
        }
        std::fs::write(c.last().unwrap(), b"V").unwrap();
        Ok((vec![], Uscita { codice: Some(0), ..Default::default() }))
    });
    p.innesta("processo.righe", righe);
    let probe: EseguiFinto = Arc::new(|_, _| Ok(Uscita { codice: Some(0), out: "10.0\n".into(), err: String::new() }));
    p.innesta("processo.esegui", probe);
    let film = p.file("film.mkv", "F");
    let pr = Programmi { abav1: Some(PathBuf::from("ab-av1")), ..prog() };
    let op = Opzioni { vmaf: true, ..o(Formato::Mp4H264, 0, Some(720)) };
    let r = converti_tutti(&pr, std::slice::from_ref(&film), None, &op, false, &Ferma::nuovo(), &|_, _| {});
    assert_eq!((r.fatti.len(), r.con_vmaf, r.vmaf_mancati, r.senza_abav1), (1, 1, 0, false));
    let c = visti.lock().unwrap();
    assert_eq!(dopo(&c[0], "--min-vmaf"), Some("95"));
    assert_eq!(dopo(&c[0], "-e"), Some("libx264"));
    assert_eq!(dopo(&c[0], "--vfilter"), Some("scale=-2:'trunc(min(ih,720)/2)*2':flags=lanczos"));
    assert_eq!(dopo(&c[0], "--cache"), Some("false"));
    assert_eq!(dopo(&c[1], "-crf"), Some("21.4"));
    drop(c);
    // ab-av1 non trova: il CRF solito
    let righe: RigheFinto = Arc::new(move |c| {
        if c.get(1).map(String::as_str) == Some("crf-search") {
            return Ok((vec![], Uscita { codice: Some(1), ..Default::default() }));
        }
        std::fs::write(c.last().unwrap(), b"V").unwrap();
        Ok((vec![], Uscita { codice: Some(0), ..Default::default() }))
    });
    p.innesta("processo.righe", righe);
    let r = converti_tutti(&pr, std::slice::from_ref(&film), None, &op, false, &Ferma::nuovo(), &|_, _| {});
    assert_eq!((r.con_vmaf, r.vmaf_mancati), (0, 1));
    // senza ab-av1: si dice
    let r = converti_tutti(&prog(), std::slice::from_ref(&film), None, &op, false, &Ferma::nuovo(), &|_, _| {});
    assert!(r.senza_abav1);
}

#[test]
fn copia_mkv_con_mkvmerge() {
    assert_eq!(mkvmerge::parte_da_riga("#GUI#progress 45%"), Some(0.45));
    assert_eq!(mkvmerge::parte_da_riga("#GUI#progress 450%"), None);
    assert_eq!(mkvmerge::parte_da_riga("progress 4%"), None);
    let p = Prova::nuova();
    let visti = Arc::new(Mutex::new(Vec::<Vec<String>>::new()));
    let v = visti.clone();
    let righe: RigheFinto = Arc::new(move |c| {
        v.lock().unwrap().push(c.to_vec());
        if c.iter().any(|a| a.contains("rotto")) {
            return Ok((vec!["#GUI#error The file could not be opened".into()], Uscita { codice: Some(2), ..Default::default() }));
        }
        let o = c.iter().position(|a| a == "-o").map_or_else(|| c.last().unwrap().clone(), |i| c[i + 1].clone());
        std::fs::write(o, b"MKV").unwrap();
        // 1 = avvisi: va bene lo stesso
        Ok((vec!["#GUI#progress 50%".into(), "#GUI#progress 100%".into()], Uscita { codice: Some(1), ..Default::default() }))
    });
    p.innesta("processo.righe", righe);
    let probe: EseguiFinto = Arc::new(|_, _| Ok(Uscita { codice: Some(0), out: "10.0\n".into(), err: String::new() }));
    p.innesta("processo.esegui", probe);
    let film = p.file("film.avi", "F");
    let rotto = p.file("rotto.avi", "R");
    let pr = Programmi { mkvmerge: Some(PathBuf::from("mkvmerge")), ..prog() };
    let parti = Arc::new(Mutex::new(Vec::new()));
    let pp = parti.clone();
    let u = converti(&pr, &film, None, &o(Formato::MkvCopia, 1, None), &Ferma::nuovo(), &move |x| pp.lock().unwrap().push(x)).unwrap();
    assert_eq!(u, p.d.join("film.mkv"));
    assert_eq!(*parti.lock().unwrap(), [0.5, 1.0, 1.0]);
    assert_eq!(visti.lock().unwrap()[0][1], "--gui-mode");
    let e = converti(&pr, &rotto, None, &o(Formato::MkvCopia, 1, None), &Ferma::nuovo(), &|_| {}).unwrap_err();
    assert!(e.contains("could not be opened"), "{e}");
    assert_eq!(p.nomi(None), ["film.avi", "film.mkv", "rotto.avi"]);
    // gli altri formati restano a ffmpeg anche con mkvmerge
    let r = converti_tutti(&pr, &[film], None, &o(Formato::Mp4H264, 1, None), false, &Ferma::nuovo(), &|_, _| {});
    assert!(!r.con_mkvmerge);
}

#[test]
fn comando_dell_anteprima() {
    let c = anteprima::comando(Path::new("ffmpeg"), Path::new("f.mkv"), Some(12.5), Path::new("o.png"));
    assert_eq!(dopo(&c, "-ss"), Some("12.50"));
    assert!(c.iter().position(|a| a == "-ss") < c.iter().position(|a| a == "-i"));
    assert_eq!(dopo(&c, "-frames:v"), Some("1"));
    assert_eq!(c.last().map(String::as_str), Some("o.png"));
    let c = anteprima::comando(Path::new("ffmpeg"), Path::new("b.mp3"), None, Path::new("o.png"));
    assert!(!c.contains(&"-ss".to_string()));
}

#[test]
fn ab_av1_dal_tar_zst() {
    let fai = |nome: &str, dati: &[u8]| {
        let mut b = tar::Builder::new(Vec::new());
        let mut h = tar::Header::new_gnu();
        h.set_size(dati.len() as u64);
        h.set_mode(0o755);
        h.set_cksum();
        b.append_data(&mut h, nome, dati).unwrap();
        let t = b.into_inner().unwrap();
        ruzstd::encoding::compress_to_vec(t.as_slice(), ruzstd::encoding::CompressionLevel::Fastest)
    };
    assert_eq!(abav1::dal_tar_zst(&fai("ab-av1", b"ELF")).unwrap(), b"ELF");
    assert_eq!(abav1::dal_tar_zst(&fai("dir/ab-av1", b"ELF2")).unwrap(), b"ELF2");
    assert!(abav1::dal_tar_zst(&fai("altro", b"X")).is_err());
    assert!(abav1::dal_tar_zst(b"non zstd").is_err());
    assert!(abav1::pacchetto_per_prova());
}

#[test]
fn ab_av1_si_installa_solo_se_l_impronta_coincide() {
    let p = Prova::nuova();
    // Linux: c'e' il file pronto; sul Mac si installerebbe davvero con Homebrew
    p.sistema(crate::ambiente::Sistema::Linux);
    p.innesta("pacchetti_linux.brew", None::<String>);
    p.innesta("ffmpeg.arch", "x86_64");
    let finto: crate::rete::ScaricaFinto = Arc::new(|_| Ok(b"non e' ab-av1".to_vec()));
    p.innesta("rete.scarica", finto);
    let e = abav1::installa(&Ferma::nuovo(), &|_, _| {});
    assert!(abav1::pacchetto().is_some());
    {
        assert_eq!(e.unwrap_err(), t("il file scaricato non corrisponde all'impronta: non installato"));
        assert!(!abav1::cartella().exists() || std::fs::read_dir(abav1::cartella()).unwrap().next().is_none());
    }
    assert_eq!(abav1::vmaf_minimo(0), "95");
    assert_eq!(abav1::vmaf_minimo(9), "93");
}

/// Prova a mano coi programmi veri: `ORG_FFMPEG=... ORG_ABAV1=... ORG_VIDEO=... cargo test -- --ignored dal_vero`.
#[test]
#[ignore = "programmi veri"]
fn dal_vero() {
    let ff = PathBuf::from(crate::ambiente::variabile("ORG_FFMPEG").unwrap());
    let probe = ff.with_file_name(if cfg!(windows) { "ffprobe.exe" } else { "ffprobe" });
    let video = PathBuf::from(crate::ambiente::variabile("ORG_VIDEO").unwrap());
    let arrivo = video.parent().unwrap().join("fuori");
    let pr = Programmi { ffmpeg: ff.clone(), ffprobe: Some(probe), abav1: crate::ambiente::variabile("ORG_ABAV1").map(PathBuf::from), ..Default::default() };
    println!("scheda h264: {:?}  hevc: {:?}  av1: {:?}", scheda::trova(&ff, Codec::H264), scheda::trova(&ff, Codec::Hevc), scheda::trova(&ff, Codec::Av1));
    for op in [
        Opzioni { scheda: true, volume: true, ..o(Formato::Mp4H264, 1, None) },
        Opzioni { scheda: true, ..o(Formato::Mp4H265, 1, Some(240)) },
        Opzioni { volume: true, ..o(Formato::Mp4Av1, 1, None) },
        Opzioni { vmaf: true, ..o(Formato::Mp4H264, 1, None) },
        Opzioni { volume: true, ..o(Formato::Opus, 1, None) },
        Opzioni { volume: true, ..o(Formato::Mp3, 0, None) },
        Opzioni { volume: true, ..o(Formato::Webm, 2, None) },
    ] {
        let r = converti_tutti(&pr, std::slice::from_ref(&video), Some(&arrivo), &op, false, &Ferma::nuovo(), &|_, _| {});
        println!("{:?} -> fatti {:?} errori {:?} scheda {:?} rip {} vmaf {} vol {}", op.formato, r.fatti.iter().map(|f| f.1.clone()).collect::<Vec<_>>(), r.errori, r.scheda, r.ripieghi, r.con_vmaf, r.volume);
    }
    println!("anteprima: {:?}", anteprima::png(&ff, pr.ffprobe.as_deref(), &video).map(|v| v.len()));
}

/// Prova a mano su una cartella di copie di file veri: `ORG_FFMPEG=... ORG_DIR=... cargo test -- --ignored dal_vero_cartella`.
#[test]
#[ignore = "programmi veri"]
fn dal_vero_cartella() {
    let ff = PathBuf::from(crate::ambiente::variabile("ORG_FFMPEG").unwrap());
    let probe = ff.with_file_name(if cfg!(windows) { "ffprobe.exe" } else { "ffprobe" });
    let dir = PathBuf::from(crate::ambiente::variabile("ORG_DIR").unwrap());
    let arrivo = dir.join("fuori");
    let pr = Programmi {
        ffmpeg: ff.clone(),
        ffprobe: Some(probe.clone()),
        abav1: crate::ambiente::variabile("ORG_ABAV1").map(PathBuf::from),
        mkvmerge: crate::ambiente::variabile("ORG_MKVMERGE").map(PathBuf::from),
        tsmuxer: crate::ambiente::variabile("ORG_TSMUXER").map(PathBuf::from),
        ..Default::default()
    };
    let mut file = elenca(&dir, false);
    file.extend(elenca_audio(&dir, false));
    let mut problemi = 0;
    for f in &file {
        let mb = std::fs::metadata(f).unwrap().len() / 1_000_000;
        let piccolo = mb < 30;
        let formati: Vec<Opzioni> = if e_audio(f) {
            vec![
                Opzioni { volume: true, ..o(Formato::Mp3, 1, None) },
                o(Formato::M4a, 0, None),
                Opzioni { volume: true, ..o(Formato::Opus, 1, None) },
                o(Formato::Ogg, 2, None),
                Opzioni { volume: true, ..o(Formato::Flac, 1, None) },
                o(Formato::Wav, 1, None),
            ]
        } else {
            let mut v = vec![
                Opzioni { scheda: true, volume: true, ..o(Formato::Mp4H264, 1, None) },
                Opzioni { scheda: true, ..o(Formato::Mp4H265, 1, Some(480)) },
                o(Formato::MkvCopia, 1, None),
                Opzioni { volume: true, ..o(Formato::Mp3, 1, None) },
                o(Formato::M4a, 1, None),
            ];
            if piccolo {
                v.extend([o(Formato::MkvH264, 2, Some(720)), o(Formato::Webm, 2, Some(480)), o(Formato::Gif, 2, None)]);
            }
            v
        };
        let dur = durata(&probe, f).unwrap_or(0.0);
        for op in formati {
            let t0 = std::time::Instant::now();
            let r = converti_tutti(&pr, std::slice::from_ref(f), Some(&arrivo), &op, false, &Ferma::nuovo(), &|_, _| {});
            let nome = f.file_name().unwrap().to_string_lossy().into_owned();
            match (r.fatti.first(), r.errori.first()) {
                (Some((_, u)), _) => {
                    let d2 = durata(&probe, u).unwrap_or(0.0);
                    let ok = op.formato == Formato::Gif || (dur - d2).abs() <= dur * 0.02 + 0.2;
                    if !ok {
                        problemi += 1;
                    }
                    println!(
                        "{} {nome} {:?} -> {} {:.1}s (orig {dur:.1}s) {:.1} MB in {:.1}s scheda {:?} rip {} vol {}",
                        if ok { "OK " } else { "DUR" },
                        op.formato,
                        u.file_name().unwrap().to_string_lossy(),
                        d2,
                        std::fs::metadata(u).unwrap().len() as f64 / 1e6,
                        t0.elapsed().as_secs_f64(),
                        r.scheda,
                        r.ripieghi,
                        r.volume
                    );
                }
                (None, Some((_, e))) => {
                    problemi += 1;
                    println!("ERR {nome} {:?}: {e}", op.formato);
                }
                _ => println!("??? {nome} {:?}", op.formato),
            }
        }
    }
    println!("problemi: {problemi}");
}
