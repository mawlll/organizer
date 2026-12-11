# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Integrità (file rotti o troncati) ed ebook in formati diversi. Cestino e registro di prova."""
import io
import json
import struct
import sys
import unittest
import zipfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from core import cli, duplicati, ebook, integrita  # noqa: E402
from test_cli import esegui  # noqa: E402
from test_core import Base  # noqa: E402


def pdf_bytes():
    from pypdf import PdfWriter
    w = PdfWriter()
    w.add_blank_page(100, 100)
    b = io.BytesIO()
    w.write(b)
    return b.getvalue()


def epub_bytes(extra=b""):
    b = io.BytesIO()
    with zipfile.ZipFile(b, "w") as z:
        z.writestr("mimetype", "application/epub+zip", compress_type=zipfile.ZIP_STORED)
        z.writestr("META-INF/container.xml", "<container/>")
        z.writestr("testo.xhtml", "ciao" * 50 + extra.decode())
    return b.getvalue()


def cbz_bytes(con_immagini=True):
    b = io.BytesIO()
    with zipfile.ZipFile(b, "w") as z:
        z.writestr("001.jpg" if con_immagini else "nota.txt", b"x" * 40)
    return b.getvalue()


def mobi_bytes(troncato=False):
    testa = bytearray(78)
    testa[:5] = b"Libro"
    testa[60:68] = b"BOOKMOBI"
    testa[76:78] = struct.pack(">H", 2)
    tab = struct.pack(">I", 100) + b"\0\0\0\0" + struct.pack(">I", 150) + b"\0\0\0\0"
    dati = bytes(testa) + tab + b"\0\0" + b"a" * 50 + b"b" * 50      # 78 + 16 + 2 + 100 = 196
    return dati[:120] if troncato else dati


def jpeg_bytes():
    from PIL import Image
    b = io.BytesIO()
    Image.new("RGB", (64, 64), (200, 30, 30)).save(b, "JPEG")
    return b.getvalue()


def esegui_senza_stderr(*argv):
    import contextlib
    out = io.StringIO()
    with contextlib.redirect_stdout(out):
        return cli.main(list(argv))


class TestIntegrita(Base):
    def scrivi(self, rel, dati):
        p = self.d / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_bytes(dati)
        return p

    def test_file_buoni(self):
        for rel, dati in (("a.pdf", pdf_bytes()), ("a.epub", epub_bytes()), ("a.cbz", cbz_bytes()),
                          ("a.mobi", mobi_bytes()), ("a.jpg", jpeg_bytes())):
            self.assertIsNone(integrita.controlla(self.scrivi(rel, dati)), rel)
            self.assertIsNone(integrita.controlla(self.d / rel, a_fondo=True), rel)

    def test_file_rotti(self):
        casi = {"v.pdf": b"", "t.pdf": pdf_bytes()[:200], "no.pdf": b"niente " * 100,
                "t.epub": epub_bytes()[:150], "t.cbz": cbz_bytes()[:30], "senza.cbz": cbz_bytes(False),
                "t.mobi": mobi_bytes(True), "no.mobi": b"x" * 200, "t.jpg": jpeg_bytes()[:-30]}
        for rel, dati in casi.items():
            self.assertTrue(integrita.controlla(self.scrivi(rel, dati)), rel)

    def test_pdf_veloce_non_usa_pypdf_se_l_indice_e_buono(self):
        import re
        from unittest import mock
        buono = pdf_bytes()
        rotto = re.sub(rb"startxref\s+\d+", b"startxref\n99", buono)   # indirizzo nel vuoto
        self.assertNotEqual(rotto, buono)
        pr = self.scrivi("r.pdf", rotto)
        pb = self.scrivi("b.pdf", buono)
        with mock.patch("pypdf.PdfReader", side_effect=AssertionError("letto tutto")) as m:
            self.assertIsNone(integrita.controlla(pb))
            self.assertEqual(m.call_count, 0)                           # buono: solo testa e coda
            self.assertIn("indice", integrita.controlla(pr))           # sospetto: confermato, pypdf fallisce
            self.assertEqual(m.call_count, 1)

    def test_pdf_con_dati_dopo_la_fine_ma_leggibile_non_e_rotto(self):
        """Molti PDF veri hanno byte dopo l'ultimo %%EOF: se pypdf li apre non sono rotti."""
        p = self.scrivi("junk.pdf", pdf_bytes() + b"\0" * 5000)
        self.assertIsNone(integrita.controlla(p))

    def test_casi_della_revisione_non_sono_rotti(self):
        """Dati dopo la fine, formati non nostri, zip vuoto, eccezioni strane: mai «rotto»."""
        self.assertIsNone(integrita.controlla(self.scrivi("moto.jpg", jpeg_bytes() + b"MOTIONPHOTO" * 20)))
        self.assertIsNone(integrita.controlla(self.scrivi("app.prc", b"x" * 200)))
        b = io.BytesIO()
        zipfile.ZipFile(b, "w").close()
        self.assertIsNone(integrita.controlla(self.scrivi("vuoto.zip", b.getvalue())))
        self.assertTrue(integrita.controlla(self.scrivi("vuoto.cbz", b.getvalue())))
        self.assertTrue(integrita.controlla(self.scrivi("t2.jpg", jpeg_bytes()[:-30])))

    def test_cli_senza_stderr(self):
        from unittest import mock
        self.scrivi("a.pdf", pdf_bytes())
        with mock.patch.object(sys, "stderr", None):
            self.assertEqual(esegui_senza_stderr("integrita", str(self.d)), 0)

    def test_sconosciuto_e_cifrato_non_sono_rotti(self):
        self.assertIsNone(integrita.controlla(self.scrivi("a.txt", b"qualunque")))
        self.assertIsNone(integrita.controlla(self.scrivi("kfx.azw", b"CONT" + b"\0" * 100)))

    def test_a_fondo_trova_dati_rovinati(self):
        dati = bytearray(epub_bytes(b"x" * 400))
        z = zipfile.ZipFile(io.BytesIO(bytes(dati)))
        info = z.getinfo("testo.xhtml")
        pos = info.header_offset + 30 + len(info.filename) + 2      # primo byte dei dati compressi
        dati[pos + 3] ^= 0xFF
        p = self.scrivi("r.epub", bytes(dati))
        self.assertIsNone(integrita.controlla(p))                   # veloce: l'indice e' a posto
        self.assertTrue(integrita.controlla(p, a_fondo=True))

    def test_cartella_solo_rotti_e_ordinati(self):
        self.scrivi("ok.pdf", pdf_bytes())
        self.scrivi("z/b.epub", epub_bytes()[:100])
        self.scrivi("a.cbz", cbz_bytes()[:20])
        self.scrivi("nota.txt", b"x")
        r = integrita.controlla_tutti(self.d)
        self.assertEqual([p.name for p, _ in r], ["a.cbz", "b.epub"])
        r = integrita.controlla_tutti(self.d, estensioni=["epub"])
        self.assertEqual([p.name for p, _ in r], ["b.epub"])
        r = integrita.controlla_tutti(self.d, sottocartelle=False)
        self.assertEqual([p.name for p, _ in r], ["a.cbz"])

    def test_cli_integrita(self):
        buono = self.scrivi("ok.pdf", pdf_bytes())
        rotto = self.scrivi("rotto.pdf", pdf_bytes()[:100])
        codice, out, _ = esegui("--json", "integrita", str(self.d))
        self.assertEqual(codice, 0)
        self.assertEqual([Path(x["percorso"]).name for x in json.loads(out)["rotti"]], ["rotto.pdf"])
        self.assertTrue(rotto.exists())                              # anteprima
        esegui("integrita", str(self.d), "--applica")
        self.assertFalse(rotto.exists())
        self.assertTrue(buono.exists())


class TestEbook(Base):
    def scrivi(self, rel, dati):
        p = self.d / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        p.write_bytes(dati)
        return p

    def test_titolo_normalizzato(self):
        t = ebook.titolo
        self.assertEqual(t(Path("Dune (1).epub")), t(Path("DUNE.mobi")))
        self.assertEqual(t(Path("Dune_compressed.pdf")), "dune")
        self.assertEqual(t(Path("Città, di: vetro!.epub")), t(Path("citta di vetro.azw")))
        self.assertNotEqual(t(Path("Dune (1984).epub")), t(Path("Dune.epub")))   # un anno non e' una copia

    def test_tiene_il_formato_preferito(self):
        e = self.scrivi("L/Dune.epub", epub_bytes())
        m = self.scrivi("L/Dune.mobi", mobi_bytes())
        a = self.scrivi("L/Dune (1).azw", mobi_bytes())
        self.scrivi("L/Altro.epub", epub_bytes())                     # un solo formato: non e' un gruppo
        g = ebook.per_titolo(self.d)
        self.assertEqual(len(g), 1)
        self.assertEqual(g[0].tieni, e)
        self.assertEqual(set(g[0].da_togliere), {m, a})
        n, err = duplicati.togli(g)
        self.assertEqual((n, err), (2, []))
        self.assertTrue(e.exists() and not m.exists() and not a.exists())

    def test_ordine_scelto_dall_utente(self):
        self.scrivi("Dune.epub", epub_bytes())
        m = self.scrivi("Dune.mobi", mobi_bytes())
        g = ebook.per_titolo(self.d, formati=["mobi", "epub"])
        self.assertEqual(g[0].tieni, m)
        with self.assertRaises(ValueError):
            ebook.per_titolo(self.d, formati=[""])

    def test_mai_tenere_un_file_rotto(self):
        e = self.scrivi("Dune.epub", epub_bytes()[:100])               # preferito ma troncato
        m = self.scrivi("Dune.mobi", mobi_bytes())
        g = ebook.per_titolo(self.d)[0]
        self.assertEqual(g.tieni, m)
        self.assertIn(e, g.da_togliere)
        self.assertIn("rotto", g.note[e])

    def test_nessun_file_integro_nessun_gruppo(self):
        self.scrivi("Dune.epub", epub_bytes()[:100])
        self.scrivi("Dune.mobi", mobi_bytes(True))
        self.assertEqual(ebook.per_titolo(self.d), [])

    def test_stesso_formato_del_tenuto_non_si_tocca(self):
        a = self.scrivi("Dune.epub", epub_bytes())
        b = self.scrivi("Dune (1).epub", epub_bytes(b"altro testo"))   # altra edizione dello stesso formato
        m = self.scrivi("Dune.mobi", mobi_bytes())
        g = ebook.per_titolo(self.d)[0]
        self.assertEqual(g.diversi, {a, b} - {g.tieni})
        esclusi = set(g.diversi)
        n, err = duplicati.togli([g], esclusi)
        self.assertEqual(n, 1)
        self.assertTrue(a.exists() and b.exists())
        self.assertFalse(m.exists())

    def test_cartelle_diverse_solo_se_richiesto(self):
        self.scrivi("A/Dune.epub", epub_bytes())
        self.scrivi("B/Dune.mobi", mobi_bytes())
        self.assertEqual(ebook.per_titolo(self.d), [])
        self.assertEqual(len(ebook.per_titolo(self.d, stessa_cartella=False)), 1)

    def test_ricontrollo_prima_del_cestino(self):
        e = self.scrivi("Dune.epub", epub_bytes())
        m = self.scrivi("Dune.mobi", mobi_bytes())
        g = ebook.per_titolo(self.d)
        e.write_bytes(epub_bytes()[:50])                              # il tenuto si rovina dopo l'anteprima
        n, err = duplicati.togli(g)
        self.assertEqual(n, 0)
        self.assertIn("non è più integro", err[0])
        self.assertTrue(m.exists())

    def test_cli_ebook(self):
        e = self.scrivi("Dune.epub", epub_bytes())
        m = self.scrivi("Dune.mobi", mobi_bytes())
        codice, out, _ = esegui("duplicati", "ebook", str(self.d))
        self.assertEqual(codice, 0)
        self.assertIn("tieni", out)
        self.assertTrue(m.exists())
        esegui("duplicati", "ebook", str(self.d), "--applica")
        self.assertTrue(e.exists())
        self.assertFalse(m.exists())


if __name__ == "__main__":
    unittest.main()
