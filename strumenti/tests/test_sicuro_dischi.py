# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Cestino sui dischi che non l'hanno e spostamenti fra dischi: mai perdere, mai mezzi file."""
import os
import stat
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
from core import sicuro, sposta  # noqa: E402


class Dischi(unittest.TestCase):
    def setUp(self):
        self._t = tempfile.TemporaryDirectory()
        self.d = Path(self._t.name)
        self.da = self.d / "film.mkv"
        self.da.write_bytes(b"x" * 100_000)
        self.a = self.d / "altro" / "film.mkv"
        self.a.parent.mkdir()
        self.env = mock.patch.dict(os.environ, {"ORGANIZER_DATI": str(self.d / "dati"),
                                                "ORGANIZER_CESTINO_PROVA": str(self.d / "cestino")})
        self.env.start()

    def tearDown(self):
        self.env.stop()
        for f in self.d.rglob("*"):
            if f.is_file():
                os.chmod(f, stat.S_IWRITE | stat.S_IREAD)
        self._t.cleanup()

    def altro_disco(self):
        return mock.patch.object(sicuro, "stesso_disco", return_value=False)

    def avanzi(self):
        return list(self.a.parent.iterdir())

    def test_senza_cestino_non_cancella(self):
        with mock.patch.object(sicuro, "senza_cestino", return_value=True):
            with self.assertRaises(OSError):
                sicuro.cestino(self.da)
        self.assertTrue(self.da.exists())
        self.assertFalse((self.d / "cestino").exists())

    @unittest.skipUnless(os.name == "nt", "solo Windows")
    def test_tipo_di_disco(self):
        self.assertFalse(sicuro.senza_cestino(self.da))
        with mock.patch("ctypes.windll.kernel32.GetDriveTypeW", return_value=4):
            self.assertTrue(sicuro.senza_cestino(self.da))

    def test_sposta_fra_dischi(self):
        with self.altro_disco():
            sicuro.sposta_file(self.da, self.a)
        self.assertFalse(self.da.exists())
        self.assertEqual(self.a.stat().st_size, 100_000)
        self.assertEqual(self.avanzi(), [self.a])

    def test_copia_interrotta(self):
        def a_meta(da, tmp):
            Path(tmp).write_bytes(b"x" * 10)
            raise OSError("disco pieno")
        with self.altro_disco(), mock.patch("shutil.copy2", a_meta):
            fatti, errori, _ = sposta.esegui([(self.da, self.a)])
        self.assertEqual((fatti, len(errori)), (0, 1))
        self.assertEqual(self.da.stat().st_size, 100_000)
        self.assertEqual(self.avanzi(), [])

    def test_copia_corta(self):
        with self.altro_disco(), mock.patch("shutil.copy2", lambda da, tmp: Path(tmp).write_bytes(b"x")):
            with self.assertRaises(OSError):
                sicuro.sposta_file(self.da, self.a)
        self.assertTrue(self.da.exists())
        self.assertEqual(self.avanzi(), [])

    def test_originale_non_cancellabile(self):
        os.chmod(self.da, stat.S_IREAD)
        vero = os.unlink

        def unlink(p, *a, **k):
            if Path(p) == self.da:
                raise PermissionError("in uso")
            vero(p, *a, **k)
        with self.altro_disco(), mock.patch("os.unlink", unlink):
            with self.assertRaises(PermissionError):
                sicuro.sposta_file(self.da, self.a)
        self.assertTrue(self.da.exists())
        self.assertEqual(self.avanzi(), [])

    def test_sola_lettura_va_sul_disco(self):
        os.chmod(self.da, stat.S_IREAD)
        with self.altro_disco(), mock.patch("os.fsync") as f:
            sicuro.sposta_file(self.da, self.a, copia=True)
        self.assertEqual(f.call_count, 1)
        self.assertFalse(self.a.stat().st_mode & stat.S_IWRITE)   # os.access mente a root

    @unittest.skipUnless(os.name == "nt", "solo Windows")
    def test_cestino_spento_o_piccolo(self):
        for valori, atteso in (({"NukeOnDelete": 1}, True), ({"MaxCapacity": 0}, True),
                               ({"MaxCapacity": 10, "NukeOnDelete": 0}, False)):
            nomi = list(valori.items())
            with mock.patch("winreg.OpenKey"),                     mock.patch("winreg.QueryInfoKey", return_value=(0, len(nomi), 0)),                     mock.patch("winreg.EnumValue", lambda k, i: (*nomi[i], 4)):
                self.assertEqual(sicuro.senza_cestino(self.da), atteso, valori)

    def test_mai_sopra(self):
        self.a.write_bytes(b"mio")
        for altro in (True, False):
            with mock.patch.object(sicuro, "stesso_disco", return_value=not altro):
                with self.assertRaises(FileExistsError):
                    sicuro.sposta_file(self.da, self.a)
        self.assertEqual(self.a.read_bytes(), b"mio")
        self.assertTrue(self.da.exists())


if __name__ == "__main__":
    unittest.main()
