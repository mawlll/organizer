# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Difetti trovati dal debug della 0.5.2: giunzioni, cartelle illeggibili, file diversi tenuti,
date impossibili, anteprima vecchia eseguita."""
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from core import analisi, duplicati, pulizia, rinomina, sicuro  # noqa: E402


def giunzione(link: Path, bersaglio: Path) -> bool:
    if os.name == "nt":
        r = subprocess.run(["cmd", "/c", "mklink", "/J", str(link), str(bersaglio)], capture_output=True)
        return r.returncode == 0
    os.symlink(bersaglio, link)
    return True


class Giunzioni(unittest.TestCase):
    def setUp(self):
        self._t = tempfile.TemporaryDirectory()
        self.d = Path(self._t.name)
        self.radice = self.d / "radice"
        (self.radice / "A").mkdir(parents=True)
        (self.radice / "A" / "x.pdf").write_bytes(b"unico" * 1000)
        self.fuori = self.d / "fuori"
        self.fuori.mkdir()
        (self.fuori / "importante.txt").write_text("non toccare")
        if not (giunzione(self.radice / "verso_A", self.radice / "A")
                and giunzione(self.radice / "verso_fuori", self.fuori)
                and giunzione(self.radice / "A" / "ciclo", self.radice)):
            self.skipTest("giunzioni non disponibili")

    def tearDown(self):
        for l in ("verso_A", "verso_fuori", "A/ciclo"):
            p = self.radice / l
            if os.path.lexists(p):
                os.rmdir(p) if os.name == "nt" else os.unlink(p)
        self._t.cleanup()

    def test_mai_doppione_di_se_stesso(self):
        self.assertEqual(duplicati.per_contenuto(self.radice), [])

    def test_pulizia_resta_dentro(self):
        piano = pulizia.piano_tieni_solo(self.radice, ["mkv"])
        self.assertEqual(piano, [self.radice / "A" / "x.pdf"])

    def test_analisi_conta_una_volta(self):
        self.assertEqual(analisi.analizza(self.radice)["file"], 1)

    def test_cartella_con_solo_un_collegamento_non_e_vuota(self):
        (self.radice / "B").mkdir()
        giunzione(self.radice / "B" / "l", self.fuori)
        try:
            self.assertNotIn(self.radice / "B", pulizia.piano_cartelle_vuote(self.radice))
        finally:
            p = self.radice / "B" / "l"
            os.rmdir(p) if os.name == "nt" else os.unlink(p)


class Altri(unittest.TestCase):
    def setUp(self):
        self._t = tempfile.TemporaryDirectory()
        self.d = Path(self._t.name)

    def tearDown(self):
        self._t.cleanup()

    def test_per_nome_non_tiene_un_file_diverso(self):
        (self.d / "x.pdf").write_bytes(b"o" * 100_000)
        (self.d / "x (1).pdf").write_bytes(b"d" * 10_000)
        g = duplicati.per_nome(self.d, False, criterio="piu_piccolo")
        self.assertEqual(g[0].tieni, self.d / "x.pdf")
        self.assertIn(self.d / "x (1).pdf", g[0].diversi)

    def test_cartella_illeggibile_mai_uguale(self):
        for p in ("p1", "p2"):
            (self.d / p / "F").mkdir(parents=True)
            (self.d / p / "F" / "a.txt").write_text("a")
        with mock.patch.object(sicuro.os, "walk", side_effect=lambda r, topdown, onerror: (
                onerror(PermissionError(13, "negato", str(Path(r) / "segreto"))),
                iter([(str(r), [], ["a.txt"])]))[1]):
            self.assertEqual(duplicati.cartelle_doppie(self.d / "p1", self.d / "p2"), [])

    def test_data_impossibile(self):
        f = self.d / "vecchio.jpg"
        f.write_bytes(b"x")
        with mock.patch.object(sicuro, "data_modifica", return_value=None), \
                mock.patch.object(rinomina, "data_modifica", return_value=None):
            with self.assertRaises(ValueError):
                rinomina._mtime(f)
            with mock.patch.object(pulizia, "data_modifica", return_value=None):
                from datetime import date
                self.assertEqual(pulizia.piano_per_data(self.d, date(1900, 1, 1), date(2100, 1, 1)), [])

    def test_file_sparito_dopo_il_confronto(self):
        for n in ("a", "b"):
            (self.d / n).write_bytes(b"z" * 200_000)
        vero = duplicati._hash

        def e_poi_sparisce(p, *a, **k):
            h = vero(p, *a, **k)
            if p.name == "b" and not (a and a[0]):
                (self.d / "a").unlink()
            return h
        with mock.patch.object(duplicati, "_hash", e_poi_sparisce):
            g = duplicati.per_contenuto(self.d, False)
        self.assertEqual(g, [])                     # nessun crash, gruppo con un file solo non proposto


class Revisione3(unittest.TestCase):
    def setUp(self):
        self._t = tempfile.TemporaryDirectory()
        self.d = Path(self._t.name)

    def tearDown(self):
        self._t.cleanup()

    def test_diverso_mai_tenuto_anche_scelto_a_mano_no(self):
        (self.d / "x.pdf").write_bytes(b"o" * 50_000)
        (self.d / "x (1).pdf").write_bytes(b"d" * 2000)
        g = duplicati.per_nome(self.d, False, criterio="piu_piccolo")
        self.assertEqual(g[0].tieni.name, "x.pdf")
        g[0].tieni = self.d / "x (1).pdf"                      # come se la finestra lo permettesse
        with mock.patch.object(duplicati, "cestino") as via:
            duplicati.togli(g)
        self.assertEqual(via.call_count, 0)

    def test_nome_ricontrolla_il_contenuto(self):
        (self.d / "x.pdf").write_bytes(b"o" * 5000)
        (self.d / "x (1).pdf").write_bytes(b"o" * 5000)
        g = duplicati.per_nome(self.d, False)
        (self.d / "x (1).pdf").write_bytes(b"n" * 5000)          # stessa dimensione, contenuto nuovo
        with mock.patch.object(duplicati, "cestino") as via:
            fatti, errori = duplicati.togli(g)
        self.assertEqual((fatti, via.call_count, len(errori)), (0, 0, 1))

    def test_impostazioni_occupate_non_si_perdono(self):
        import tema
        (self.d / "impostazioni.json").write_text('{"tmdb": "k", "tema": "chiaro"}', encoding="utf-8")
        with mock.patch.object(Path, "read_text", side_effect=PermissionError("occupato")):
            with self.assertRaises(PermissionError):
                tema.salva_valore(self.d, "tema", "scuro")
        self.assertIn('"tmdb": "k"', (self.d / "impostazioni.json").read_text(encoding="utf-8"))
        (self.d / "impostazioni.json").write_text("{rotto", encoding="utf-8")
        tema.salva_valore(self.d, "tema", "scuro")
        self.assertTrue((self.d / "impostazioni.rotto").exists())


class Compressa(unittest.TestCase):
    def test_scelta_fra_originale_e_compressa(self):
        with tempfile.TemporaryDirectory() as t:
            d = Path(t)
            (d / "x.pdf").write_bytes(b"o" * 50_000)
            (d / "x_compressed.pdf").write_bytes(b"c" * 2000)
            g = duplicati.per_nome(d, False, criterio="piu_piccolo")             # predefinito: originale
            self.assertEqual(g[0].tieni.name, "x.pdf")
            self.assertEqual([p.name for p in g[0].da_togliere], ["x_compressed.pdf"])
            g = duplicati.per_nome(d, False, criterio="piu_grande", compressa="compressa")
            self.assertEqual(g[0].tieni.name, "x_compressed.pdf")
            with mock.patch.object(duplicati, "cestino") as via:
                self.assertEqual(duplicati.togli(g), (1, []))
            self.assertEqual(via.call_args[0][0].name, "x.pdf")


class Finestra(unittest.TestCase):
    def test_anteprima_vecchia_non_si_esegue(self):
        import importlib.machinery
        import importlib.util
        os.environ.setdefault("ORGANIZER_DATI", tempfile.mkdtemp())
        # caricatore esplicito: su Linux ".pyw" non e' riconosciuto come sorgente
        sorgente = str(Path(__file__).resolve().parent.parent / "organizer_file.pyw")
        spec = importlib.util.spec_from_loader("of", importlib.machinery.SourceFileLoader("of", sorgente))
        of = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(of)
        try:
            app = of.App()
        except Exception as e:                     # niente schermo
            self.skipTest(str(e))
        try:
            s = next(x for x in app.schede if isinstance(x, of.SchedaPulizia))
            s.svuota()
            s.aggiungi(Path("x"), ("x", "", ""))
            self.assertEqual(s.scelti(), [Path("x")])
            s.modo.set(s.MODI[2])
            with mock.patch.object(of.messagebox, "showinfo") as avviso:
                self.assertEqual(s.scelti(), [])
            avviso.assert_called_once()
            # opzione cambiata MENTRE il lavoro girava: conta quella del via
            s.modo.set(s.MODI[0])
            app.firme_al_via = {id(s): s._firma()}
            s.modo.set(s.MODI[1])
            s.svuota()
            s.aggiungi(Path("y"), ("y", "", ""))
            app.firme_al_via = None
            with mock.patch.object(of.messagebox, "showinfo") as avviso:
                self.assertEqual(s.scelti(), [])
        finally:
            app.destroy()


if __name__ == "__main__":
    unittest.main()
