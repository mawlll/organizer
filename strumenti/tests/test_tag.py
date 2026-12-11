# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Collaudi dei tag audio: file mp3 e flac minimi costruiti qui, niente rete."""
import json
import struct
import sys
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
sys.path.insert(0, str(Path(__file__).resolve().parent))

from test_core import Base  # noqa: E402


def mp3_finto(p: Path):
    p.write_bytes((b"\xff\xfb\x90\x00" + b"\x00" * 413) * 12)         # 12 frame da 128 kbps, 44,1 kHz


def flac_finto(p: Path):
    streaminfo = (struct.pack(">HH", 4096, 4096) + b"\x00\x00\x00" + b"\x00\x00\x00"
                  + ((44100 << 44) | (1 << 41) | (15 << 36) | 44100).to_bytes(8, "big") + b"\x00" * 16)
    p.write_bytes(b"fLaC" + bytes([0x80, 0, 0, 34]) + streaminfo)


class TestTag(Base):
    def audio(self, nome="a.mp3"):
        p = self.d / nome
        (flac_finto if nome.endswith(".flac") else mp3_finto)(p)
        return p

    def test_scrive_legge_e_annulla_mp3_e_flac(self):
        from core import sicuro, tag
        for nome in ("a.mp3", "b.flac"):
            p = self.audio(nome)
            piano, prob = tag.piano_campi([p], {"title": "Canzone", "artist": "Io", "tracknumber": "03",
                                                 "date": "2021-05-03", "comment": "ciao"})
            self.assertEqual(prob, [])
            n, err, reg = tag.applica(piano)
            self.assertEqual((n, err), (1, []), nome)
            t = tag.leggi(p)
            self.assertEqual((t["title"], t["artist"], t["tracknumber"], t["date"], t["comment"]),
                             ("Canzone", "Io", "3", "2021-05-03", "ciao"), nome)
            self.assertEqual(tag.leggi(p)["album"], "")
            n, prob = sicuro.annulla_registro(str(reg))
            self.assertEqual((n, prob), (1, []), nome)
            self.assertEqual(tag.leggi(p)["title"], "", nome)
            self.assertTrue(json.loads(Path(reg).read_text(encoding="utf-8"))["annullato"])

    def test_cancella_con_vuoto_e_non_tocca_il_resto(self):
        from core import tag
        p = self.audio()
        tag.applica(tag.piano_campi([p], {"title": "T", "album": "A"})[0])
        piano, _ = tag.piano_campi([p], {"album": tag.VUOTO})
        self.assertEqual(piano[0].cambi, {"album": None})
        tag.applica(piano)
        self.assertEqual((tag.leggi(p)["title"], tag.leggi(p)["album"]), ("T", ""))

    def test_nessun_cambio_nessun_piano(self):
        from core import tag
        p = self.audio()
        tag.applica(tag.piano_campi([p], {"title": "T"})[0])
        self.assertEqual(tag.piano_campi([p], {"title": "T"}), ([], []))

    def test_valori_non_validi_rifiutati_prima_di_toccare(self):
        from core import tag
        p = self.audio()
        for campo, v in (("tracknumber", "tre"), ("date", "ieri"), ("title", "x" * 501)):
            with self.assertRaises(ValueError):
                tag.piano_campi([p], {campo: v})
        with self.assertRaises(ValueError):
            tag.piano_campi([p], {})
        self.assertEqual(tag.leggi(p)["title"], "")

    def test_testo_pulito_da_a_capo_e_bidi(self):
        from core import tag
        self.assertEqual(tag.pulisci("title", "ab\ncd" + chr(0x202e) + "ef"), "abcdef")
        buono = "Ciao" + chr(0xA0) + "mondo " + chr(0x1F468) + chr(0x200D) + chr(0x1F469)
        self.assertEqual(tag.pulisci("title", buono), buono)

    def test_da_nome_file(self):
        from core import tag
        a, b = self.audio("Queen - Radio Ga Ga.mp3"), self.audio("senza trattino.mp3")
        piano, prob = tag.piano_da_nome([a, b], "{artist} - {title}")
        self.assertEqual(piano[0].cambi, {"artist": "Queen", "title": "Radio Ga Ga"})
        self.assertEqual(len(prob), 1)
        self.assertIn("modello", prob[0][1])
        for cattivo in ("niente campi", "{artist} {artist}", "{nome}"):
            with self.assertRaises(ValueError):
                tag.piano_da_nome([a], cattivo)

    def test_numera_per_cartella_in_ordine_naturale(self):
        from core import tag
        f = [self.audio(n) for n in ("t10.mp3", "t2.mp3", "t1.mp3")]
        altra = self.d / "altra"
        altra.mkdir()
        g = altra / "x.mp3"
        mp3_finto(g)
        piano, _ = tag.piano_numera(f + [g], con_totale=True)
        num = {m.file.name: m.cambi["tracknumber"] for m in piano}
        self.assertEqual(num, {"t1.mp3": "1/3", "t2.mp3": "2/3", "t10.mp3": "3/3", "x.mp3": "1/1"})

    def test_file_cambiato_dopo_anteprima_saltato(self):
        from core import tag
        p = self.audio()
        piano, _ = tag.piano_campi([p], {"title": "Nuovo"})
        tag.applica(tag.piano_campi([p], {"title": "Altro"})[0])          # qualcuno lo cambia
        n, err, reg = tag.applica(piano)
        self.assertEqual(n, 0)
        self.assertIn("cambiato dopo l'anteprima", err[0])
        self.assertEqual(tag.leggi(p)["title"], "Altro")

    def test_annulla_non_tocca_file_cambiato_dopo(self):
        from core import sicuro, tag
        p = self.audio()
        _, _, reg = tag.applica(tag.piano_campi([p], {"title": "Uno"})[0])
        tag.applica(tag.piano_campi([p], {"title": "Due"})[0])
        n, prob = sicuro.annulla_registro(str(reg))
        self.assertEqual(n, 0)
        self.assertIn("cambiati dopo", prob[0])
        self.assertEqual(tag.leggi(p)["title"], "Due")
        self.assertFalse(json.loads(Path(reg).read_text(encoding="utf-8"))["annullato"])

    def test_verifica_fallita_rimette_i_valori(self):
        from core import tag
        p = self.audio()
        tag.applica(tag.piano_campi([p], {"title": "Prima"})[0])
        piano, _ = tag.piano_campi([p], {"title": "Dopo"})
        with mock.patch.object(tag, "_uguali", return_value=False):
            n, err, reg = tag.applica(piano)
        self.assertEqual(n, 0)
        self.assertIn("verifica", err[0])
        self.assertIsNone(reg)
        self.assertEqual(tag.leggi(p)["title"], "Prima")

    def test_file_rotto_e_formato_sconosciuto_sono_problemi_non_crash(self):
        from core import tag
        rotto = self.d / "rotto.mp3"
        rotto.write_bytes(b"non e' audio")
        piano, prob = tag.piano_campi([rotto], {"title": "x"})
        self.assertEqual((piano, len(prob)), ([], 1))

    def test_tutti_i_campi_esistono_per_m4a_e_mp3(self):
        from mutagen.easyid3 import EasyID3
        from mutagen.easymp4 import EasyMP4Tags
        from core import tag
        tag.leggi(self.audio())                                   # registra i campi mancanti
        for campo in tag.CAMPI:
            self.assertIn(campo, EasyID3.valid_keys)
            self.assertIn(campo, EasyMP4Tags.Set)

    def test_elenco_solo_audio(self):
        from core import tag
        self.audio("a.mp3")
        self.file("b.txt")
        self.file(".nascosto.mp3")
        self.assertEqual([p.name for p in tag.elenco(self.d)], ["a.mp3"])


def immagine_finta(p: Path, colore="red", formato="PNG"):
    from PIL import Image
    Image.new("RGB", (8, 8), colore).save(p, formato)
    return str(p)


class TestCopertina(Base):
    audio = TestTag.audio

    def test_mette_cambia_toglie_e_annulla(self):
        from core import copertina, sicuro, tag
        rosso = immagine_finta(self.d / "r.png")
        blu = immagine_finta(self.d / "b.jpg", "blue", "JPEG")
        for nome in ("a.mp3", "b.flac"):
            p = self.audio(nome)
            n, err, _ = tag.applica(tag.piano_campi([p], {"title": "T"}, rosso)[0])
            self.assertEqual((n, err), (1, []), nome)
            primo = copertina.leggi(p)
            self.assertEqual(primo[0][0], "image/png", nome)
            _, _, reg = tag.applica(tag.piano_campi([p], {}, blu)[0])
            self.assertEqual(copertina.leggi(p)[0][0], "image/jpeg", nome)
            self.assertEqual(sicuro.annulla_registro(str(reg)), (1, []), nome)
            self.assertEqual(copertina.leggi(p), primo, nome)
            tag.applica(tag.piano_campi([p], {}, tag.VUOTO)[0])
            self.assertEqual(copertina.leggi(p), [], nome)
            self.assertEqual(tag.leggi(p)["title"], "T", nome)

    def test_stessa_copertina_nessun_piano(self):
        from core import tag
        p, img = self.audio(), immagine_finta(self.d / "r.png")
        tag.applica(tag.piano_campi([p], {}, img)[0])
        self.assertEqual(tag.piano_campi([p], {}, img), ([], []))

    def test_immagine_non_valida_rifiutata(self):
        from core import tag
        p = self.audio()
        finta = self.file("finta.png", "non e' un'immagine")
        gif = immagine_finta(self.d / "g.gif", formato="GIF")
        for cattiva in (str(finta), gif, str(self.d / "manca.jpg")):
            with self.assertRaises(ValueError):
                tag.piano_campi([p], {}, cattiva)

    def test_altre_immagini_restano(self):
        from core import copertina, tag
        from mutagen.id3 import APIC, ID3
        p = self.audio()
        i = ID3()
        i.add(APIC(encoding=3, mime="image/png", type=4, desc="retro", data=b"retro"))
        i.save(p)
        tag.applica(tag.piano_campi([p], {}, immagine_finta(self.d / "r.png"))[0])
        self.assertEqual(len(ID3(p).getall("APIC")), 2)
        self.assertEqual(len(copertina.leggi(p)), 1)

    def test_scrittura_fallita_a_meta_originale_intatto(self):
        from core import copertina, tag
        p, img = self.audio(), immagine_finta(self.d / "r.png")
        prima = p.read_bytes()
        piano, _ = tag.piano_campi([p], {"title": "Nuovo"}, img)
        with mock.patch.object(copertina, "scrivi", side_effect=OSError("disco pieno")):
            n, err, reg = tag.applica(piano)
        self.assertEqual((n, reg, p.read_bytes() == prima), (0, None, True))
        self.assertIn("disco pieno", err[0])
        self.assertEqual([x.name for x in self.d.glob(".orgtmp_*")], [])

    def test_annulla_rimette_i_valori_multipli(self):
        from mutagen.id3 import ID3, TPE1
        from core import sicuro, tag
        p = self.audio()
        i = ID3()
        i.add(TPE1(encoding=3, text=["Uno", "Due"]))
        i.save(p)
        _, _, reg = tag.applica(tag.piano_campi([p], {"artist": "Tre"})[0])
        self.assertEqual(sicuro.annulla_registro(str(reg)), (1, []))
        self.assertEqual(ID3(p)["TPE1"].text, ["Uno", "Due"])

    def test_id3_v23_resta_v23_anche_dopo_annulla(self):
        from mutagen.id3 import ID3, TIT2
        from core import sicuro, tag
        p = self.audio()
        i = ID3()
        i.add(TIT2(encoding=1, text=["Vecchio"]))
        i.save(p, v2_version=3)
        self.assertEqual(ID3(p).version[:2], (2, 3))
        _, _, reg = tag.applica(tag.piano_campi([p], {"title": "Nuovo"})[0])
        self.assertEqual((ID3(p).version[:2], ID3(p)["TIT2"].text), ((2, 3), ["Nuovo"]))
        self.assertEqual(sicuro.annulla_registro(str(reg)), (1, []))
        self.assertEqual((ID3(p).version[:2], ID3(p)["TIT2"].text), ((2, 3), ["Vecchio"]))


def pdf_finto(p: Path, **meta):
    from pypdf import PdfWriter
    w = PdfWriter()
    w.add_blank_page(width=72, height=72)
    w.add_blank_page(width=72, height=72)
    if meta:
        w.add_metadata(meta)
    with open(p, "wb") as f:
        w.write(f)
    return p


OPF = ('<?xml version="1.0" encoding="utf-8"?><package xmlns="http://www.idpf.org/2007/opf" version="2.0">'
       '<metadata xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:opf="http://www.idpf.org/2007/opf">'
       '<dc:title>Vecchio</dc:title><dc:creator opf:role="aut">Uno</dc:creator></metadata></package>')


def epub_finto(p: Path, opf=OPF, extra=()):
    import zipfile
    with zipfile.ZipFile(p, "w") as z:
        z.writestr("mimetype", "application/epub+zip")
        z.writestr("META-INF/container.xml", '<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container">'
                   '<rootfiles><rootfile full-path="c.opf"/></rootfiles></container>')
        z.writestr("c.opf", opf)
        z.writestr("testo.html", "<p>ciao</p>")
        for nome, dati in extra:
            z.writestr(nome, dati)
    return p


class TestDocumenti(Base):
    def test_pdf_scrive_e_annulla_byte_per_byte(self):
        from pypdf import PdfReader
        from core import sicuro, tag
        p = pdf_finto(self.d / "d.pdf", **{"/Title": "Vecchio", "/Producer": "prova"})
        originale = p.read_bytes()
        piano, prob = tag.piano_campi([p], {"title": "Nuovo", "artist": "Io", "genre": "a, b"})
        self.assertEqual(prob, [])
        n, err, reg = tag.applica(piano)
        self.assertEqual((n, err), (1, []))
        self.assertEqual(len(PdfReader(p).pages), 2)
        self.assertEqual((tag.leggi(p)["title"], tag.leggi(p)["artist"]), ("Nuovo", "Io"))
        self.assertEqual(sicuro.annulla_registro(str(reg)), (1, []))
        self.assertEqual(p.read_bytes(), originale)
        self.assertEqual([x.name for x in self.d.glob(".orgtmp_*")], [])

    def test_epub_scrive_e_conserva_il_resto(self):
        import zipfile
        from core import tag
        p = epub_finto(self.d / "l.epub")
        piano, prob = tag.piano_campi([p], {"title": "Nuovo & <bello>", "genre": "giallo"})
        n, err, _ = tag.applica(piano)
        self.assertEqual((n, err, prob), (1, [], []))
        t = tag.leggi(p)
        self.assertEqual((t["title"], t["genre"], t["artist"]), ("Nuovo & <bello>", "giallo", "Uno"))
        with zipfile.ZipFile(p) as z:
            self.assertEqual(z.namelist()[0], "mimetype")
            self.assertEqual(z.getinfo("mimetype").compress_type, zipfile.ZIP_STORED)
            self.assertEqual(z.read("testo.html"), b"<p>ciao</p>")
            self.assertIn(b'opf:role="aut"', z.read("c.opf"))

    def test_campi_non_previsti_e_file_rifiutati(self):
        from core import tag
        p = pdf_finto(self.d / "d.pdf")
        piano, prob = tag.piano_campi([p], {"album": "x"})
        self.assertEqual(piano, [])
        self.assertIn("non previsto", prob[0][1])
        piano, prob = tag.piano_numera([p])
        self.assertEqual((piano, len(prob)), ([], 1))
        cattivo = epub_finto(self.d / "x.epub", '<!DOCTYPE p [<!ENTITY a "b">]>' + OPF.split("?>", 1)[1])
        self.assertIn("non ammesso", tag.piano_campi([cattivo], {"title": "x"})[1][0][1])
        _, prob = tag.piano_campi([p], {}, immagine_finta(self.d / "r.png"))
        self.assertIn("non prevista", prob[0][1])

    def test_pdf_cifrato_e_epub_firmato_non_toccati(self):
        from pypdf import PdfWriter
        from core import tag
        c = self.d / "c.pdf"
        w = PdfWriter()
        w.add_blank_page(width=72, height=72)
        w.encrypt("x", algorithm="RC4-128")
        with open(c, "wb") as f:
            w.write(f)
        self.assertEqual(len(tag.piano_campi([c], {"title": "x"})[1]), 1)
        e = epub_finto(self.d / "f.epub", extra=[("META-INF/signatures.xml", "<s/>")])
        prima = e.read_bytes()
        n, err, _ = tag.applica(tag.piano_campi([e], {"title": "x"})[0])
        self.assertEqual((n, e.read_bytes() == prima), (0, True))
        self.assertIn("firmato", err[0])

    def test_scambio_fallito_originale_intatto_e_niente_temporanei(self):
        from core import tag
        p = pdf_finto(self.d / "d.pdf", **{"/Title": "Vecchio"})
        prima = p.read_bytes()
        piano, _ = tag.piano_campi([p], {"title": "Nuovo"})
        with mock.patch("core.tag.os.replace", side_effect=OSError("in uso")):
            n, err, reg = tag.applica(piano)
        self.assertEqual((n, reg, p.read_bytes() == prima), (0, None, True))
        self.assertEqual([x.name for x in self.d.glob(".orgtmp_*")], [])

    def test_annulla_documento_cambiato_dopo_non_tocca(self):
        from core import sicuro, tag
        p = pdf_finto(self.d / "d.pdf")
        _, _, reg = tag.applica(tag.piano_campi([p], {"title": "Uno"})[0])
        tag.applica(tag.piano_campi([p], {"title": "Due"})[0])
        n, prob = sicuro.annulla_registro(str(reg))
        self.assertEqual((n, tag.leggi(p)["title"]), (0, "Due"))
        self.assertIn("cambiato", prob[0])

    def test_annulla_rimette_file_identico_anche_senza_titolo(self):
        from core import sicuro, tag
        senza = OPF.replace("<dc:title>Vecchio</dc:title>", "").replace(
            "</metadata>", "<dc:subject>a</dc:subject><dc:subject>b</dc:subject></metadata>")
        p = epub_finto(self.d / "s.epub", senza)
        prima = p.read_bytes()
        n, err, reg = tag.applica(tag.piano_campi([p], {"title": "Nuovo", "genre": "c"})[0])
        self.assertEqual((n, err), (1, []))
        self.assertEqual(sicuro.annulla_registro(str(reg)), (1, []))
        self.assertEqual(p.read_bytes(), prima)


if __name__ == "__main__":
    unittest.main()
