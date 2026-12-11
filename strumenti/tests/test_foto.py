# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Foto simili: impronta dHash, gruppi, tenuta la piu' grande, cache, ricontrollo prima del Cestino."""
import random
import sys
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from PIL import Image, ImageDraw  # noqa: E402

from core import duplicati, foto  # noqa: E402
from test_cli import esegui  # noqa: E402
from test_core import Base  # noqa: E402


def scena(seme, lato=240):
    """Immagine con macchie di forma e luminosita' casuali: due semi = due foto diverse."""
    r = random.Random(seme)
    im = Image.new("RGB", (lato, lato), (r.randrange(256),) * 3)
    d = ImageDraw.Draw(im)
    for _ in range(14):
        x, y = r.randrange(lato), r.randrange(lato)
        d.ellipse((x, y, x + r.randrange(30, 120), y + r.randrange(30, 120)),
                  fill=tuple(r.randrange(256) for _ in range(3)))
    return im


class TestFoto(Base):
    def salva(self, rel, im, **kw):
        p = self.d / rel
        p.parent.mkdir(parents=True, exist_ok=True)
        im.save(p, **kw)
        return p

    def test_gruppo_tiene_la_piu_grande(self):
        a = scena(1)
        grande = self.salva("grande.png", a.resize((300, 300)))
        piccola = self.salva("piccola.png", a.resize((120, 120)))
        jpg = self.salva("compressa.jpg", a, quality=40)
        altra = self.salva("altra.png", scena(2))
        g = foto.simili(self.d)
        self.assertEqual(len(g), 1)
        self.assertEqual(set(g[0].elementi), {grande, piccola, jpg})
        self.assertEqual(g[0].tieni, grande)
        self.assertNotIn(altra, g[0].elementi)
        self.assertEqual(g[0].note[piccola], "120x120")

    def test_soglia_zero_solo_identiche(self):
        a = scena(3)
        self.salva("a.png", a)
        self.salva("b.png", a)
        self.salva("c.jpg", a, quality=30)
        g = foto.simili(self.d, soglia=0)
        for gr in g:                                   # jpg puo' scostarsi: a e b restano insieme
            self.assertTrue(len(gr.elementi) >= 2)
        self.assertTrue(any({p.name for p in gr.elementi} >= {"a.png", "b.png"} for gr in g))

    def test_risoluzione_vera_dei_jpeg_grandi(self):
        """draft() riduce la misura letta: la risoluzione salvata deve essere quella vera."""
        a = scena(9, 400)
        self.salva("grande.jpg", a, quality=90)
        self.salva("media.jpg", a.resize((200, 200)), quality=90)
        g = foto.simili(self.d)
        self.assertEqual(g[0].tieni.name, "grande.jpg")
        self.assertEqual(g[0].note[g[0].tieni], "400x400")

    def test_togli_manda_al_cestino_solo_le_piccole(self):
        a = scena(4)
        grande = self.salva("g.png", a)
        piccola = self.salva("p.png", a.resize((100, 100)))
        g = foto.simili(self.d)
        n, err = duplicati.togli(g)
        self.assertEqual((n, err), (1, []))
        self.assertTrue(grande.exists() and not piccola.exists())

    def test_ricontrollo_se_la_foto_cambia(self):
        a = scena(5)
        self.salva("g.png", a)
        piccola = self.salva("p.png", a.resize((100, 100)))
        g = foto.simili(self.d)
        self.salva("p.png", scena(6, 100))               # sostituita da un'altra foto
        n, err = duplicati.togli(g)
        self.assertEqual(n, 0)
        self.assertTrue(piccola.exists())
        self.assertEqual(len(err), 1)

    def test_file_rotti_saltati_e_cache(self):
        a = scena(7)
        self.salva("g.png", a)
        self.salva("p.png", a.resize((90, 90)))
        (self.d / "rotta.jpg").write_bytes(b"non e' una foto")
        self.assertEqual(len(foto.simili(self.d)), 1)
        with mock.patch.object(foto, "dhash", side_effect=AssertionError("riletta")):
            self.assertEqual(len(foto.simili(self.d)), 1)   # seconda volta: tutto dalla cache

    def test_cli_anteprima_e_applica(self):
        a = scena(8)
        self.salva("g.png", a)
        p = self.salva("p.png", a.resize((100, 100)))
        codice, out, _ = esegui("duplicati", "foto", str(self.d))
        self.assertEqual(codice, 0)
        self.assertTrue(p.exists())
        esegui("duplicati", "foto", str(self.d), "--applica")
        self.assertFalse(p.exists())


if __name__ == "__main__":
    unittest.main()
