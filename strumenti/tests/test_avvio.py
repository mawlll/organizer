# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""La finestra si apre con tutte le schede (crash del 03/12: barra di stato usata prima di esistere)."""
import os
import runpy
import tempfile
import unittest
from pathlib import Path


class TestAvvio(unittest.TestCase):
    def test_finestra_e_schede(self):
        with tempfile.TemporaryDirectory() as t:
            os.environ["ORGANIZER_DATI"] = t
            m = runpy.run_path(str(Path(__file__).resolve().parents[1] / "organizer_file.pyw"), run_name="prova")
            app = m["App"]()
            try:
                app.update()
                nb = app.nametowidget(".!notebook")
                schede = [nb.tab(i, "text") for i in nb.tabs()]
                self.assertEqual(schede, ["Programmi", "Rinomina", "Duplicati", "Sposta e smista",
                                          "Pulizia", "Integrità", "Impronte", "Archivi", "Nomi problematici", "PDF e fumetti", "Media", "Tag", "Immagini", "Analisi", "Confronto", "Spazio", "Osserva", "Pianifica", "Registro", "Impostazioni"])
            finally:
                app.destroy()


if __name__ == "__main__":
    unittest.main()
