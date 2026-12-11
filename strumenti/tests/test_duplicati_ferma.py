# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Duplicati: avanzamento anche durante la lettura intera e Ferma a meta' di un file."""
import os
import sys
import tempfile
import threading
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from core import duplicati  # noqa: E402


class Ferma(unittest.TestCase):
    def setUp(self):
        self._t = tempfile.TemporaryDirectory()
        self.d = Path(self._t.name)
        dati = os.urandom(3 << 20)
        for n in ("a.bin", "b.bin"):
            (self.d / n).write_bytes(dati)
        for n in ("c.txt", "d.txt"):
            (self.d / n).write_bytes(b"piccolo")
        for p in ("p1", "p2"):
            (self.d / p / "x").mkdir(parents=True)
            (self.d / p / "x" / "g.bin").write_bytes(dati)

    def tearDown(self):
        self._t.cleanup()

    def piatta(self, **kw):
        return duplicati.per_contenuto(self.d, False, **kw)

    def test_avanzamento_in_mb(self):
        visti = []
        g = self.piatta(avanzamento=lambda *a: visti.append(a))
        self.assertEqual(len(g), 2)
        mb = [a for a in visti if len(a) == 3]
        self.assertEqual(mb[-1], (6, 6, "MB"))
        self.assertGreater(len(mb), 3)

    def test_piccoli_letti_una_volta(self):
        with mock.patch.object(duplicati, "_hash", wraps=duplicati._hash) as h:
            self.piatta()
        interi = [c.args[0].name for c in h.call_args_list if not c.args[1]]
        self.assertEqual(sorted(interi), ["a.bin", "b.bin"])

    def test_ferma_a_meta_file(self):
        stop = threading.Event()
        visti = []

        def av(*a):
            visti.append(a)
            if len(a) == 3:
                stop.set()
        g = self.piatta(annulla_evento=stop, avanzamento=av)
        self.assertEqual([x.elementi[0].suffix for x in g], [".txt"])    # il grande non confrontato
        self.assertEqual(len([a for a in visti if len(a) == 3]), 1)      # fermo al primo blocco

    def test_cartelle_e_nomi_si_fermano(self):
        stop = threading.Event()
        stop.set()
        with self.assertRaises(InterruptedError):
            duplicati._hash(self.d / "a.bin", False, stop)
        self.assertEqual(duplicati.cartelle_doppie(self.d / "p1", self.d / "p2", annulla_evento=stop), [])
        (self.d / "a (1).bin").write_bytes((self.d / "a.bin").read_bytes())
        self.assertEqual(duplicati.per_nome(self.d, False, annulla_evento=stop), [])

    def test_ferma_durante_il_ricontrollo_non_cestina(self):
        g = self.piatta()
        stop = threading.Event()
        vero = duplicati._ancora_doppio

        def premi(gr, p, ev=None):
            stop.set()
            return vero(gr, p, ev)
        with mock.patch.object(duplicati, "_ancora_doppio", premi), \
                mock.patch.object(duplicati, "cestino") as via:
            fatti, errori = duplicati.togli(g, annulla_evento=stop)
        self.assertEqual((fatti, errori, via.call_count), (0, [], 0))


if __name__ == "__main__":
    unittest.main()
