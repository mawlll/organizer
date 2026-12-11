# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Lingue del programma e del sito: cataloghi completi e senza errori certi, finestra che parte in
un'altra lingua, menu a tendina che restituiscono sempre la voce italiana, sito con tutte le lingue.
La finestra in un'altra lingua gira in un processo a parte: i testi a livello di modulo si leggono
all'importazione, e nel processo dei collaudi sono gia' in italiano."""
import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

QUI = Path(__file__).resolve().parents[1]
SITO = QUI.parent / "sito"
sys.path.insert(0, str(QUI))

import lingue_strumento                                   # noqa: E402
from core import lingua, versione                         # noqa: E402

FINESTRA = r"""
import json, runpy, sys
from core import lingua
lingua.registro = set()
m = runpy.run_path(sys.argv[1], run_name="prova")
app = m["App"]()
try:
    app.update()
    per_nome = {app._sezione(s): s for s in app.schede}
    modo = per_nome["Sposta"].modo
    a_video = list(modo.combo.cget("values"))
    modo.set(modo.voci[1])
    scelta_it = modo.get()
    mostrata = modo.combo.get()
    titoli = [app.menu.item(i, "text") for g in app.menu.get_children() for i in app.menu.get_children(g)] \
        if hasattr(app, "menu") and hasattr(app.menu, "get_children") else []
    print(json.dumps({"lingua": lingua.attuale, "sezioni": sorted(per_nome), "voci": modo.voci, "a_video": a_video,
                      "scelta_it": scelta_it, "mostrata": mostrata, "titoli": titoli,
                      "chiesti": sorted(lingua.registro), "titolo": app.title()}))
finally:
    app.destroy()
"""


def finestra(codice):
    with tempfile.TemporaryDirectory() as t:
        ambiente = dict(os.environ, ORGANIZER_LINGUA=codice, ORGANIZER_SENZA_RETE="1", ORGANIZER_DATI=t,
                        ORGANIZER_CESTINO_PROVA=str(Path(t) / "cestino"), PYTHONIOENCODING="utf-8")
        r = subprocess.run([sys.executable, "-c", FINESTRA, str(QUI / "organizer_file.pyw")], cwd=QUI, env=ambiente,
                           capture_output=True, text=True, encoding="utf-8", timeout=180)
    if r.returncode:
        raise AssertionError(f"la finestra in «{codice}» non parte:\n{r.stderr[-3000:]}")
    return json.loads(r.stdout.strip().splitlines()[-1])


class TestCataloghi(unittest.TestCase):
    def test_chiavi_estratte_aggiornate(self):
        # un testo nuovo nel codice senza `lingue_strumento.py estrai` = testo che resta in italiano ovunque
        salvate = json.loads((QUI / "lingue" / "_chiavi.json").read_text(encoding="utf-8"))
        self.assertEqual(lingue_strumento.chiavi(), salvate)

    def test_ogni_lingua_ha_un_catalogo_senza_errori(self):
        attese = lingue_strumento.chiavi()
        for codice in lingue_strumento.lingue_attese():
            with self.subTest(lingua=codice):
                self.assertEqual(lingue_strumento.errori_catalogo(codice, attese), [])

    def test_controllo_vede_gli_errori(self):
        attese = ["File: {0}", "Fatto.\n", " in coda "]
        casi = {"segnaposto": {"File: {0}": "File: {1}"}, "bordi": {" in coda ": "in coda"},
                "a-capo": {"Fatto.\n": "Fatto."}, "vuoto": {"File: {0}": " "},
                "invisibile": {"File: {0}": "File: {0}" + chr(0x202e)}}
        buono = {"File: {0}": "File: {0}", "Fatto.\n": "Done.\n", " in coda ": " at the end "}
        with tempfile.TemporaryDirectory() as t, mock.patch.object(lingue_strumento, "LINGUE", Path(t)):
            (Path(t) / "xx.json").write_text(json.dumps(buono), encoding="utf-8")
            self.assertEqual(lingue_strumento.errori_catalogo("xx", attese), [])
            for nome, cambio in casi.items():
                with self.subTest(errore=nome):
                    (Path(t) / "xx.json").write_text(json.dumps(dict(buono, **cambio)), encoding="utf-8")
                    self.assertTrue(lingue_strumento.errori_catalogo("xx", attese))
            (Path(t) / "xx.json").write_text(json.dumps({"File: {0}": "File: {0}"}), encoding="utf-8")
            self.assertTrue(lingue_strumento.errori_catalogo("xx", attese))          # ne mancano due

    @unittest.skipUnless(SITO.is_dir(), "la cartella del sito non c'e' (compilazione Linux)")
    def test_stesse_lingue_nel_programma_e_nel_sito(self):
        sys.path.insert(0, str(SITO))
        import lingue_sito
        self.assertEqual(list(lingua.LINGUE), list(lingue_sito.LINGUE))
        self.assertEqual(len(lingua.LINGUE), 27)


class TestScelta(unittest.TestCase):
    def tearDown(self):
        lingua.imposta("it")

    def test_codici_di_sistema(self):
        for testo, atteso in (("pt_BR", "pt"), ("zh-CN", "zh"), ("nb_NO.UTF-8", "no"), ("nn", "no"), ("IT", "it"),
                              ("xx", None), ("", None), (None, None), (7, None), ("../en", None)):
            self.assertEqual(lingua.codice_valido(testo), atteso, testo)

    def test_ordine_ambiente_poi_impostazioni(self):
        with tempfile.TemporaryDirectory() as t, mock.patch.dict(os.environ, {"ORGANIZER_DATI": t}):
            from core import impostazioni
            impostazioni.metti_generale("lingua", "de")
            with mock.patch.dict(os.environ, {"ORGANIZER_LINGUA": "fr"}):
                self.assertEqual(lingua.scegli(), "fr")
            with mock.patch.dict(os.environ, {"ORGANIZER_LINGUA": ""}):
                self.assertEqual(lingua.scegli(), "de")

    def test_testo_mancante_torna_inglese_poi_italiano(self):
        with tempfile.TemporaryDirectory() as t, mock.patch.object(lingua, "cartella", lambda: Path(t)):
            (Path(t) / "en.json").write_text(json.dumps({"Annulla": "Cancel", "Cartella": "Folder"}), encoding="utf-8")
            (Path(t) / "fr.json").write_text(json.dumps({"Annulla": "Annuler", "Cartella": ""}), encoding="utf-8")
            (Path(t) / "de.json").write_text("{ rotto", encoding="utf-8")
            lingua.imposta("fr")
            self.assertEqual(lingua.T("Annulla"), "Annuler")
            self.assertEqual(lingua.T("Cartella"), "Folder")              # vuoto in francese: inglese
            self.assertEqual(lingua.T("Mai tradotto"), "Mai tradotto")    # da nessuna parte: italiano
            lingua.imposta("de")                                          # catalogo rotto: inglese, mai un errore
            self.assertEqual(lingua.T("Annulla"), "Cancel")
            lingua.imposta("it")
            self.assertEqual(lingua.T("Annulla"), "Annulla")


class TestFinestraInAltraLingua(unittest.TestCase):
    def controlla(self, codice):
        r = finestra(codice)
        self.assertEqual(r["lingua"], codice)
        # i nomi interni delle sezioni e la voce restituita dai menu restano italiani: la logica li confronta
        self.assertIn("Impostazioni", r["sezioni"])
        self.assertIn("Sposta", r["sezioni"])
        self.assertEqual(r["scelta_it"], r["voci"][1])
        self.assertNotEqual(r["a_video"], r["voci"])                      # a video sono tradotte
        self.assertEqual(r["mostrata"], r["a_video"][1])
        # tutto quello che la finestra chiede e' fra i testi estratti (quindi nei cataloghi)
        fuori = set(r["chiesti"]) - set(lingue_strumento.chiavi()) - {"JPG", "PNG", "WebP"}
        self.assertEqual(fuori, set())
        catalogo = json.loads((QUI / "lingue" / f"{codice}.json").read_text(encoding="utf-8"))
        tradotti = [t for t in r["chiesti"] if catalogo.get(t, t) != t]
        self.assertGreater(len(tradotti), 200)

    def test_inglese(self):
        self.controlla("en")

    def test_cinese(self):
        self.controlla("zh")

    def test_russo(self):
        self.controlla("ru")


class TestAppImage(unittest.TestCase):
    def test_la_pianificazione_lancia_il_file_appimage(self):
        # dentro un AppImage sys.executable sta in una cartella montata che sparisce: domani non c'e' piu'
        from core import pianifica
        with tempfile.TemporaryDirectory() as t:
            immagine = Path(t) / "Organizer-0.10.0-x86_64.AppImage"
            immagine.write_bytes(b"x")
            with mock.patch.object(sys, "frozen", True, create=True):
                with mock.patch.dict(os.environ, {"APPIMAGE": str(immagine)}):
                    self.assertEqual(pianifica.avvio_exe(), [str(immagine)])
                with mock.patch.dict(os.environ, {"APPIMAGE": str(Path(t) / "sparita.AppImage")}):
                    self.assertEqual(pianifica.avvio_exe(), [sys.executable])
                with mock.patch.dict(os.environ, {"APPIMAGE": ""}):
                    self.assertEqual(pianifica.avvio_exe(), [sys.executable])


@unittest.skipUnless(SITO.is_dir(), "la cartella del sito non c'e' (compilazione Linux)")
class TestSito(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        sys.path.insert(0, str(SITO))
        import genera
        import legale
        import lingue_sito
        cls.genera, cls.legale, cls.lingue_sito = genera, legale, lingue_sito
        cls.rif = lingue_sito.raccogli(genera, legale, "en")

    def test_tutte_le_lingue_caricate(self):
        self.assertEqual(self.genera.SALTATE, {})
        self.assertEqual(list(self.genera.T), list(self.lingue_sito.LINGUE))

    def test_file_di_lingua_rovinato_salta_la_lingua(self):
        import tempfile
        from unittest import mock
        g, ls = self.genera, self.lingue_sito
        with tempfile.TemporaryDirectory() as t:
            with mock.patch.object(ls, "CARTELLA", Path(t)):
                (Path(t) / "fr.json").write_bytes(b"\xef\xbb\xbf" + b'{"pagina": {}}')
                self.assertEqual(ls.leggi("fr"), {"pagina": {}})          # il BOM non disturba
                (Path(t) / "fr.json").write_text("{ non json", encoding="utf-8")
                with self.assertRaises(ValueError):
                    ls.leggi("fr")
        ordine, salvo = list(g.T), g.T.pop("fr")
        try:
            with mock.patch.object(ls, "leggi", side_effect=ValueError("rovinato")):
                g.carica_lingue()                                         # non alza: la lingua salta
            self.assertIn("fr", g.SALTATE)
            self.assertNotIn("fr", g.T)
        finally:
            g.SALTATE.pop("fr", None)
            g.T["fr"] = salvo
            tutte = dict(g.T)
            g.T.clear()
            g.T.update({k: tutte[k] for k in ordine})

    def test_controllo_del_sito_vede_gli_errori(self):
        import copy
        ok = self.lingue_sito.controlla
        self.assertEqual(ok(self.rif, copy.deepcopy(self.rif)), [])

        def rotto(cambia):
            d = copy.deepcopy(self.rif)
            cambia(d)
            return ok(self.rif, d)
        p = self.rif["pagina"]
        self.assertTrue(rotto(lambda d: d["pagina"].pop("h1")))
        self.assertTrue(rotto(lambda d: d["pagina"]["schede"].pop()))
        self.assertTrue(rotto(lambda d: d["pagina"].__setitem__("h1", "")))
        self.assertTrue(rotto(lambda d: d["pagina"].__setitem__("h1", p["h1"].replace("<em>", "<b>"))))
        self.assertTrue(rotto(lambda d: d["pagina"].__setitem__("h1", p["h1"] + "<script>x</script>")))
        self.assertTrue(rotto(lambda d: d["pagina"].__setitem__("titolo", "a < b")))
        # stessi tag, ordine rovesciato: «</em>x<em>»
        storto = p["h1"].replace("</em>", "\x00").replace("<em>", "</em>").replace("\x00", "<em>")
        self.assertNotEqual(storto, p["h1"])
        self.assertTrue(rotto(lambda d: d["pagina"].__setitem__("h1", storto)))
        self.assertTrue(rotto(lambda d: d["pagina"].__setitem__("titolo", "a & b")))
        self.assertTrue(rotto(lambda d: d["pagina"].__setitem__("scarica", p["scarica"].replace("{v}", "{x}"))))
        self.assertTrue(rotto(lambda d: d["pagina"].__setitem__("scarica", p["scarica"] + " {")))
        self.assertTrue(rotto(lambda d: d["pagina"].__setitem__("titolo", p["titolo"] + chr(0x202e))))
        self.assertTrue(rotto(lambda d: d["pagina"].__setitem__("titolo", p["titolo"] + chr(10) + "x")))
        self.assertTrue(rotto(lambda d: d["legale"].__setitem__(
            "fa_fede", d["legale"]["fa_fede"].replace("/privacy.html", "https://altrove.example/"))))
        self.assertTrue(rotto(lambda d: d["legale"]["privacy"][0][1].__setitem__(0, "senza segnaposto")))

    def test_pagine_di_ogni_lingua(self):
        g = self.genera
        vero = g.dati_file

        def dati(v):                                       # prima della build l'exe nuovo non c'e' ancora
            try:
                return vero(v)
            except FileNotFoundError:
                return f"Organizer-{v}.exe", 61.44, "0" * 64
        with mock.patch.object(g, "dati_file", dati):
            for codice, (nome, attr) in self.lingue_sito.LINGUE.items():
                with self.subTest(lingua=codice):
                    p = g.pagina(codice)
                    self.assertIn(f'<html lang="{attr}">', p)
                    self.assertEqual(p.count('rel="alternate" hreflang='), 28)        # 27 lingue + x-default
                    self.assertEqual(p.count('<li><a href="/'), 27)                   # il menu delle lingue
                    self.assertIn(f'aria-current="page">{nome}</a>', p)
                    for resto in ("{v}", "{p}", "{f}", "[[", "None"):
                        self.assertNotIn(resto, p)
                    for quale in ("privacy", "note"):
                        pl = g.pagina_legale(codice, quale)
                        self.assertNotIn("[[", pl)
                        self.assertIn(self.legale.TITOLARE, pl)
                        self.assertEqual(pl.count('<li><a href="/'), 27)
                        if codice != "it":             # la traduzione rimanda alla stessa pagina in italiano
                            self.assertIn(f'href="/{self.legale.NOMI["it"][quale][0]}"', pl)
            letto = versione.leggi_risposta(g.versione_json().encode("ascii"))
        self.assertEqual(letto["versione"], g.VERSIONI[0][0])
        self.assertIn("windows", letto["sha256"])


if __name__ == "__main__":
    unittest.main()
