# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Collaudi della parte Linux che non serve Linux per girare: sistema, nomi, comandi."""
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from core import pacchetti_linux as pl  # noqa: E402

UBUNTU = 'NAME="Ubuntu"\nID=ubuntu\nID_LIKE=debian\nPRETTY_NAME="Ubuntu 24.04 LTS"\n'
MINT = 'ID=linuxmint\nID_LIKE="ubuntu debian"\n'
ARCH = 'NAME="Arch Linux"\nID=arch\n'
MANJARO = 'ID=manjaro\nID_LIKE=arch\n'
FEDORA = 'ID=fedora\n'


class TestPacchettiLinux(unittest.TestCase):
    def test_famiglia(self):
        for testo, fam in ((UBUNTU, "apt"), (MINT, "apt"), ('ID=debian\n', "apt"), (ARCH, "pacman"),
                           (MANJARO, "pacman"), (FEDORA, None), ("", None)):
            self.assertEqual(pl.famiglia(pl.leggi_os_release(testo)), fam, testo)
        self.assertEqual(pl.nome_sistema(pl.leggi_os_release(UBUNTU)), "Ubuntu 24.04 LTS")

    def test_nomi_lista_bianca(self):
        self.assertEqual(pl.pacchetto({"apt": "vlc", "pacman": "vlc"}, "apt"), "vlc")
        self.assertEqual(pl.pacchetto({"apt": "libreoffice-writer"}, "apt"), "libreoffice-writer")
        for cattivo in ("vlc; rm -rf /", "$(id)", "-y", "VLC", "a b", "", "x" * 101, 5, None):
            self.assertIsNone(pl.pacchetto({"apt": cattivo}, "apt"), cattivo)
        self.assertIsNone(pl.pacchetto({"pacman": "vlc"}, "apt"))
        self.assertFalse(pl.installato("vlc;id", "apt"))

    def test_comandi(self):
        c = pl.comando("apt", ["vlc", "gimp"], root=False)
        self.assertEqual(c[:3], ["pkexec", "/bin/sh", "-c"])
        self.assertTrue(c[3].endswith("apt-get install -y -- vlc gimp"))
        self.assertEqual(pl.comando("pacman", ["vlc"], root=True),
                         ["pacman", "-S", "--needed", "--noconfirm", "--", "vlc"])
        with self.assertRaises(ValueError):
            pl.comando("apt", ["vlc", "x;id"], root=False)
        with self.assertRaises(ValueError):
            pl.comando("apt", [], root=False)
        with self.assertRaises(ValueError):
            pl.comando("dnf", ["vlc"], root=False)


if __name__ == "__main__":
    unittest.main()
