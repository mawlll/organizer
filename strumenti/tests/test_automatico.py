# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Cartella osservata e pianificazione. Mai il sistema vero: nessuna chiamata a schtasks/systemctl."""
import json
import sys
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from core import osserva, pianifica  # noqa: E402
from test_cli import esegui  # noqa: E402
from test_core import Base  # noqa: E402


class TestOsserva(Base):
    def test_baseline_poi_nuovo_e_stabile(self):
        self.file("vecchio.pdf")
        stato = {}
        self.assertEqual(osserva.passo(self.d, stato, 100, 10, baseline=True), [])
        self.assertEqual(osserva.passo(self.d, stato, 200, 10), [])                 # il vecchio non conta mai
        nuovo = self.file("nuovo.pdf")
        self.assertEqual(osserva.passo(self.d, stato, 300, 10), [])                 # appena visto
        self.assertEqual(osserva.passo(self.d, stato, 305, 10), [])                 # fermo da 5 s: presto
        self.assertEqual(osserva.passo(self.d, stato, 311, 10), [nuovo])           # fermo da 11 s

    def test_file_che_cambia_riparte_l_attesa(self):
        stato = {}
        osserva.passo(self.d, stato, 0, 10, baseline=True)
        p = self.file("in_scarico.zip", "a")
        osserva.passo(self.d, stato, 100, 10)
        p.write_text("piu' grande", encoding="utf-8")                              # sta ancora arrivando
        self.assertEqual(osserva.passo(self.d, stato, 111, 10), [])
        self.assertEqual(osserva.passo(self.d, stato, 122, 10), [p])

    def test_temporanei_e_nascosti_mai(self):
        stato = {}
        osserva.passo(self.d, stato, 0, 0, baseline=True)
        for n in ("a.crdownload", "b.part", "~$c.docx", ".nascosto", "d.tmp"):
            self.file(n)
        ok = self.file("e.txt")
        osserva.passo(self.d, stato, 10, 0)
        self.assertEqual(osserva.passo(self.d, stato, 20, 0), [ok])

    def test_cartelle_e_filtro_estensioni(self):
        stato = {}
        osserva.passo(self.d, stato, 0, 0, baseline=True, estensioni=["pdf"])
        (self.d / "sotto").mkdir()
        self.file("sotto/x.pdf")
        self.file("a.txt")
        p = self.file("b.pdf")
        osserva.passo(self.d, stato, 10, 0, estensioni=["pdf"])
        self.assertEqual(osserva.passo(self.d, stato, 20, 0, estensioni=["pdf"]), [p])

    def test_file_sparito_si_dimentica(self):
        stato = {}
        osserva.passo(self.d, stato, 0, 0, baseline=True)
        p = self.file("a.txt")
        osserva.passo(self.d, stato, 1, 0)
        p.unlink()
        osserva.passo(self.d, stato, 2, 0)
        self.assertEqual(stato, {})

    def test_piano_regole_senza_sovrascrivere(self):
        a = self.file("Foto.JPG")
        b = self.file("zeta.pdf")
        dest = self.t / "ordinati"
        self.file("../ordinati/PDF/zeta.pdf")                                      # c'e' gia': nome (2)
        mosse = dict(osserva.piano([a, b], "estensione", dest))
        self.assertEqual(mosse[a], dest / "JPG" / "Foto.JPG")
        self.assertEqual(mosse[b].name, "zeta (2).pdf")
        self.assertEqual(dict(osserva.piano([b], "az", dest))[b], dest / "Z" / "zeta.pdf")
        self.assertEqual(dict(osserva.piano([b], "raccogli", dest))[b], dest / "zeta.pdf")
        with self.assertRaises(ValueError):
            osserva.piano([a], "boh", dest)

    def test_cli_una_volta_avviso_e_automatico(self):
        dest = self.t / "ordinati"
        stato = self.t / "stato.json"
        base = ["osserva", str(self.d), str(dest), "--una-volta", "--stabile", "0", "--stato", str(stato)]
        self.file("gia.txt")
        esegui(*base)                                                               # baseline
        nuovo = self.file("nuovo.txt")
        esegui(*base)                                                               # visto
        codice, out, _ = esegui(*base)                                              # solo avviso
        self.assertEqual(codice, 0)
        self.assertIn("da spostare", out)
        self.assertTrue(nuovo.exists())
        codice, out, _ = esegui(*base, "--automatico")
        self.assertFalse(nuovo.exists())
        self.assertTrue((dest / "TXT" / "nuovo.txt").exists())
        self.assertTrue((self.d / "gia.txt").exists())                              # il vecchio mai toccato


class TestPianifica(Base):
    def setUp(self):
        super().setUp()
        self.crea = mock.patch.object(pianifica, "_sistema_crea")
        self.togli_s = mock.patch.object(pianifica, "_sistema_togli")
        self.m_crea, self.m_togli = self.crea.start(), self.togli_s.start()

    def tearDown(self):
        self.crea.stop()
        self.togli_s.stop()
        super().tearDown()

    def test_solo_comandi_di_lettura(self):
        for cmd in (["pulizia", "tieni", "x"], ["sposta", "az", "a", "b"], ["duplicati", "contenuto", "x", "--applica"],
                    ["duplicati"], [], ["osserva", "x", "y"], ["integrita", "x", "--automatico"],
                    ["confronta", "a", "b", "--copia-in-b"], ["spazio", "x", "--json"]):
            with self.assertRaises(ValueError, msg=str(cmd)):
                pianifica.controlla_comando(cmd)
        for cmd in (["duplicati", "foto", "x"], ["integrita", "x", "--a-fondo"], ["spazio", "x"],
                    ["analisi", "x"], ["confronta", "a", "b"]):
            pianifica.controlla_comando(cmd)

    def test_abbreviazioni_e_csv_non_aggirano_il_divieto(self):
        for cmd in (["integrita", "x", "--appl"], ["duplicati", "contenuto", "x", "--applic"],
                    ["confronta", "a", "b", "--copia-in-"], ["analisi", "x", "--csv", "f.csv"],
                    ["analisi", "x", "--cs=f.csv"], ["spazio", "x", "--applica=1"]):
            with self.assertRaises(ValueError, msg=str(cmd)):
                pianifica.controlla_comando(cmd)
        from core import cli
        for abbreviata in ("--appl", "--applic"):
            with self.assertRaises(SystemExit):                # il parser stesso non accetta abbreviazioni
                cli._parser().parse_args(["integrita", str(self.d), abbreviata])

    def test_schtasks_che_fallisce_e_un_errore_pulito(self):
        self.crea.stop()
        try:
            with mock.patch("core.pianifica.os.name", "nt"), mock.patch("core.pianifica.avvio_exe", return_value=["x.exe"]), mock.patch("core.pianifica.subprocess.run") as run:
                run.return_value = mock.Mock(returncode=1, stderr="troppo lungo", stdout="")
                with self.assertRaises(OSError):
                    pianifica._sistema_crea({"id": "abcd1234", "ora": "03:00"})
        finally:
            self.crea.start()

    def test_aggiungi_giro_ultimo_togli(self):
        self.file("a.txt", "stesso")
        self.file("b.txt", "stesso")
        j = pianifica.aggiungi("Doppioni", "03:30", ["duplicati", "contenuto", str(self.d)])
        self.m_crea.assert_called_once()
        self.assertEqual(len(pianifica.carica()), 1)
        self.assertIsNone(pianifica.ultimo(j["id"]))
        d = pianifica.giro(j["id"])
        self.assertEqual(d["risultato"]["gruppi_n"], 1)
        self.assertTrue((self.d / "a.txt").exists() and (self.d / "b.txt").exists())   # solo anteprima
        self.assertIn("1 gruppi", pianifica.riassunto(pianifica.ultimo(j["id"])))
        self.assertTrue(pianifica.togli(j["id"]))
        self.m_togli.assert_called_once_with(j["id"])
        self.assertEqual(pianifica.carica(), [])
        self.assertIsNone(pianifica.ultimo(j["id"]))

    def test_ora_sbagliata_e_sistema_che_fallisce(self):
        for ora in ("25:00", "3:30", "03:60", "", "ab:cd"):
            with self.assertRaises(ValueError):
                pianifica.aggiungi("x", ora, ["spazio", str(self.d)])
        self.m_crea.side_effect = OSError("niente systemd")
        with self.assertRaises(OSError):
            pianifica.aggiungi("x", "03:00", ["spazio", str(self.d)])
        self.assertEqual(pianifica.carica(), [])                                   # niente a meta'

    def test_file_manomesso_non_agisce(self):
        j = pianifica.aggiungi("x", "03:00", ["spazio", str(self.d)])
        f = Path(pianifica._file())
        jobs = json.loads(f.read_text())
        jobs[0]["comando"] = ["pulizia", "tieni", str(self.d), "--ext", "pdf", "--applica"]
        f.write_text(json.dumps(jobs))
        with self.assertRaises(ValueError):
            pianifica.giro(j["id"])

    def test_identificativo_non_valido(self):
        with self.assertRaises(ValueError):
            pianifica.togli("../../x")
        with self.assertRaises(ValueError):
            pianifica.giro("zz")
        self.assertIsNone(pianifica.ultimo("../x"))

    def test_comandi_di_sistema(self):
        j = {"id": "abcd1234", "ora": "03:30", "nome": "x", "comando": ["spazio", "x"]}
        c = pianifica.comando_schtasks(j, [r"C:\\Program Files\\Organizer.exe"])
        self.assertEqual(c[:2], ["schtasks", "/Create"])
        self.assertIn("/ST", c)
        self.assertEqual(c[c.index("/ST") + 1], "03:30")
        self.assertIn('"C:\\\\Program Files\\\\Organizer.exe" giro abcd1234', c[c.index("/TR") + 1])
        servizio, timer = pianifica.testo_unita_systemd(j, ["/usr/bin/organizer"])
        self.assertIn('ExecStart="/usr/bin/organizer" giro abcd1234', servizio)
        self.assertIn("OnCalendar=*-*-* 03:30:00", timer)
        # apostrofo, virgolette, % e $ nel percorso: l'unita' resta valida
        servizio, _ = pianifica.testo_unita_systemd(j, ["/home/dell'orto/a\"b%c$d/organizer"])
        self.assertIn('ExecStart="/home/dell\'orto/a\\"b%%c$$d/organizer" giro abcd1234', servizio)

    def test_cli(self):
        self.file("a.bin", "x" * 10)
        codice, out, _ = esegui("--json", "pianifica", "aggiungi", "--ora", "04:00", "--", "spazio", str(self.d))
        self.assertEqual(codice, 0)
        jid = json.loads(out)["id"]
        self.assertEqual(esegui("giro", jid)[0], 0)
        codice, out, _ = esegui("--json", "pianifica", "elenco")
        self.assertIn("1 file", json.loads(out)["pianificazioni"][0]["ultimo"])
        self.assertEqual(esegui("pianifica", "aggiungi", "--ora", "04:00", "--", "pulizia", "vuote", str(self.d))[0], 2)
        self.assertEqual(esegui("pianifica", "togli", jid)[0], 0)


if __name__ == "__main__":
    unittest.main()
