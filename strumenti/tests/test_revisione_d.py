# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Un collaudo per ogni difetto trovato dalla revisione finale della 0.10.0."""
import json
import lzma
import os
import shutil
import stat
import sys
import unittest
import zipfile
import zlib
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
sys.path.insert(0, str(Path(__file__).resolve().parent))
from core import (archivi, confronto, duplicati, ebook, impostazioni, integrita, nomi, osserva,  # noqa: E402
                  pdf_cbz, pianifica, ripristino, sicuro, sposta)
from test_cli import esegui  # noqa: E402
from test_core import Base as _Base  # noqa: E402
from test_integrita_ebook import epub_bytes, mobi_bytes  # noqa: E402

LUNGO = "\\\\?\\"                                    # prefisso che fa vedere a Windows il punto finale

try:
    from PIL import Image
except ImportError:                                 # pragma: no cover
    Image = None


class Base(_Base):
    """Le pulizie di addCleanup girano DOPO tearDown, quando la cartella temporanea e' gia'
    stata tolta (e un nome col punto finale la blocca): queste girano prima."""

    def prima_di_pulire(self, f, *args):
        self.__dict__.setdefault("_prima", []).append((f, args))

    def tearDown(self):
        for f, args in reversed(self.__dict__.get("_prima", [])):
            try:
                f(*args)
            except OSError:
                pass
        super().tearDown()


def collega_cartella(link: Path, bersaglio: Path):
    """Collegamento a una cartella: giunzione su Windows (non chiede permessi), symlink altrove."""
    if os.name == "nt":
        import _winapi
        _winapi.CreateJunction(str(bersaglio), str(link))
    else:
        os.symlink(bersaglio, link, target_is_directory=True)


class TestNomiStorti(Base):
    @unittest.skipUnless(os.name == "nt", "il punto finale confonde solo Windows")
    def test_file_vuoto_in_cartella_col_punto_non_cestina_il_gemello(self):
        storta = LUNGO + str(self.d / "cart") + "."
        os.mkdir(storta)
        self.prima_di_pulire(shutil.rmtree, storta, True)
        with open(storta + "\\x.txt", "w"):
            pass
        buono = self.file("cart/x.txt", "")          # stesso nome, nella cartella senza punto
        vuoti = [v for v in nomi.cerca(self.d) if v["problema"] == "vuoto" and "cart." in v["percorso"]]
        self.assertEqual(len(vuoti), 1)
        r = nomi.sistema(vuoti)
        self.assertEqual(r["cestinati"], 0)
        self.assertEqual(len(r["errori"]), 1)
        self.assertTrue(buono.exists())              # prima finiva lui nel Cestino
        self.assertTrue(os.path.exists(storta + "\\x.txt"))

    @unittest.skipUnless(os.name == "nt", "il punto finale confonde solo Windows")
    def test_cestino_e_spostamento_rifiutano_un_percorso_storto(self):
        self.assertTrue(sicuro.percorso_storto(r"C:\a\dir.\x.txt"))
        self.assertTrue(sicuro.percorso_storto("C:/a/dir /x.txt"))
        self.assertFalse(sicuro.percorso_storto(r"C:\a\..\dir\x.txt"))
        buono = self.file("cart/x.txt")
        with self.assertRaises(OSError):
            sicuro.cestino(str(self.d / "cart") + ".\\x.txt")
        with self.assertRaises(OSError):
            sicuro.sposta_file(buono, Path(str(self.d / "altra") + ".\\x.txt"))
        self.assertTrue(buono.exists())

    def test_nome_libero_vede_un_collegamento_rotto(self):
        link, bersaglio = self.d / "x.zip", self.t / "bersaglio"
        bersaglio.mkdir()
        try:
            collega_cartella(link, bersaglio)       # giunzione su Windows: non chiede permessi
        except (OSError, NotImplementedError):
            self.skipTest("qui non si possono creare collegamenti")
        self.prima_di_pulire(os.rmdir if os.name == "nt" else os.unlink, link)
        bersaglio.rmdir()                            # ora il collegamento non porta a niente
        self.assertTrue(os.path.lexists(link) and not link.exists())
        self.assertEqual(sicuro.nome_libero(link).name, "x (2).zip")
        # il ciclo di archivi.comprimi: prima girava all'infinito su questo nome
        self.file("x/a.txt", "dentro")
        z, n = archivi.comprimi(self.d / "x")
        self.assertEqual((z.name, n), ("x (2).zip", 1))

    @unittest.skipUnless(os.name == "nt", "CLI: i nomi storti esistono solo su Windows")
    def test_la_riga_di_comando_dice_i_nomi_saltati(self):
        self.file("a.txt", "uguale")
        self.file("b.txt", "uguale")
        with open(LUNGO + str(self.d / "c.txt") + ".", "w") as f:
            f.write("uguale")
        self.prima_di_pulire(os.unlink, LUNGO + str(self.d / "c.txt") + ".")
        codice, out, err = esegui("--json", "duplicati", "contenuto", str(self.d))
        self.assertIn("nomi_saltati", json.loads(out))
        self.assertIn("punto o spazio", err)


class TestConfronto(Base):
    def test_file_di_a_non_letto_rende_il_confronto_incompleto(self):
        a, b = self.d / "A", self.d / "B"
        self.file("A/bloccato.txt", "uno")
        self.file("B/bloccato.txt", "uno")
        vero = Path.stat

        def stat_finto(p, *aa, **kw):
            if p.name == "bloccato.txt" and p.parent.name == "A":
                raise PermissionError(13, "bloccato")
            return vero(p, *aa, **kw)
        with mock.patch.object(Path, "stat", stat_finto):
            r = confronto.confronta(a, b)
        self.assertTrue(r["incompleto"])
        self.assertEqual(len(r["illeggibili"]), 1)
        with self.assertRaises(ValueError):          # niente si toglie da B
            confronto.piano_specchio(r, b, togli_extra=True)

    def test_collegamento_in_a_rende_il_confronto_incompleto(self):
        a, b = self.d / "A", self.d / "B"
        a.mkdir()
        altrove = self.t / "altrove"
        altrove.mkdir()
        (altrove / "x.txt").write_text("vero")
        try:
            collega_cartella(a / "docs", altrove)
        except (OSError, NotImplementedError):
            self.skipTest("qui non si possono creare collegamenti")
        self.file("B/docs/x.txt", "vero")
        r = confronto.confronta(a, b)
        self.assertTrue(r["incompleto"])
        with self.assertRaises(ValueError):
            confronto.piano_specchio(r, b, togli_extra=True)

    def test_la_copia_dello_specchio_non_esce_da_b(self):
        a, b = self.d / "A", self.d / "B"
        self.file("A/sub/nuovo.txt", "da copiare")
        b.mkdir()
        fuori = self.t / "fuori"
        fuori.mkdir()
        try:
            collega_cartella(b / "sub", fuori)
        except (OSError, NotImplementedError):
            self.skipTest("qui non si possono creare collegamenti")
        r = confronto.confronta(a, b)
        azioni = confronto.piano_specchio(r, b)
        self.assertEqual([x[0] for x in azioni], ["copia"])
        s = confronto.esegui_specchio(azioni, b=b)
        self.assertEqual((s["copiati"], len(s["errori"])), (0, 1))
        self.assertEqual(list(fuori.iterdir()), [])
        # senza la cartella B la copia non parte nemmeno
        s = confronto.esegui_specchio(azioni)
        self.assertEqual((s["copiati"], len(s["errori"])), (0, 1))

    def test_copia_dei_mancanti_non_esce_dalla_cartella(self):
        a, b = self.d / "A", self.d / "B"
        self.file("A/sub/nuovo.txt", "da copiare")
        b.mkdir()
        fuori = self.t / "fuori"
        fuori.mkdir()
        try:
            collega_cartella(b / "sub", fuori)
        except (OSError, NotImplementedError):
            self.skipTest("qui non si possono creare collegamenti")
        r = confronto.confronta(a, b)
        with self.assertRaises(OSError):
            confronto.piano_copia(r["solo_a"], b)
        codice, _out, err = esegui("confronta", str(a), str(b), "--copia-in-b", "--applica")
        self.assertNotEqual(codice, 0)
        self.assertEqual(list(fuori.iterdir()), [])

    def test_la_prova_delle_maiuscole_scende_nelle_sottocartelle(self):
        self.file("2024/Foto.jpg")
        self.assertEqual(confronto._confonde(self.d), os.path.exists(self.d / "2024" / "fOTO.JPG"))
        vuota = self.d / "vuota"
        vuota.mkdir()
        self.assertFalse(confronto._confonde(vuota))

    def test_disco_che_confonde_le_maiuscole_anche_fuori_da_windows(self):
        a, b = self.d / "A", self.d / "B"
        self.file("A/Foto.jpg", "uno")
        self.file("B/foto.jpg", "uno")
        with mock.patch("core.confronto.MAIUSCOLE_UGUALI", False), \
                mock.patch("core.confronto._confonde", return_value=True):
            r = confronto.confronta(a, b)
        self.assertEqual((r["uguali"], r["solo_a"], r["solo_b"]), (1, [], []))

    def test_la_prova_delle_maiuscole_guarda_il_disco(self):
        self.file("Nome.txt")
        self.assertEqual(confronto._confonde(self.d), os.path.exists(self.d / "nOME.TXT"))
        self.assertTrue(confronto._confonde(self.d / "non_esiste"))   # non si sa: prudente


class TestArchivi(Base):
    def test_zip_con_dati_rovinati_e_un_rifiuto_non_un_errore(self):
        p = self.d / "x.zip"
        with zipfile.ZipFile(p, "w", zipfile.ZIP_DEFLATED) as z:
            z.writestr("a.txt", "ciao " * 500)
        for errore in (zlib.error("finto"), lzma.LZMAError("finto")):
            with mock.patch.object(zipfile.ZipFile, "testzip", side_effect=errore):
                with self.assertRaises(archivi.ArchivioRifiutato):
                    archivi.controlla(p)

    def test_cartella_con_un_file_prima_del_1980_si_comprime(self):
        f = self.file("vecchia/a.txt", "antico")
        os.utime(f, (86400 * 365, 86400 * 365))      # 1971
        z, n = archivi.comprimi(self.d / "vecchia")
        self.assertEqual(n, 1)
        with zipfile.ZipFile(z) as zz:
            self.assertEqual(zz.read("a.txt"), b"antico")

    def test_cbz_con_un_collegamento_non_si_crea_e_data_vecchia_si(self):
        f = self.file("Vol/p1.jpg", "uno")
        os.utime(f, (86400 * 365, 86400 * 365))      # 1971: il cbz si crea lo stesso
        esito, dest = pdf_cbz.crea_cbz(self.d / "Vol")
        self.assertTrue(dest.exists())
        dest.unlink()
        altrove = self.t / "altrove"
        altrove.mkdir()
        (altrove / "p2.jpg").write_text("due")
        try:
            collega_cartella(self.d / "Vol" / "extra", altrove)
        except (OSError, NotImplementedError):
            self.skipTest("qui non si possono creare collegamenti")
        with self.assertRaises(OSError):
            pdf_cbz.crea_cbz(self.d / "Vol", cestina_cartella=True)
        self.assertTrue(f.exists())
        self.assertFalse(dest.exists())

    @unittest.skipUnless(os.name == "nt", "il punto finale confonde solo Windows")
    def test_cbz_con_un_nome_saltato_non_si_crea(self):
        self.file("fumetto/p1.jpg", "uno")
        storto = LUNGO + str(self.d / "fumetto" / "p2.jpg") + "."
        with open(storto, "w") as f:
            f.write("due")
        self.prima_di_pulire(os.unlink, storto)
        with self.assertRaises(OSError):
            pdf_cbz.crea_cbz(self.d / "fumetto", cestina_cartella=True)
        self.assertTrue((self.d / "fumetto" / "p1.jpg").exists())
        self.assertTrue(os.path.exists(storto))
        self.assertEqual([p.name for p in self.d.iterdir()], ["fumetto"])
        sicuro.NOMI_STORTI.clear()


@unittest.skipIf(Image is None, "manca Pillow")
class TestImmagini(Base):
    def test_sedici_bit_non_si_converte(self):
        from core import immagini
        Image.new("I;16", (40, 20), 40000).save(self.d / "raggi.png")
        (v,) = immagini.piano(self.d, formato="JPG")
        self.assertIn("16 bit", v["salta"])
        (v,) = immagini.piano(self.d, lato_max=16)
        self.assertIn("16 bit", v["salta"])

    def test_sedici_bit_di_altro_tipo_non_passa_nemmeno_in_png(self):
        from core import immagini
        try:
            Image.new("I;16B", (40, 20), 40000).save(self.d / "be.tif")
            Image.new("F", (40, 20), 0.5).save(self.d / "f.tif")
        except (OSError, ValueError, KeyError):
            self.skipTest("questa Pillow non scrive questi TIFF")
        if ".tif" not in immagini.estensioni():
            self.skipTest("i TIFF non sono fra i formati letti")
        for v in immagini.piano(self.d, formato="PNG", sostituisci=True):
            self.assertIn("16 bit", v["salta"], v["p"].name)

    def test_via_i_dati_toglie_anche_il_commento(self):
        from core import immagini
        for nome, lato in (("fermo.jpg", 0), ("ridotto.jpg", 32)):
            p = self.d / nome
            Image.new("RGB", (64, 48), (10, 120, 200)).save(p, comment=b"segreto di famiglia")
            self.assertIn(b"segreto di famiglia", p.read_bytes())
            (v,) = [x for x in immagini.piano(self.d, dati="tutti", lato_max=lato) if x["p"] == p]
            self.assertEqual(v["salta"], "", nome)
            r = immagini.esegui([v], dati="tutti")
            self.assertEqual(r["errori"], [])
            self.assertNotIn(b"segreto di famiglia", Path(v["dest"]).read_bytes(), nome)
            p.unlink()
            Path(v["dest"]).unlink()

    def test_posizione_solo_nell_xmp_si_vede_e_si_toglie(self):
        from core import immagini
        p = self.d / "gita.jpg"
        xmp = (b'<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">'
               b'<rdf:Description xmlns:exif="http://ns.adobe.com/exif/1.0/" exif:GPSLatitude="45,28.0N" '
               b'exif:GPSLongitude="9,11.0E"/></rdf:RDF></x:xmpmeta>')
        Image.new("RGB", (64, 48), (10, 120, 200)).save(p, xmp=xmp)
        if b"GPSLatitude" not in p.read_bytes():
            self.skipTest("questa Pillow non scrive l'XMP")
        (v,) = immagini.piano(self.d, dati="gps")
        self.assertIn("via la posizione", v["cosa"])
        r = immagini.esegui([v], dati="gps")
        self.assertEqual(r["errori"], [])
        self.assertNotIn(b"GPSLatitude", Path(v["dest"]).read_bytes())

    def test_jpg_con_due_immagini_ha_il_suo_motivo(self):
        from core import immagini
        a, b = Image.new("RGB", (40, 30), (200, 0, 0)), Image.new("RGB", (40, 30), (0, 200, 0))
        try:
            a.save(self.d / "doppia.jpg", format="MPO", save_all=True, append_images=[b])
        except (KeyError, OSError, ValueError):
            self.skipTest("questa Pillow non scrive MPO")
        (v,) = immagini.piano(self.d, dati="tutti")
        self.assertEqual(v["salta"], "piu' immagini nello stesso file: non si tocca")


class TestFileRovinati(Base):
    def test_impostazioni_con_mille_parentesi_non_fermano_il_programma(self):
        f = impostazioni._file()
        f.parent.mkdir(parents=True, exist_ok=True)
        f.write_text("[" * 200000, encoding="utf-8")
        self.assertEqual(impostazioni.leggi(), {})
        impostazioni.metti("tema", "scuro")
        self.assertEqual(impostazioni.leggi(), {"tema": "scuro"})

    def test_pianificazione_senza_campi_non_entra(self):
        f = pianifica._file()
        f.parent.mkdir(parents=True, exist_ok=True)
        buona = {"id": "abcdef12", "nome": "giro", "ora": "07:30", "comando": ["integrita", "C:/x"]}
        rotte = [{"id": "abcdef13"}, {**buona, "id": "abcdef14", "ora": "25:00"},
                 {**buona, "id": "abcdef15", "comando": "integrita"}, {**buona, "id": "abcdef16", "nome": 5},
                 {**buona, "id": "abcdef17", "comando": []}, "testo"]
        f.write_text(json.dumps([buona] + rotte), encoding="utf-8")
        self.assertEqual(pianifica.carica(), [buona])
        with self.assertRaises(ValueError):
            pianifica.giro("abcdef13")
        f.write_text("[" * 200000, encoding="utf-8")
        self.assertEqual(pianifica.carica(), [])


class TestEbook(Base):
    def libro(self, nome):
        p = self.d / nome
        p.write_bytes(epub_bytes() if nome.endswith(".epub") else mobi_bytes())
        return p

    def test_un_file_che_non_si_apre_non_e_la_copia_buona(self):
        epub = self.libro("Il nome della rosa.epub")
        self.libro("Il nome della rosa.mobi")
        self.assertEqual(len(ebook.per_titolo(self.d)), 1)
        with mock.patch("core.integrita.illeggibile", side_effect=lambda p: Path(p) == epub):
            self.assertEqual(ebook.per_titolo(self.d), [])

    def test_illeggibile(self):
        p = self.file("a.txt")
        self.assertFalse(integrita.illeggibile(p))
        self.assertTrue(integrita.illeggibile(self.d / "non_esiste.txt"))

    def test_all_esecuzione_il_tenuto_illeggibile_ferma_la_mossa(self):
        epub = self.libro("Il nome della rosa.epub")
        mobi = self.libro("Il nome della rosa.mobi")
        (g,) = ebook.per_titolo(self.d)
        with mock.patch("core.integrita.illeggibile", side_effect=lambda p: Path(p) == g.tieni):
            n, errori = duplicati.togli([g])
        self.assertEqual((n, len(errori)), (0, 1))
        self.assertTrue(epub.exists() and mobi.exists())


class TestSmista(Base):
    def test_osserva_una_data_impossibile_non_ferma_gli_altri(self):
        buono, storto = self.file("in/buono.txt"), self.file("in/storto.txt")
        vera = sposta.cartella_data

        def data(p):
            if p.name == "storto.txt":
                raise OSError(22, "data fuori scala")
            return vera(p)
        with mock.patch("core.sposta.cartella_data", data):
            piano = osserva.piano([buono, storto], "data", self.d / "fuori")
        self.assertEqual([da.name for da, _a in piano], ["buono.txt"])

    def test_destinazione_relativa_dentro_la_sorgente_si_esclude(self):
        self.file("ordinati/A/alfa.txt")
        self.file("ordinati/A/zeta.txt")             # fuori posto dentro la destinazione: senza l'esclusione verrebbe spostato
        self.file("beta.txt")
        prima = os.getcwd()
        os.chdir(self.d)
        try:
            # il caso vero: sorgente scritta intera, destinazione relativa
            piano = sposta.piano_smista_az(str(self.d), "ordinati", sottocartelle=True)
        finally:
            os.chdir(prima)
        self.assertEqual([da.name for da, _a in piano], ["beta.txt"])


class TestRegistro(Base):
    def test_annulla_con_un_file_bloccato_rimette_gli_altri(self):
        a, b = self.file("a.txt", "A"), self.file("b.txt", "B")
        a2, b2 = self.d / "a2.txt", self.d / "b2.txt"
        os.rename(a, a2)
        os.rename(b, b2)
        reg = sicuro.scrivi_registro("rinomina", [(a, a2), (b, b2)], "prova")
        vera = sicuro.rinomina_esclusiva

        def bloccata(da, a_):
            if Path(da).name == "b2.txt":
                raise PermissionError(13, "aperto da un altro programma")
            return vera(da, a_)
        with mock.patch("core.sicuro.rinomina_esclusiva", bloccata):
            n, problemi = sicuro.annulla_registro(str(reg))
        self.assertEqual(n, 1)
        self.assertEqual(len(problemi), 1)
        self.assertEqual(sorted(p.name for p in self.d.iterdir()), ["a.txt", "b2.txt"])
        d = json.loads(Path(reg).read_text(encoding="utf-8"))
        self.assertFalse(d["annullato"])
        self.assertEqual([Path(x[1]).name for x in d["mosse"]], ["b2.txt"])
        n, problemi = sicuro.annulla_registro(str(reg))     # sbloccato: si riprova
        self.assertEqual((n, problemi), (1, []))
        self.assertEqual(sorted(p.name for p in self.d.iterdir()), ["a.txt", "b.txt"])

    def test_il_ripristino_passa_l_ora_del_cestino(self):
        voce = [str(self.d / "x.txt"), 3, False, "", 1234.5]
        with mock.patch("core.ripristino._trova", return_value=None) as trova:
            ripristino.ripristina([voce])
        self.assertEqual(trova.call_args[0][3], 1234.5)
        with mock.patch("core.ripristino._trova", return_value=None) as trova:
            ripristino.ripristina([voce[:4]])
        self.assertIsNone(trova.call_args[0][3])

    @unittest.skipUnless(os.name == "nt", "il «sola lettura» blocca la cancellazione solo su Windows")
    def test_spostamento_fallito_lascia_il_sola_lettura(self):
        p = self.file("ro.txt", "solo lettura")
        os.chmod(p, stat.S_IREAD)
        self.prima_di_pulire(os.chmod, p, stat.S_IREAD | stat.S_IWRITE)
        dest = self.d / "altro" / "ro.txt"
        dest.parent.mkdir()
        with mock.patch("core.sicuro.stesso_disco", return_value=False), \
                mock.patch("core.sicuro.os.unlink", side_effect=[PermissionError(13, "in uso"), None]):
            with self.assertRaises(PermissionError):
                sicuro.sposta_file(p, dest)
        self.assertFalse(os.stat(p).st_mode & stat.S_IWRITE)

    @unittest.skipIf(os.name == "nt", "fuori da Windows i permessi non si toccano")
    def test_fuori_da_windows_lo_spostamento_non_cambia_i_permessi(self):
        p = self.file("ro.txt", "solo lettura")
        os.chmod(p, 0o444)
        dest = self.d / "altro" / "ro.txt"
        dest.parent.mkdir()
        vero = os.chmod
        toccati = []

        def chmod(q, *a, **k):
            toccati.append(Path(q))
            return vero(q, *a, **k)
        with mock.patch("core.sicuro.stesso_disco", return_value=False), mock.patch("core.sicuro.os.chmod", chmod):
            sicuro.sposta_file(p, dest)
        self.assertNotIn(p, toccati)
        self.assertEqual(dest.read_text(encoding="utf-8"), "solo lettura")


class TestEsitiETesti(Base):
    def test_l_avviso_del_pdf_e_un_tipo_non_una_parola(self):
        import subprocess
        p = self.d / "x.pdf"
        p.write_bytes(b"%PDF-1.4\n%%EOF\n")
        errore = subprocess.CalledProcessError(1, "gs", stderr=b"rotto")
        with mock.patch("core.pdf_cbz.subprocess.run", side_effect=errore):
            esito, _prima, _dopo = pdf_cbz.comprimi_uno("gs", p)
        self.assertIsInstance(esito, pdf_cbz.Avviso)
        self.file("Vol/p1.jpg")
        esito, _dest = pdf_cbz.crea_cbz(self.d / "Vol")
        self.assertNotIsInstance(esito, pdf_cbz.Avviso)
        with mock.patch("core.pdf_cbz._stato_cartella", side_effect=[["prima"], ["dopo"]]):
            esito, _dest = pdf_cbz.crea_cbz(self.d / "Vol", cestina_cartella=True)
        self.assertIsInstance(esito, pdf_cbz.Avviso)
        self.assertTrue((self.d / "Vol").is_dir())

    def test_cartella_dal_menu_di_esplora(self):
        from core import menu_esplora
        self.assertEqual(menu_esplora.cartella_da_argomenti([str(self.d)]), str(self.d))
        self.assertEqual(menu_esplora.cartella_da_argomenti(['"' + str(self.d) + '"']), str(self.d))
        self.assertIsNone(menu_esplora.cartella_da_argomenti([str(self.d / "non_esiste")]))
        self.assertIsNone(menu_esplora.cartella_da_argomenti([]))
        if os.name == "nt":
            disco = os.path.splitdrive(str(self.d))[0]                  # «C:»
            self.assertEqual(menu_esplora.cartella_da_argomenti([disco + '"']), disco + "\\")

    @unittest.skipUnless(os.name == "nt", "menu di Esplora risorse: solo Windows")
    def test_la_voce_del_menu_segue_la_lingua(self):
        import uuid
        import winreg
        from core import menu_esplora
        base = rf"Software\OrganizerCollaudo_{uuid.uuid4().hex[:8]}"
        try:
            self.assertFalse(menu_esplora.aggiorna_testo(base))          # non attiva: non scrive niente
            self.assertFalse(menu_esplora.attivo(base))
            menu_esplora.metti([r"C:\Organizer.exe"], "", base)
            self.assertFalse(menu_esplora.aggiorna_testo(base))          # stessa lingua
            with mock.patch("core.menu_esplora.T", lambda s: "Open with Organizer"):
                self.assertTrue(menu_esplora.aggiorna_testo(base))
                self.assertFalse(menu_esplora.aggiorna_testo(base))
            for voce in menu_esplora.VOCI:
                with winreg.OpenKey(winreg.HKEY_CURRENT_USER, rf"{base}\{voce}") as k:
                    self.assertEqual(winreg.QueryValueEx(k, None)[0], "Open with Organizer")
        finally:
            menu_esplora.togli(base)
            for chiave in (r"Directory\Background\shell", r"Directory\Background", r"Directory\shell", "Directory", ""):
                try:
                    winreg.DeleteKey(winreg.HKEY_CURRENT_USER, rf"{base}\{chiave}".rstrip("\\"))
                except OSError:
                    pass


class TestFinestra(Base):
    def test_difetti_della_finestra(self):
        import runpy
        from datetime import date
        os.environ["ORGANIZER_SENZA_RETE"] = "1"
        impostazioni.salva_ultime({"Pdf": {"modo": 1}, "Pulizia": {"a": "01/01/2020"}})
        m = runpy.run_path(str(Path(__file__).resolve().parents[1] / "organizer_file.pyw"), run_name="prova")
        app = m["App"]()
        try:
            app.update()
            per_tipo = {type(s).__name__: s for s in app.schede}
            # all'avvio i valori ricordati non fanno dire «modo cambiato»
            self.assertNotIn("Modo cambiato", app.testo.cget("text"))
            pdf = per_tipo["SchedaPdf"]
            pdf.oggetti["finto"] = object()
            pdf._cambio_modo()
            self.assertIn("Modo cambiato", app.testo.cget("text"))
            # il campo «al» della Pulizia e' sempre oggi, e non si ricorda
            pulizia_ = per_tipo["SchedaPulizia"]
            self.assertEqual(pulizia_.a.get(), date.today().strftime("%d/%m/%Y"))
            self.assertNotIn("a", pulizia_.valori(ricordo=True))
            self.assertIn("a", pulizia_.valori())                       # preimpostazioni e profili lo tengono
            self.assertNotIn("a", app.tutte_le_sezioni(ricordo=True)["Pulizia"])
            # tag: cartella cambiata dopo l'anteprima = si ricomincia, niente piano sui file di prima
            tag_ = per_tipo["SchedaTag"]
            tag_.cartella.set(str(self.d))
            tag_.fase, tag_._files, tag_._firma_files = "anteprima", [self.file("a.mp3")], tag_._firma()
            tag_.cartella.set(str(self.t))
            with mock.patch.object(m["messagebox"], "showinfo") as avviso, \
                    mock.patch.object(app, "in_fondo") as lavoro:
                tag_.anteprima()
            self.assertTrue(avviso.called)
            self.assertFalse(lavoro.called)
            self.assertIsNone(tag_.fase)
            # «dimentica» dura anche dopo la chiusura
            with mock.patch.object(m["messagebox"], "askyesno", return_value=True):
                per_tipo["SchedaImpostazioni"].dimentica()
            self.assertEqual(impostazioni.ultime(), {})
            app.chiudi()
        finally:
            try:
                app.destroy()
            except Exception:
                pass
        self.assertEqual(impostazioni.ultime(), {})


if __name__ == "__main__":
    unittest.main()
