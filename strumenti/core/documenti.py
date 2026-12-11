# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Metadati di PDF ed EPUB, con gli stessi nomi di campo dei tag audio.
Il file va riscritto per intero: qui si prepara e si controlla la copia nuova; la copia
dell'originale e lo scambio li fa tag.py. Mai una scrittura sopra l'originale."""
import shutil
import zipfile
from pathlib import Path
from xml.dom import minidom
from .lingua import T

PDF = {"title": "/Title", "artist": "/Author", "comment": "/Subject", "genre": "/Keywords"}
EPUB = {"title": "title", "artist": "creator", "comment": "description", "genre": "subject", "date": "date"}
ESTENSIONI = {".pdf", ".epub"}
DC = "http://purl.org/dc/elements/1.1/"
TETTO_OPF = 5 * 1024 * 1024
TETTO_EPUB = 500 * 1024 * 1024                   # somma scompattata: oltre e' una bomba zip


def campi(p) -> dict:
    return PDF if Path(p).suffix.lower() == ".pdf" else EPUB


# --- PDF -----------------------------------------------------------------------------------

def _pdf_apri(p: Path):
    from pypdf import PdfReader
    r = PdfReader(p)
    if r.is_encrypted:
        raise ValueError(T("PDF protetto da password: non lo modifico"))
    return r


def _pdf_firmato(r) -> bool:
    radice = r.trailer["/Root"]
    if "/Perms" in radice:
        return True
    modulo = radice.get("/AcroForm")
    return bool(modulo and modulo.get_object().get("/SigFlags", 0) & 1)


def _pdf_leggi(p: Path) -> dict:
    meta = _pdf_apri(p).metadata or {}
    return {k: str(meta.get(v) or "").strip() for k, v in PDF.items()}


def _pdf_scrivi(p: Path, tmp: Path, valori: dict):
    from pypdf import PdfWriter
    r = _pdf_apri(p)
    if _pdf_firmato(r):
        raise ValueError(T("PDF firmato digitalmente: riscriverlo annullerebbe la firma"))
    w = PdfWriter(clone_from=r)
    meta = {k: str(v) for k, v in (r.metadata or {}).items()}
    for campo, v in valori.items():
        if v is None:
            meta.pop(PDF[campo], None)
        else:
            meta[PDF[campo]] = v
    w.metadata = None
    if meta:
        w.add_metadata(meta)
    _xmp_aggiorna(w, valori)
    with open(tmp, "xb") as f:
        w.write(f)
    if len(_pdf_apri(tmp).pages) != len(r.pages):
        raise ValueError(T("la copia nuova non ha le stesse pagine: originale lasciato com'era"))


RDF = "http://www.w3.org/1999/02/22-rdf-syntax-ns#"
NS_PDF = "http://ns.adobe.com/pdf/1.3/"
# campo -> (spazio dei nomi, nome, contenitore rdf o None se testo semplice)
XMP = {"title": (DC, "title", "Alt"), "artist": (DC, "creator", "Seq"),
       "comment": (DC, "description", "Alt"), "genre": (NS_PDF, "Keywords", None)}


def _xmp_aggiorna(w, valori: dict):
    """Molti lettori (Acrobat per primo) leggono i metadati XMP prima del dizionario Info: se il PDF
    li ha, i campi cambiati si aggiornano anche li', altrimenti la modifica sembrerebbe non fatta.
    Si toccano solo i campi che l'XMP ha gia'; XMP illeggibile o insolito = lasciato com'e'."""
    try:
        flusso = w._root_object.get("/Metadata")
        if flusso is None:
            return
        flusso = flusso.get_object()
        doc = _xml(flusso.get_data())
    except Exception:
        return
    cambiato = False
    for campo, v in valori.items():
        if campo not in XMP:
            continue
        ns, nome, cont = XMP[campo]
        for desc in doc.getElementsByTagNameNS(RDF, "Description"):
            if desc.hasAttributeNS(ns, nome):           # forma breve: attributo
                if v is None:
                    desc.removeAttributeNS(ns, nome)
                else:
                    desc.setAttributeNS(ns, desc.getAttributeNodeNS(ns, nome).name, v)
                cambiato = True
            for el in [e for e in desc.childNodes if e.nodeType == e.ELEMENT_NODE
                       and e.namespaceURI == ns and e.localName == nome]:
                if v is None:
                    desc.removeChild(el)
                elif cont is None:
                    while el.firstChild:
                        el.removeChild(el.firstChild)
                    el.appendChild(doc.createTextNode(v))
                else:
                    voci = el.getElementsByTagNameNS(RDF, "li")
                    if not voci:
                        continue                         # struttura insolita: non si tocca
                    for li in voci[1:]:
                        li.parentNode.removeChild(li)
                    while voci[0].firstChild:
                        voci[0].removeChild(voci[0].firstChild)
                    voci[0].appendChild(doc.createTextNode(v))
                cambiato = True
    if cambiato:
        dati = doc.toxml(encoding="utf-8")         # tiene anche i <?xpacket?> intorno
        if dati.startswith(b"<?xml "):             # dichiarazione aggiunta da minidom: l'XMP non l'aveva
            dati = dati.split(b"?>", 1)[1]
        flusso.set_data(dati)


# --- EPUB ----------------------------------------------------------------------------------

def _xml(dati: bytes):
    if len(dati) > TETTO_OPF:
        raise ValueError(T("EPUB con metadati troppo grandi"))
    testo = dati.decode("utf-8-sig", errors="replace")
    if "<!DOCTYPE" in testo.upper() or "<!ENTITY" in testo.upper() or "\x00" in testo:
        raise ValueError(T("EPUB con XML non ammesso"))
    return minidom.parseString(dati)


def _voce(z: zipfile.ZipFile, nome: str) -> bytes:
    try:
        info = z.getinfo(nome)
    except KeyError:
        raise ValueError(T("EPUB incompleto")) from None
    if info.file_size > TETTO_OPF:
        raise ValueError(T("EPUB con metadati troppo grandi"))
    return z.read(info)


def _opf(z: zipfile.ZipFile):
    """(nome del file OPF dentro lo zip, documento, elemento metadata)."""
    radici = _xml(_voce(z, "META-INF/container.xml")).getElementsByTagNameNS("*", "rootfile")
    if not radici:
        raise ValueError(T("EPUB senza indice"))
    nome = radici[0].getAttribute("full-path")
    doc = _xml(_voce(z, nome))
    meta = doc.getElementsByTagNameNS("*", "metadata")
    if not meta:
        raise ValueError(T("EPUB senza metadati"))
    return nome, doc, meta[0]


def _testo(e) -> str:
    return "".join(n.data for n in e.childNodes if n.nodeType in (n.TEXT_NODE, n.CDATA_SECTION_NODE)).strip()


def _epub_leggi(p: Path) -> dict:
    with zipfile.ZipFile(p) as z:
        _, _, meta = _opf(z)
        return {k: "; ".join(t for t in (_testo(e) for e in meta.getElementsByTagNameNS(DC, v)) if t)
                for k, v in EPUB.items()}


def _epub_modifica(doc, meta, valori: dict):
    for campo, v in valori.items():
        nodi = list(meta.getElementsByTagNameNS(DC, EPUB[campo]))
        if v is None:
            if campo == "title":
                raise ValueError(T("un EPUB deve avere un titolo: non lo cancello"))
            for n in nodi:
                n.parentNode.removeChild(n)
            continue
        if nodi:
            primo = nodi[0]
            for n in nodi[1:]:
                n.parentNode.removeChild(n)
            while primo.firstChild:
                primo.removeChild(primo.firstChild)
        else:
            primo = doc.createElementNS(DC, "dc:" + EPUB[campo])
            primo.setAttribute("xmlns:dc", DC)
            meta.appendChild(primo)
        primo.appendChild(doc.createTextNode(v))


def _epub_scrivi(p: Path, tmp: Path, valori: dict):
    with zipfile.ZipFile(p) as z:
        nomi = z.namelist()
        if sum(i.file_size for i in z.infolist()) > TETTO_EPUB:
            raise ValueError(T("EPUB troppo grande una volta scompattato"))
        if len(set(nomi)) != len(nomi):
            raise ValueError(T("EPUB con voci doppie: non lo riscrivo"))
        if "META-INF/signatures.xml" in nomi:
            raise ValueError(T("EPUB firmato: riscriverlo annullerebbe la firma"))
        opf, doc, meta = _opf(z)
        _epub_modifica(doc, meta, valori)
        nuovo = doc.toxml(encoding="utf-8")
        with zipfile.ZipFile(tmp, "x") as out:
            # "mimetype" per primo e non compresso, come vuole lo standard
            for i in sorted(z.infolist(), key=lambda i: i.filename != "mimetype"):
                if i.filename == opf:
                    out.writestr(i.filename, nuovo, compress_type=zipfile.ZIP_DEFLATED)
                    continue
                voce = zipfile.ZipInfo(i.filename, i.date_time)
                voce.compress_type = zipfile.ZIP_STORED if i.filename == "mimetype" else zipfile.ZIP_DEFLATED
                voce.external_attr, voce.file_size = i.external_attr, i.file_size
                with z.open(i) as da, out.open(voce, "w") as a:      # a pezzi: niente file interi in memoria
                    shutil.copyfileobj(da, a, 1 << 20)
    with zipfile.ZipFile(tmp) as z:
        if z.testzip() is not None or z.namelist().__len__() != len(nomi):
            raise ValueError(T("la copia nuova non è integra: originale lasciato com'era"))


# --- comune --------------------------------------------------------------------------------

def leggi(p) -> dict:
    p = Path(p)
    return _pdf_leggi(p) if p.suffix.lower() == ".pdf" else _epub_leggi(p)


def prepara(p, tmp: Path, valori: dict):
    """Scrive in tmp la versione di p con i valori nuovi e controlla che torni."""
    p = Path(p)
    estranei = [k for k in valori if k not in campi(p)]
    if estranei:
        raise ValueError(T("campo non previsto per ") + p.suffix.lower())
    (_pdf_scrivi if p.suffix.lower() == ".pdf" else _epub_scrivi)(p, tmp, valori)
    letti = leggi(tmp)
    if any((v or "") != letti.get(k, "") for k, v in valori.items()):
        raise ValueError(T("la copia nuova non ha i valori richiesti: originale lasciato com'era"))
