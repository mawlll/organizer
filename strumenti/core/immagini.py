# SPDX-License-Identifier: GPL-3.0-or-later
# Copyright (C) 2026 Organizer contributors - written with Claude (Anthropic)
"""Immagini in blocco: cambia formato (JPG, PNG, WebP; legge anche HEIC se c'e' pillow-heif),
riduce il lato lungo, toglie la posizione GPS o tutti i dati nascosti (EXIF, XMP, IPTC).

Regole: il risultato nasce accanto all'originale con un nome libero; «sostituisci» manda
l'originale nel Cestino solo dopo che il file nuovo e' scritto e riletto. Mai ingrandire.
Un JPG a cui si tolgono solo i dati NON viene ricompresso: si tagliano i blocchi dei dati e
l'immagine resta identica, pixel per pixel."""
import uuid
from pathlib import Path

from . import sicuro
from .sicuro import tutti
from .lingua import T

FORMATI = {"JPG": ".jpg", "PNG": ".png", "WebP": ".webp"}
DATI = ("tieni", "gps", "tutti")                   # dati nascosti: tenerli, togliere la posizione, toglierli tutti
LEGGE = {".jpg", ".jpeg", ".png", ".webp", ".bmp", ".tif", ".tiff", ".gif"}
HEIC = {".heic", ".heif"}
ORIENTAMENTO, GPS = 0x0112, 0x8825
_heic = None


def legge_heic() -> bool:
    """True se pillow-heif c'e' (le foto degli iPhone)."""
    global _heic
    if _heic is None:
        try:
            import pillow_heif
            pillow_heif.register_heif_opener()
            _heic = True
        except Exception:
            _heic = False
    return _heic


def estensioni() -> set:
    return LEGGE | (HEIC if legge_heic() else set())


def _formato_di(p: Path) -> str | None:
    e = p.suffix.lower()
    return {".jpg": "JPG", ".jpeg": "JPG", ".png": "PNG", ".webp": "WebP"}.get(e)


def _exif_nuovo(img, dati: str) -> bytes:
    """EXIF da scrivere: «gps» = tutto meno la posizione; «tutti» = solo l'orientamento, cosi'
    la foto non appare girata."""
    from PIL import Image
    vecchio = img.getexif()
    if dati == "gps":
        if GPS in vecchio:
            del vecchio[GPS]
        return vecchio.tobytes() if len(vecchio) else b""
    nuovo = Image.Exif()
    if vecchio.get(ORIENTAMENTO, 1) != 1:
        nuovo[ORIENTAMENTO] = vecchio[ORIENTAMENTO]
    return nuovo.tobytes() if len(nuovo) else b""


def ha_gps(p) -> bool:
    from PIL import Image
    try:
        with Image.open(p) as img:
            return bool(img.getexif().get_ifd(GPS))
    except Exception:
        return False


XMP = (b"http://ns.adobe.com/xap/1.0/\x00", b"http://ns.adobe.com/xmp/extension/\x00")


def jpeg_senza_dati(dati: bytes, exif: bytes, tutto: bool) -> bytes:
    """Riscrive i blocchi iniziali di un JPG senza toccare l'immagine: via EXIF e XMP (e con
    `tutto` anche IPTC e commenti), dentro l'EXIF nuovo (puo' essere vuoto)."""
    if dati[:2] != b"\xff\xd8":
        raise ValueError(T("non e' un JPG"))
    testa, tenuti, i = b"\xff\xd8", [], 2
    while i + 4 <= len(dati) and dati[i] == 0xFF:
        segno = dati[i + 1]
        if segno == 0xDA or 0xD0 <= segno <= 0xD9:   # inizio dell'immagine: il resto si copia com'e'
            break
        lung = int.from_bytes(dati[i + 2:i + 4], "big")
        if lung < 2 or i + 2 + lung > len(dati):
            raise ValueError(T("JPG rovinato"))
        corpo = dati[i + 4:i + 2 + lung]
        via = (segno == 0xE1 and (corpo.startswith(b"Exif\x00\x00") or corpo.startswith(XMP)))
        if tutto and segno in (0xED, 0xFE):          # IPTC di Photoshop, commento
            via = True
        if not via:
            tenuti.append(dati[i:i + 2 + lung])
        i += 2 + lung
    nuovo = b""
    if exif:
        corpo = exif if exif.startswith(b"Exif\x00\x00") else b"Exif\x00\x00" + exif
        if len(corpo) + 2 > 0xFFFF:
            raise ValueError(T("EXIF troppo grande"))
        nuovo = b"\xff\xe1" + (len(corpo) + 2).to_bytes(2, "big") + corpo
    # l'EXIF va subito dopo il blocco JFIF, se c'e'
    if tenuti and tenuti[0][1] == 0xE0:
        return testa + tenuti[0] + nuovo + b"".join(tenuti[1:]) + dati[i:]
    return testa + nuovo + b"".join(tenuti) + dati[i:]


def misura_nuova(w: int, h: int, lato_max: int) -> tuple[int, int]:
    """Lato lungo portato a `lato_max`, proporzioni tenute; mai ingrandire."""
    if not lato_max or max(w, h) <= lato_max:
        return w, h
    k = lato_max / max(w, h)
    return max(1, round(w * k)), max(1, round(h * k))


def piano(cartella, sottocartelle=True, formato=None, lato_max=0, dati="tieni", sostituisci=False) -> list[dict]:
    """Una voce per immagine: {"p", "dest", "w", "h", "nw", "nh", "cosa", "salta"}.
    `salta` = motivo per cui non si tocca (gia' a posto, animata, non si apre)."""
    from PIL import Image
    if formato is not None and formato not in FORMATI:
        raise ValueError(T("formato sconosciuto: {0}").format(formato))
    if dati not in DATI:
        raise ValueError(T("scelta sconosciuta: {0}").format(dati))
    if lato_max < 0 or (0 < lato_max < 16):
        raise ValueError(T("lato lungo: almeno 16 pixel (0 = non ridurre)"))
    ammessi, occupati, out = estensioni(), set(), []
    for p in sorted(tutti(Path(cartella), sottocartelle)):
        if not p.is_file() or p.suffix.lower() not in ammessi:
            continue
        v = {"p": p, "dest": None, "w": 0, "h": 0, "nw": 0, "nh": 0, "cosa": "", "salta": ""}
        out.append(v)
        try:
            with Image.open(p) as img:
                v["w"], v["h"] = img.size
                animata = getattr(img, "n_frames", 1) > 1
                piu_immagini = animata and img.format == "MPO"
                profonda = img.mode in ("I", "F") or img.mode.startswith("I;16")
                intatta = img.mode == "I;16"         # l'unica che il PNG sa riscrivere com'e'
                xmp = img.info.get("xmp") or b""
                xmp = xmp.encode("utf-8", "replace") if isinstance(xmp, str) else bytes(xmp)
                gps_xmp = b"GPSLatitude" in xmp or b"GPSLongitude" in xmp
                con_dati = bool(len(img.getexif())) or bool(xmp) or bool(img.info.get("comment"))
                con_gps = bool(img.getexif().get_ifd(GPS)) or gps_xmp
        except Exception as e:
            v["salta"] = T("non si apre: {0}").format(type(e).__name__)
            continue
        if piu_immagini:                             # JPG con una seconda immagine dentro (anteprima, profondita')
            v["salta"] = T("piu' immagini nello stesso file: non si tocca")
            continue
        if animata:
            v["salta"] = T("animata: non si tocca")
            continue
        di = _formato_di(p)
        verso = formato or di
        if verso is None:
            v["salta"] = T("scegli un formato di arrivo")
            continue
        v["nw"], v["nh"] = misura_nuova(v["w"], v["h"], lato_max)
        if profonda and (not intatta or verso != "PNG" or (v["nw"], v["nh"]) != (v["w"], v["h"])):
            # 16 bit per punto: portata a 8 diventerebbe bianca o perderebbe i toni
            v["salta"] = T("a 16 bit: convertirla la rovinerebbe")
            continue
        v["gps_xmp"] = gps_xmp
        cose = []
        if verso != di:
            cose.append(T("in {0}").format(verso))
        if (v["nw"], v["nh"]) != (v["w"], v["h"]):
            cose.append(T("ridotta a {0}×{1}").format(v["nw"], v["nh"]))
        if dati == "gps" and con_gps:
            cose.append(T("via la posizione"))
        elif dati == "tutti" and con_dati:
            cose.append(T("via i dati"))
        if not cose:
            v["salta"] = T("gia' a posto")
            continue
        v["cosa"], v["verso"] = ", ".join(cose), verso
        v["senza_perdita"] = verso == di == "JPG" and (v["nw"], v["nh"]) == (v["w"], v["h"])
        est = p.suffix if verso == di else FORMATI[verso]
        if sostituisci:
            cand = p.with_suffix(est)
            # stesso nome dell'originale: lo prende quando l'originale e' nel Cestino
            v["dest"] = cand if cand == p else sicuro.nome_libero(cand, occupati)
        else:
            v["dest"] = sicuro.nome_libero(p.with_name(f"{p.stem}_nuova{est}") if verso == di
                                           else p.with_suffix(est), occupati)
    return out


def _salva(img, dest: Path, verso: str, exif: bytes | None, qualita: int):
    opz = {}
    if verso == "JPG":
        if img.mode not in ("RGB", "L", "CMYK"):
            from PIL import Image
            if "A" in img.getbands() or img.mode == "P":
                img = img.convert("RGBA")
                fondo = Image.new("RGB", img.size, (255, 255, 255))      # il JPG non ha trasparenza
                fondo.paste(img, mask=img.getchannel("A"))
                img = fondo
            else:
                img = img.convert("RGB")
        opz = {"quality": qualita, "optimize": True}
    elif verso == "WebP":
        if img.mode not in ("RGB", "RGBA"):
            img = img.convert("RGBA" if "A" in img.getbands() or img.mode == "P" else "RGB")
        opz = {"quality": qualita, "method": 4}
    elif verso == "PNG":
        if img.mode not in ("RGB", "RGBA", "L", "LA", "P", "1", "I", "I;16"):
            img = img.convert("RGBA" if "A" in img.getbands() else "RGB")
        opz = {"optimize": True}
    if exif is not None:
        opz["exif"] = exif
    profilo = img.info.get("icc_profile")
    if profilo:
        opz["icc_profile"] = profilo
    img.save(dest, {"JPG": "JPEG", "PNG": "PNG", "WebP": "WEBP"}[verso], **opz)


def converti(v: dict, dati="tieni", qualita=90) -> Path:
    """Esegue una voce del piano. Scrive in un provvisorio accanto, lo rilegge, poi gli da' il
    nome vero; ritorna il file nuovo. L'originale non si tocca qui."""
    from PIL import Image
    p, dest = Path(v["p"]), Path(v["dest"])
    tmp = dest.with_name(f".orgtmp_{uuid.uuid4().hex[:10]}{dest.suffix}")
    try:
        with Image.open(p) as img:
            exif = None if dati == "tieni" else _exif_nuovo(img, dati)
            if v.get("senza_perdita"):
                tmp.write_bytes(jpeg_senza_dati(p.read_bytes(), exif or b"", dati == "tutti"))
            else:
                if dati == "tieni":
                    exif = img.info.get("exif")                    # i dati passano al file nuovo
                else:
                    img.info.pop("xmp", None)
                    img.info.pop("XML:com.adobe.xmp", None)
                    if dati == "tutti":
                        img.info.pop("comment", None)                # il commento e' un dato anche lui
                img.load()
                lavoro = img
                if (v["nw"], v["nh"]) != img.size:
                    lavoro = img.resize((v["nw"], v["nh"]), Image.LANCZOS)
                    lavoro.info = dict(img.info)
                _salva(lavoro, tmp, v["verso"], exif, qualita)
        with Image.open(tmp) as prova:                               # riletto: si apre ed e' della misura giusta
            prova.load()
            if prova.size != (v["nw"], v["nh"]):
                raise OSError(T("il file nuovo non ha la misura attesa"))
        if dest == p:
            return tmp                                               # il chiamante cestina l'originale e rinomina
        sicuro.rinomina_esclusiva(tmp, dest)
        return dest
    except BaseException:
        if tmp.exists():
            sicuro._togli_nostro(tmp)
        raise


def esegui(voci, dati="tieni", qualita=90, sostituisci=False, annulla_evento=None, avanzamento=None) -> dict:
    """{"fatti": [(originale, nuovo)], "errori": [testo], "prima": byte, "dopo": byte}."""
    fatti, errori, prima, dopo = [], [], 0, 0
    with sicuro.giro_cestino(T("immagini: originali sostituiti")):
        for i, v in enumerate(voci):
            if annulla_evento is not None and annulla_evento.is_set():
                break
            p, dest = Path(v["p"]), Path(v["dest"])
            try:
                peso = p.stat().st_size
                nuovo = converti(v, dati, qualita)
                if sostituisci:
                    try:
                        sicuro.cestino(p)
                        if nuovo != dest:
                            sicuro.rinomina_esclusiva(nuovo, dest)
                    except BaseException:
                        if nuovo != dest and nuovo.exists():
                            sicuro._togli_nostro(nuovo)
                        raise
                fatti.append((p, dest))
                prima, dopo = prima + peso, dopo + dest.stat().st_size
            except Exception as e:
                errori.append(f"{p.name}: {e}")
            if avanzamento:
                avanzamento(i + 1, len(voci))
    return {"fatti": fatti, "errori": errori, "prima": prima, "dopo": dopo}
