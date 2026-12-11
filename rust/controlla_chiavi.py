# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Controllo provvisorio dei testi (lo sostituira' `cargo xtask lingue controlla`).

Cerca nei sorgenti Rust i testi passati a t("..."), tf("..."), tn("..."), segna("...") e dice quali
NON sono nel catalogo inglese (rust/lingue/en.json): una chiave che manca = testo non tradotto,
quasi sempre perche' non e' stata copiata identica da Python.

Uso:  python rust/controlla_chiavi.py <cartella o file .rs> [...]
Esce con 1 se manca qualcosa. I file prove.rs (collaudi) non si guardano.
"""
import json
import re
import sys
from pathlib import Path

QUI = Path(__file__).resolve().parent
CHIAMATA = re.compile(r'\b(?:t|tf|tn|segna)\(\s*(r#*)?"', re.S)


def _letterale(testo: str, i: int, cancelletti: str | None):
    """Il letterale che comincia subito dopo le virgolette in posizione i; (valore, fine)."""
    if cancelletti is not None:                      # r"..." o r#"..."#
        fine = testo.find('"' + cancelletti[1:], i)
        return (testo[i:fine], fine) if fine >= 0 else (None, i)
    pezzi, j = [], i
    while j < len(testo):
        c = testo[j]
        if c == '"':
            return "".join(pezzi), j
        if c == "\\":
            n = testo[j + 1] if j + 1 < len(testo) else ""
            if n == "u":                             # \u{202e}
                m = re.match(r"u\{([0-9a-fA-F_]+)\}", testo[j + 1:])
                if m:
                    pezzi.append(chr(int(m.group(1).replace("_", ""), 16)))
                    j += 1 + m.end()
                    continue
            if n == "x":
                pezzi.append(chr(int(testo[j + 2:j + 4], 16)))
                j += 4
                continue
            if n == "\n":                            # a-capo con barra: continua, saltando gli spazi
                j += 2
                while j < len(testo) and testo[j] in " \t\r\n":
                    j += 1
                continue
            pezzi.append({"n": "\n", "t": "\t", "r": "\r", "0": "\0"}.get(n, n))
            j += 2
            continue
        pezzi.append(c)
        j += 1
    return None, i


def testi_di(sorgente: str) -> set:
    trovati = set()
    for m in CHIAMATA.finditer(sorgente):
        valore, _ = _letterale(sorgente, m.end(), m.group(1))
        if valore is not None:
            trovati.add(valore)
    return trovati


def main(argomenti) -> int:
    if not argomenti:
        print(__doc__)
        return 2
    catalogo = json.loads((QUI / "lingue" / "en.json").read_text(encoding="utf-8"))
    mancano = 0
    for a in argomenti:
        p = Path(a)
        file = [p] if p.is_file() else sorted(p.rglob("*.rs"))
        for f in file:
            if f.name == "prove.rs":
                continue
            righe = f.read_text(encoding="utf-8").splitlines()
            sorgente = chr(10).join(r for r in righe if not r.lstrip().startswith("//"))   # i commenti no
            for testo in sorted(testi_di(sorgente)):
                if testo and testo not in catalogo:
                    mancano += 1
                    print(f"{f}: non nel catalogo: {testo!r}")
    print(f"testi fuori catalogo: {mancano}")
    return 1 if mancano else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
