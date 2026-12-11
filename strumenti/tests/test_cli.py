# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Riga di comando: anteprima di default, --applica agisce, codici di uscita, JSON.
Cestino e registro sono di prova (ORGANIZER_CESTINO_PROVA / ORGANIZER_DATI): niente di vero."""
import contextlib
import io
import json
import subprocess
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from core import cli  # noqa: E402
from test_core import Base  # noqa: E402


def esegui(*argv):
    out, err = io.StringIO(), io.StringIO()
    with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
        codice = cli.main(list(argv))
    return codice, out.getvalue(), err.getvalue()


class TestCli(Base):
    def coppia(self):
        a = self.file("a/x.txt", "stesso")
        b = self.file("b/y.txt", "stesso")
        self.file("b/z.txt", "diverso")
        return a, b

    def test_anteprima_non_tocca_niente(self):
        a, b = self.coppia()
        codice, out, _ = esegui("duplicati", "contenuto", str(self.d))
        self.assertEqual(codice, 0)
        self.assertIn("1 gruppi", out)
        self.assertTrue(a.exists() and b.exists())
        self.assertFalse(self.cestino.exists())

    def test_applica_manda_al_cestino_uno_solo(self):
        a, b = self.coppia()
        codice, out, _ = esegui("duplicati", "contenuto", str(self.d), "--applica")
        self.assertEqual(codice, 0)
        self.assertEqual(a.exists() + b.exists(), 1)                      # ne resta uno
        self.assertEqual(len(list(self.cestino.iterdir())), 1)
        self.assertTrue((self.d / "b" / "z.txt").exists())

    def test_json_valido(self):
        self.coppia()
        _, out, _ = esegui("--json", "duplicati", "contenuto", str(self.d))
        d = json.loads(out)
        self.assertEqual(d["gruppi_n"], 1)
        self.assertEqual(len(d["gruppi"][0]["togli"]), 1)

    def test_pulizia_tieni_e_data(self):
        t = self.file("a.pdf")
        j = self.file("b.jpg")
        codice, out, _ = esegui("pulizia", "tieni", str(self.d), "--ext", "pdf")
        self.assertEqual(codice, 0)
        self.assertTrue(j.exists())                                       # anteprima
        esegui("pulizia", "tieni", str(self.d), "--ext", "pdf", "--applica")
        self.assertTrue(t.exists())
        self.assertFalse(j.exists())
        codice, _, err = esegui("pulizia", "data", str(self.d), "--da", "2030-01-01", "--a", "2020-01-01")
        self.assertEqual(codice, 2)
        self.assertIn("data iniziale", err)

    def test_pulizia_tieni_senza_estensioni_rifiutato(self):
        self.file("a.pdf")
        codice, _, _ = esegui("pulizia", "tieni", str(self.d), "--ext", ",")
        self.assertEqual(codice, 2)

    def test_pulizia_vuote(self):
        v = self.d / "v" / "w"
        v.mkdir(parents=True)
        self.file("pieno/a.txt")
        esegui("pulizia", "vuote", str(self.d), "--applica")
        self.assertFalse((self.d / "v").exists())
        self.assertTrue((self.d / "pieno" / "a.txt").exists())

    def test_ramo_vuoto_va_al_cestino_ma_non_se_ha_un_file(self):
        """Ricontrollo prima del Cestino: solo cartelle dentro = vuota; un file nuovo la salva."""
        from core import pulizia
        (self.d / "v" / "w").mkdir(parents=True)
        (self.d / "m" / "n").mkdir(parents=True)
        self.file("m/n/nuovo.txt")                                        # arrivato dopo l'anteprima
        fatti, errori = pulizia.al_cestino([self.d / "v", self.d / "m"])
        self.assertEqual(fatti, 1)
        self.assertEqual(len(errori), 1)
        self.assertFalse((self.d / "v").exists())
        self.assertTrue((self.d / "m" / "n" / "nuovo.txt").exists())

    def test_sposta_e_annulla(self):
        a = self.file("src/uno.txt")
        dest = self.t / "dest"
        codice, out, _ = esegui("sposta", "raccogli", str(self.d / "src"), str(dest))
        self.assertEqual(codice, 0)
        self.assertTrue(a.exists())                                       # anteprima
        esegui("--json", "sposta", "az", str(self.d / "src"), str(dest), "--applica")
        self.assertFalse(a.exists())
        self.assertTrue((dest / "U" / "uno.txt").exists())
        reg = next((self.t / "_dati" / "registro").glob("*.json"))
        codice, out, _ = esegui("annulla", str(reg))
        self.assertEqual(codice, 0)
        self.assertTrue(a.exists())

    def test_sposta_copia_lascia_originale(self):
        a = self.file("src/uno.txt")
        dest = self.t / "dest"
        esegui("sposta", "estensione", str(self.d / "src"), str(dest), "--copia", "--applica")
        self.assertTrue(a.exists())
        self.assertTrue((dest / "TXT" / "uno.txt").exists())

    def test_analisi_e_csv(self):
        self.file("a.txt", "1234")
        csv_ = self.t / "r.csv"
        codice, out, _ = esegui("analisi", str(self.d), "--csv", str(csv_))
        self.assertEqual(codice, 0)
        self.assertTrue(csv_.exists())
        self.assertIn("1 file", out)

    def test_uso_sbagliato(self):
        self.assertEqual(esegui("duplicati", "contenuto", str(self.t / "non_esiste"))[0], 2)
        self.assertEqual(esegui("non_un_comando")[0], 2)

    def test_exe_senza_finestra(self):
        """Lo script con argomenti non apre la finestra e restituisce il codice di uscita."""
        self.coppia()
        pyw = Path(__file__).resolve().parents[1] / "organizer_file.pyw"
        r = subprocess.run([sys.executable, str(pyw), "--json", "duplicati", "contenuto", str(self.d)],
                           capture_output=True, text=True, timeout=60)
        self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(json.loads(r.stdout)["gruppi_n"], 1)


if __name__ == "__main__":
    unittest.main()
