# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Collaudi di film/serie e raccolte. Niente rete: le risposte online sono finte."""
import json
import sys
import unittest
import zipfile
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
sys.path.insert(0, str(Path(__file__).resolve().parent))

from test_core import Base  # noqa: E402


class TestVideo(Base):
    def test_riconoscimento(self):
        from core import media
        i = media.analizza("Dune.Part.Two.2024.1080p.WEB-DL.x264.mkv")
        self.assertEqual((i.tipo, i.titolo, i.anno), ("film", "Dune Part Two", "2024"))
        self.assertEqual((media.analizza("1917 (2019).mkv").titolo, media.analizza("1917 (2019).mkv").anno),
                         ("1917", "2019"))
        i = media.analizza("The_Office_S02E03E04_720p.mkv")
        self.assertEqual((i.tipo, i.titolo, i.stagione, i.episodio, i.episodio2), ("serie", "The Office", 2, 3, 4))
        i = media.analizza(self.d / "Dark" / "Season 1" / "1x02.mkv")
        self.assertEqual((i.titolo, i.stagione, i.episodio), ("Dark", 1, 2))

    def test_riordino_con_sottotitoli_e_annulla(self):
        from core import media, sicuro
        self.file("Dune.2021.1080p.mkv")
        self.file("Dune.2021.1080p.it.srt")
        self.file("Dark.S01E02.mkv")
        piano = media.piano_riordino(self.d)
        self.assertEqual(media.esegui_riordino(piano), 3)
        self.assertTrue((self.d / "Dune (2021)/Dune (2021).it.srt").exists())
        self.assertTrue((self.d / "Dark/Season 01/Dark - S01E02.mkv").exists())
        self.assertEqual(media.piano_riordino(self.d), [])
        sicuro.annulla_registro(sicuro.elenco_registri()[0]["file"])
        self.assertEqual(self.nomi(), ["Dark.S01E02.mkv", "Dune.2021.1080p.it.srt", "Dune.2021.1080p.mkv"])

    def test_doppione_non_si_sovrascrive(self):
        from core import media
        self.file("a/Dune.2021.mkv", "uno")
        self.file("b/Dune 2021 720p.mkv", "due")
        piano = media.piano_riordino(self.d)
        self.assertEqual(sorted(bool(s.nota) for s in piano), [False, True])
        self.assertEqual(media.esegui_riordino(piano), 1)
        self.assertEqual(len(list(self.d.rglob("*.mkv"))), 2)

    def test_titolo_ostile_resta_dentro(self):
        from core import media
        for cattivo in ("..", "../../x", "CON", "a/b\\c:d", ""):
            n = media.nome_sicuro(cattivo)
            self.assertNotIn("/", n)
            self.assertNotIn("\\", n)
            self.assertNotIn(n, ("", ".", "..", "CON"))

    def test_controllo(self):
        from core import media
        self.file("Dark.S01E01.mkv")
        self.file("Dark.S01E03.mkv")
        self.assertIn("episodi mancanti: 2", [p for _, p in media.controllo(self.d)])

    def test_csv_senza_formule(self):
        from core import media
        f = media.esporta_csv([("=1+1", "ok")], ("a", "b"), self.d / "x.csv")
        self.assertIn("'=1+1", Path(f).read_text(encoding="utf-8-sig"))


class TestTmdb(Base):
    def test_nfo_e_chiave_mai_negli_errori(self):
        import urllib.error
        from core import media, tmdb
        v = self.file("Dune (2021).mkv")
        api = tmdb.Tmdb("0" * 32)
        api.dettagli = lambda t, i: {"title": "Dune", "release_date": "2021-09-15", "id": 1, "overview": "x\x01<y>",
                                     "poster_path": "/../cattivo.jpg"}
        self.assertEqual(tmdb.scarica_dati(api, media.analizza(v), 1), ["Dune (2021).nfo"])
        self.assertEqual(media.info_con_nfo(v).titolo, "Dune")
        errore = urllib.error.HTTPError("https://x?api_key=" + "0" * 32, 401, "no", {}, None)
        with mock.patch("urllib.request.urlopen", side_effect=errore):
            with self.assertRaises(ValueError) as c:
                tmdb.Tmdb("0" * 32).chiedi("/search/movie", query="x")
        self.assertNotIn("0" * 32, str(c.exception))
        with self.assertRaises(ValueError):
            tmdb.Tmdb("corta")


class TestRaccolte(Base):
    def test_libro_e_copertina(self):
        from core import media, raccolte
        self.file("in/Frank Herbert - Dune.mobi")
        self.file("in/cover.jpg")
        media.esegui_riordino(raccolte.piano_riordino(self.d, "libri"))
        self.assertTrue((self.d / "Frank Herbert/Dune/Dune - Frank Herbert.mobi").exists())
        self.assertTrue((self.d / "Frank Herbert/Dune/cover.jpg").exists())

    def test_musica_senza_tag_resta_ferma(self):
        from core import raccolte
        self.file("brano.mp3")
        piano = raccolte.piano_riordino(self.d, "musica")
        self.assertEqual(piano[0].nota, "mancano i tag artista/album")

    def test_musica_con_tag(self):
        from core import raccolte
        e = raccolte.Elemento(self.d / "x.flac", "musica", titolo="Something", autore="The Beatles",
                              album="Abbey Road", anno="1969", numero=2)
        a, _ = raccolte.destinazione_di(e, self.d)
        self.assertEqual(a.relative_to(self.d).as_posix(), "The Beatles/Abbey Road (1969)/02 - Something.flac")

    def test_fumetti(self):
        from core import media, raccolte
        for n in ("Berserk v01.cbz", "Berserk_v03.cbz", "Saga #012 (2013).cbr"):
            self.file(n)
        self.assertIn("mancano: 2", [p for c, p in raccolte.controllo(self.d, "fumetti") if "Berserk - volume" in c])
        media.esegui_riordino(raccolte.piano_riordino(self.d, "fumetti"))
        self.assertTrue((self.d / "Berserk/Berserk v03.cbz").exists())
        self.assertTrue((self.d / "Saga/Saga #012.cbr").exists())

    def test_foto_per_data(self):
        from core import raccolte
        import os
        import time
        f = self.file("IMG_1.jpg")
        quando = time.mktime((2024, 5, 10, 12, 0, 0, 0, 0, -1))
        os.utime(f, (quando, quando))
        self.assertEqual(raccolte.piano_riordino(self.d, "foto")[0].a, self.d / "2024" / "2024-05" / "IMG_1.jpg")


class TestOnline(Base):
    def test_host_consentiti(self):
        from core import online
        for url in ("http://openlibrary.org/x", "https://openlibrary.org.evil.test/x", "file:///etc/passwd",
                    "https://127.0.0.1/"):
            with self.assertRaises(ValueError):
                online.scarica(url)

    def test_comicinfo_originale_al_cestino(self):
        from core import online, raccolte
        f = self.d / "Berserk v01.cbz"
        with zipfile.ZipFile(f, "w") as z:
            z.writestr("1.jpg", "x")
        e = raccolte.leggi(f, "fumetti")
        c = {"titolo": "Berserk", "anno": "1989", "autore": "Miura", "trama": "a<b", "generi": ["Azione"]}
        self.assertTrue(online.metti_comicinfo(f, online.comicinfo(c, e)))
        self.assertEqual(raccolte.leggi(f, "fumetti").anno, "1989")
        self.assertEqual(len(list(self.cestino.iterdir())), 1)
        self.assertFalse(online.metti_comicinfo(f, b"<ComicInfo/>"))

    def test_libro_non_sovrascrive(self):
        from core import online, raccolte
        f = self.file("Dune.epub")
        self.file("metadata.opf", "mio")
        e = raccolte.Elemento(f, "libri", titolo="Dune")
        with mock.patch.object(online, "scarica", return_value=json.dumps({"description": "t"}).encode()):
            c = {"id": "/works/OL1W", "titolo": "Dune", "autore": "H", "anno": "1965", "copertina": None}
            self.assertEqual(online.scarica_dati(e, c, True), [])
        self.assertEqual((self.d / "metadata.opf").read_text(encoding="utf-8"), "mio")


if __name__ == "__main__":
    unittest.main()
