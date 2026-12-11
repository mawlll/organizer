# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Riga di comando: le stesse funzioni della finestra, senza finestra.
Regola unica: senza --applica mostra solo l'anteprima e non tocca niente.
Eliminare = sempre Cestino. Ctrl+C ferma il lavoro e lascia il risultato parziale.
Codici di uscita: 0 ok, 1 errori durante l'azione, 2 uso sbagliato."""
import argparse
import hashlib
import json
import os
import sys
import threading
from datetime import date
from pathlib import Path

from . import analisi, archivi, confronto, duplicati, ebook, foto, immagini, impronte, integrita, nomi, osserva, pianifica, pulizia, sicuro, sposta, spazio
from .lingua import T

OK, ERRORI, USO = 0, 1, 2


def _elenco(testo):
    return [e.strip() for e in (testo or "").split(",") if e.strip()] or None


def _data(testo):
    try:
        return date.fromisoformat(testo)
    except ValueError:
        raise argparse.ArgumentTypeError(T("data non valida: {0} (serve AAAA-MM-GG)").format(testo))


def _cartella(testo):
    p = Path(testo)
    if not p.is_dir():
        raise argparse.ArgumentTypeError(T("non è una cartella: {0}").format(testo))
    return p


class _Parser(argparse.ArgumentParser):
    """Niente abbreviazioni delle opzioni: «--appl» non deve valere «--applica» (la pianificazione
    controlla i nomi esatti)."""

    def __init__(self, *a, **k):
        k.setdefault("allow_abbrev", False)
        super().__init__(*a, **k)


def _parser():
    p = _Parser(prog="organizer", description=T("Riga di comando: le stesse funzioni della finestra, senza finestra."),
                                formatter_class=argparse.RawDescriptionHelpFormatter,
                                epilog=T("Senza --applica: solo anteprima."))
    p.add_argument("--json", action="store_true", help=T("uscita in JSON"))
    sub = p.add_subparsers(dest="comando", required=True)

    def comune(s, sottocartelle_di_default=True):
        s.add_argument("--ext", type=_elenco, default=None, metavar="a,b",
                       help=T("solo queste estensioni (es. pdf,epub)"))
        if sottocartelle_di_default:
            s.add_argument("--senza-sottocartelle", action="store_true")
        else:
            s.add_argument("--sottocartelle", action="store_true")

    d = sub.add_parser("duplicati", help=T("trova e togli i doppioni"))
    ds = d.add_subparsers(dest="modo", required=True)
    c = ds.add_parser("contenuto", help=T("file identici byte per byte"))
    c.add_argument("cartella", type=_cartella)
    comune(c)
    c.add_argument("--criterio", default="piu_vecchio",
                   choices=["piu_vecchio", "piu_recente", "percorso_corto", "piu_piccolo", "piu_grande"])
    c.add_argument("--applica", action="store_true")
    n = ds.add_parser("nome", help=T("x.pdf, x (1).pdf, x_compressed.pdf"))
    n.add_argument("cartella", type=_cartella)
    comune(n)
    n.add_argument("--criterio", default="piu_piccolo",
                   choices=["piu_vecchio", "piu_recente", "percorso_corto", "piu_piccolo", "piu_grande"])
    n.add_argument("--compressa", default="originale", choices=["originale", "compressa"],
                   help=T("con una x_compressed tieni l'originale o la compressa"))
    n.add_argument("--applica", action="store_true")
    e = ds.add_parser("ebook", help=T("stesso libro in formati diversi: tieni il preferito"))
    e.add_argument("cartella", type=_cartella)
    e.add_argument("--senza-sottocartelle", action="store_true")
    e.add_argument("--formati", type=_elenco, default=None, metavar="epub,azw3,...",
                   help=T("ordine di preferenza, il primo vince (default epub,azw3,mobi,azw,pdf,fb2)"))
    e.add_argument("--anche-fra-cartelle", action="store_true",
                   help=T("stesso titolo anche in cartelle diverse (più rischioso)"))
    e.add_argument("--a-fondo", action="store_true", help=T("controllo integrità completo (lento)"))
    e.add_argument("--applica", action="store_true")
    ft = ds.add_parser("foto", help=T("foto simili (stessa foto, risoluzione o compressione diversa)"))
    ft.add_argument("cartella", type=_cartella)
    comune(ft)
    ft.add_argument("--soglia", type=int, default=foto.SOGLIA, metavar="0-12",
                    help=T("somiglianza: più alto = gruppi più larghi, più rischio di errori"))
    ft.add_argument("--applica", action="store_true")
    fc = ds.add_parser("confronto", help=T("file di B già presenti identici in A: si tiene A, si propone B"))
    fc.add_argument("origine", type=_cartella, help=T("A: da tenere, non si tocca mai"))
    fc.add_argument("altra", type=_cartella, help=T("B: da liberare"))
    comune(fc)
    fc.add_argument("--applica", action="store_true")
    cd = ds.add_parser("cartelle", help=T("sottocartelle uguali fra due percorsi"))
    cd.add_argument("cartella1", type=_cartella)
    cd.add_argument("cartella2", type=_cartella)
    cd.add_argument("--tieni", default="primo", choices=["primo", "secondo"])
    cd.add_argument("--applica", action="store_true")

    ig = sub.add_parser("integrita", help=T("trova file rotti o troncati (PDF, EPUB, CBZ, MOBI, AZW, immagini)"))
    ig.add_argument("cartella", type=_cartella)
    comune(ig)
    ig.add_argument("--a-fondo", action="store_true", help=T("legge tutto il file: lento ma completo"))
    ig.add_argument("--applica", action="store_true", help=T("manda i file rotti al Cestino"))

    pu = sub.add_parser("pulizia", help=T("manda al Cestino file o cartelle vuote"))
    ps = pu.add_subparsers(dest="modo", required=True)
    t = ps.add_parser("tieni", help=T("tieni solo queste estensioni, il resto va al Cestino"))
    t.add_argument("cartella", type=_cartella)
    t.add_argument("--ext", type=_elenco, required=True, metavar="a,b")
    t.add_argument("--senza-sottocartelle", action="store_true")
    t.add_argument("--applica", action="store_true")
    da = ps.add_parser("data", help=T("file modificati fra due date"))
    da.add_argument("cartella", type=_cartella)
    da.add_argument("--da", type=_data, required=True)
    da.add_argument("--a", type=_data, required=True)
    comune(da)
    da.add_argument("--applica", action="store_true")
    v = ps.add_parser("vuote", help=T("cartelle vuote"))
    v.add_argument("cartella", type=_cartella)
    v.add_argument("--applica", action="store_true")

    sp = sub.add_parser("sposta", help=T("raccogli o smista i file"))
    ss = sp.add_subparsers(dest="modo", required=True)
    for nome, aiuto, sott in (("raccogli", T("tutti i file in una cartella"), True),
                              ("az", T("in sottocartelle A-Z"), False),
                              ("estensione", T("in sottocartelle per estensione"), False),
                              ("data", T("in sottocartelle Anno/Anno-Mese (data di scatto delle foto)"), False)):
        s = ss.add_parser(nome, help=aiuto)
        s.add_argument("sorgente", type=_cartella)
        s.add_argument("destinazione", type=Path)
        comune(s, sott)
        s.add_argument("--copia", action="store_true", help=T("copia, l'originale resta"))
        s.add_argument("--togli-vuote", action="store_true", help=T("dopo, togli le cartelle rimaste vuote"))
        s.add_argument("--applica", action="store_true")

    im = sub.add_parser("impronte", help=T("impronte SHA-256 di una cartella: scopre i file rovinati dal disco"))
    ims = im.add_subparsers(dest="modo", required=True)
    x = ims.add_parser("crea", help=T("crea o aggiorna le impronte (scrive .organizer_impronte.json nella cartella)"))
    x.add_argument("cartella", type=_cartella)
    x.add_argument("--senza-sottocartelle", action="store_true")
    x = ims.add_parser("verifica", help=T("rilegge i file e li confronta con le impronte"))
    x.add_argument("cartella", type=_cartella)

    ar = sub.add_parser("archivi", help=T("estrae ogni archivio in una cartella, o chiude ogni sottocartella in uno zip"))
    ars = ar.add_subparsers(dest="modo", required=True)
    for nome, aiuto in (("estrai", T("ogni archivio (zip, tar, 7z, rar) in una cartella col suo nome")),
                        ("comprimi", T("ogni sottocartella diretta in uno zip accanto"))):
        x = ars.add_parser(nome, help=aiuto)
        x.add_argument("cartella", type=_cartella)
        x.add_argument("--senza-sottocartelle", action="store_true")
        x.add_argument("--cestina", action="store_true", help=T("originale nel Cestino, solo se riuscito"))
        x.add_argument("--applica", action="store_true")

    ig = sub.add_parser("immagini", help=T("cambia formato, riduce, toglie posizione o dati nascosti"))
    ig.add_argument("cartella", type=_cartella)
    ig.add_argument("--formato", choices=list(immagini.FORMATI), default=None)
    ig.add_argument("--lato", type=int, default=0, metavar="PIXEL", help=T("lato lungo massimo (mai ingrandisce)"))
    ig.add_argument("--dati", choices=immagini.DATI, default="tieni",
                    help=T("gps = via la posizione; tutti = via EXIF, XMP, IPTC"))
    ig.add_argument("--qualita", type=int, default=90, metavar="30-100")
    ig.add_argument("--sostituisci", action="store_true", help=T("l'originale va nel Cestino"))
    ig.add_argument("--senza-sottocartelle", action="store_true")
    ig.add_argument("--applica", action="store_true")

    nm = sub.add_parser("nomi", help=T("nomi che Windows non sa usare: percorsi lunghi, punto finale, riservati"))
    nm.add_argument("cartella", type=_cartella)
    nm.add_argument("--senza-sottocartelle", action="store_true")
    nm.add_argument("--vuoti", action="store_true", help=T("elenca anche i file vuoti; con --applica vanno nel Cestino"))
    nm.add_argument("--applica", action="store_true", help=T("rinomina i nomi sbagliati (mai sopra un altro file)"))

    a = sub.add_parser("analisi", help=T("spazio per estensione e file più grandi"))
    a.add_argument("cartella", type=_cartella)
    a.add_argument("--grandi", type=int, default=50, metavar="N")
    a.add_argument("--csv", type=Path, default=None, metavar="FILE")

    cf = sub.add_parser("confronta", help=T("confronta due cartelle (per percorso relativo)"))
    cf.add_argument("a", type=_cartella)
    cf.add_argument("b", type=_cartella)
    cf.add_argument("--ext", type=_elenco, default=None, metavar="a,b")
    cf.add_argument("--a-fondo", action="store_true", help=T("confronta tutto il contenuto (lento)"))
    cp = cf.add_mutually_exclusive_group()
    cp.add_argument("--copia-in-b", action="store_true", help=T("copia in B i file che mancano in B"))
    cp.add_argument("--copia-in-a", action="store_true", help=T("copia in A i file che mancano in A"))
    cp.add_argument("--specchio", action="store_true",
                    help=T("rende B uguale ad A: copia i mancanti, aggiorna i diversi (versione di B nel Cestino)"))
    cf.add_argument("--togli-extra", action="store_true",
                    help=T("con --specchio: i file che ci sono solo in B vanno nel Cestino"))
    cf.add_argument("--applica", action="store_true")

    sz = sub.add_parser("spazio", help=T("peso di ogni sottocartella e file più grandi"))
    sz.add_argument("cartella", type=_cartella)
    sz.add_argument("--grandi", type=int, default=20, metavar="N")

    os_ = sub.add_parser("osserva", help=T("guarda una cartella e smista i file nuovi (avviso o automatico)"))
    os_.add_argument("cartella", type=_cartella)
    os_.add_argument("destinazione", type=Path)
    os_.add_argument("--regola", choices=osserva.REGOLE, default="estensione")
    os_.add_argument("--ext", type=_elenco, default=None, metavar="a,b")
    os_.add_argument("--automatico", action="store_true",
                     help=T("sposta da solo (con registro, annullabile). Senza: solo avvisi"))
    os_.add_argument("--ogni", type=float, default=10, metavar="SEC", help=T("ogni quanti secondi controlla"))
    os_.add_argument("--stabile", type=float, default=10, metavar="SEC",
                     help=T("un file è pronto se non cambia da questi secondi"))
    os_.add_argument("--massimo", type=int, default=50, metavar="N", help=T("file al massimo per controllo"))
    os_.add_argument("--una-volta", action="store_true", help=T("un solo controllo (per le pianificazioni)"))
    os_.add_argument("--stato", type=Path, default=None, metavar="FILE", help=T("dove ricordare i file visti"))

    gi = sub.add_parser("giro", help=T("(pianificazioni) esegue una volta una pianificazione, solo anteprima"))
    gi.add_argument("id")
    pi = sub.add_parser("pianifica", help=T("controlli ricorrenti: solo anteprima, mai azioni da soli"))
    ps = pi.add_subparsers(dest="modo", required=True)
    ps.add_parser("elenco")
    pa = ps.add_parser("aggiungi", help=T("organizer pianifica aggiungi --ora 03:00 -- integrita /cartella"))
    pa.add_argument("--nome", default="")
    pa.add_argument("--ora", required=True, metavar="HH:MM")
    pa.add_argument("cmd", nargs=argparse.REMAINDER, metavar="comando")
    pt = ps.add_parser("togli")
    pt.add_argument("id")
    pu_ = ps.add_parser("ultimo", help=T("risultato dell'ultimo giro"))
    pu_.add_argument("id")

    sub.add_parser("storico", help=T("elenco delle operazioni annullabili (più recenti per prime)"))
    an = sub.add_parser("annulla", help=T("annulla un'operazione dal suo registro"))
    an.add_argument("registro", type=Path)
    an.add_argument("--solo", type=_elenco, default=None, metavar="0,2",
                    help=T("giri «cestino»: rimetti solo questi numeri (vedi storico)"))
    return p


class _Uscita:
    """Raccoglie il risultato: testo per l'utente, struttura per --json."""

    def __init__(self, json_):
        self.json = json_
        self.dati = {}

    def riga(self, testo=""):
        if not self.json:
            print(testo)

    def metti(self, **kw):
        self.dati.update(kw)

    def fine(self):
        if self.json:
            print(json.dumps(self.dati, ensure_ascii=False, indent=2, default=str))


def _avanzamento(args):
    if args.json or sys.stderr is None or not sys.stderr.isatty():
        return None

    def f(fatti, tot, unita=""):
        if tot:
            print(f"\r{fatti}/{tot} {unita}".rstrip() + "   ", end="", file=sys.stderr, flush=True)
    return f


def _fine_avanzamento(av):
    if av:
        print(file=sys.stderr)


def _mostra_gruppi(u, gruppi):
    u.metti(gruppi=[{"chiave": g.chiave, "tieni": str(g.tieni),
                     "togli": [str(p) for p in g.da_togliere],
                     "diversi": sorted(str(p) for p in g.diversi),
                     "note": {str(p): m for p, m in g.note.items()}} for g in gruppi])
    liberi = 0
    for g in gruppi:
        u.riga(f"= {g.chiave}")
        u.riga(T("  tieni: {0}").format(g.tieni))
        for p in g.da_togliere:
            u.riga(T("  togli: {0}").format(p) + (T("  (non toccato)") if p in g.diversi else "")
                   + (f"  [{g.note[p]}]" if p in g.note else ""))
            if p not in g.diversi:
                liberi += g.dimensioni.get(p, 0)
    u.metti(gruppi_n=len(gruppi), byte_da_liberare=liberi)
    u.riga(T("{0} gruppi, {1} da liberare").format(len(gruppi), analisi.misura(liberi)))


def _togli_gruppi(u, gruppi, evento, av):
    esclusi = {p for g in gruppi for p in g.diversi}      # stesso nome ma contenuto diverso: mai
    fatti, errori = duplicati.togli(gruppi, esclusi, evento, av)
    _fine_avanzamento(av)
    u.metti(cestinati=fatti, errori=errori)
    u.riga(T("nel Cestino: {0}").format(fatti))
    for e in errori:
        u.riga(T("errore: {0}").format(e))
    return ERRORI if errori else OK


def _esegui(args, u, evento):
    av = _avanzamento(args)
    c = args.comando
    if c == "duplicati":
        sott = not getattr(args, "senza_sottocartelle", False)
        if args.modo == "contenuto":
            g = duplicati.per_contenuto(args.cartella, sott, args.ext, args.criterio, evento, av)
        elif args.modo == "nome":
            g = duplicati.per_nome(args.cartella, sott, args.ext, args.criterio, evento, av,
                                   compressa=args.compressa)
        elif args.modo == "foto":
            g = foto.simili(args.cartella, sott, args.ext, args.soglia, evento, av)
        elif args.modo == "confronto":
            g = duplicati.fra_cartelle(args.origine, args.altra, sott, args.ext, evento, av)
        elif args.modo == "ebook":
            g = ebook.per_titolo(args.cartella, sott, args.formati, not args.anche_fra_cartelle,
                                 args.a_fondo, evento, av)
        else:
            g = duplicati.cartelle_doppie(args.cartella1, args.cartella2, args.tieni, evento, av)
        _fine_avanzamento(av)
        _mostra_gruppi(u, g)
        return _togli_gruppi(u, g, evento, av) if args.applica and g else OK

    if c == "integrita":
        rotti = integrita.controlla_tutti(args.cartella, not args.senza_sottocartelle, args.ext,
                                          args.a_fondo, evento, av)
        _fine_avanzamento(av)
        u.metti(rotti=[{"percorso": str(p), "motivo": m} for p, m in rotti])
        for p, m in rotti:
            u.riga(T("rotto: {0}  ({1})").format(p, m))
        u.riga(T("{0} file rotti").format(len(rotti)))
        if not (args.applica and rotti):
            return OK
        fatti, errori = pulizia.al_cestino([p for p, _ in rotti], evento, av)
        _fine_avanzamento(av)
        u.metti(cestinati=fatti, errori=errori)
        u.riga(T("nel Cestino: {0}").format(fatti))
        for e in errori:
            u.riga(T("errore: {0}").format(e))
        return ERRORI if errori else OK

    if c == "pulizia":
        if args.modo == "tieni":
            piano = pulizia.piano_tieni_solo(args.cartella, args.ext, not args.senza_sottocartelle)
            tipo = "togli"
        elif args.modo == "data":
            piano = pulizia.piano_per_data(args.cartella, args.da, args.a, args.ext,
                                           not args.senza_sottocartelle)
            tipo = "togli"
        else:
            piano = pulizia.piano_cartelle_vuote(args.cartella)
            tipo = "vuota"
        u.metti(piano=[str(p) for p in piano])
        for p in piano:
            u.riga(f"{tipo}: {p}")
        u.riga(T("{0} da mandare al Cestino").format(len(piano)))
        if not (args.applica and piano):
            return OK
        fatti, errori = pulizia.al_cestino(piano, evento, av)
        _fine_avanzamento(av)
        u.metti(cestinati=fatti, errori=errori)
        u.riga(T("nel Cestino: {0}").format(fatti))
        for e in errori:
            u.riga(T("errore: {0}").format(e))
        return ERRORI if errori else OK

    if c == "sposta":
        sott = getattr(args, "sottocartelle", True) if args.modo != "raccogli" else not args.senza_sottocartelle
        f = {"raccogli": sposta.piano_raccogli, "az": sposta.piano_smista_az,
             "estensione": sposta.piano_smista_estensione, "data": sposta.piano_smista_data}[args.modo]
        piano = f(args.sorgente, args.destinazione, args.ext, sott)
        u.metti(piano=[[str(a), str(b)] for a, b in piano])
        for a, b in piano:
            u.riga(f"{a} -> {b}")
        u.riga((T("{0} file da copiare") if args.copia else T("{0} file da spostare")).format(len(piano)))
        if not (args.applica and piano):
            return OK
        fatti, errori, reg = sposta.esegui(piano, args.copia,
                                           args.sorgente if args.togli_vuote else None, evento, av)
        _fine_avanzamento(av)
        u.metti(fatti=fatti, errori=errori, registro=reg)
        u.riga(T("fatti: {0}").format(fatti) + (T(", registro: {0}").format(reg) if reg else ""))
        for e in errori:
            u.riga(T("errore: {0}").format(e))
        return ERRORI if errori else OK

    if c == "impronte":
        if args.modo == "crea":
            r = impronte.crea(args.cartella, not args.senza_sottocartelle, evento, av)
            _fine_avanzamento(av)
            u.metti(**r)
            u.riga(T("impronte di {0} file ({1} lette ora, {2} tolte)").format(r['file'], r['nuovi'], r['tolti']))
            return OK
        r = impronte.verifica(args.cartella, evento, av)
        _fine_avanzamento(av)
        u.metti(**r)
        for nome, uno in (("rovinati", T("rovinato")), ("modificati", T("modificato")), ("mancanti", T("mancante")),
                          ("nuovi", T("nuovo")), ("illeggibili", T("illeggibile"))):
            for rel in r[nome]:
                u.riga(f"{uno}: {rel}")
        u.riga(T("{0} controllati, {1} rovinati, {2} modificati, {3} mancanti, {4} nuovi").format(r['controllati'], len(r['rovinati']), len(r['modificati']), len(r['mancanti']), len(r['nuovi'])))
        return OK

    if c == "archivi":
        estrae = args.modo == "estrai"
        if estrae:
            voci, rifiutati = [], []
            for p in archivi.trova(args.cartella, not args.senza_sottocartelle):
                try:
                    r = archivi.controlla(p)
                    voci.append(p)
                    u.riga(T("{0}: {1} file, {2}").format(p, r['file'], analisi.misura(r['byte'])))
                except OSError as e:
                    rifiutati.append(f"{p.name}: {e}")
                    u.riga(T("non si estrae: {0}: {1}").format(p, e))
        else:
            voci = sorted(p for p in sicuro.tutti(args.cartella, False)
                          if p.is_dir() and any(x.is_file() for x in sicuro.tutti(p, True)))
            rifiutati = []
            for p in voci:
                u.riga(str(p))
        u.metti(trovati=[str(p) for p in voci], rifiutati=rifiutati)
        u.riga((T("{0} da estrarre, {1} rifiutati") if estrae else T("{0} da chiudere in zip, {1} rifiutati")).format(
            len(voci), len(rifiutati)))
        if not (args.applica and voci):
            return ERRORI if rifiutati else OK
        r = archivi.esegui(voci, args.modo, args.cestina, evento, av)
        _fine_avanzamento(av)
        u.metti(fatti=[str(x[1]) for x in r["fatti"]], cestinati=r["cestinati"], errori=r["errori"])
        u.riga(T("fatti: {0}, originali nel Cestino: {1}").format(len(r['fatti']), r['cestinati']))
        for e in r["errori"]:
            u.riga(T("errore: {0}").format(e))
        return ERRORI if (r["errori"] or rifiutati) else OK

    if c == "immagini":
        if not 30 <= args.qualita <= 100:
            u.riga(T("errore: --qualita fra 30 e 100"))
            return ERRORI
        try:
            voci = immagini.piano(args.cartella, not args.senza_sottocartelle, args.formato, args.lato,
                                  args.dati, args.sostituisci)
        except ValueError as e:
            u.riga(T("errore: {0}").format(e))
            return ERRORI
        pronte = [v for v in voci if not v["salta"]]
        for v in pronte:
            u.riga(f"{v['p']} -> {v['dest'].name}: {v['cosa']}")
        u.metti(da_fare=[{"file": str(v["p"]), "diventa": str(v["dest"]), "cosa": v["cosa"]} for v in pronte],
                saltate=[{"file": str(v["p"]), "motivo": v["salta"]} for v in voci if v["salta"]])
        u.riga(T("{0} da fare, {1} saltate").format(len(pronte), len(voci) - len(pronte)))
        if not (args.applica and pronte):
            return OK
        r = immagini.esegui(pronte, args.dati, args.qualita, args.sostituisci, evento, av)
        _fine_avanzamento(av)
        u.metti(fatte=len(r["fatti"]), prima=r["prima"], dopo=r["dopo"], errori=r["errori"])
        u.riga(T("fatte: {0}, da {1} a {2}").format(len(r['fatti']), analisi.misura(r['prima']), analisi.misura(r['dopo'])))
        for e in r["errori"]:
            u.riga(T("errore: {0}").format(e))
        return ERRORI if r["errori"] else OK

    if c == "nomi":
        voci = nomi.cerca(args.cartella, not args.senza_sottocartelle, args.vuoti, evento, av)
        _fine_avanzamento(av)
        for v in voci:
            u.riga(f"{nomi.PROBLEMI[v['problema']]}: {nomi._corto(v['percorso'])}"
                   + (f" -> {v['nuovo']}" if v["nuovo"] else ""))
        u.metti(trovati=[{"percorso": nomi._corto(v["percorso"]), "problema": v["problema"], "diventa": v["nuovo"]}
                         for v in voci])
        u.riga(T("{0} trovati").format(len(voci)))
        da_fare = [v for v in voci if v["problema"] in nomi.RINOMINA or v["problema"] == "vuoto"]
        if not (args.applica and da_fare):
            return OK
        r = nomi.sistema(da_fare, evento, av)
        _fine_avanzamento(av)
        u.metti(rinominati=len(r["rinominati"]), cestinati=r["cestinati"], errori=r["errori"])
        u.riga(T("rinominati: {0}, nel Cestino: {1}").format(len(r['rinominati']), r['cestinati']))
        for e in r["errori"]:
            u.riga(T("errore: {0}").format(e))
        return ERRORI if r["errori"] else OK

    if c == "analisi":
        r = analisi.analizza(args.cartella, evento, av, args.grandi)
        _fine_avanzamento(av)
        u.metti(file=r["file"], byte=r["byte"],
                estensioni=[{"estensione": e, "file": n, "byte": s} for e, n, s in r["estensioni"]],
                grandi=[{"byte": s, "percorso": str(p)} for s, p in r["grandi"]])
        u.riga(T("{0} file, {1}").format(r['file'], analisi.misura(r['byte'])))
        for e, n, s in r["estensioni"][:20]:
            u.riga(T("  {0:<12} {1:>8} file  {2:>10}").format(e, n, analisi.misura(s)))
        if args.csv:
            analisi.esporta_csv(r, args.csv)
            u.riga(T("CSV: {0}").format(args.csv))
        return OK

    if c == "confronta":
        r = confronto.confronta(args.a, args.b, args.ext, args.a_fondo, evento, av)
        _fine_avanzamento(av)
        u.metti(uguali=r["uguali"], percentuale=r["percentuale"],
                solo_a=[x[0] for x in r["solo_a"]], solo_b=[x[0] for x in r["solo_b"]],
                diversi=[x[0] for x in r["diversi"]])
        u.riga(T("uguali: {0} ({1}%)").format(r['uguali'], r['percentuale']))
        for etichetta, voci in ((T("solo in A"), r["solo_a"]), (T("solo in B"), r["solo_b"])):
            for x in voci:
                u.riga(f"{etichetta}: {x[0]}")
        for x in r["diversi"]:
            u.riga(T("diverso: {0}").format(x[0]))
        if r["incompleto"]:
            u.riga(T("confronto incompleto: fermato o cartelle non lette"))
        if args.specchio:
            try:
                azioni = confronto.piano_specchio(r, args.b, args.togli_extra)
            except ValueError as e:
                u.riga(T("errore: {0}").format(e))
                return ERRORI
            conta = {c: sum(1 for x in azioni if x[0] == c) for c in ("copia", "aggiorna", "togli")}
            u.metti(da_copiare=conta["copia"], da_aggiornare=conta["aggiorna"], da_togliere=conta["togli"])
            u.riga(T("specchio di A in B: {0} da copiare, {1} da aggiornare, {2} da togliere").format(conta['copia'], conta['aggiorna'], conta['togli']))
            if not (args.applica and azioni):
                return OK
            s = confronto.esegui_specchio(azioni, evento, av, b=args.b)
            _fine_avanzamento(av)
            u.metti(copiati=s["copiati"], aggiornati=s["aggiornati"], tolti=s["tolti"], errori=s["errori"])
            u.riga(T("copiati: {0}, aggiornati: {1}, tolti: {2}").format(s['copiati'], s['aggiornati'], s['tolti']))
            for e in s["errori"]:
                u.riga(T("errore: {0}").format(e))
            return ERRORI if s["errori"] else OK
        if not (args.copia_in_a or args.copia_in_b):
            return OK
        piano = (confronto.piano_copia(r["solo_a"], args.b) if args.copia_in_b
                 else confronto.piano_copia(r["solo_b"], args.a))
        u.riga(T("{0} file da copiare").format(len(piano)))
        if not (args.applica and piano):
            return OK
        fatti, errori, _ = sposta.esegui(piano, True, None, evento, av)
        _fine_avanzamento(av)
        u.metti(copiati=fatti, errori=errori)
        u.riga(T("copiati: {0}").format(fatti))
        for e in errori:
            u.riga(T("errore: {0}").format(e))
        return ERRORI if errori else OK

    if c == "spazio":
        r = spazio.cartelle(args.cartella, evento, av, args.grandi)
        _fine_avanzamento(av)
        u.metti(file=r["file"], byte=r["byte"],
                cartelle=[{"nome": n, "byte": b, "file": q} for n, b, q in r["voci"]],
                grandi=[{"byte": b, "percorso": str(p)} for b, p in r["grandi"]])
        u.riga(T("{0} file, {1}").format(r['file'], analisi.misura(r['byte'])))
        for n, b, q in r["voci"][:30]:
            u.riga(T("  {0:>10}  {1:>7} file  {2}").format(analisi.misura(b), q, n))
        for b, p in r["grandi"]:
            u.riga(f"  {analisi.misura(b):>10}  {p}")
        return OK

    if c == "osserva":
        return _osserva(args, u, evento, av)

    if c == "giro":
        d = pianifica.giro(args.id)
        u.metti(**{k: d[k] for k in ("id", "nome", "quando", "codice")})
        u.riga(pianifica.riassunto(d))
        # il codice del comando pianificato: l'Utilita' di pianificazione / systemd mostrano l'esito vero
        return d["codice"] if d.get("codice") in (OK, ERRORI, USO) else ERRORI

    if c == "pianifica":
        if args.modo == "elenco":
            jobs = pianifica.carica()
            u.metti(pianificazioni=[dict(j, ultimo=pianifica.riassunto(pianifica.ultimo(j["id"]))) for j in jobs])
            for j in jobs:
                u.riga(T("{0}  ogni giorno alle {1}  {2}  [{3}]").format(j['id'], j['ora'], j['nome'], pianifica.riassunto(pianifica.ultimo(j['id']))))
        elif args.modo == "aggiungi":
            cmd = [a for a in args.cmd if a != "--"]
            j = pianifica.aggiungi(args.nome, args.ora, cmd)
            u.metti(id=j["id"])
            u.riga(T("pianificata {0}: ogni giorno alle {1}, solo anteprima").format(j['id'], j['ora']))
        elif args.modo == "togli":
            u.metti(tolta=pianifica.togli(args.id))
            u.riga(T("tolta") if u.dati["tolta"] else T("non c'era"))
        else:
            d = pianifica.ultimo(args.id)
            u.metti(ultimo=d)
            u.riga(pianifica.riassunto(d))
        return OK

    if c == "storico":
        voci = sicuro.elenco_registri()
        u.metti(registri=[{"file": d["file"], "quando": d.get("quando"), "tipo": d.get("tipo"),
                           "descrizione": d.get("descrizione", ""), "annullato": bool(d.get("annullato")),
                           "elementi": len(d.get("voci", d.get("mosse", d.get("tag", []))))} for d in voci])
        for d in voci:
            u.riga(f"{d.get('quando')}  {d.get('tipo'):<8} {T('annullato') if d.get('annullato') else T('attivo'):<9} "
                   f"{d.get('descrizione', '')}  [{d['file']}]")
        return OK

    if c == "annulla":
        if args.solo:
            d = json.loads(args.registro.read_text(encoding="utf-8"))
            if d.get("tipo") != "cestino":
                print(T("errore: --solo vale solo per i giri «cestino»"), file=sys.stderr)
                return USO
            rimessi, problemi = sicuro.annulla_cestino(args.registro, d, [int(x) for x in args.solo])
        else:
            rimessi, problemi = sicuro.annulla_registro(str(args.registro))
        u.metti(rimessi=rimessi, problemi=problemi)
        u.riga(T("rimessi: {0}").format(rimessi))
        for e in problemi:
            u.riga(T("problema: {0}").format(e))
        return ERRORI if problemi else OK
    return USO


def _osserva(args, u, evento, av) -> int:
    stato_file = args.stato or (sicuro.cartella_dati() / ("osserva_" + hashlib.sha1(
        str(args.cartella.resolve()).encode()).hexdigest()[:10] + ".json"))
    try:
        stato = json.loads(stato_file.read_text(encoding="utf-8"))
        nuovo = not isinstance(stato, dict)
    except (OSError, ValueError):
        stato, nuovo = {}, True
    if nuovo:
        stato = {}
    annunciati, totale, sbagli = set(), 0, 0
    print((T("Osservo {0} (automatico). Ctrl+C per fermare.") if args.automatico
           else T("Osservo {0} (solo avvisi). Ctrl+C per fermare.")).format(args.cartella),
          file=sys.stderr)
    try:
        while True:
            pronti = osserva.passo(args.cartella, stato, None, args.stabile, baseline=nuovo, estensioni=args.ext)
            nuovo = False
            pronti = pronti[:max(1, args.massimo)]
            mosse = osserva.piano(pronti, args.regola, args.destinazione) if pronti else []
            if args.automatico and mosse:
                fatti, errori, reg = sposta.esegui(mosse, False, None, evento, None)
                totale += fatti
                u.riga(T("spostati {0}").format(fatti) + (T(", registro: {0}").format(reg) if reg else ""))
                sbagli += len(errori)
                for e in errori:
                    u.riga(T("errore: {0}").format(e))
            else:
                for da, a in mosse:
                    if da not in annunciati:
                        annunciati.add(da)
                        u.riga(T("da spostare: {0} -> {1}").format(da, a))
            try:
                tmp = stato_file.with_suffix(".tmp")
                tmp.write_text(json.dumps(stato), encoding="utf-8")
                os.replace(tmp, stato_file)
            except OSError:
                pass
            if args.una_volta:
                break
            if evento.wait(max(0.2, args.ogni)):
                break
    except KeyboardInterrupt:
        evento.set()
    u.metti(spostati=totale, errori=sbagli)
    return ERRORI if sbagli else OK


def main(argv=None) -> int:
    try:
        args = _parser().parse_args(argv)
    except SystemExit as e:
        return e.code if isinstance(e.code, int) else USO
    for flusso in (sys.stdout, sys.stderr):        # nomi giapponesi & co. anche con l'uscita in un file
        try:
            if flusso.isatty():
                flusso.reconfigure(errors="replace")
            else:                                  # in un file: UTF-8, non la codifica della console
                flusso.reconfigure(encoding="utf-8", errors="replace")
        except (AttributeError, ValueError, OSError):
            pass
    u = _Uscita(args.json)
    evento = threading.Event()
    try:
        sicuro.NOMI_STORTI.clear()
        codice = _esegui(args, u, evento)
        storti = sicuro.annuncia_storti()
        if storti:
            u.metti(nomi_saltati=storti)
            print(storti, file=sys.stderr)
        u.fine()
    except KeyboardInterrupt:
        evento.set()
        print(T("Fermato."), file=sys.stderr)
        return ERRORI
    except (ValueError, OSError) as e:
        print(T("errore: {0}").format(e), file=sys.stderr)
        return USO if isinstance(e, ValueError) else ERRORI
    return codice
