# SPDX-License-Identifier: GPL-3.0-or-later
"""macOS: le parti del porting che si provano su qualunque sistema (testi del Mac letti, comandi
costruiti, file scritti). Quelle che parlano col sistema vero girano sul Mac nel workflow macos.yml."""
import os
import plistlib
import sys
import unittest
from pathlib import Path
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
sys.path.insert(0, str(Path(__file__).resolve().parent))

from core import aggiorna, confronto, duplicati, lingua, pacchetti_linux, pianifica, ripristino, sicuro, versione  # noqa: E402
from test_core import Base  # noqa: E402


class TestLinguaMac(unittest.TestCase):
    def test_prima_lingua_che_abbiamo(self):
        self.assertEqual(lingua.da_apple('(\n    "it-IT",\n    "en-US"\n)\n'), "it")
        self.assertEqual(lingua.da_apple('(\n    "ja-JP",\n    "de-DE"\n)'), "de")    # giapponese non c'e'
        self.assertEqual(lingua.da_apple('(\n    "zh-Hans-CN"\n)'), "zh")
        self.assertIsNone(lingua.da_apple(""))
        self.assertIsNone(lingua.da_apple(None))

    def test_mac_legge_defaults(self):
        risposta = mock.Mock(stdout='(\n    "fr-FR"\n)')
        with mock.patch.object(sys, "platform", "darwin"), mock.patch("subprocess.run", return_value=risposta) as r:
            self.assertEqual(lingua.del_sistema(), "fr")
        self.assertEqual(r.call_args[0][0], ["defaults", "read", "-g", "AppleLanguages"])


class TestHomebrew(unittest.TestCase):
    def test_brew_outdated(self):
        testo = ("ffmpeg (7.1_1) < 8.0\nvlc (3.0.20) != 3.0.21\nwget (1.24.5, 1.25.0) < 1.25.1\n"
                 "rotto senza versione\n--rimuovi (1.0) < 2.0\n")
        self.assertEqual(aggiorna.analizza_brew(testo),
                         [("vlc", "vlc", "3.0.20", "3.0.21"), ("wget", "wget", "1.25.0", "1.25.1")]
                         if not aggiorna.VERSIONE.match("7.1_1") else
                         [("ffmpeg", "ffmpeg", "7.1_1", "8.0"), ("vlc", "vlc", "3.0.20", "3.0.21"),
                          ("wget", "wget", "1.25.0", "1.25.1")])

    def test_comandi_senza_root_e_senza_nomi_cattivi(self):
        with mock.patch.object(pacchetti_linux, "brew", return_value="/opt/homebrew/bin/brew"):
            self.assertEqual(pacchetti_linux.comando("brew", ["vlc", "ffmpeg"]),
                             ["/opt/homebrew/bin/brew", "install", "vlc", "ffmpeg"])
            self.assertEqual(aggiorna.comando("brew", ["vlc"]), ["/opt/homebrew/bin/brew", "upgrade", "vlc"])
            with self.assertRaises(ValueError):
                pacchetti_linux.comando("brew", ["--force"])
            with self.assertRaises(ValueError):
                aggiorna.comando("brew", ["vlc; rm -rf ~"])

    def test_famiglia_sul_mac(self):
        with mock.patch.object(sys, "platform", "darwin"):
            with mock.patch.object(pacchetti_linux, "brew", return_value="/usr/local/bin/brew"):
                self.assertEqual(pacchetti_linux.famiglia(), "brew")
                self.assertFalse(pacchetti_linux.manca_pkexec())
            with mock.patch.object(pacchetti_linux, "brew", return_value=None):
                self.assertIsNone(pacchetti_linux.famiglia())
        # con os-release esplicito resta Linux, anche sul Mac
        self.assertEqual(pacchetti_linux.famiglia({"ID": "debian"}), "apt")


class TestLaunchd(unittest.TestCase):
    def test_plist_ogni_giorno_senza_shell(self):
        job = {"id": "ab12cd34", "ora": "07:05"}
        exe = ["/Applications/Organizer.app/Contents/MacOS/Organizer"]
        d = plistlib.loads(pianifica.testo_plist_launchd(job, exe))
        self.assertEqual(d["Label"], "space.multiutility.organizer.ab12cd34")
        self.assertEqual(d["ProgramArguments"], exe + ["giro", "ab12cd34"])
        self.assertEqual(d["StartCalendarInterval"], {"Hour": 7, "Minute": 5})

    def test_percorso_con_caratteri_speciali_resta_un_argomento(self):
        exe = ["/Users/dell'orto/<a & b>/Organizer"]
        d = plistlib.loads(pianifica.testo_plist_launchd({"id": "00000000", "ora": "23:59"}, exe))
        self.assertEqual(d["ProgramArguments"][0], exe[0])

    def test_crea_e_togli_nel_mac(self):
        with mock.patch.object(sys, "platform", "darwin"), mock.patch.object(pianifica, "avvio_exe", return_value=["/A/Organizer"]), \
                mock.patch.object(pianifica, "_agenti_dir", return_value=Path(self._d())), \
                mock.patch.object(pianifica, "_launchctl", return_value=mock.Mock(returncode=0, stdout="", stderr="")) as lc, \
                mock.patch.object(os, "getuid", create=True, return_value=501):
            pianifica._sistema_crea({"id": "ab12cd34", "ora": "06:00", "comando": ["analisi", "/x"]})
            f = Path(self._d()) / "space.multiutility.organizer.ab12cd34.plist"
            self.assertTrue(f.exists())
            self.assertEqual(lc.call_args[0][:2], ("bootstrap", "gui/501"))
            pianifica._sistema_togli("ab12cd34")
            self.assertFalse(f.exists())
            self.assertEqual(lc.call_args[0], ("bootout", "gui/501/space.multiutility.organizer.ab12cd34"))

    def test_launchctl_rifiuta_niente_file_lasciato(self):
        with mock.patch.object(sys, "platform", "darwin"), mock.patch.object(pianifica, "avvio_exe", return_value=["/A/Organizer"]), \
                mock.patch.object(pianifica, "_agenti_dir", return_value=Path(self._d())), \
                mock.patch.object(pianifica, "_launchctl", return_value=mock.Mock(returncode=5, stdout="", stderr="Input/output error")), \
                mock.patch.object(os, "getuid", create=True, return_value=501):
            with self.assertRaises(OSError):
                pianifica._sistema_crea({"id": "ab12cd34", "ora": "06:00", "comando": ["analisi", "/x"]})
        self.assertEqual(list(Path(self._d()).iterdir()), [])

    def _d(self):
        if not hasattr(self, "_tmp"):
            import tempfile
            self._tmp = tempfile.TemporaryDirectory()
            self.addCleanup(self._tmp.cleanup)
        return self._tmp.name


class TestFileDiSistema(Base):
    def test_ds_store_mai_doppione(self):
        for c in ("a", "b"):
            self.file(f"{c}/.DS_Store", "uguale")
            self.file(f"{c}/._foto.jpg", "uguale")
        gruppi = duplicati.per_contenuto(self.d)
        self.assertEqual(gruppi, [])

    def test_ds_store_non_e_una_differenza(self):
        a, b = self.d / "a", self.d / "b"
        self.file("a/x.txt", "1")
        self.file("b/x.txt", "1")
        self.file("a/.DS_Store", "finder a")
        self.file("b/Thumbs.db", "esplora b")
        r = confronto.confronta(a, b)
        self.assertEqual((r["solo_a"], r["solo_b"], r["diversi"]), ([], [], []))

    def test_di_sistema(self):
        for n in (".DS_Store", "._IMG_1.jpg", "Thumbs.db", "desktop.ini", ".localized"):
            self.assertTrue(sicuro.di_sistema(n), n)
        for n in ("foto.jpg", ".bashrc", "DS_Store.txt", "_x"):
            self.assertFalse(sicuro.di_sistema(n), n)


class TestCartellaEVersione(unittest.TestCase):
    def test_dati_in_application_support(self):
        with mock.patch.dict(os.environ, {"ORGANIZER_DATI": ""}), mock.patch.object(sicuro, "MAC", True), \
                mock.patch.object(Path, "mkdir"):
            p = sicuro.cartella_dati()
        self.assertEqual(p, Path.home() / "Library" / "Application Support" / "organizer")

    def test_impronta_giusta_per_il_mac(self):
        with mock.patch.object(sys, "platform", "darwin"):
            with mock.patch("platform.machine", return_value="arm64"):
                self.assertEqual(versione.chiave_sistema(), "mac-arm64")
            with mock.patch("platform.machine", return_value="x86_64"):
                self.assertEqual(versione.chiave_sistema(), "mac-x86_64")
        a, b = "a" * 64, "b" * 64
        r = versione.leggi_risposta(('{"versione": "1.0.0", "sha256": {"mac-arm64": "%s", "mac-x86_64": "%s", "mac": "%s"}}'
                                     % (a, b, a)).encode())
        self.assertEqual(r["sha256"], {"mac-arm64": a, "mac-x86_64": b})


class TestRipristinoMac(Base):
    def test_posto_annotato_solo_dentro_un_cestino(self):
        cest = self.t / "utente" / ".Trash"
        cest.mkdir(parents=True)
        f = cest / "foto 12.34.56.jpg"
        f.write_text("x")
        self.assertEqual(ripristino._mac(self.d / "foto.jpg", str(f)), (f, None))
        fuori = self.file("altrove.jpg")
        with mock.patch.object(Path, "home", return_value=self.t / "nessuno"):
            self.assertIsNone(ripristino._mac(self.d / "altrove.jpg", str(fuori)))   # mai da fuori del Cestino

    def test_senza_posto_cerca_nel_cestino_dell_utente(self):
        casa = self.t / "casa"
        (casa / ".Trash").mkdir(parents=True)
        (casa / ".Trash" / "a.pdf").write_text("x")
        with mock.patch.object(Path, "home", return_value=casa):
            self.assertEqual(ripristino._mac(self.d / "a.pdf", ""), (casa / ".Trash" / "a.pdf", None))
            self.assertIsNone(ripristino._mac(self.d / "b.pdf", ""))


if __name__ == "__main__":
    unittest.main()
