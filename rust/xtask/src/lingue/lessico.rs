// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
//! Un analizzatore lessicale piccolo di Rust, quanto basta per trovare i testi da tradurre:
//! le stringhe letterali passate subito a `t(...)`, `tf(...)`, `tn(...)`, `segna(...)`.
//!
//! Conosce commenti (`//`, `/* */` anche annidati), letterali normali con le sequenze di escape,
//! letterali grezzi `r"..."` `r#"..."#`, byte e C (`b"..."`, `br"..."`, `c"..."`), caratteri
//! (`'"'`, `'\''`) e durate (`'a`), identificatori grezzi (`r#type`). Cosi' un `t("x")` dentro un
//! commento o dentro un'altra stringa non conta, e un `"` dentro un carattere non confonde.
//! Le chiamate di metodo (`x.t("...")`) non contano: i testi passano dalle funzioni di `lingua`.

/// Le funzioni il cui primo argomento letterale e' un testo del catalogo.
pub const FUNZIONI: &[&str] = &["t", "tf", "tn", "segna"];

/// Un testo trovato: il valore (con gli escape gia' risolti) e la riga dove comincia il letterale.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trovato {
    pub testo: String,
    pub riga: usize,
}

#[derive(Debug, Clone, PartialEq)]
enum Gettone {
    Nome(String),
    /// Letterale di testo; `None` per byte e C (non sono testi da tradurre).
    Testo(Option<String>),
    Segno(char),
}

struct Lettore {
    c: Vec<char>,
    i: usize,
    riga: usize,
}

impl Lettore {
    fn a(&self, i: usize) -> Option<char> {
        self.c.get(i).copied()
    }

    fn qui(&self) -> Option<char> {
        self.a(self.i)
    }

    fn dopo(&self, n: usize) -> Option<char> {
        self.a(self.i + n)
    }

    /// Avanza di un carattere contando gli a-capo.
    fn avanza(&mut self) -> Option<char> {
        let c = self.qui()?;
        if c == '\n' {
            self.riga += 1;
        }
        self.i += 1;
        Some(c)
    }

    fn errore(&self, riga: usize, cosa: &str) -> String {
        format!("riga {riga}: {cosa}")
    }

    fn commento_di_riga(&mut self) {
        while let Some(c) = self.qui() {
            if c == '\n' {
                break;
            }
            self.i += 1;
        }
    }

    fn commento_a_blocco(&mut self) -> Result<(), String> {
        let inizio = self.riga;
        self.i += 2;
        let mut livello = 1usize;
        while livello > 0 {
            match (self.qui(), self.dopo(1)) {
                (Some('/'), Some('*')) => {
                    livello += 1;
                    self.i += 2;
                }
                (Some('*'), Some('/')) => {
                    livello -= 1;
                    self.i += 2;
                }
                (Some(_), _) => {
                    self.avanza();
                }
                (None, _) => return Err(self.errore(inizio, "commento /* non chiuso")),
            }
        }
        Ok(())
    }

    /// Letterale normale; `self.i` e' subito dopo le virgolette d'apertura.
    /// Con `byte` (`b"..."`) l'escape `\x` arriva fino a FF.
    fn letterale(&mut self, inizio: usize, byte: bool) -> Result<String, String> {
        let mut valore = String::new();
        loop {
            let Some(c) = self.avanza() else {
                return Err(self.errore(inizio, "letterale non chiuso"));
            };
            match c {
                '"' => return Ok(valore),
                '\\' => {
                    let Some(n) = self.avanza() else {
                        return Err(self.errore(inizio, "letterale non chiuso"));
                    };
                    match n {
                        'n' => valore.push('\n'),
                        'r' => valore.push('\r'),
                        't' => valore.push('\t'),
                        '0' => valore.push('\0'),
                        '\\' | '\'' | '"' => valore.push(n),
                        'x' => {
                            let cifre: String = [self.avanza(), self.avanza()].iter().flatten().collect();
                            match u8::from_str_radix(&cifre, 16) {
                                Ok(v) if cifre.len() == 2 && (byte || v <= 0x7f) => valore.push(char::from(v)),
                                _ => return Err(self.errore(self.riga, "escape \\x sbagliato")),
                            }
                        }
                        'u' => {
                            if self.avanza() != Some('{') {
                                return Err(self.errore(self.riga, "escape \\u sbagliato"));
                            }
                            let mut cifre = String::new();
                            loop {
                                match self.avanza() {
                                    Some('}') => break,
                                    Some('_') => {}
                                    Some(d) if d.is_ascii_hexdigit() && cifre.len() < 6 => cifre.push(d),
                                    _ => return Err(self.errore(self.riga, "escape \\u sbagliato")),
                                }
                            }
                            match u32::from_str_radix(&cifre, 16).ok().and_then(char::from_u32) {
                                Some(v) => valore.push(v),
                                None => return Err(self.errore(self.riga, "escape \\u sbagliato")),
                            }
                        }
                        // a-capo con la barra: si continua saltando gli spazi della riga dopo
                        '\n' => {
                            while matches!(self.qui(), Some(' ' | '\t' | '\n' | '\r')) {
                                self.avanza();
                            }
                        }
                        _ => return Err(self.errore(self.riga, &format!("escape sconosciuto \\{n}"))),
                    }
                }
                c => valore.push(c),
            }
        }
    }

    /// Letterale grezzo; `self.i` e' sul primo `#` o sulle virgolette.
    fn grezzo(&mut self, inizio: usize) -> Result<String, String> {
        let mut cancelletti = 0usize;
        while self.qui() == Some('#') {
            cancelletti += 1;
            self.i += 1;
        }
        if self.qui() != Some('"') {
            return Err(self.errore(inizio, "letterale grezzo sbagliato"));
        }
        self.i += 1;
        let mut valore = String::new();
        loop {
            let Some(c) = self.avanza() else {
                return Err(self.errore(inizio, "letterale grezzo non chiuso"));
            };
            if c == '"' && (0..cancelletti).all(|k| self.dopo(k) == Some('#')) {
                self.i += cancelletti;
                return Ok(valore);
            }
            valore.push(c);
        }
    }

    /// Un carattere `'x'` o una durata `'a`; `self.i` e' sull'apice.
    fn apice(&mut self) {
        match (self.dopo(1), self.dopo(2)) {
            (Some('\\'), _) => {
                self.i += 3; // apice, barra, carattere dopo la barra
                while let Some(c) = self.qui() {
                    self.i += 1;
                    if c == '\'' || c == '\n' {
                        if c == '\n' {
                            self.riga += 1;
                        }
                        break;
                    }
                }
            }
            (Some(c), Some('\'')) if c != '\n' => self.i += 3,
            _ => self.i += 1, // durata o etichetta: il nome lo legge il giro dopo
        }
    }

    fn grezzo_dopo(&self) -> bool {
        // `r"`, `r#"`, `r##"`...
        let mut k = 0usize;
        while self.dopo(k) == Some('#') {
            k += 1;
        }
        self.dopo(k) == Some('"')
    }

    fn gettoni(&mut self) -> Result<Vec<(Gettone, usize)>, String> {
        let mut uscita = Vec::new();
        while let Some(c) = self.qui() {
            let riga = self.riga;
            if c.is_whitespace() {
                self.avanza();
            } else if c == '/' && self.dopo(1) == Some('/') {
                self.commento_di_riga();
            } else if c == '/' && self.dopo(1) == Some('*') {
                self.commento_a_blocco()?;
            } else if c == '"' {
                self.i += 1;
                let v = self.letterale(riga, false)?;
                uscita.push((Gettone::Testo(Some(v)), riga));
            } else if c == '\'' {
                self.apice();
            } else if c.is_alphabetic() || c == '_' {
                let mut nome = String::new();
                while let Some(x) = self.qui().filter(|x| x.is_alphanumeric() || *x == '_') {
                    nome.push(x);
                    self.i += 1;
                }
                match nome.as_str() {
                    "r" | "br" | "cr" if self.grezzo_dopo() => {
                        let v = self.grezzo(riga)?;
                        uscita.push((Gettone::Testo((nome == "r").then_some(v)), riga));
                    }
                    "r" if self.qui() == Some('#') => {
                        // identificatore grezzo: r#type
                        self.i += 1;
                    }
                    "b" | "c" if self.qui() == Some('"') => {
                        self.i += 1;
                        self.letterale(riga, true)?; // b"" e c"": \x fino a FF
                        uscita.push((Gettone::Testo(None), riga));
                    }
                    "b" if self.qui() == Some('\'') => self.apice(),
                    _ => uscita.push((Gettone::Nome(nome), riga)),
                }
            } else if c.is_ascii_digit() {
                while self.qui().is_some_and(|x| x.is_alphanumeric() || x == '_') {
                    self.i += 1;
                }
            } else {
                self.i += 1;
                uscita.push((Gettone::Segno(c), riga));
            }
        }
        Ok(uscita)
    }
}

/// I testi passati a `t`, `tf`, `tn`, `segna` in un sorgente Rust, nell'ordine in cui compaiono.
/// Errore (con la riga) se il sorgente ha un letterale o un commento non chiuso.
pub fn testi_di(sorgente: &str) -> Result<Vec<Trovato>, String> {
    // rustc legge CRLF come LF, anche dentro i letterali grezzi
    let normale = sorgente.replace("\r\n", "\n");
    let mut lettore = Lettore { c: normale.chars().collect(), i: 0, riga: 1 };
    let gettoni = lettore.gettoni()?;
    let mut trovati = Vec::new();
    for (k, (g, _)) in gettoni.iter().enumerate() {
        let Gettone::Nome(nome) = g else { continue };
        if !FUNZIONI.contains(&nome.as_str()) {
            continue;
        }
        let prima = k.checked_sub(1).and_then(|p| gettoni.get(p)).map(|(g, _)| g);
        if prima == Some(&Gettone::Segno('.')) || prima == Some(&Gettone::Nome("fn".to_string())) {
            continue;
        }
        if gettoni.get(k + 1).map(|(g, _)| g) != Some(&Gettone::Segno('(')) {
            continue;
        }
        if let Some((Gettone::Testo(Some(testo)), riga)) = gettoni.get(k + 2) {
            trovati.push(Trovato { testo: testo.clone(), riga: *riga });
        }
    }
    Ok(trovati)
}
