# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Collaudi delle funzioni nuove della 0.10.0."""
import os
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
sys.path.insert(0, str(Path(__file__).resolve().parent))
from core import aggiorna  # noqa: E402
from test_core import Base  # noqa: E402

WINGET = """   -\r   \\\r                                                                                \r
Nome                           ID                      Versione    Disponibile Origine
---------------------------------------------------------------------------------------
7-Zip 26.03 (x64)              7zip.7zip               26.03       26.06       winget
Bionic 1.1.10+8                ElementLabs.Bionic      1.1.10+8    1.2.6+2     winget
Vecchio Programma              Ditta.Vecchio           < 2.0       3.0         winget
Cattivo & calc                 a&calc                  1.0         2.0         winget
3 aggiornamenti disponibili.

I pacchetti seguenti hanno un aggiornamento disponibile, ma richiedono la selezione esplicita:
Nome     ID            Versione Disponibile Origine
---------------------------------------------------
Discord  Discord.Discord 1.0.9  1.0.10      winget
"""


class TestAggiorna(Base):
    def test_winget_letto_da_destra_e_filtrato(self):
        r = aggiorna.analizza_winget(WINGET)
        self.assertEqual([x[1] for x in r], ["7zip.7zip", "ElementLabs.Bionic", "Discord.Discord"])
        self.assertEqual(r[0], ("7-Zip 26.03 (x64)", "7zip.7zip", "26.03", "26.06"))

    def test_apt_e_pacman(self):
        apt = ("Listing... Done\n"
               "vlc/jammy-updates 3.0.20-1 amd64 [upgradable from: 3.0.16-1]\n"
               "cattivo;rm/jammy 1 amd64 [upgradable from: 0]\n")
        self.assertEqual(aggiorna.analizza_apt(apt), [("vlc", "vlc", "3.0.16-1", "3.0.20-1")])
        self.assertEqual(aggiorna.analizza_pacman("vlc 3.0.16-1 -> 3.0.20-1\nriga strana\n"),
                         [("vlc", "vlc", "3.0.16-1", "3.0.20-1")])

    def test_comando_solo_id_validi(self):
        c = aggiorna.comando("winget", ["7zip.7zip", "Discord.Discord"])
        self.assertEqual(c[:2], ["cmd.exe", "/k"])
        self.assertEqual(c[2].count("winget upgrade --id"), 2)
        for cattivo in ("a&calc", "x y", "a|b", "", '"q"'):
            with self.assertRaises(ValueError, msg=cattivo):
                aggiorna.comando("winget", [cattivo])
        with self.assertRaises(ValueError):
            aggiorna.comando("apt", ["nano-"])
        self.assertIn("--only-upgrade -- vlc", aggiorna.comando("apt", ["vlc"], root=True)[-1])
        self.assertEqual(aggiorna.comando("pacman", ["vlc"], root=True), ["pacman", "-Syu", "--noconfirm"])


class TestImpronte(Base):
    def test_crea_verifica_e_scopre_il_file_rovinato(self):
        from core import impronte
        a, b = self.file("a.txt", "contenuto a"), self.file("sub/b.txt", "contenuto b")
        r = impronte.crea(self.d)
        self.assertEqual((r["file"], r["nuovi"]), (2, 2))
        self.assertEqual(impronte.verifica(self.d)["controllati"], 2)
        st = a.stat()
        a.write_text("contenuto X", encoding="utf-8")            # stessa lunghezza
        os.utime(a, ns=(st.st_atime_ns, st.st_mtime_ns))         # e stessa data: guasto del disco
        b.write_text("cambiato da me, piu' lungo", encoding="utf-8")
        self.file("nuovo.txt")
        r = impronte.verifica(self.d)
        self.assertEqual((r["rovinati"], r["modificati"], r["nuovi"], r["mancanti"]),
                         (["a.txt"], ["sub/b.txt"], ["nuovo.txt"], []))

    def test_aggiornare_non_benedice_il_file_rovinato(self):
        from core import impronte
        a = self.file("a.txt", "contenuto a")
        impronte.crea(self.d)
        st = a.stat()
        a.write_text("contenuto X", encoding="utf-8")
        os.utime(a, ns=(st.st_atime_ns, st.st_mtime_ns))
        self.file("altro.txt")
        r = impronte.crea(self.d)
        self.assertEqual(r["nuovi"], 1)                          # solo altro.txt riletto
        self.assertEqual(impronte.verifica(self.d)["rovinati"], ["a.txt"])

    def test_mancante_e_senza_impronte(self):
        from core import impronte
        a = self.file("a.txt")
        with self.assertRaises(ValueError):
            impronte.verifica(self.d)
        impronte.crea(self.d)
        a.unlink()
        self.assertEqual(impronte.verifica(self.d)["mancanti"], ["a.txt"])

    def test_cli_e_pianificazione(self):
        from core import pianifica
        from test_cli import esegui
        self.file("a.txt")
        self.assertEqual(esegui("impronte", "crea", str(self.d))[0], 0)
        codice, out, _ = esegui("--json", "impronte", "verifica", str(self.d))
        self.assertEqual(codice, 0)
        self.assertIn('"controllati": 1', out)
        pianifica.controlla_comando(["impronte", "verifica", str(self.d)])
        with self.assertRaises(ValueError):
            pianifica.controlla_comando(["impronte", "crea", str(self.d)])


class TestSpecchio(Base):
    def setUp(self):
        super().setUp()
        self.a, self.b = self.d / "A", self.d / "B"
        for c in (self.a, self.b):
            (c / "sub").mkdir(parents=True)
        (self.a / "uguale.txt").write_text("stesso")
        (self.b / "uguale.txt").write_text("stesso")
        (self.a / "sub" / "nuovo.txt").write_text("nuovo")
        (self.a / "cambiato.txt").write_text("versione di A")
        (self.b / "cambiato.txt").write_text("B vecchia")
        (self.b / "extra.txt").write_text("solo in B")

    def test_senza_togli_extra_b_tiene_i_suoi(self):
        from core import confronto, sicuro
        r = confronto.confronta(self.a, self.b)
        self.assertFalse(r["incompleto"])
        azioni = confronto.piano_specchio(r, self.b)
        self.assertEqual(sorted(x[0] for x in azioni), ["aggiorna", "copia"])
        s = confronto.esegui_specchio(azioni, b=self.b)
        self.assertEqual((s["copiati"], s["aggiornati"], s["tolti"], s["errori"]), (1, 1, 0, []))
        self.assertEqual((self.b / "sub" / "nuovo.txt").read_text(), "nuovo")
        self.assertEqual((self.b / "cambiato.txt").read_text(), "versione di A")
        self.assertTrue((self.b / "extra.txt").exists())
        self.assertEqual((self.a / "cambiato.txt").read_text(), "versione di A")      # A mai toccata
        self.assertEqual([p.name for p in self.b.rglob(".orgtmp_*")], [])
        # la versione vecchia di B e' nel Cestino, con un registro per rimetterla
        self.assertEqual([p.read_text() for p in self.cestino.rglob("cambiato.txt")], ["B vecchia"])
        self.assertEqual(len([x for x in sicuro.elenco_registri() if x["tipo"] == "cestino"]), 1)

    def test_togli_extra_e_poi_tutto_uguale(self):
        from core import confronto
        r = confronto.confronta(self.a, self.b)
        s = confronto.esegui_specchio(confronto.piano_specchio(r, self.b, togli_extra=True), b=self.b)
        self.assertEqual((s["copiati"], s["aggiornati"], s["tolti"]), (1, 1, 1))
        self.assertFalse((self.b / "extra.txt").exists())
        self.assertEqual([p.read_text() for p in self.cestino.rglob("extra.txt")], ["solo in B"])
        r = confronto.confronta(self.a, self.b, a_fondo=True)
        self.assertEqual((r["percentuale"], r["solo_a"], r["solo_b"], r["diversi"]), (100.0, [], [], []))

    def test_confronto_fermato_non_toglie(self):
        import threading
        from core import confronto
        stop = threading.Event()
        stop.set()
        r = confronto.confronta(self.a, self.b, annulla_evento=stop)
        self.assertTrue(r["incompleto"])
        with self.assertRaises(ValueError):
            confronto.piano_specchio(r, self.b, togli_extra=True)
        confronto.piano_specchio(r, self.b)                      # senza togliere resta permesso

    def test_copia_mai_sopra_un_file_comparso(self):
        from core import confronto
        r = confronto.confronta(self.a, self.b)
        azioni = confronto.piano_specchio(r, self.b)
        (self.b / "sub" / "nuovo.txt").write_text("comparso dopo")
        s = confronto.esegui_specchio(azioni)
        self.assertEqual(len(s["errori"]), 1)
        self.assertEqual((self.b / "sub" / "nuovo.txt").read_text(), "comparso dopo")

    def test_righe_spuntate(self):
        from core import confronto
        r = confronto.confronta(self.a, self.b)
        scelti = [("a", r["solo_a"][0][1], r["solo_a"][0][0]),
                  ("d", r["diversi"][0][1], r["diversi"][0][2]),
                  ("b", r["solo_b"][0][1], r["solo_b"][0][0])]
        self.assertEqual([x[0] for x in confronto.azioni_specchio(scelti, self.b)],
                         ["copia", "aggiorna", "togli"])

    def test_cli(self):
        from test_cli import esegui
        codice, out, _ = esegui("confronta", str(self.a), str(self.b), "--specchio", "--togli-extra")
        self.assertEqual(codice, 0)
        self.assertIn("1 da copiare, 1 da aggiornare, 1 da togliere", out)
        self.assertTrue((self.b / "extra.txt").exists())          # senza --applica niente si muove
        codice, out, _ = esegui("confronta", str(self.a), str(self.b), "--specchio", "--applica")
        self.assertEqual(codice, 0)
        self.assertIn("copiati: 1, aggiornati: 1, tolti: 0", out)
        self.assertTrue((self.b / "extra.txt").exists())


class TestArchivi(Base):
    def zip(self, nome, voci):
        import zipfile
        p = self.d / nome
        with zipfile.ZipFile(p, "w", zipfile.ZIP_DEFLATED) as z:
            for n, testo in voci:
                z.writestr(n, testo)
        return p

    def test_estrae_in_cartella_col_suo_nome(self):
        from core import archivi
        p = self.zip("foto.zip", [("a.txt", "uno"), ("sub/b.txt", "due")])
        self.assertEqual(archivi.controlla(p), {"tipo": "zip", "file": 2, "byte": 6})
        c, n = archivi.estrai(p)
        self.assertEqual((c, n), (self.d / "foto", 2))
        self.assertEqual((c / "sub" / "b.txt").read_text(), "due")
        c2, _ = archivi.estrai(p)                                # mai dentro una cartella che c'e' gia'
        self.assertEqual(c2, self.d / "foto (2)")
        self.assertTrue(p.exists())
        self.assertEqual([x.name for x in self.d.iterdir() if x.name.startswith(".orgtmp_")], [])

    def test_percorsi_che_escono_rifiutati(self):
        from core import archivi
        for cattivo in ("../fuori.txt", "/assoluto.txt", "C:/win.txt", "a/../../fuori.txt", "..\\fuori.txt"):
            p = self.zip("cattivo.zip", [("buono.txt", "x"), (cattivo, "male")])
            with self.assertRaises(archivi.ArchivioRifiutato, msg=cattivo):
                archivi.estrai(p)
            p.unlink()
        self.assertEqual(sorted(x.name for x in self.t.iterdir()), ["lavoro"])     # niente uscito
        self.assertEqual(list(self.d.iterdir()), [])

    def test_archivio_che_mente_sul_peso(self):
        import io
        from core import archivi
        resto = [3]
        with self.assertRaises(archivi.ArchivioRifiutato):
            archivi._scrivi(io.BytesIO(b"12345"), self.d / "x.bin", resto, None)

    def test_senza_spazio_non_comincia(self):
        from unittest import mock
        from core import archivi
        p = self.zip("grande.zip", [("a.txt", "uno")])
        finto = mock.Mock(free=10)
        with mock.patch.object(archivi.shutil, "disk_usage", return_value=finto):
            with self.assertRaises(archivi.ArchivioRifiutato):
                archivi.estrai(p)
        self.assertEqual([x.name for x in self.d.iterdir()], ["grande.zip"])

    def test_rovinato_non_va_nel_cestino(self):
        from core import archivi
        buono = self.zip("buono.zip", [("a.txt", "uno")])
        rotto = self.d / "rotto.zip"
        rotto.write_bytes(buono.read_bytes()[:40])
        r = archivi.esegui([buono, rotto], "estrai", cestina=True)
        self.assertEqual(len(r["fatti"]), 1)
        self.assertEqual(len(r["errori"]), 1)
        self.assertEqual(r["cestinati"], 1)
        self.assertTrue(rotto.exists())
        self.assertFalse(buono.exists())
        self.assertEqual(len(list(self.cestino.rglob("buono.zip"))), 1)

    def test_tar_salta_i_collegamenti(self):
        import io
        import tarfile
        from core import archivi
        p = self.d / "roba.tar.gz"
        with tarfile.open(p, "w:gz") as tf:
            dati = b"contenuto"
            m = tarfile.TarInfo("dir/a.txt")
            m.size = len(dati)
            tf.addfile(m, io.BytesIO(dati))
            link = tarfile.TarInfo("dir/link")
            link.type = tarfile.SYMTYPE
            link.linkname = "../../../fuori"
            tf.addfile(link)
        c, n = archivi.estrai(p)
        self.assertEqual((c.name, n), ("roba", 1))
        self.assertEqual([x.name for x in (c / "dir").iterdir()], ["a.txt"])

    def test_tar_con_percorso_che_esce(self):
        import io
        import tarfile
        from core import archivi
        p = self.d / "male.tar"
        with tarfile.open(p, "w") as tf:
            m = tarfile.TarInfo("../fuori.txt")
            m.size = 1
            tf.addfile(m, io.BytesIO(b"x"))
        with self.assertRaises(archivi.ArchivioRifiutato):
            archivi.estrai(p)

    def test_comprimi_e_cestina_solo_se_riuscito(self):
        import zipfile
        from core import archivi
        self.file("album/a.txt", "uno")
        self.file("album/sub/b.txt", "due")
        (self.d / "album" / "vuota").mkdir()
        r = archivi.esegui([self.d / "album"], "comprimi", cestina=True)
        self.assertEqual(r["errori"], [])
        z, n = r["fatti"][0][1], r["fatti"][0][2]
        self.assertEqual((z, n), (self.d / "album.zip", 2))
        with zipfile.ZipFile(z) as f:
            self.assertEqual(sorted(f.namelist()), ["a.txt", "sub/b.txt", "vuota/"])
        self.assertFalse((self.d / "album").exists())            # nel Cestino, zip verificato
        self.file("album/a.txt", "nuovo")
        z2, _ = archivi.comprimi(self.d / "album")               # mai sopra lo zip che c'e' gia'
        self.assertEqual(z2, self.d / "album (2).zip")

    def test_nome_cartella_e_tipo(self):
        from core import archivi
        self.assertEqual(archivi.nome_cartella(Path("foto.tar.gz")), "foto")
        self.assertEqual(archivi.nome_cartella(Path("a.b.ZIP")), "a.b")
        self.assertEqual(archivi.tipo(Path("x.TGZ")), "tar")
        self.assertIsNone(archivi.tipo(Path("x.pdf")))
        self.zip("uno.zip", [("a", "b")])
        self.file("no.txt")
        self.assertEqual([p.name for p in archivi.trova(self.d)], ["uno.zip"])


class TestImmagini(Base):
    def jpg(self, nome="foto.jpg", misura=(400, 200), gps=True):
        from PIL import Image
        p = self.d / nome
        img = Image.new("RGB", misura, (200, 30, 30))
        exif = Image.Exif()
        exif[0x010F] = "Marca"                                   # Make
        exif[0x0112] = 6                                         # orientamento: girata
        if gps:
            exif[0x8825] = {1: "N", 2: (45.0, 28.0, 0.0), 3: "E", 4: (9.0, 11.0, 0.0)}
        img.save(p, "JPEG", quality=90, exif=exif.tobytes())
        return p

    def test_via_la_posizione_senza_ricomprimere(self):
        from PIL import Image
        from core import immagini
        p = self.jpg()
        self.assertTrue(immagini.ha_gps(p))
        voci = [v for v in immagini.piano(self.d, dati="gps") if not v["salta"]]
        self.assertEqual([(v["cosa"], v["senza_perdita"], v["dest"].name) for v in voci],
                         [("via la posizione", True, "foto_nuova.jpg")])
        r = immagini.esegui(voci, dati="gps")
        self.assertEqual(r["errori"], [])
        nuovo = self.d / "foto_nuova.jpg"
        self.assertFalse(immagini.ha_gps(nuovo))
        with Image.open(p) as a, Image.open(nuovo) as b:
            self.assertEqual(a.tobytes(), b.tobytes())           # immagine identica, pixel per pixel
            self.assertEqual(b.getexif()[0x010F], "Marca")       # il resto dei dati resta
            self.assertEqual(b.getexif()[0x0112], 6)
        self.assertTrue(immagini.ha_gps(p))                      # originale mai toccato

    def test_via_tutti_i_dati_resta_solo_l_orientamento(self):
        from PIL import Image
        from core import immagini
        p = self.jpg()
        voci = [v for v in immagini.piano(self.d, dati="tutti") if not v["salta"]]
        immagini.esegui(voci, dati="tutti")
        with Image.open(self.d / "foto_nuova.jpg") as b:
            self.assertEqual(dict(b.getexif()), {0x0112: 6})
        self.assertNotIn(b"Marca", (self.d / "foto_nuova.jpg").read_bytes())
        self.assertIn(b"Marca", p.read_bytes())

    def test_riduce_e_cambia_formato_mai_ingrandisce(self):
        from PIL import Image
        from core import immagini
        self.jpg("grande.jpg", (400, 200), gps=False)
        self.jpg("piccola.jpg", (100, 50), gps=False)
        voci = immagini.piano(self.d, formato="WebP", lato_max=200)
        per_nome = {v["p"].name: v for v in voci}
        self.assertEqual((per_nome["grande.jpg"]["nw"], per_nome["grande.jpg"]["nh"]), (200, 100))
        self.assertEqual((per_nome["piccola.jpg"]["nw"], per_nome["piccola.jpg"]["nh"]), (100, 50))
        r = immagini.esegui(voci)
        self.assertEqual(r["errori"], [])
        with Image.open(self.d / "grande.webp") as b:
            self.assertEqual((b.format, b.size), ("WEBP", (200, 100)))
        self.assertTrue((self.d / "grande.jpg").exists())
        self.assertEqual(immagini.misura_nuova(100, 50, 0), (100, 50))

    def test_sostituisci_manda_l_originale_nel_cestino(self):
        from PIL import Image
        from core import immagini, sicuro
        self.jpg("a.jpg", (400, 200))
        img = Image.new("RGBA", (64, 64), (0, 0, 255, 0))
        img.save(self.d / "b.png")
        voci = [v for v in immagini.piano(self.d, formato="JPG", lato_max=100, sostituisci=True) if not v["salta"]]
        self.assertEqual(sorted(v["dest"].name for v in voci), ["a.jpg", "b.jpg"])
        r = immagini.esegui(voci, sostituisci=True)
        self.assertEqual(r["errori"], [])
        self.assertEqual(self.nomi(), ["a.jpg", "b.jpg"])
        with Image.open(self.d / "a.jpg") as a:
            self.assertEqual(a.size, (100, 50))
        with Image.open(self.d / "b.jpg") as b:
            self.assertEqual(b.getpixel((5, 5)), (255, 255, 255))   # trasparente = bianco, non nero
        self.assertEqual(sorted(p.name for p in self.cestino.rglob("*") if p.is_file()), ["a.jpg", "b.png"])
        self.assertEqual(len([x for x in sicuro.elenco_registri() if x["tipo"] == "cestino"]), 1)

    def test_gia_a_posto_animata_e_rotta_si_saltano(self):
        from PIL import Image
        from core import immagini
        self.jpg("ok.jpg", gps=False)
        (self.d / "rotta.png").write_bytes(b"non sono una immagine")
        f = [Image.new("RGB", (10, 10), (i * 90, 0, 0)) for i in range(3)]
        f[0].save(self.d / "anim.gif", save_all=True, append_images=f[1:])
        salti = {v["p"].name: v["salta"] for v in immagini.piano(self.d, dati="gps")}
        self.assertEqual(salti["ok.jpg"], "gia' a posto")
        self.assertTrue(salti["rotta.png"].startswith("non si apre"))
        self.assertEqual(salti["anim.gif"], "animata: non si tocca")
        with self.assertRaises(ValueError):
            immagini.piano(self.d, formato="BMP")

    def test_jpg_rovinato_non_si_scrive(self):
        from core import immagini
        with self.assertRaises(ValueError):
            immagini.jpeg_senza_dati(b"\xff\xd8\xff\xe1\xff\xff", b"", True)
        with self.assertRaises(ValueError):
            immagini.jpeg_senza_dati(b"PNG", b"", True)


class TestNomi(Base):
    def test_problema_e_nome_sistemato(self):
        from core import nomi
        self.assertEqual(nomi.problema("nota. "), "fine")
        self.assertEqual(nomi.problema("a:b.txt"), "carattere")
        self.assertEqual(nomi.problema("NUL.txt"), "riservato")
        self.assertIsNone(nomi.problema("normale.txt"))
        self.assertEqual(nomi.nome_sistemato("nota. "), "nota")
        self.assertEqual(nomi.nome_sistemato("a:b?.txt"), "a_b_.txt")
        self.assertEqual(nomi.nome_sistemato("con.txt"), "_con.txt")
        self.assertEqual(nomi.nome_sistemato(" . "), "senza nome")

    def crea(self, nome, testo="x"):
        """File con un nome che solo il percorso lungo sa scrivere su Windows."""
        from core import nomi
        p = nomi._lungo(str(self.d / "x"))[:-1] + nome
        with open(p, "w") as f:
            f.write(testo)
        return p

    def test_trova_e_sistema_il_punto_finale(self):
        from core import nomi
        self.crea("nota.")
        self.file("nota", "occupato")
        self.file("vuoto.txt", "")
        self.file("buono.txt")
        trovati = {(v["nome"], v["problema"]) for v in nomi.cerca(self.d)}
        self.assertEqual(trovati, {("nota.", "fine"), ("vuoto.txt", "vuoto")})
        r = nomi.sistema(nomi.cerca(self.d))
        self.assertEqual(r["errori"], [])
        self.assertEqual(r["cestinati"], 1)
        self.assertEqual(sorted(os.listdir(self.d)), ["buono.txt", "nota", "nota (2)"])
        self.assertEqual((self.d / "nota").read_text(), "occupato")   # mai sopra un altro file
        self.assertEqual((self.d / "nota (2)").read_text(), "x")
        self.assertEqual(nomi.cerca(self.d), [])

    def test_percorso_lungo_segnalato_non_toccato(self):
        from core import nomi
        lunga = nomi._lungo(str(self.d))
        for _ in range(6):
            lunga = os.path.join(lunga, "c" * 50)
        os.makedirs(lunga)
        with open(os.path.join(lunga, "file.txt"), "w") as f:
            f.write("x")
        try:
            trovati = [v for v in nomi.cerca(self.d) if v["problema"] == "lungo"]
            self.assertTrue(any(v["nome"] == "file.txt" for v in trovati))
            r = nomi.sistema(trovati)
            self.assertEqual(len(r["errori"]), len(trovati))
            self.assertTrue(os.path.exists(os.path.join(lunga, "file.txt")))
        finally:
            import shutil
            shutil.rmtree(nomi._lungo(str(self.d / ("c" * 50))))

    def test_cartella_e_file_dentro_dal_fondo(self):
        from core import nomi
        base = nomi._lungo(str(self.d))
        os.mkdir(os.path.join(base, "dir "))
        with open(os.path.join(base, "dir ", "f."), "w") as f:
            f.write("x")
        r = nomi.sistema([v for v in nomi.cerca(self.d) if v["problema"] == "fine"])
        self.assertEqual(r["errori"], [])
        self.assertEqual((self.d / "dir" / "f").read_text(), "x")


class TestCliNuovi(Base):
    def test_archivi(self):
        import zipfile
        from test_cli import esegui
        with zipfile.ZipFile(self.d / "uno.zip", "w") as z:
            z.writestr("a.txt", "x")
        (self.d / "rotto.zip").write_bytes(b"PK niente")
        codice, out, _ = esegui("archivi", "estrai", str(self.d))
        self.assertEqual(codice, 1)                              # un archivio rifiutato = da guardare
        self.assertIn("1 da estrarre, 1 rifiutati", out)
        self.assertFalse((self.d / "uno").exists())              # senza --applica niente
        esegui("archivi", "estrai", str(self.d), "--applica", "--cestina")
        self.assertEqual((self.d / "uno" / "a.txt").read_text(), "x")
        self.assertFalse((self.d / "uno.zip").exists())
        self.assertTrue((self.d / "rotto.zip").exists())
        codice, out, _ = esegui("archivi", "comprimi", str(self.d), "--applica")
        self.assertEqual(codice, 0)
        self.assertTrue((self.d / "uno.zip").exists() and (self.d / "uno").exists())

    def test_immagini(self):
        from PIL import Image
        from test_cli import esegui
        Image.new("RGB", (300, 100), (1, 2, 3)).save(self.d / "a.png")
        codice, out, _ = esegui("immagini", str(self.d), "--formato", "JPG", "--lato", "150")
        self.assertEqual(codice, 0)
        self.assertIn("1 da fare, 0 saltate", out)
        self.assertEqual(self.nomi(), ["a.png"])
        codice, out, _ = esegui("immagini", str(self.d), "--formato", "JPG", "--lato", "150", "--applica")
        self.assertEqual(codice, 0)
        with Image.open(self.d / "a.jpg") as img:
            self.assertEqual(img.size, (150, 50))
        self.assertEqual(esegui("immagini", str(self.d), "--qualita", "5")[0], 1)

    def test_nomi(self):
        from core import nomi
        from test_cli import esegui
        with open(nomi._lungo(str(self.d / "x"))[:-1] + "nota.", "w") as f:
            f.write("x")
        self.file("vuoto.txt", "")
        codice, out, _ = esegui("nomi", str(self.d))
        self.assertEqual(codice, 0)
        self.assertIn("1 trovati", out)                          # i vuoti solo con --vuoti
        esegui("nomi", str(self.d), "--vuoti", "--applica")
        self.assertEqual(sorted(os.listdir(self.d)), ["nota"])

    def test_pianificabili(self):
        from core import pianifica
        pianifica.controlla_comando(["archivi", "estrai", str(self.d)])
        pianifica.controlla_comando(["immagini", str(self.d), "--dati", "gps"])
        pianifica.controlla_comando(["nomi", str(self.d)])
        pianifica.controlla_comando(["confronta", str(self.d), str(self.t), "--specchio"])
        for comando in (["archivi", "estrai", str(self.d), "--applica"],
                        ["confronta", str(self.d), str(self.t), "--specchio", "--applica"]):
            with self.assertRaises(ValueError):                  # la pianificazione guarda, non agisce
                pianifica.controlla_comando(comando)


class TestImpostazioni(Base):
    def test_generali_e_valori_sbagliati(self):
        from core import impostazioni, sicuro
        self.assertTrue(impostazioni.generale("ricorda"))
        impostazioni.metti_generale("ricorda", False)
        self.assertFalse(impostazioni.generale("ricorda"))
        with self.assertRaises(ValueError):
            impostazioni.metti_generale("ricorda", "si")
        with self.assertRaises(ValueError):
            impostazioni.metti_generale("inventata", True)
        impostazioni.metti("avviso_versione", "testo messo a mano")
        self.assertTrue(impostazioni.generale("avviso_versione"))       # forma sbagliata = valore di fabbrica
        f = sicuro.cartella_dati() / "impostazioni.json"
        f.write_text("{ rotto", encoding="utf-8")
        self.assertEqual(impostazioni.leggi(), {})
        impostazioni.metti_generale("ricorda", False)                    # riparte, e tiene la copia del rotto
        self.assertTrue(f.with_suffix(".rotto").exists())

    def test_non_tocca_tema_e_chiave(self):
        import tema
        from core import impostazioni, sicuro
        tema.salva_valore(sicuro.cartella_dati(), "tmdb", "chiave-finta")
        impostazioni.salva_preimpostata("Rinomina", "vacanze", {"pre": "2026_"})
        self.assertEqual(tema.leggi_valore(sicuro.cartella_dati(), "tmdb"), "chiave-finta")

    def test_preimpostate_per_sezione_e_profili(self):
        from core import impostazioni
        impostazioni.salva_preimpostata("Rinomina", "  vacanze   2026 ", {"pre": "x", "sotto": True, "caso": 2,
                                                                          "strano": [1, 2], 5: "no"})
        self.assertEqual(impostazioni.preimpostate("Rinomina"), {"vacanze 2026": {"pre": "x", "sotto": True, "caso": 2}})
        self.assertEqual(impostazioni.preimpostate("Duplicati"), {})
        for cattivo in ("", "   ", "x" * 41, "a" + chr(7) + "b"):
            with self.assertRaises(ValueError):
                impostazioni.salva_preimpostata("Rinomina", cattivo, {})
        impostazioni.togli_preimpostata("Rinomina", "vacanze 2026")
        self.assertEqual(impostazioni.preimpostate("Rinomina"), {})
        impostazioni.salva_profilo("lavoro", {"Rinomina": {"pre": "a"}, "Sposta": {"copia": True}})
        impostazioni.salva_ultime({"Sposta": {"copia": False}})
        self.assertEqual(impostazioni.profili()["lavoro"]["Sposta"], {"copia": True})
        self.assertEqual(impostazioni.ultime(), {"Sposta": {"copia": False}})
        impostazioni.togli_profilo("lavoro")
        self.assertEqual(impostazioni.profili(), {})

    def test_file_modificato_a_mano(self):
        from core import impostazioni
        impostazioni.metti("preimpostate", {"Rinomina": "non un dizionario", "Sposta": {"a": "non valori"}})
        impostazioni.metti("profili", ["lista"])
        impostazioni.metti("ultime", {"Sposta": {"copia": {"dentro": 1}, "est": "x" * 5000}})
        self.assertEqual(impostazioni.preimpostate("Rinomina"), {})
        self.assertEqual(impostazioni.preimpostate("Sposta"), {"a": {}})
        self.assertEqual(impostazioni.profili(), {})
        self.assertEqual(impostazioni.ultime(), {"Sposta": {"est": "x" * 2000}})


class TestVersione(Base):
    def test_confronto_di_versioni(self):
        from core import versione
        self.assertTrue(versione.piu_nuova("0.10.0", "0.9.1"))           # 10 > 9: numeri, non testo
        self.assertFalse(versione.piu_nuova("0.9.1", "0.9.1"))
        self.assertFalse(versione.piu_nuova("0.9.0", "0.10.0"))
        self.assertFalse(versione.piu_nuova("boh", "0.1.0"))

    def test_risposta_del_sito_presa_solo_se_in_forma(self):
        from core import versione
        sha = "a" * 64
        buona = ('{"versione": "0.11.0", "sha256": {"windows": "%s", "linux": "ZZ", "altro": "%s"}, '
                 '"messaggio": "<b>clicca qui</b>"}' % (sha, sha)).encode()
        self.assertEqual(versione.leggi_risposta(buona), {"versione": "0.11.0", "sha256": {"windows": sha}})
        for cattiva in (b"", b"<html>", b"[1]", b'{"versione": 3}', b'{"versione": "1.0.0\\nfalso"}',
                        b'{"versione": "1.0"}', b"\xff\xfe"):
            self.assertIsNone(versione.leggi_risposta(cattiva), cattiva)

    def test_una_volta_al_giorno_e_spegnibile(self):
        from unittest import mock
        from core import impostazioni, versione
        self.assertTrue(versione.da_controllare(1000.0))
        nuova = {"versione": "9.0.0", "sha256": {}}
        with mock.patch.object(versione, "scarica", return_value=nuova) as s:
            self.assertEqual(versione.controlla("0.10.0"), nuova)
            self.assertIsNone(versione.controlla("0.10.0"))              # gia' controllato oggi
            self.assertEqual(s.call_count, 1)
            self.assertEqual(versione.controlla("0.10.0", forza=True), nuova)
            self.assertIsNone(versione.controlla("9.0.0", forza=True))   # non piu' nuova
        impostazioni.metti("ultimo_controllo", 0)
        impostazioni.metti_generale("avviso_versione", False)
        self.assertFalse(versione.da_controllare())

    def test_senza_rete_nei_collaudi(self):
        from core import versione
        os.environ["ORGANIZER_SENZA_RETE"] = "1"
        self.assertIsNone(versione.scarica("0.10.0"))


class TestEsporta(Base):
    def test_csv_e_formule(self):
        import csv
        from core import esporta
        f = self.d / "elenco.csv"
        n = esporta.scrivi_csv(f, ("file", "peso"), [("=cmd|' /C calc'!A0", "1 KB"), ("normale; con punto e virgola", 2),
                                                     ("-meno", None), ("@x", "+1")])
        self.assertEqual(n, 4)
        with open(f, encoding="utf-8-sig", newline="") as h:
            righe = list(csv.reader(h, delimiter=";"))
        self.assertEqual(righe[0], ["file", "peso"])
        self.assertEqual(righe[1][0], "'=cmd|' /C calc'!A0")
        self.assertEqual(righe[2], ["normale; con punto e virgola", "2"])
        self.assertEqual(righe[3], ["'-meno", ""])
        self.assertEqual(righe[4], ["'@x", "'+1"])
        self.assertEqual(self.nomi(), ["elenco.csv"])


@unittest.skipUnless(os.name == "nt", "menu di Esplora risorse: solo Windows")
class TestMenuEsplora(Base):
    def test_mette_e_toglie_solo_le_sue_chiavi(self):
        import uuid
        import winreg
        from core import menu_esplora
        base = rf"Software\OrganizerCollaudo_{uuid.uuid4().hex[:8]}"
        try:
            self.assertFalse(menu_esplora.attivo(base))
            menu_esplora.metti([r"C:\Programmi con spazi\Organizer.exe"], "", base)
            self.assertTrue(menu_esplora.attivo(base))
            with winreg.OpenKey(winreg.HKEY_CURRENT_USER, rf"{base}\Directory\shell\Organizer\command") as k:
                self.assertEqual(winreg.QueryValueEx(k, None)[0],
                                 r'"C:\Programmi con spazi\Organizer.exe" apri "%1"')
            menu_esplora.togli(base)
            self.assertFalse(menu_esplora.attivo(base))
            menu_esplora.togli(base)                                     # due volte: nessun errore
            with self.assertRaises(ValueError):
                menu_esplora.comando(['C:\\a"b.exe'], "%1")
        finally:
            for chiave in (r"Directory\Background\shell", r"Directory\Background", r"Directory\shell", "Directory", ""):
                try:
                    winreg.DeleteKey(winreg.HKEY_CURRENT_USER, rf"{base}\{chiave}".rstrip("\\"))
                except OSError:
                    pass


class TestFinestraImpostazioni(Base):
    def test_campi_ricordati_preimpostate_e_cartella_aperta(self):
        import runpy
        from core import impostazioni
        os.environ["ORGANIZER_SENZA_RETE"] = "1"
        m = runpy.run_path(str(Path(__file__).resolve().parents[1] / "organizer_file.pyw"), run_name="prova")
        app = m["App"]()
        try:
            app.update()
            per_nome = {app._sezione(s): s for s in app.schede}
            sposta_ = per_nome["Sposta"]
            sposta_.sorg.set(str(self.d))
            sposta_.copia.set(True)
            sposta_.modo.set(list(sposta_.modo.combo.cget("values"))[2])
            v = sposta_.valori()
            self.assertEqual((v["sorg"], v["copia"], v["modo"]), (str(self.d), True, 2))
            self.assertNotIn("chiave", per_nome["Media"].valori())       # la chiave TMDB non finisce nei profili
            self.assertEqual(per_nome["Impostazioni"].valori(), {})
            impostazioni.salva_preimpostata("Sposta", "mia", v)
            app.chiudi()                                                 # ricorda i campi di ogni sezione
        finally:
            try:
                app.destroy()
            except Exception:
                pass
        self.assertEqual(impostazioni.ultime()["Sposta"]["modo"], 2)
        app = m["App"](str(self.t))                                      # riaperta da «Apri con Organizer»
        try:
            app.update()
            per_nome = {app._sezione(s): s for s in app.schede}
            sposta_ = per_nome["Sposta"]
            self.assertTrue(sposta_.copia.get())                         # ricordato
            self.assertEqual(sposta_.modo.get(), list(sposta_.modo.combo.cget("values"))[2])
            self.assertEqual(sposta_.sorg.get(), str(self.t))            # la cartella aperta vince su quella ricordata
            self.assertEqual(per_nome["Rinomina"].cartella.get(), str(self.t))
            sposta_.copia.set(False)
            sposta_.metti_valori({"copia": "non un si/no", "modo": 99, "sorg": 5, "inventato": 1})
            self.assertFalse(sposta_.copia.get())                        # valori in forma sbagliata: ignorati
            self.assertEqual(sposta_.sorg.get(), str(self.t))
            sposta_.metti_valori(impostazioni.preimpostate("Sposta")["mia"])
            self.assertTrue(sposta_.copia.get())
            self.assertEqual(sposta_.sorg.get(), str(self.d))
            self.assertEqual(app.tutte_le_sezioni()["Sposta"]["copia"], True)
        finally:
            app.destroy()


if __name__ == "__main__":
    unittest.main()
