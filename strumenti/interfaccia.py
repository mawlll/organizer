# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Pezzi grafici su misura (tkinter + Pillow): pulsanti arrotondati, icone a linea e menu laterale a
sezioni. Colori dalla palette di tema.py: `imposta_palette(p)` li cambia tutti a finestra aperta."""
import tkinter as tk
import weakref
from tkinter import font as tkfont
from tkinter import ttk

from PIL import Image, ImageDraw, ImageTk

PAL: dict = {}
_vivi: "weakref.WeakSet" = weakref.WeakSet()
_cache: dict = {}


def imposta_palette(p: dict):
    PAL.clear()
    PAL.update(p)
    _cache.clear()
    for w in list(_vivi):
        try:
            w.ricolora()
        except tk.TclError:
            pass


def fattore(w) -> float:
    try:
        return max(1.0, w.winfo_fpixels("1i") / 96.0)
    except tk.TclError:
        return 1.0


# --- icone a linea su griglia 24x24 ---------------------------------------------------------------
ICONE = {
    "ren": [("l", [(4, 7), (20, 7)]), ("l", [(4, 12), (14, 12)]), ("l", [(4, 17), (10, 17)])],
    "dup": [("r", (8, 8, 20, 20, 2)), ("l", [(16, 8), (16, 6), (14, 4), (6, 4), (4, 6), (4, 14), (6, 16), (8, 16)])],
    "mov": [("l", [(3, 7), (5, 5), (9, 5), (11, 7), (19, 7), (21, 9), (21, 17), (19, 19), (5, 19), (3, 17), (3, 7)])],
    "cln": [("l", [(4, 7), (20, 7)]), ("l", [(10, 11), (10, 17)]), ("l", [(14, 11), (14, 17)]),
            ("l", [(6, 7), (7, 19), (17, 19), (18, 7)]), ("l", [(9, 7), (9, 4), (15, 4), (15, 7)])],
    "int": [("l", [(12, 3), (20, 6), (20, 12), (17, 17), (12, 21), (7, 17), (4, 12), (4, 6), (12, 3)]),
            ("l", [(9, 12), (11, 14), (15, 10)])],
    "imp": [("l", [(7, 11), (7, 8), (9, 5), (12, 4), (15, 5), (17, 8), (17, 12)]), ("l", [(10, 20), (10, 9), (12, 7), (14, 9), (14, 13)]),
            ("l", [(4, 16), (4, 12)]), ("l", [(20, 16), (20, 13)]), ("l", [(14, 17), (14, 20)]), ("l", [(7, 15), (7, 19)]), ("l", [(17, 16), (17, 19)])],
    "cmp": [("l", [(8, 3), (8, 21)]), ("l", [(16, 3), (16, 21)]), ("l", [(3, 8), (8, 8)]), ("l", [(16, 16), (21, 16)])],
    "spc": [("r", (3, 3, 11, 13, 1)), ("r", (13, 3, 21, 9, 1)), ("r", (13, 11, 21, 21, 1)), ("r", (3, 15, 11, 21, 1))],
    "ana": [("l", [(4, 20), (4, 10)]), ("l", [(10, 20), (10, 4)]), ("l", [(16, 20), (16, 12)]), ("l", [(2, 20), (22, 20)])],
    "eye": [("l", [(2, 12), (6, 7), (12, 5), (18, 7), (22, 12), (18, 17), (12, 19), (6, 17), (2, 12)]), ("c", (12, 12, 3))],
    "clk": [("c", (12, 12, 9)), ("l", [(12, 7), (12, 12), (15, 14)])],
    "set": [("l", [(4, 7), (20, 7)]), ("l", [(4, 12), (20, 12)]), ("l", [(4, 17), (20, 17)]),
            ("c", (9, 7, 2)), ("c", (15, 12, 2)), ("c", (8, 17, 2))],
    "arc": [("r", (4, 4, 20, 20, 2)), ("l", [(12, 4), (12, 7)]), ("l", [(12, 9), (12, 11)]), ("r", (10, 13, 14, 17, 1))],
    "nom": [("l", [(12, 4), (21, 20), (3, 20), (12, 4)]), ("l", [(12, 10), (12, 15)]), ("c", (12, 17.5, 0.6))],
    "img": [("r", (3, 5, 21, 19, 2)), ("c", (8.5, 10, 1.5)), ("l", [(4, 18), (10, 13), (13, 16), (16, 12), (20, 17)])],
    "med": [("r", (3, 5, 21, 19, 2)), ("l", [(10, 9), (15, 12), (10, 15), (10, 9)])],
    "tag": [("l", [(3, 12), (3, 4), (11, 4), (21, 14), (13, 22), (3, 12)]), ("c", (7.5, 8.5, 1.2))],
    "pdf": [("l", [(6, 3), (14, 3), (19, 8), (19, 21), (6, 21), (6, 3)]), ("l", [(14, 3), (14, 8), (19, 8)])],
    "app": [("r", (3, 3, 10, 10, 1)), ("r", (14, 3, 21, 10, 1)), ("r", (3, 14, 10, 21, 1)), ("r", (14, 14, 21, 21, 1))],
    "reg": [("l", [(3, 12), (4, 8), (7, 5), (12, 3), (17, 4), (21, 8), (21, 14), (18, 19), (12, 21), (7, 20), (4, 17), (3, 12)]),
            ("l", [(12, 8), (12, 12), (15, 14)])],
}


def icona(nome: str, colore: str, dim: int) -> ImageTk.PhotoImage:
    k = ("i", nome, colore, dim)
    if k in _cache:
        return _cache[k]
    S = 4
    n = dim * S
    im = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    u = n / 24.0
    larg = max(2, round(1.7 * u))
    for forma, dati in ICONE.get(nome, []):
        if forma == "l":
            pts = [(x * u, y * u) for x, y in dati]
            d.line(pts, fill=colore, width=larg, joint="curve")
            for x, y in (pts[0], pts[-1]):                      # estremi tondi
                d.ellipse((x - larg / 2, y - larg / 2, x + larg / 2, y + larg / 2), fill=colore)
        elif forma == "r":
            x0, y0, x1, y1, r = dati
            d.rounded_rectangle((x0 * u, y0 * u, x1 * u, y1 * u), radius=r * u, outline=colore, width=larg)
        elif forma == "c":
            cx, cy, r = dati
            d.ellipse(((cx - r) * u, (cy - r) * u, (cx + r) * u, (cy + r) * u), outline=colore, width=larg)
    foto = ImageTk.PhotoImage(im.resize((dim, dim), Image.LANCZOS))
    _cache[k] = foto
    return foto


def _rettangolo(w: int, h: int, raggio: int, riempi, bordo, spessore: float):
    """Rettangolo arrotondato antialias (disegnato 3 volte piu' grande e ridotto)."""
    k = ("r", w, h, raggio, riempi, bordo, spessore)
    if k in _cache:
        return _cache[k]
    S = 3
    im = Image.new("RGBA", (w * S, h * S), (0, 0, 0, 0))
    ImageDraw.Draw(im).rounded_rectangle((0, 0, w * S - 1, h * S - 1), radius=raggio * S,
                                         fill=riempi or None, outline=bordo or None,
                                         width=max(1, round(spessore * S)))
    foto = ImageTk.PhotoImage(im.resize((w, h), Image.LANCZOS))
    _cache[k] = foto
    return foto


# --- pulsante arrotondato ------------------------------------------------------------------------
STILI = {"Accento.TButton": "accento", "Pericolo.TButton": "pericolo", "TButton": "normale"}


class Pulsante(tk.Canvas):
    """Sostituto di ttk.Button: stessi argomenti (text, command, style, state), angoli arrotondati."""

    def __init__(self, master, text="", command=None, style="TButton", state="normal", **kw):
        super().__init__(master, highlightthickness=0, bd=0, takefocus=1, cursor="hand2", **kw)
        self._testo, self._cmd, self._stato = text, command, state
        self._stile = STILI.get(style, "normale")
        self._sopra = self._premuto = False
        self._imm = None
        _vivi.add(self)
        for ev, f in (("<Enter>", self._entra), ("<Leave>", self._esce), ("<ButtonPress-1>", self._giu),
                      ("<ButtonRelease-1>", self._su), ("<Return>", self._tasto), ("<space>", self._tasto),
                      ("<FocusIn>", lambda e: self.disegna()), ("<FocusOut>", lambda e: self.disegna())):
            self.bind(ev, f)
        self.ricolora()

    # compatibilita' con ttk.Button
    def configure(self, cnf=None, **kw):
        cnf = dict(cnf or {}, **kw)
        for k, v in list(cnf.items()):
            if k == "text":
                self._testo = v
            elif k == "command":
                self._cmd = v
            elif k == "state":
                self._stato = str(v)
                self.config(cursor="arrow" if self._stato == "disabled" else "hand2")
            elif k == "style":
                self._stile = STILI.get(v, "normale")
            else:
                continue
            cnf.pop(k)
        if cnf:
            super().configure(**cnf)
        self.ricolora()
    config = configure

    def invoke(self):
        if self._stato != "disabled" and self._cmd:
            self._cmd()

    def ricolora(self):
        if not PAL:
            return
        f = fattore(self)
        carattere = tkfont.nametofont("TkDefaultFont")
        self._car = carattere
        larg = carattere.measure(self._testo) + int(29 * f)
        alt = carattere.metrics("linespace") + int(14 * f)
        self._dim = (max(larg, int(64 * f)), alt)
        super().configure(width=self._dim[0], height=self._dim[1], background=PAL["fondo"])
        self.disegna()

    def _colori(self):
        p = PAL
        if self._stato == "disabled":
            return p["pulsante"], p["linea"], p["muto"]
        if self._stile == "accento":
            return (p["accento_su"] if self._sopra else p["accento"]), p["accento"], p["accento_testo"]
        if self._stile == "pericolo":
            return (p["premuto"] if self._sopra else p["fondo"]), p["errore"], p["errore"]
        return (p["premuto"] if (self._sopra or self._premuto) else p["pulsante"]), p["bordo"], p["testo"]

    def disegna(self):
        if not PAL:
            return
        w, h = self._dim
        riempi, bordo, testo = self._colori()
        if self.focus_get() is self and self._stato != "disabled":
            bordo = PAL["accento"]
        self.delete("all")
        self._imm = _rettangolo(w, h, int(10 * fattore(self)), riempi, bordo, 1.0)
        self.create_image(0, 0, image=self._imm, anchor="nw")
        self.create_text(w // 2, h // 2 + (1 if self._premuto else 0), text=self._testo, fill=testo, font=self._car)

    def _entra(self, _e):
        self._sopra = True
        self.disegna()

    def _esce(self, _e):
        self._sopra = self._premuto = False
        self.disegna()

    def _giu(self, _e):
        if self._stato != "disabled":
            self.focus_set()
            self._premuto = True
            self.disegna()

    def _su(self, e):
        premuto, self._premuto = self._premuto, False
        self.disegna()
        if premuto and 0 <= e.x <= self._dim[0] and 0 <= e.y <= self._dim[1]:
            self.invoke()

    def _tasto(self, _e):
        self.invoke()


# --- menu laterale a sezioni ------------------------------------------------------------------------

class _Voce(tk.Canvas):
    def __init__(self, master, nav, chiave, testo, nome_icona):
        super().__init__(master, highlightthickness=0, bd=0, cursor="hand2", takefocus=1)
        self.nav, self.chiave, self.testo, self.nome_icona = nav, chiave, testo, nome_icona
        self.sopra = False
        for ev, f in (("<Enter>", lambda e: self._hover(True)), ("<Leave>", lambda e: self._hover(False)),
                      ("<ButtonRelease-1>", lambda e: nav.scegli(chiave)), ("<Configure>", lambda e: self.disegna()),
                      ("<Return>", lambda e: nav.scegli(chiave)), ("<space>", lambda e: nav.scegli(chiave)),
                      ("<Up>", lambda e: nav.vicina(chiave, -1)), ("<Down>", lambda e: nav.vicina(chiave, 1)),
                      ("<FocusIn>", lambda e: (self.disegna(), nav.mostra(self))),
                      ("<FocusOut>", lambda e: self.disegna())):
            self.bind(ev, f)

    def _hover(self, v):
        self.sopra = v
        self.disegna()

    def disegna(self):
        if not PAL:
            return
        f = fattore(self)
        self.delete("all")
        w, h = max(self.winfo_width(), 20), max(self.winfo_height(), 20)
        attiva = self.nav.corrente == self.chiave
        super().configure(background=PAL["fondo"] if not self.nav.fondo else self.nav.fondo)
        if attiva or self.sopra:
            self._bg = _rettangolo(w - 2, h - 2, int(9 * f), PAL["selezione"] if attiva else PAL["pulsante"], None, 0)
            self.create_image(1, 1, image=self._bg, anchor="nw")
        if self.focus_get() is self:                # da tastiera: si vede dove si e'
            self._fuoco = _rettangolo(w - 2, h - 2, int(9 * f), None, PAL["accento"], 1.5)
            self.create_image(1, 1, image=self._fuoco, anchor="nw")
        d = int(18 * f)
        colore = PAL["accento"] if attiva else PAL["tenue"]
        self._ic = icona(self.nome_icona, colore, d)
        self.create_image(int(14 * f), h // 2, image=self._ic, anchor="w")
        self.create_text(int(14 * f) + d + int(11 * f), h // 2, text=self.testo, anchor="w",
                         fill=PAL["testo"] if attiva else PAL["tenue"],
                         font=self.nav.car_forte if attiva else self.nav.car)


class Navigazione(tk.Frame):
    """Colonna a sinistra con le sezioni. gruppi = [(titolo, [(chiave, testo, icona)])]."""

    def __init__(self, master, gruppi, quando_scelto, titolo="", fondo_chiave="carta"):
        super().__init__(master, bd=0, highlightthickness=0)
        self.quando_scelto, self.corrente, self.voci, self.intest = quando_scelto, None, {}, []
        self.fondo_chiave = fondo_chiave
        self.fondo = None
        self.car = tkfont.nametofont("TkDefaultFont")
        self.car_forte = tkfont.Font(font=self.car)
        self.car_forte.configure(weight="bold")
        self.car_piccolo = tkfont.Font(font=self.car)
        self.car_piccolo.configure(size=max(8, int(self.car.cget("size")) - 1))
        _vivi.add(self)
        f = fattore(self)
        self.barra = ttk.Scrollbar(self, orient="vertical")
        self.tela = tk.Canvas(self, highlightthickness=0, bd=0, width=int(214 * f), yscrollcommand=self._barra)
        self.barra.configure(command=self.tela.yview)
        self.tela.pack(side="left", fill="both", expand=True)
        self.dentro = tk.Frame(self.tela, bd=0, highlightthickness=0)
        self._finestra = self.tela.create_window(0, 0, window=self.dentro, anchor="nw", width=int(214 * f))
        self.dentro.bind("<Configure>", lambda e: self.tela.configure(scrollregion=self.tela.bbox("all")))
        self.etichetta_titolo = tk.Label(self.dentro, text=titolo, anchor="w", bd=0)
        self.etichetta_titolo.pack(fill="x", padx=int(18 * f), pady=(int(10 * f), int(2 * f)))
        for tit, voci in gruppi:
            e = tk.Label(self.dentro, text=tit.upper(), anchor="w", bd=0)
            e.pack(fill="x", padx=int(18 * f), pady=(int(8 * f), int(2 * f)))
            self.intest.append(e)
            for chiave, testo, ic in voci:
                v = _Voce(self.dentro, self, chiave, testo, ic)
                v.configure(height=int(29 * f))
                v.pack(fill="x", padx=int(8 * f), pady=1)
                self.voci[chiave] = v
        # rotella su ogni pezzo del menu (non bind_all: non ruba la rotella al resto della finestra);
        # Linux con Tk 8.6: tasti 4 e 5
        for w in [self.tela, self.dentro, self.etichetta_titolo, *self.intest, *self.voci.values()]:
            w.bind("<MouseWheel>", self._rotella)
            w.bind("<Button-4>", lambda e: self._scorri(-1))
            w.bind("<Button-5>", lambda e: self._scorri(1))
        self.ricolora()

    def _barra(self, primo, ultimo):
        """Barra di scorrimento solo quando il menu non entra (finestra bassa, scala di Windows alta)."""
        self.barra.set(primo, ultimo)
        serve = float(primo) > 0 or float(ultimo) < 1
        if serve and not self.barra.winfo_ismapped():
            self.barra.pack(side="right", fill="y", before=self.tela)
        elif not serve and self.barra.winfo_ismapped():
            self.barra.pack_forget()

    def _scorri(self, verso):
        if self.dentro.winfo_height() > self.tela.winfo_height():
            self.tela.yview_scroll(verso, "units")

    def _rotella(self, e):
        self._scorri(-1 if e.delta > 0 else 1)

    def vicina(self, chiave, passo):
        chiavi = list(self.voci)
        self.voci[chiavi[(chiavi.index(chiave) + passo) % len(chiavi)]].focus_set()

    def mostra(self, voce):
        """Porta in vista la voce che ha il fuoco (tastiera)."""
        alto = self.dentro.winfo_height()
        if alto <= self.tela.winfo_height() or alto <= 0:
            return
        y0, y1 = voce.winfo_y(), voce.winfo_y() + voce.winfo_height()
        vista0, vista1 = (float(x) * alto for x in self.tela.yview())
        if y0 < vista0:
            self.tela.yview_moveto(y0 / alto)
        elif y1 > vista1:
            self.tela.yview_moveto((y1 - (vista1 - vista0)) / alto)

    def ricolora(self):
        if not PAL:
            return
        self.fondo = PAL[self.fondo_chiave]
        self.configure(background=self.fondo)
        self.tela.configure(background=self.fondo)
        self.dentro.configure(background=self.fondo)
        self.etichetta_titolo.configure(background=self.fondo, foreground=PAL["testo"], font=self.car_forte)
        for e in self.intest:
            e.configure(background=self.fondo, foreground=PAL["muto"], font=self.car_piccolo)
        for v in self.voci.values():
            v.disegna()

    def scegli(self, chiave, notifica=True):
        self.corrente = chiave
        for v in self.voci.values():
            v.disegna()
        if notifica:
            self.quando_scelto(chiave)
