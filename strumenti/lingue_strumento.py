# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Strumento dei cataloghi delle lingue (non fa parte del programma: serve a chi lo sviluppa).

  python lingue_strumento.py estrai      riscrive lingue/_chiavi.json con i testi trovati nel codice
  python lingue_strumento.py controlla   controlla ogni catalogo lingue/<codice>.json
  python lingue_strumento.py mancanti    dopo un cambio di testi: scrive lingue/_delta.json (solo i testi nuovi)
  python lingue_strumento.py aggiungi <codice>   unisce lingue/_delta_<codice>.json al catalogo e lo controlla

I testi si trovano leggendo il codice: `T("...")`, i nomi delle colonne (`colonne = (...)`), le
voci dei menu a tendina e i titoli delle sezioni scritti nelle classi delle schede.
Il controllo cerca solo errori certi: chiavi mancanti o in piu', segnaposto diversi, testi vuoti,
a-capo e spazi ai bordi diversi, lunghezze fuori misura, caratteri di controllo."""
import ast
import json
import re
import string
import sys
from pathlib import Path

QUI = Path(__file__).resolve().parent
LINGUE = QUI / "lingue"
SORGENTI = ["organizer_file.pyw", "interfaccia.py", "tema.py", "core/*.py"]
# dizionari di modulo le cui CHIAVI sono voci di un menu a tendina
DI_MODULO = {"pdf_cbz.py": {"QUALITA"}}
# nomi di classe che non contengono testo da mostrare
NON_TESTO = {"larghezze", "FUORI_FIRMA", "NON_SALVARE", "TIPI_FILE"}
LETTERE = re.compile(r"[^\W\d_]{2,}")
IDENTIFICATORE = re.compile(r"[a-z0-9_]{1,3}|[a-z0-9]+_[a-z0-9_]+|[A-Za-z]+\.T[A-Za-z]+|-.*|\..*")
# caratteri di controllo e di direzione del testo (bidi), scritti come codici: mai incollati qui
CONTROLLO = re.compile("[" + "".join(f"{chr(a)}-{chr(z)}" for a, z in (
    (0x00, 0x08), (0x0B, 0x0C), (0x0E, 0x1F), (0x7F, 0x9F), (0x061C, 0x061C), (0x200B, 0x200F),
    (0x2028, 0x202E), (0x2066, 0x2069), (0xFEFF, 0xFEFF))) + "]")


def _testo(s: str) -> bool:
    return bool(LETTERE.search(s)) and not IDENTIFICATORE.fullmatch(s)


def _stringhe(nodo):
    for n in ast.walk(nodo):
        if isinstance(n, ast.Constant) and isinstance(n.value, str):
            yield n.value


def chiavi_di(percorso: Path) -> set:
    albero = ast.parse(percorso.read_text(encoding="utf-8"))
    out = set()
    for n in ast.walk(albero):
        if isinstance(n, ast.Call) and isinstance(n.func, ast.Name) and n.func.id == "T":
            for a in n.args:
                if isinstance(a, ast.Constant) and isinstance(a.value, str):
                    out.add(a.value)
        # schede della finestra: colonne, voci dei menu, stati, titoli (super().__init__(app, nb, "Titolo"))
        if isinstance(n, ast.ClassDef) and (n.name.startswith("Scheda") or n.name == "App"):
            di_classe = {}
            for b in n.body:
                if isinstance(b, (ast.Assign, ast.AnnAssign)) and b.value is not None:
                    for t in (b.targets if isinstance(b, ast.Assign) else [b.target]):
                        if isinstance(t, ast.Name):
                            di_classe[t.id] = b.value
            if "colonne" in di_classe:
                out.update(_stringhe(di_classe["colonne"]))
            if "GRUPPI_MENU" in di_classe:             # ((gruppo, ((titolo, icona), ...)), ...)
                for g in di_classe["GRUPPI_MENU"].elts:
                    out.add(g.elts[0].value)
            for c in ast.walk(n):
                # self.scelta(padre, etichetta, self.MODI) o list(self.CRITERI): le voci stanno nella classe
                if (isinstance(c, ast.Call) and isinstance(c.func, ast.Attribute) and c.func.attr == "scelta"
                        and len(c.args) > 2):
                    a = c.args[2]
                    if isinstance(a, ast.Call) and a.args:
                        a = a.args[0]
                    if isinstance(a, ast.Attribute) and isinstance(a.value, ast.Name) and a.value.id == "self":
                        v = di_classe.get(a.attr)
                        if isinstance(v, ast.Dict):
                            out.update(k.value for k in v.keys if isinstance(k, ast.Constant))
                        elif v is not None:
                            out.update(_stringhe(v))
            for c in ast.walk(n):
                if (isinstance(c, ast.Call) and isinstance(c.func, ast.Attribute) and c.func.attr == "__init__"
                        and len(c.args) == 3 and isinstance(c.args[2], ast.Constant)):
                    out.add(c.args[2].value)
                # self.scelta(padre, etichetta, ["voce", ...]): voci scritte sul posto
                if (isinstance(c, ast.Call) and isinstance(c.func, ast.Attribute) and c.func.attr == "scelta"
                        and len(c.args) > 2 and isinstance(c.args[2], ast.List)):
                    out.update(_stringhe(c.args[2]))
    for b in albero.body:
        if isinstance(b, ast.Assign) and isinstance(b.value, ast.Dict):
            nomi = {t.id for t in b.targets if isinstance(t, ast.Name)}
            if nomi & DI_MODULO.get(percorso.name, set()):
                out.update(k.value for k in b.value.keys if isinstance(k, ast.Constant) and isinstance(k.value, str))
    return out


def chiavi() -> list:
    out = set()
    for modello in SORGENTI:
        for f in sorted(QUI.glob(modello)):
            out |= chiavi_di(f)
    return sorted(out)


def segnaposto(s: str) -> list:
    """I campi {0}, {1:>8}... di un testo, ordinati; ValueError se le graffe sono sbagliate."""
    return sorted(f"{nome}!{conv or ''}:{formato or ''}"
                  for _lett, nome, formato, conv in string.Formatter().parse(s) if nome is not None)


def bordi(s: str) -> tuple:
    return s[:len(s) - len(s.lstrip())], s[len(s.rstrip()):]


def errori_catalogo(codice: str, attese: list) -> list:
    """Errori certi di lingue/<codice>.json rispetto alle chiavi attese."""
    f = LINGUE / f"{codice}.json"
    try:
        d = json.loads(f.read_text(encoding="utf-8"))
    except (OSError, ValueError) as e:
        return [f"{codice}: non si legge ({e})"]
    if not isinstance(d, dict):
        return [f"{codice}: non e' un dizionario"]
    out = []
    mancano = [k for k in attese if k not in d]
    avanzano = [k for k in d if k not in set(attese)]
    if mancano:
        out.append(f"{codice}: mancano {len(mancano)} testi, il primo: {mancano[0]!r}")
    if avanzano:
        out.append(f"{codice}: {len(avanzano)} testi in piu', il primo: {avanzano[0]!r}")
    for k in attese:
        v = d.get(k)
        if v is None:
            continue
        if not isinstance(v, str) or not v.strip():
            out.append(f"{codice}: vuoto: {k!r}")
            continue
        try:
            if segnaposto(v) != segnaposto(k):
                out.append(f"{codice}: segnaposto diversi: {k!r} -> {v!r}")
        except (ValueError, IndexError):
            out.append(f"{codice}: graffe sbagliate: {k!r} -> {v!r}")
        if bordi(v) != bordi(k):
            out.append(f"{codice}: spazi o a-capo ai bordi diversi: {k!r} -> {v!r}")
        if v.count("\n") != k.count("\n"):
            out.append(f"{codice}: numero di a-capo diverso: {k!r}")
        if CONTROLLO.search(v):
            out.append(f"{codice}: carattere invisibile in: {k!r}")
        if len(k) >= 12 and not (0.25 <= len(v) / len(k) <= 3.5) and codice != "zh":
            out.append(f"{codice}: lunghezza sospetta: {k!r} -> {v!r}")
        if codice == "zh" and len(k) >= 12 and not (0.1 <= len(v) / len(k) <= 2):
            out.append(f"{codice}: lunghezza sospetta: {k!r} -> {v!r}")
    return out


def lingue_attese() -> list:
    sys.path.insert(0, str(QUI))
    from core import lingua
    return [c for c in lingua.LINGUE if c != "it"]


def main(argv) -> int:
    if argv[:1] == ["estrai"]:
        LINGUE.mkdir(exist_ok=True)
        k = chiavi()
        (LINGUE / "_chiavi.json").write_text(json.dumps(k, ensure_ascii=False, indent=0) + "\n", encoding="utf-8")
        print(f"{len(k)} testi in lingue/_chiavi.json")
        return 0
    if argv[:1] == ["numera"]:                     # per chi traduce: {numero: testo italiano}
        k = json.loads((LINGUE / "_chiavi.json").read_text(encoding="utf-8"))
        (LINGUE / "_numerate.json").write_text(
            json.dumps({str(i): t for i, t in enumerate(k)}, ensure_ascii=False, indent=0) + "\n", encoding="utf-8")
        print(f"{len(k)} testi in lingue/_numerate.json")
        return 0
    if argv[:1] == ["unisci"] and len(argv) == 2:  # lingue/_tmp_<codice>.json {numero: traduzione} -> <codice>.json
        k = json.loads((LINGUE / "_chiavi.json").read_text(encoding="utf-8"))
        t = json.loads((LINGUE / f"_tmp_{argv[1]}.json").read_text(encoding="utf-8"))
        mancano = [str(i) for i in range(len(k)) if not isinstance(t.get(str(i)), str)]
        if mancano:
            print(f"{argv[1]}: mancano {len(mancano)} numeri: {', '.join(mancano[:30])}")
            return 1
        (LINGUE / f"{argv[1]}.json").write_text(
            json.dumps({testo: t[str(i)] for i, testo in enumerate(k)}, ensure_ascii=False, indent=0) + "\n",
            encoding="utf-8")
        return main(["controlla", argv[1]])
    if argv[:1] == ["mancanti"]:                   # dopo un cambio di testi: cosa resta da tradurre
        import difflib
        attese = json.loads((LINGUE / "_chiavi.json").read_text(encoding="utf-8"))
        nuovi, tolti = set(), set()
        for c in lingue_attese():
            d = json.loads((LINGUE / f"{c}.json").read_text(encoding="utf-8"))
            nuovi |= {k for k in attese if k not in d}
            tolti |= {k for k in d if k not in set(attese)}
        # il testo vecchio piu' vicino: chi traduce parte dalla traduzione che c'e' gia'
        delta = [{"testo": k, "prima": (difflib.get_close_matches(k, sorted(tolti), 1, 0.6) or [""])[0]}
                 for k in attese if k in nuovi]
        (LINGUE / "_delta.json").write_text(json.dumps(delta, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
        print(f"{len(delta)} testi da tradurre in lingue/_delta.json, {len(tolti)} non piu' usati")
        return 0
    if argv[:1] == ["aggiungi"] and len(argv) == 2:  # lingue/_delta_<codice>.json {testo italiano: traduzione}
        attese = json.loads((LINGUE / "_chiavi.json").read_text(encoding="utf-8"))
        d = json.loads((LINGUE / f"{argv[1]}.json").read_text(encoding="utf-8"))
        d.update(json.loads((LINGUE / f"_delta_{argv[1]}.json").read_text(encoding="utf-8")))
        (LINGUE / f"{argv[1]}.json").write_text(
            json.dumps({k: d[k] for k in attese if k in d}, ensure_ascii=False, indent=0) + "\n", encoding="utf-8")
        return main(["controlla", argv[1]])
    if argv[:1] == ["controlla"]:
        attese = json.loads((LINGUE / "_chiavi.json").read_text(encoding="utf-8"))
        tutti = []
        for c in (argv[1:] or lingue_attese()):
            e = errori_catalogo(c, attese)
            print(f"{c}: {'ok' if not e else str(len(e)) + ' errori'}")
            tutti += e
        for e in tutti[:200]:
            print(" ", e)
        return 1 if tutti else 0
    print(__doc__)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
