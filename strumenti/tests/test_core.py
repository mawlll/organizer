# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Collaudi del nucleo. Tutto in cartelle temporanee; il "cestino" e' una cartella di prova
(ORGANIZER_CESTINO_PROVA), il registro pure (ORGANIZER_DATI): niente tocca file veri.
Avvio: python -m unittest discover -s tests -v
"""
import os
import sys
import tempfile
import unittest
import zipfile
from datetime import date, timedelta
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))


class Base(unittest.TestCase):
    def setUp(self):
        self._tmp = tempfile.TemporaryDirectory()
        self.t = Path(self._tmp.name)
        self.cestino = self.t / "_cestino"
        os.environ["ORGANIZER_CESTINO_PROVA"] = str(self.cestino)
        os.environ["ORGANIZER_DATI"] = str(self.t / "_dati")
        self.d = self.t / "lavoro"
        self.d.mkdir()

    def tearDown(self):
        self._tmp.cleanup()

    def file(self, rel, testo="x"):
        p = self.d / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_text(testo, encoding="utf-8")
        return p

    def nomi(self, cartella=None):
        return sorted(p.name for p in (cartella or self.d).iterdir() if p.is_file())


class TestSicuro(Base):
    def test_cestino_mai_definitivo(self):
        from core.sicuro import cestino
        p = self.file("a.txt")
        cestino(p)
        self.assertFalse(p.exists())
        self.assertTrue((self.cestino / "a.txt").exists())

    def test_nome_libero(self):
        from core.sicuro import nome_libero
        self.file("a.pdf")
        occ = set()
        self.assertEqual(nome_libero(self.d / "a.pdf", occ).name, "a (2).pdf")
        self.assertEqual(nome_libero(self.d / "a.pdf", occ).name, "a (3).pdf")

    def test_problema_nome(self):
        from core.sicuro import problema_nome
        self.assertIsNone(problema_nome("ok.txt"))
        for cattivo in ("a?b", "CON.txt", "fine.", "", "a:b"):
            self.assertIsNotNone(problema_nome(cattivo), cattivo)


class TestRinomina(Base):
    def rin(self, **kw):
        from core import rinomina
        r = rinomina.Regole(**kw)
        voci = rinomina.anteprima(rinomina.elenca(self.d), r)
        return rinomina, voci

    def test_base_e_annulla(self):
        from core import sicuro
        for n in ("Foto_uno.JPG", "Foto_due.JPG"):
            self.file(n)
        rinomina, voci = self.rin(trova="foto_", sostituisci="", caso="iniziali", estensione="minuscola")
        self.assertEqual(sorted(v.nuovo for v in voci), ["Due.jpg", "Uno.jpg"])
        n, reg = rinomina.esegui(voci)
        self.assertEqual(n, 2)
        self.assertEqual(self.nomi(), ["Due.jpg", "Uno.jpg"])
        fatti, prob = sicuro.annulla_registro(reg)
        self.assertEqual((fatti, prob), (2, []))
        self.assertEqual(self.nomi(), ["Foto_due.JPG", "Foto_uno.JPG"])

    def test_scambio_e_solo_maiuscole(self):
        self.file("a.txt", "A")
        self.file("b.txt", "B")
        rinomina, voci = self.rin(trova="^(a|b)$", sostituisci="", regex=True)  # svuota: errore
        self.assertTrue(all(v.problema for v in voci if v.cambia))
        # scambio a<->b fatto a mano sul piano
        from core.rinomina import Voce, esegui
        voci = [Voce(self.d / "a.txt", "b.txt"), Voce(self.d / "b.txt", "a.txt")]
        esegui(voci)
        self.assertEqual((self.d / "a.txt").read_text(), "B")
        self.assertEqual((self.d / "b.txt").read_text(), "A")
        _, voci = self.rin(caso="maiuscole")
        esegui(voci)
        self.assertEqual(self.nomi(), ["A.txt", "B.txt"])

    def test_numerazione_regex_e_conflitti(self):
        for n in ("c.txt", "a.txt", "b.txt"):
            self.file(n)
        _, voci = self.rin(modello="Cap", numera="suffisso", numera_cifre=2)
        self.assertEqual([v.nuovo for v in voci], ["Cap 01.txt", "Cap 02.txt", "Cap 03.txt"])
        _, voci = self.rin(modello="uguale")
        self.assertTrue(all(v.problema for v in voci))
        self.file("x.txt")
        _, voci = self.rin(trova=r"^([a-c])$", sostituisci=r"x", regex=True)
        self.assertTrue(all("x" == v.nuovo[0] and v.problema for v in voci if v.cambia))
        _, voci = self.rin(trova=r"^(\w)$", sostituisci=r"\1_\1", regex=True)
        self.assertIn("a_a.txt", [v.nuovo for v in voci])

    def test_modello_epub_e_campo_mancante(self):
        p = self.d / "libro.epub"
        with zipfile.ZipFile(p, "w") as z:
            z.writestr("META-INF/container.xml", '<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container">'
                       '<rootfiles><rootfile full-path="c.opf"/></rootfiles></container>')
            z.writestr("c.opf", '<package xmlns="http://www.idpf.org/2007/opf" xmlns:dc="http://purl.org/dc/elements/1.1/">'
                       '<metadata><dc:title>Il Titolo</dc:title><dc:creator>Un Autore</dc:creator></metadata></package>')
        self.file("altro.txt")
        _, voci = self.rin(modello="{autore} - {titolo}")
        per = {v.vecchio.name: v for v in voci}
        self.assertEqual(per["libro.epub"].nuovo, "Un Autore - Il Titolo.epub")
        self.assertIn("manca", per["altro.txt"].problema)

    def test_data_modifica(self):
        p = self.file("x.txt")
        os.utime(p, (946684800, 946684800))  # 2000-01-01
        _, voci = self.rin(modello="{mdata:%Y} {nome}")
        self.assertEqual(voci[0].nuovo, "2000 x.txt")


class TestDuplicati(Base):
    def test_contenuto(self):
        from core import duplicati
        self.file("a.txt", "uguale")
        self.file("sub/b.txt", "uguale")
        self.file("c.txt", "diverso")
        g = duplicati.per_contenuto(self.d)
        self.assertEqual(len(g), 1)
        self.assertEqual(len(g[0].elementi), 2)
        tieni = g[0].tieni
        n, err = duplicati.togli(g)
        self.assertEqual((n, err), (1, []))
        self.assertTrue(tieni.exists())

    def test_stessa_dimensione_contenuto_diverso_non_doppione(self):
        from core import duplicati
        self.file("a.txt", "AAAA")
        self.file("b.txt", "BBBB")
        self.assertEqual(duplicati.per_contenuto(self.d), [])

    def test_nome_e_esclusi(self):
        from core import duplicati
        self.file("libro.pdf", "123456")
        self.file("libro (1).pdf", "123456")    # copia identica: un file diverso non si toglie mai
        self.file("libro_compressed.pdf", "12")
        g = duplicati.per_nome(self.d, criterio="piu_piccolo", compressa="compressa")
        self.assertEqual(g[0].tieni.name, "libro_compressed.pdf")
        n, _ = duplicati.togli(g, esclusi={self.d / "libro.pdf"})
        self.assertEqual(n, 1)
        self.assertEqual(self.nomi(), ["libro.pdf", "libro_compressed.pdf"])

    def test_cartelle(self):
        from core import duplicati
        self.file("p1/Album/1.mp3", "aa")
        self.file("p2/Album/1.mp3", "aa")
        self.file("p1/Altro/1.mp3", "aa")
        self.file("p2/Altro/1.mp3", "aaaa")
        g = duplicati.cartelle_doppie(self.d / "p1", self.d / "p2")
        self.assertEqual([x.chiave for x in g], ["Album"])
        duplicati.togli(g)
        self.assertTrue((self.d / "p1/Album").exists())
        self.assertFalse((self.d / "p2/Album").exists())


class TestSposta(Base):
    def test_raccogli_senza_sovrascrivere_e_annulla(self):
        from core import sicuro, sposta
        self.file("x/a.pdf", "1")
        self.file("y/a.pdf", "2")
        self.file("y/b.txt")
        dest = self.d / "PDF"
        piano = sposta.piano_raccogli(self.d, dest, ["pdf"])
        self.assertEqual(sorted(a.name for _, a in piano), ["a (2).pdf", "a.pdf"])
        n, err, reg = sposta.esegui(piano, togli_vuote_da=self.d)
        self.assertEqual((n, err), (2, []))
        self.assertFalse((self.d / "x").exists())
        self.assertTrue((self.d / "y/b.txt").exists())
        sicuro.annulla_registro(reg)
        self.assertEqual((self.d / "x/a.pdf").read_text(), "1")
        self.assertEqual((self.d / "y/a.pdf").read_text(), "2")

    def test_az_e_destinazione_dentro_sorgente(self):
        from core import sposta
        for n in ("alfa.txt", "Èlite.txt", "1uno.txt", "_x.txt"):
            self.file(n)
        piano = sposta.piano_smista_az(self.d, self.d)
        dest = {da.name: a.parent.name for da, a in piano}
        self.assertEqual(dest, {"alfa.txt": "A", "Èlite.txt": "E", "1uno.txt": "#", "_x.txt": "#"})
        sposta.esegui(piano)
        self.assertEqual(sposta.piano_smista_az(self.d, self.d, sottocartelle=True), [])

    def test_copia(self):
        from core import sposta
        self.file("a.epub")
        n, _, reg = sposta.esegui(sposta.piano_smista_estensione(self.d, self.t / "out"), copia=True)
        self.assertEqual((n, reg), (1, None))
        self.assertTrue((self.d / "a.epub").exists() and (self.t / "out/EPUB/a.epub").exists())


class TestPulizia(Base):
    def test_tieni_solo(self):
        from core import pulizia
        self.file("a.pdf"), self.file("b.EPUB"), self.file("c.txt"), self.file("s/d.jpg")
        lista = pulizia.piano_tieni_solo(self.d, ["pdf", ".epub"])
        self.assertEqual(sorted(p.name for p in lista), ["c.txt", "d.jpg"])
        pulizia.al_cestino(lista)
        self.assertEqual(self.nomi(), ["a.pdf", "b.EPUB"])
        with self.assertRaises(ValueError):
            pulizia.piano_tieni_solo(self.d, [])

    def test_per_data_e_vuote(self):
        from core import pulizia
        vecchio = self.file("v.pdf")
        os.utime(vecchio, (946684800, 946684800))
        self.file("n.pdf")
        (self.d / "vuota/dentro").mkdir(parents=True)
        lista = pulizia.piano_per_data(self.d, date(2000, 1, 1), date(2000, 1, 31), ["pdf"])
        self.assertEqual([p.name for p in lista], ["v.pdf"])
        oggi = date.today()
        self.assertEqual(len(pulizia.piano_per_data(self.d, oggi - timedelta(days=1), oggi + timedelta(days=1))), 1)
        self.assertEqual([p.name for p in pulizia.piano_cartelle_vuote(self.d)], ["vuota"])


class TestCbzAnalisi(Base):
    def test_cbz(self):
        from core import pdf_cbz
        self.file("Vol1/01.jpg", "a")
        self.file("Vol1/02.jpg", "b")
        (self.d / "Vuota").mkdir()
        lista = pdf_cbz.piano_cbz(self.d)
        self.assertEqual([p.name for p in lista], ["Vol1"])
        esito, dest = pdf_cbz.crea_cbz(lista[0], cestina_cartella=True)
        self.assertEqual(dest.name, "Vol1.cbz")
        with zipfile.ZipFile(dest) as z:
            self.assertEqual(z.namelist(), ["01.jpg", "02.jpg"])
        self.assertFalse((self.d / "Vol1").exists())

    def test_analisi(self):
        from core import analisi
        self.file("a.pdf", "12345")
        self.file("b.pdf", "1")
        r = analisi.analizza(self.d)
        self.assertEqual((r["file"], r["byte"]), (2, 6))
        self.assertEqual(r["estensioni"][0][:2], (".pdf", 2))
        analisi.esporta_csv(r, self.t / "r.csv")
        self.assertTrue((self.t / "r.csv").stat().st_size > 0)


if __name__ == "__main__":
    unittest.main()
