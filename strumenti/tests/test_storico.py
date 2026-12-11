# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Storico: i file mandati al Cestino finiscono in un registro e si rimettono dove erano.
Cestino e dati di prova (ORGANIZER_CESTINO_PROVA / ORGANIZER_DATI)."""
import json
import os
import sys
import unittest
from unittest import mock
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from core import duplicati, pulizia, sicuro  # noqa: E402
from test_cli import esegui  # noqa: E402
from test_core import Base  # noqa: E402


def registri(t):
    return sorted((t / "_dati" / "registro").glob("*_cestino_*.json"))


class TestStorico(Base):
    def test_un_giro_un_registro(self):
        a, b = self.file("a.txt", "AA"), self.file("sotto/b.txt", "BBB")
        fatti, err = pulizia.al_cestino([a, b])
        self.assertEqual((fatti, err), (2, []))
        r = registri(self.t)
        self.assertEqual(len(r), 1)
        d = json.loads(r[0].read_text(encoding="utf-8"))
        self.assertEqual((d["tipo"], len(d["voci"]), d["annullato"]), ("cestino", 2, False))
        self.assertEqual({Path(v[0]).name for v in d["voci"]}, {"a.txt", "b.txt"})

    def test_annulla_rimette_tutto_dov_era(self):
        a, b = self.file("a.txt", "AA"), self.file("sotto/b.txt", "BBB")
        pulizia.al_cestino([a, b])
        n, prob = sicuro.annulla_registro(str(registri(self.t)[0]))
        self.assertEqual((n, prob), (2, []))
        self.assertEqual(a.read_text(), "AA")
        self.assertEqual(b.read_text(), "BBB")
        self.assertTrue(json.loads(registri(self.t)[0].read_text())["annullato"])

    def test_solo_alcuni_e_poi_il_resto(self):
        a, b = self.file("a.txt"), self.file("b.txt")
        pulizia.al_cestino([a, b])
        f = registri(self.t)[0]
        d = json.loads(f.read_text())
        n, prob = sicuro.annulla_cestino(f, d, [0])
        self.assertEqual(n, 1)
        self.assertTrue(a.exists() and not b.exists())
        d = json.loads(f.read_text())
        self.assertFalse(d["annullato"])
        self.assertEqual(len(d["voci"]), 1)
        n, prob = sicuro.annulla_registro(str(f))
        self.assertEqual(n, 1)
        self.assertTrue(b.exists())

    def test_non_sovrascrive_un_file_nuovo(self):
        a = self.file("a.txt", "vecchio")
        pulizia.al_cestino([a])
        a.write_text("nuovo", encoding="utf-8")                      # intanto e' stato ricreato
        n, prob = sicuro.annulla_registro(str(registri(self.t)[0]))
        self.assertEqual(n, 0)
        self.assertIn("posto occupato", prob[0])
        self.assertEqual(a.read_text(), "nuovo")
        self.assertFalse(json.loads(registri(self.t)[0].read_text())["annullato"])   # si puo' riprovare

    def test_cartella_ripristinata(self):
        (self.d / "cart" / "dentro").mkdir(parents=True)             # la Pulizia manda solo cartelle vuote
        pulizia.al_cestino([self.d / "cart"])
        self.assertFalse((self.d / "cart").exists())
        n, prob = sicuro.annulla_registro(str(registri(self.t)[0]))
        self.assertEqual((n, prob), (1, []))
        self.assertTrue((self.d / "cart" / "dentro").is_dir())

    def test_svuotato_dal_cestino_e_detto(self):
        a = self.file("a.txt")
        pulizia.al_cestino([a])
        for f in self.cestino.iterdir():
            f.unlink()                                               # il Cestino viene svuotato
        n, prob = sicuro.annulla_registro(str(registri(self.t)[0]))
        self.assertEqual(n, 0)
        self.assertIn("non è più nel Cestino", prob[0])

    def test_doppioni_in_un_giro_solo(self):
        self.file("a/x.txt", "stesso")
        self.file("b/y.txt", "stesso")
        self.file("b/z.txt", "stesso")
        g = duplicati.per_contenuto(self.d)
        duplicati.togli(g)
        self.assertEqual(len(registri(self.t)), 1)
        self.assertEqual(len(json.loads(registri(self.t)[0].read_text())["voci"]), 2)

    def test_sostituzione_in_posto_non_registrata(self):
        a = self.file("a.txt")
        with sicuro.giro_cestino("prova"):
            sicuro.cestino(a, ripristinabile=False)
        self.assertEqual(registri(self.t), [])

    def test_cestino_fuori_da_un_giro_non_scrive(self):
        sicuro.cestino(self.file("a.txt"))
        self.assertEqual(registri(self.t), [])

    @unittest.skipIf(os.name == "nt", "Cestino XDG: solo Linux (la prova vera su Windows e' a mano)")
    def test_linux_cestino_xdg_vero_in_cartella_di_prova(self):
        try:
            __import__("send2trash")
        except ImportError:
            self.skipTest("manca send2trash")
        os.environ.pop("ORGANIZER_CESTINO_PROVA")
        xdg = self.t / "xdg"
        os.environ["XDG_DATA_HOME"] = str(xdg)
        # send2trash legge XDG_DATA_HOME una volta sola, all'import: lo si rimanda alla cartella di prova
        import send2trash.plat_other as po
        radice = os.fsencode(str(xdg))
        with mock.patch.object(po, "XDG_DATA_HOME", radice), mock.patch.object(po, "HOMETRASH_B", os.path.join(radice, b"Trash")), mock.patch.object(po, "HOMETRASH", os.path.join(str(xdg), "Trash")):
            self._giro_xdg()

    def _giro_xdg(self):
        try:
            a = self.file("a.txt", "linux")
            pulizia.al_cestino([a])
            self.assertFalse(a.exists())
            n, prob = sicuro.annulla_registro(str(registri(self.t)[0]))
            self.assertEqual((n, prob), (1, []))
            self.assertEqual(a.read_text(), "linux")
        finally:
            os.environ.pop("XDG_DATA_HOME", None)

    def test_cli_storico_e_annulla_solo(self):
        a, b = self.file("a.txt"), self.file("b.txt")
        pulizia.al_cestino([a, b])
        codice, out, _ = esegui("--json", "storico")
        self.assertEqual(codice, 0)
        reg = json.loads(out)["registri"][0]
        self.assertEqual((reg["tipo"], reg["elementi"]), ("cestino", 2))
        codice, out, _ = esegui("annulla", reg["file"], "--solo", "1")
        self.assertEqual(codice, 0)
        self.assertEqual(a.exists() + b.exists(), 1)
        self.assertEqual(esegui("annulla", reg["file"], "--solo", "x")[0], 2)


if __name__ == "__main__":
    unittest.main()
