# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Un collaudo per ogni difetto trovato nel debug del 10/12/2026 (versione 0.9.1)."""
import os
import stat
import sys
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
sys.path.insert(0, str(Path(__file__).resolve().parent))
from core import confronto, duplicati, integrita, osserva, pacchetti_linux, pdf_cbz, pulizia, ripristino, sicuro  # noqa: E402
from test_cli import esegui  # noqa: E402
from test_core import Base  # noqa: E402

LUNGO = "\\\\?\\"                                    # prefisso che fa vedere a Windows il punto finale


def scrivi_vero(p: Path, dati: bytes):
    with open(LUNGO + str(p), "wb") as f:
        f.write(dati)


def leggi_vero(p: Path) -> bytes:
    with open(LUNGO + str(p), "rb") as f:
        return f.read()


@unittest.skipUnless(os.name == "nt", "il punto finale confonde solo Windows")
class TestNomiStorti(Base):
    def tearDown(self):
        for n in os.listdir(self.d):                 # rmtree non sa togliere "a."
            p = self.d / n
            if n.endswith((".", " ")):
                os.remove(LUNGO + str(p))
        sicuro.NOMI_STORTI.clear()
        super().tearDown()

    def test_doppioni_non_cestinano_il_file_da_tenere(self):
        scrivi_vero(self.d / "a", b"X" * 10)
        scrivi_vero(self.d / "a.", b"Y" * 10)
        gruppi = duplicati.per_contenuto(self.d)
        self.assertEqual(gruppi, [])
        self.assertEqual((leggi_vero(self.d / "a"), leggi_vero(self.d / "a.")), (b"X" * 10, b"Y" * 10))
        self.assertIn("1 nome con punto o spazio in fondo", sicuro.annuncia_storti())
        self.assertEqual(sicuro.annuncia_storti(), "")

    def test_pulizia_non_tocca_il_pdf_vero(self):
        scrivi_vero(self.d / "report.pdf", b"VERO")
        scrivi_vero(self.d / "report.pdf.", b"altro")
        piano = pulizia.piano_tieni_solo(self.d, ["pdf"], False)
        self.assertEqual(piano, [])
        self.assertEqual(leggi_vero(self.d / "report.pdf"), b"VERO")

    def test_cestino_e_spostamento_rifiutano_il_nome(self):
        scrivi_vero(self.d / "b.", b"z")
        with self.assertRaises(OSError):
            sicuro.cestino(self.d / "b.")
        with self.assertRaises(OSError):
            sicuro.sposta_file(self.d / "b.", self.d / "c")

    def test_cartella_con_nome_storto_non_e_vuota(self):
        sub = self.d / "vuota"
        sub.mkdir()
        scrivi_vero(sub / "x.", b"z")
        self.assertNotIn(sub, pulizia.piano_cartelle_vuote(self.d))
        os.remove(LUNGO + str(sub / "x."))


class TestCorrezioni091(Base):
    def test_osserva_cartella_scritta_in_due_modi_non_rinomina(self):
        p = self.file("new.txt", "x")
        cwd = os.getcwd()
        os.chdir(self.d)
        try:
            mosse = osserva.piano([Path("new.txt")], "raccogli", self.d)
        finally:
            os.chdir(cwd)
        self.assertEqual(mosse, [])
        self.assertTrue(p.exists())

    def test_integrita_file_bloccato_non_e_rotto(self):
        for nome in ("a.png", "b.zip", "c.pdf"):
            p = self.file(nome, "dati")
            with mock.patch("builtins.open", side_effect=PermissionError(13, "Permission denied")), \
                    mock.patch("zipfile.ZipFile", side_effect=PermissionError(13, "Permission denied")):
                self.assertIsNone(integrita.controlla(p, False), nome)

    def test_apt_nome_con_meno_in_fondo_rifiutato(self):
        self.assertIsNone(pacchetti_linux.pacchetto({"apt": "nano-"}, "apt"))
        self.assertEqual(pacchetti_linux.pacchetto({"apt": "g++"}, "apt"), "g++")
        self.assertEqual(pacchetti_linux.pacchetto({"apt": "vlc"}, "apt"), "vlc")
        with self.assertRaises(ValueError):
            pacchetti_linux.comando("apt", ["coreutils-"])

    def test_ghostscript_percento_raddoppiato(self):
        c = self.d / "100% manga"
        c.mkdir()
        p = c / "x.pdf"
        p.write_bytes(b"%PDF-1.4\n%%EOF\n")
        with mock.patch("core.pdf_cbz.subprocess.run", side_effect=OSError("finto")) as run:
            with self.assertRaises(OSError):
                pdf_cbz.comprimi_uno("gs", p)
        uscita = [a for a in run.call_args[0][0] if a.startswith("-sOutputFile=")][0]
        self.assertIn("100%% manga", uscita)

    def test_confronto_maiuscole_distinte_dove_il_disco_le_distingue(self):
        a, b = self.d / "A", self.d / "B"
        self.file("A/Foto.jpg", "uno")
        self.file("B/foto.jpg", "uno")
        with mock.patch("core.confronto.MAIUSCOLE_UGUALI", False), mock.patch("core.confronto._confonde", return_value=False):
            r = confronto.confronta(a, b)
        self.assertEqual((len(r["solo_a"]), len(r["solo_b"]), r["uguali"]), (1, 1, 0))
        if os.name == "nt":
            r = confronto.confronta(a, b)
            self.assertEqual(r["uguali"], 1)

    def test_spostamento_fra_dischi_di_un_file_in_sola_lettura(self):
        p = self.file("ro.txt", "solo lettura")
        os.chmod(p, stat.S_IREAD)
        dest = self.d / "altro" / "ro.txt"
        dest.parent.mkdir()
        with mock.patch("core.sicuro.stesso_disco", return_value=False):
            sicuro.sposta_file(p, dest)
        self.assertFalse(p.exists())
        self.assertEqual(dest.read_text(encoding="utf-8"), "solo lettura")
        os.chmod(dest, stat.S_IREAD | stat.S_IWRITE)

    def test_ripristino_sceglie_la_voce_piu_vicina_all_ora(self):
        cand = [(100.0, "vecchia", None), (500.0, "nuova", None)]
        self.assertEqual(ripristino._piu_vicina(cand, 110.0)[0], "vecchia")
        self.assertEqual(ripristino._piu_vicina(cand, None)[0], "nuova")

    def test_cestino_registra_l_ora(self):
        p = self.file("x.txt")
        with sicuro.giro_cestino("prova"):
            sicuro.cestino(p)
        reg = sorted((self.t / "_dati" / "registro").glob("*cestino*.json"))[0]
        import json
        voce = json.loads(reg.read_text(encoding="utf-8"))["voci"][0]
        self.assertIsInstance(voce[4], float)

    def test_annulla_catena_con_un_anello_bloccato_non_alza(self):
        a, b = self.file("a.txt", "A"), self.file("b.txt", "B")
        c = self.d / "c.txt"
        os.rename(b, c)
        os.rename(a, b)
        reg = sicuro.scrivi_registro("rinomina", [(b, c), (a, b)])
        self.file("a.txt", "NUOVO")                  # l'utente ricrea a.txt
        n, problemi = sicuro.annulla_registro(str(reg))
        self.assertEqual(n, 0)
        self.assertEqual(len(problemi), 2)
        self.assertEqual((a.read_text(encoding="utf-8"), b.read_text(encoding="utf-8"),
                          c.read_text(encoding="utf-8")), ("NUOVO", "A", "B"))

    def test_giro_restituisce_il_codice_del_comando(self):
        finto = {"id": "abcd1234", "nome": "x", "quando": "ora", "codice": 1, "errori": "", "risultato": {}}
        with mock.patch("core.pianifica.giro", return_value=finto), \
                mock.patch("core.pianifica.riassunto", return_value="errori"):
            codice, _, _ = esegui("giro", "abcd1234")
        self.assertEqual(codice, 1)

    def test_pdf_xmp_aggiornato_con_il_dizionario_info(self):
        from pypdf import PdfReader, PdfWriter
        from pypdf.generic import NameObject, StreamObject
        from core import documenti
        xmp = ('<?xpacket begin="" id="W5M0MpCehiHzreSzNTczkc9d"?><x:xmpmeta xmlns:x="adobe:ns:meta/">'
               '<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" '
               'xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:pdf="http://ns.adobe.com/pdf/1.3/" '
               'pdf:Keywords="vecchie"><dc:title><rdf:Alt><rdf:li xml:lang="x-default">Vecchio</rdf:li></rdf:Alt>'
               '</dc:title><dc:creator><rdf:Seq><rdf:li>A</rdf:li><rdf:li>B</rdf:li></rdf:Seq></dc:creator>'
               '</rdf:Description></rdf:RDF></x:xmpmeta><?xpacket end="w"?>').encode()
        w = PdfWriter()
        w.add_blank_page(width=72, height=72)
        s = StreamObject()
        s.set_data(xmp)
        s[NameObject("/Type")] = NameObject("/Metadata")
        s[NameObject("/Subtype")] = NameObject("/XML")
        w._root_object[NameObject("/Metadata")] = w._add_object(s)
        p, tmp = self.d / "x.pdf", self.d / "y.pdf"
        w.write(p)
        documenti._pdf_scrivi(p, tmp, {"title": "Nuovo", "artist": "Tizio", "genre": "nuove"})
        x = PdfReader(tmp).xmp_metadata
        self.assertEqual((x.dc_title, x.dc_creator, x.pdf_keywords), ({"x-default": "Nuovo"}, ["Tizio"], "nuove"))


if __name__ == "__main__":
    unittest.main()


class TestFotoPerData(Base):
    def foto(self, nome, quando=None):
        from PIL import Image
        p = self.d / nome
        im = Image.new("RGB", (8, 8), "red")
        if quando:
            ex = Image.Exif()
            ex[306] = quando
            im.save(p, exif=ex)
        else:
            im.save(p)
        return p

    def test_smista_per_data_di_scatto_e_data_del_file(self):
        from core import sposta
        a = self.foto("a.jpg", "2021:07:15 10:00:00")
        b = self.foto("b.jpg")
        os.utime(b, (1_600_000_000, 1_600_000_000))            # 13 settembre 2020
        dest = self.t / "ordinate"
        piano = dict(sposta.piano_smista_data(self.d, dest))
        self.assertEqual(piano[a], dest / "2021" / "2021-07" / "a.jpg")
        self.assertEqual(piano[b], dest / "2020" / "2020-09" / "b.jpg")
        fatti, errori, reg = sposta.esegui(list(piano.items()))
        self.assertEqual((fatti, errori), (2, []))
        self.assertEqual(sicuro.annulla_registro(reg), (2, []))
        self.assertTrue(a.exists() and b.exists())

    def test_cli_sposta_data_solo_anteprima(self):
        a = self.foto("a.jpg", "2022:01:02 03:04:05")
        codice, out, _ = esegui("--json", "sposta", "data", str(self.d), str(self.t / "o"))
        self.assertEqual(codice, 0)
        self.assertIn("2022-01", out)
        self.assertTrue(a.exists())
