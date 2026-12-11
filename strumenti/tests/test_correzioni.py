# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Collaudi delle correzioni del debug 03/12/2026: un caso per ogni difetto trovato."""
import json
import sys
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
sys.path.insert(0, str(Path(__file__).resolve().parent))

from test_core import Base  # noqa: E402


class TestDuplicatiNome(Base):
    def test_anni_e_numeri_senza_originale_non_sono_copie(self):
        from core import duplicati
        self.file("Dune (1984).mkv", "a")
        self.file("Dune (2021).mkv", "a")
        self.file("Foto (1).jpg", "b")
        self.file("Foto (2).jpg", "b")
        self.assertEqual(duplicati.per_nome(self.d), [])

    def test_copia_diversa_non_spuntata(self):
        from core import duplicati
        self.file("x.pdf", "uguale")
        self.file("x (1).pdf", "uguale")
        self.file("x (2).pdf", "diverso!")
        self.file("x_compressed.pdf", "c")
        g = duplicati.per_nome(self.d)
        self.assertEqual(len(g), 1)
        self.assertEqual({p.name for p in g[0].diversi}, {"x (2).pdf"})

    def test_cartelle_stessi_nomi_e_pesi_contenuto_diverso(self):
        from core import duplicati
        self.file("p1/Album/1.mp3", "ab")
        self.file("p2/Album/1.mp3", "ba")
        self.assertEqual(duplicati.cartelle_doppie(self.d / "p1", self.d / "p2"), [])

    def test_ricontrollo_prima_del_cestino(self):
        from core import duplicati
        a = self.file("a.txt", "stesso")
        b = self.file("b.txt", "stesso")
        g = duplicati.per_contenuto(self.d)
        doppio = b if g[0].tieni == a else a
        doppio.write_text("cambia", encoding="utf-8")      # cambiato dopo l'anteprima
        n, err = duplicati.togli(g)
        self.assertEqual(n, 0)
        self.assertTrue(doppio.exists())
        self.assertIn("cambiato", err[0])

    def test_tieni_sparito_niente_cestino(self):
        from core import duplicati
        self.file("a.txt", "stesso")
        self.file("b.txt", "stesso")
        g = duplicati.per_contenuto(self.d)
        g[0].tieni.unlink()
        n, _ = duplicati.togli(g)
        self.assertEqual(n, 0)
        self.assertEqual(len(self.nomi()), 1)


class TestPuliziaPdf(Base):
    def test_cartella_non_piu_vuota_saltata(self):
        from core import pulizia
        (self.d / "v").mkdir()
        piano = pulizia.piano_cartelle_vuote(self.d)
        self.file("v/nuovo.txt")
        n, err = pulizia.al_cestino(piano)
        self.assertEqual(n, 0)
        self.assertTrue((self.d / "v/nuovo.txt").exists())
        self.assertIn("non è più vuota", err[0])

    def test_guardie_modo_sbagliato(self):
        from core import pdf_cbz
        f = self.file("a.pdf")
        with self.assertRaises(ValueError):
            pdf_cbz.crea_cbz(f)
        (self.d / "cartella").mkdir()
        with self.assertRaises(ValueError):
            pdf_cbz.comprimi_uno("gs", self.d / "cartella")
        with self.assertRaises(ValueError):
            pdf_cbz.comprimi_uno("gs", self.file("b.txt"))

    def test_pagine_pdf_rotto(self):
        from core import pdf_cbz
        self.assertIsNone(pdf_cbz.pagine(self.file("rotto.pdf", "non e' un pdf")))

    def test_compresso_rotto_non_tenuto(self):
        from core import pdf_cbz
        p = self.file("doc.pdf", "x" * 5000)
        finto = mock.Mock(side_effect=lambda cmd, **k: Path(cmd[-2].split("=", 1)[1]).write_bytes(b"rotto"))
        with mock.patch("core.pdf_cbz.subprocess.run", finto):
            esito, _, _ = pdf_cbz.comprimi_uno("gs", p, modo="sostituisci")
        self.assertIn("non valido", esito)
        self.assertEqual(p.read_text(encoding="utf-8"), "x" * 5000)
        self.assertEqual(self.nomi(), ["doc.pdf"])                  # niente temporanei rimasti

    def test_cbz_non_sovrascrive(self):
        from core import pdf_cbz
        self.file("Vol/1.jpg")
        self.file("Vol.cbz", "vecchio")
        _, dest = pdf_cbz.crea_cbz(self.d / "Vol")
        self.assertEqual(dest.name, "Vol (2).cbz")
        self.assertEqual((self.d / "Vol.cbz").read_text(encoding="utf-8"), "vecchio")


class TestAnnullaERipristino(Base):
    def _fai(self, mosse):
        from core import sicuro
        fatte = sicuro.sposta_a_due_fasi(mosse)
        return sicuro.scrivi_registro("prova", fatte)

    def test_annulla_scambio_e_catena(self):
        from core import sicuro
        a, b, c = self.file("a.txt", "A"), self.file("b.txt", "B"), self.d / "c.txt"
        reg = self._fai([(a, b), (b, a)])                          # scambio
        self.assertEqual(a.read_text(encoding="utf-8"), "B")
        n, prob = sicuro.annulla_registro(reg)
        self.assertEqual((n, prob), (2, []))
        self.assertEqual(a.read_text(encoding="utf-8"), "A")
        reg = self._fai([(b, c), (a, b)])                          # catena a->b->c
        n, prob = sicuro.annulla_registro(reg)
        self.assertEqual((n, prob), (2, []))
        self.assertEqual((a.read_text(encoding="utf-8"), b.read_text(encoding="utf-8")), ("A", "B"))
        self.assertTrue(json.loads(Path(reg).read_text(encoding="utf-8"))["annullato"])

    def test_annullamento_parziale_si_riprova(self):
        from core import sicuro
        a, b = self.file("a.txt", "A"), self.file("b.txt", "B")
        reg = self._fai([(a, self.d / "a2.txt"), (b, self.d / "b2.txt")])
        (self.d / "b2.txt").rename(self.d / "via.txt")             # uno sparito
        n, prob = sicuro.annulla_registro(reg)
        self.assertEqual(n, 1)
        d = json.loads(Path(reg).read_text(encoding="utf-8"))
        self.assertFalse(d["annullato"])
        self.assertEqual(len(d["mosse"]), 1)
        (self.d / "via.txt").rename(self.d / "b2.txt")             # torna: si riprova
        n, prob = sicuro.annulla_registro(reg)
        self.assertEqual((n, prob), (1, []))
        self.assertEqual(self.nomi(), ["a.txt", "b.txt"])

    def test_rinomina_esclusiva_mai_sopra(self):
        from core import sicuro
        a, b = self.file("a.txt", "A"), self.file("b.txt", "B")
        with self.assertRaises(FileExistsError):
            sicuro.rinomina_esclusiva(a, b)
        self.assertEqual(b.read_text(encoding="utf-8"), "B")
        self.assertEqual(sicuro.metti_senza_sovrascrivere(a, b).name, "b (2).txt")

    def test_errore_torna_tutto_com_era(self):
        from core import sicuro
        a, b, x = self.file("a.txt", "A"), self.file("b.txt", "B"), self.file("x.txt", "X")
        with self.assertRaises(FileExistsError):
            sicuro.sposta_a_due_fasi([(a, self.d / "a2.txt"), (b, x)])   # x occupato
        self.assertEqual(self.nomi(), ["a.txt", "b.txt", "x.txt"])

    def test_ripristino_fallito_lascia_registro_di_recupero(self):
        from core import sicuro
        a, b, x = self.file("a.txt", "A"), self.file("b.txt", "B"), self.file("x.txt", "X")
        vera = sicuro.rinomina_esclusiva

        def rotta(da, verso):                      # il ritorno di a.txt fallisce
            if Path(verso) == a and ".orgtmp_" in Path(da).name:
                raise PermissionError("bloccato")
            return vera(da, verso)
        with mock.patch.object(sicuro, "rinomina_esclusiva", rotta):
            with self.assertRaises(sicuro.RipristinoIncompleto):
                sicuro.sposta_a_due_fasi([(a, self.d / "a2.txt"), (b, x)])
        self.assertFalse(a.exists())
        reg = [r for r in sicuro.elenco_registri() if r["tipo"] == "recupero"]
        self.assertEqual(len(reg), 1)
        n, prob = sicuro.annulla_registro(reg[0]["file"])
        self.assertEqual((n, prob), (1, []))
        self.assertEqual(self.nomi(), ["a.txt", "b.txt", "x.txt"])


if __name__ == "__main__":
    unittest.main()
