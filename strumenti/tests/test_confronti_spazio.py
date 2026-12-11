# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Doppioni fra due cartelle, cartelle quasi uguali, rapporto spazio. Cestino e dati di prova."""
import json
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from core import confronto, duplicati, spazio  # noqa: E402
from test_cli import esegui  # noqa: E402
from test_core import Base  # noqa: E402


class TestFraCartelle(Base):
    def due(self):
        self.file("A/x.txt", "stesso")
        self.file("A/x2.txt", "stesso")                    # doppione dentro A: non si tocca
        self.file("A/solo.txt", "soloA")
        b1 = self.file("B/y.txt", "stesso")
        b2 = self.file("B/sub/z.txt", "stesso")
        self.file("B/diverso.txt", "altro!")
        self.file("B/stesso_peso.txt", "STESSO")           # stessa dimensione, contenuto diverso
        return self.d / "A", self.d / "B", b1, b2

    def test_propone_solo_la_seconda(self):
        a, b, b1, b2 = self.due()
        g = duplicati.fra_cartelle(a, b)
        self.assertEqual(len(g), 1)
        self.assertEqual(g[0].tieni.parent, a)
        self.assertEqual(set(g[0].da_togliere), {b1, b2})
        n, err = duplicati.togli(g)
        self.assertEqual((n, err), (2, []))
        self.assertEqual(len(list(a.iterdir())), 3)         # A intatta
        self.assertFalse(b1.exists() or b2.exists())
        self.assertTrue((b / "diverso.txt").exists() and (b / "stesso_peso.txt").exists())

    def test_file_grandi_letti_per_intero(self):
        grande = "x" * (duplicati.INIZIO + 10)
        self.file("A/g.bin", grande)
        self.file("B/g.bin", grande)
        self.file("B/h.bin", grande[:-1] + "y")           # stesso inizio e dimensione, fine diversa
        g = duplicati.fra_cartelle(self.d / "A", self.d / "B")
        self.assertEqual([p.name for p in g[0].da_togliere], ["g.bin"])

    def test_cartelle_annidate_o_uguali_rifiutate(self):
        self.file("A/x.txt")
        with self.assertRaises(ValueError):
            duplicati.fra_cartelle(self.d / "A", self.d / "A")
        with self.assertRaises(ValueError):
            duplicati.fra_cartelle(self.d, self.d / "A")

    def test_ricontrollo_se_cambia_dopo_l_anteprima(self):
        a, b, b1, b2 = self.due()
        g = duplicati.fra_cartelle(a, b)
        b1.write_text("modificato!", encoding="utf-8")
        n, err = duplicati.togli(g)
        self.assertEqual(n, 1)
        self.assertEqual(len(err), 1)
        self.assertTrue(b1.exists())

    def test_cli(self):
        a, b, b1, b2 = self.due()
        codice, out, _ = esegui("duplicati", "confronto", str(a), str(b))
        self.assertEqual(codice, 0)
        self.assertTrue(b1.exists())
        esegui("duplicati", "confronto", str(a), str(b), "--applica")
        self.assertFalse(b1.exists())
        self.assertTrue((a / "x.txt").exists())


class TestConfronto(Base):
    def test_confronto_per_percorso(self):
        self.file("A/uguale.txt", "1")
        self.file("B/uguale.txt", "1")
        self.file("A/solo_a.txt", "a")
        self.file("B/solo_b.txt", "b")
        self.file("A/d/x.txt", "aaa")
        self.file("B/d/X.txt", "bbb")                      # maiuscole: stesso percorso
        r = confronto.confronta(self.d / "A", self.d / "B")
        self.assertEqual(r["uguali"], 1)
        if confronto._confonde(self.d / "A"):               # Windows, o un disco che confonde le maiuscole
            self.assertEqual([x[0] for x in r["solo_a"]], ["solo_a.txt"])
            self.assertEqual([x[0] for x in r["solo_b"]], ["solo_b.txt"])
            self.assertEqual([x[0] for x in r["diversi"]], ["d/x.txt"])
            self.assertEqual(r["percentuale"], 25.0)
        else:                                               # Linux: x.txt e X.txt sono due file
            self.assertEqual([x[0] for x in r["solo_a"]], ["d/x.txt", "solo_a.txt"])
            self.assertEqual([x[0] for x in r["solo_b"]], ["d/X.txt", "solo_b.txt"])
            self.assertEqual(r["diversi"], [])
            self.assertEqual(r["percentuale"], 20.0)

    def test_copia_mancanti_senza_sovrascrivere(self):
        self.file("A/n/uno.txt", "A1")
        self.file("A/due.txt", "A2")
        self.file("B/due.txt", "B2")                       # gia' presente e diverso
        r = confronto.confronta(self.d / "A", self.d / "B")
        piano = confronto.piano_copia(r["solo_a"], self.d / "B")
        self.assertEqual([d.relative_to(self.d / "B").as_posix() for _, d in piano], ["n/uno.txt"])
        codice, out, _ = esegui("confronta", str(self.d / "A"), str(self.d / "B"), "--copia-in-b", "--applica")
        self.assertEqual(codice, 0)
        self.assertEqual((self.d / "B" / "n" / "uno.txt").read_text(), "A1")
        self.assertEqual((self.d / "B" / "due.txt").read_text(), "B2")         # intatto
        self.assertTrue((self.d / "A" / "n" / "uno.txt").exists())             # copia, non sposta

    def test_cli_anteprima_non_copia(self):
        self.file("A/uno.txt")
        (self.d / "B").mkdir()
        esegui("confronta", str(self.d / "A"), str(self.d / "B"), "--copia-in-b")
        self.assertFalse((self.d / "B" / "uno.txt").exists())


class TestSpazio(Base):
    def test_pesi_per_cartella_e_grandi(self):
        self.file("a/1.bin", "x" * 1000)
        self.file("a/s/2.bin", "x" * 500)
        self.file("b/3.bin", "x" * 100)
        self.file("radice.txt", "x" * 10)
        r = spazio.cartelle(self.d)
        self.assertEqual([(n, b, q) for n, b, q in r["voci"]],
                         [("a", 1500, 2), ("b", 100, 1), ("(file qui)", 10, 1)])
        self.assertEqual(r["byte"], 1610)
        self.assertEqual(r["grandi"][0][0], 1000)

    def test_treemap_riempie_senza_sovrapporre(self):
        pesi = [500, 300, 120, 60, 20]
        r = spazio.treemap(pesi, 400, 200)
        self.assertEqual(sorted(i for *_, i in r), [0, 1, 2, 3, 4])
        self.assertAlmostEqual(sum(w * h for _, _, w, h, _ in r), 400 * 200, places=3)
        for x, y, w, h, _ in r:
            self.assertTrue(x >= -1e-9 and y >= -1e-9 and x + w <= 400 + 1e-6 and y + h <= 200 + 1e-6)
        for i, (x1, y1, w1, h1, _) in enumerate(r):
            for x2, y2, w2, h2, _ in r[i + 1:]:
                self.assertFalse(x1 + 1e-6 < x2 + w2 and x2 + 1e-6 < x1 + w1 and
                                 y1 + 1e-6 < y2 + h2 and y2 + 1e-6 < y1 + h1)
        self.assertEqual(spazio.treemap([], 10, 10), [])

    def test_cli_spazio_json(self):
        self.file("a/1.bin", "x" * 50)
        codice, out, _ = esegui("--json", "spazio", str(self.d))
        self.assertEqual(codice, 0)
        self.assertEqual(json.loads(out)["cartelle"][0]["nome"], "a")


if __name__ == "__main__":
    unittest.main()
