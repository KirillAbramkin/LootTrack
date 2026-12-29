"""Сборка portable LootTrack: один LootTrack.exe (HUD + движок Rust) + Tesseract + sounds.

Запуск:
    python packaging/build_portable.py --build --zip
    python packaging/build_portable.py --check
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import sqlite3
import struct
import subprocess
import sys
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
DIST = ROOT / "dist"
TARGET = DIST / "LootTrackPortable"
UI_DIR = ROOT / "ui-rune"
UI_EXE = UI_DIR / "target" / "release" / "loottrack-ui.exe"
PACK = ROOT / "packaging"
SOUNDS_SRC = ROOT / "sounds"
TESS_SOURCES = (
    ROOT / "Tesseract-OCR",
    ROOT / "dist" / "LootTrackEngine" / "_internal" / "Tesseract-OCR",
)
TESS_LANGS = ("rus.traineddata", "eng.traineddata")
SOUND_EXTS = (".mp3", ".wav", ".ogg")
# Цели из спеки (в МиБ, как их считает --check).
PORTABLE_TARGET_MB = 300.0
ZIP_TARGET_MB = 200.0
MONSTERS_TOTAL = 778
LOCATIONS_TOTAL = 223


def build_ui() -> None:
    cargo = shutil.which("cargo") or os.environ.get("CARGO")
    if not cargo:
        fallback = Path.home() / ".cargo" / "bin" / "cargo.exe"
        if fallback.is_file():
            cargo = str(fallback)
        else:
            cargo = "cargo"
    print(f"[build] cargo build --release ({UI_DIR})")
    result = subprocess.run([cargo, "build", "--release"], cwd=UI_DIR)
    if result.returncode != 0:
        raise SystemExit("cargo build --release завершился с ошибкой")
    if not UI_EXE.is_file():
        raise SystemExit(f"нет UI: {UI_EXE}")


def pe_imports(path: Path) -> list[str]:
    """Список импортируемых DLL из PE-файла (без внешних зависимостей)."""
    try:
        data = path.read_bytes()
    except OSError:
        return []
    if len(data) < 0x40 or data[:2] != b"MZ":
        return []
    pe_off = struct.unpack_from("<I", data, 0x3C)[0]
    if pe_off + 24 > len(data) or data[pe_off:pe_off + 4] != b"PE\0\0":
        return []
    coff = pe_off + 4
    nsec = struct.unpack_from("<H", data, coff + 2)[0]
    opt_size = struct.unpack_from("<H", data, coff + 16)[0]
    opt = coff + 20
    if opt + 2 > len(data):
        return []
    magic = struct.unpack_from("<H", data, opt)[0]
    dd_off = opt + (112 if magic == 0x20B else 96)
    if dd_off + 16 > len(data):
        return []
    import_rva = struct.unpack_from("<I", data, dd_off + 8)[0]
    if not import_rva:
        return []
    sec_off = opt + opt_size
    sections: list[tuple[int, int, int]] = []
    for i in range(nsec):
        base = sec_off + i * 40
        if base + 40 > len(data):
            break
        vsize, vaddr, rawsize, rawptr = struct.unpack_from("<IIII", data, base + 8)
        sections.append((vaddr, max(vsize, rawsize), rawptr))

    def rva_to_off(rva: int) -> int | None:
        for vaddr, span, rawptr in sections:
            if vaddr <= rva < vaddr + span:
                off = rawptr + (rva - vaddr)
                return off if off < len(data) else None
        return None

    off = rva_to_off(import_rva)
    names: list[str] = []
    while off is not None and off + 20 <= len(data):
        ilt, _ts, _fc, name_rva, iat = struct.unpack_from("<IIIII", data, off)
        if not (ilt or name_rva or iat):
            break
        noff = rva_to_off(name_rva)
        if noff is None:
            break
        end = data.find(b"\0", noff)
        if end < 0:
            break
        names.append(data[noff:end].decode("ascii", "replace"))
        off += 20
    return names


def tesseract_closure(src: Path) -> list[str]:
    """Замыкание импортов libtesseract-5.dll среди DLL в папке Tesseract-OCR."""
    available = {p.name.lower(): p for p in src.iterdir() if p.is_file() and p.suffix.lower() == ".dll"}
    if "libtesseract-5.dll" not in available:
        raise SystemExit(f"нет libtesseract-5.dll в {src}")
    seen: set[str] = set()
    order: list[str] = []
    stack = ["libtesseract-5.dll"]
    while stack:
        name = stack.pop().lower()
        if name in seen:
            continue
        seen.add(name)
        dll = available.get(name)
        if dll is None:
            continue
        order.append(dll.name)
        for dep in pe_imports(dll):
            dep_l = dep.lower()
            if dep_l not in seen and dep_l in available:
                stack.append(dep_l)
    return order


def find_tesseract_source() -> Path:
    for candidate in TESS_SOURCES:
        if (candidate / "libtesseract-5.dll").is_file() and (candidate / "tessdata").is_dir():
            return candidate
    raise SystemExit("не найдена папка Tesseract-OCR с libtesseract-5.dll и tessdata")


def assemble() -> None:
    if not UI_EXE.is_file():
        raise SystemExit(f"нет UI: {UI_EXE}; сначала cargo build --release")
    if not (ROOT / "cards.db").is_file():
        raise SystemExit("нет cards.db в корне проекта")
    if not (ROOT / "monsters.db").is_file():
        raise SystemExit("нет monsters.db в корне проекта")
    if not (ROOT / "locations.db").is_file():
        raise SystemExit("нет locations.db в корне проекта")
    if not (ROOT / "item_icons.db").is_file():
        raise SystemExit("нет item_icons.db в корне проекта")
    if TARGET.exists():
        shutil.rmtree(TARGET)
    TARGET.mkdir(parents=True)
    shutil.copy2(UI_EXE, TARGET / "LootTrack.exe")

    # Tesseract: только libtesseract-5.dll + его DLL-зависимости + rus/eng.
    tess_src = find_tesseract_source()
    tess_dst = TARGET / "Tesseract-OCR"
    (tess_dst / "tessdata").mkdir(parents=True)
    closure = tesseract_closure(tess_src)
    for name in closure:
        shutil.copy2(tess_src / name, tess_dst / name)
    for lang in TESS_LANGS:
        src_lang = tess_src / "tessdata" / lang
        if not src_lang.is_file():
            raise SystemExit(f"нет {src_lang}")
        shutil.copy2(src_lang, tess_dst / "tessdata" / lang)

    # Эффекты дропа (data-driven JSON) рядом с exe.
    effects_src = ROOT / "effects"
    if effects_src.is_dir():
        effects_dst = TARGET / "effects"
        effects_dst.mkdir(exist_ok=True)
        for path in sorted(effects_src.glob("*.json")):
            if path.is_file():
                shutil.copy2(path, effects_dst / path.name)

    # Звуки рядом с exe.
    if SOUNDS_SRC.is_dir():
        (TARGET / "sounds").mkdir(exist_ok=True)
        for path in sorted(SOUNDS_SRC.iterdir()):
            if path.is_file() and path.suffix.lower() in SOUND_EXTS:
                shutil.copy2(path, TARGET / "sounds" / path.name)

    for name in ("prices.json", "aliases.json", "cards.db", "monsters.db", "locations.db", "item_icons.db"):
        source = ROOT / name
        if source.is_file():
            shutil.copy2(source, TARGET / name)
    supporters_src = ROOT / "supporters.json"
    if supporters_src.is_file():
        shutil.copy2(supporters_src, TARGET / "supporters.json")
    for name in ("LootTrack.vbs", "README.txt", "INSTALL.txt"):
        shutil.copy2(PACK / name, TARGET / name)
    size = sum(p.stat().st_size for p in TARGET.rglob("*") if p.is_file())
    print(f"[build] готово: {TARGET}")
    print(f"[build] размер: {size / 1024 / 1024:.1f} МБ; Tesseract DLL: {len(closure)} шт.")


def check() -> int:
    tess = TARGET / "Tesseract-OCR"
    required = [
        TARGET / "LootTrack.exe",
        TARGET / "cards.db",
        TARGET / "monsters.db",
        TARGET / "locations.db",
        TARGET / "item_icons.db",
        TARGET / "prices.json",
        TARGET / "LootTrack.vbs",
        TARGET / "README.txt",
        TARGET / "INSTALL.txt",
        tess / "libtesseract-5.dll",
        tess / "libleptonica-6.dll",
        tess / "tessdata" / "rus.traineddata",
        tess / "tessdata" / "eng.traineddata",
    ]
    missing = [str(path) for path in required if not path.is_file()]
    if missing:
        print("нет файлов:\n  " + "\n  ".join(missing))
        return 1
    if (TARGET / "engine").exists():
        print("в Portable не должно быть папки engine/ (движок встроен в LootTrack.exe)")
        return 1
    forbidden = [
        p for p in TARGET.rglob("*")
        if (p.is_dir() and (p.name.lower() in ("engine", "__pycache__")))
        or (p.is_file() and (
            p.name.lower() == "loottrackengine.exe"
            or p.name.lower() == "python.exe"
            or (p.name.lower().startswith("python") and p.suffix.lower() == ".dll")
            or p.suffix.lower() in (".py", ".pyc", ".pyo", ".spec")
        ))
    ]
    if forbidden:
        print("лишние файлы Python/старого движка: " + ", ".join(str(p) for p in forbidden[:5]))
        return 1
    closure = tesseract_closure(tess)
    if "libtesseract-5.dll" not in [n.lower() for n in closure]:
        print("Tesseract DLL не читается")
        return 1
    actual_tess = {
        p.relative_to(tess).as_posix().lower()
        for p in tess.rglob("*") if p.is_file()
    }
    expected_tess = {n.lower() for n in closure} | {"tessdata/rus.traineddata", "tessdata/eng.traineddata"}
    if actual_tess != expected_tess:
        extra = sorted(actual_tess - expected_tess)
        missing_tess = sorted(expected_tess - actual_tess)
        print(f"состав Tesseract-OCR не совпадает: лишние {extra[:5]}, не хватает {missing_tess[:5]}")
        return 1
    sounds = [p for p in (TARGET / "sounds").glob("*") if p.is_file() and p.suffix.lower() in SOUND_EXTS]
    if not sounds:
        print("нет звуков в sounds/")
        return 1
    src_sounds = [p for p in SOUNDS_SRC.glob("*") if p.is_file() and p.suffix.lower() in SOUND_EXTS] if SOUNDS_SRC.is_dir() else []
    if len(sounds) != len(src_sounds):
        print(f"звуков в Portable {len(sounds)}, ожидалось {len(src_sounds)}")
        return 1
    cards_db = TARGET / "cards.db"
    try:
        con = sqlite3.connect(str(cards_db))
        try:
            cards = con.execute("select count(*) from cards").fetchone()[0]
            types = con.execute("select count(*) from item_types").fetchone()[0]
        finally:
            con.close()
    except sqlite3.Error as exc:
        print(f"cards.db: {exc}")
        return 1
    if cards != 302:
        print(f"cards.db: {cards} карт, ожидалось 302")
        return 1
    if types != 2322:
        print(f"cards.db: {types} типов, ожидалось 2322")
        return 1
    print(f"cards.db: {cards} карт, {types} типов")
    monsters_db = TARGET / "monsters.db"
    try:
        con = sqlite3.connect(str(monsters_db))
        try:
            total = con.execute("select count(*) from monsters").fetchone()[0]
            meta_row = con.execute(
                "select value from meta where key = 'monsters_total'"
            ).fetchone()
        finally:
            con.close()
    except sqlite3.Error as exc:
        print(f"monsters.db: {exc}")
        return 1
    if total != MONSTERS_TOTAL:
        print(f"monsters.db: {total} имён, ожидалось {MONSTERS_TOTAL}")
        return 1
    meta_total = meta_row[0] if meta_row else None
    if str(meta_total) != str(MONSTERS_TOTAL):
        print(f"monsters.db: meta.monsters_total={meta_total!r}, ожидалось {MONSTERS_TOTAL}")
        return 1
    print(f"monsters.db: {total} имён")
    locations_db = TARGET / "locations.db"
    try:
        con = sqlite3.connect(str(locations_db))
        try:
            total = con.execute("select count(*) from locations").fetchone()[0]
            meta_row = con.execute(
                "select value from meta where key = 'locations_total'"
            ).fetchone()
        finally:
            con.close()
    except sqlite3.Error as exc:
        print(f"locations.db: {exc}")
        return 1
    if total != LOCATIONS_TOTAL:
        print(f"locations.db: {total} локаций, ожидалось {LOCATIONS_TOTAL}")
        return 1
    meta_total = meta_row[0] if meta_row else None
    if str(meta_total) != str(LOCATIONS_TOTAL):
        print(f"locations.db: meta.locations_total={meta_total!r}, ожидалось {LOCATIONS_TOTAL}")
        return 1
    print(f"locations.db: {total} локаций")
    effects_dir = TARGET / "effects"
    effects = sorted(effects_dir.glob("*.json")) if effects_dir.is_dir() else []
    if not effects:
        print("нет эффектов в effects/")
        return 1
    for path in effects:
        try:
            data = json.loads(path.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError) as exc:
            print(f"битый JSON эффекта {path.name}: {exc}")
            return 1
        if not isinstance(data, dict) or not isinstance(data.get("layers"), list):
            print(f"битый эффект {path.name}: нет layers")
            return 1
    print(f"effects: {len(effects)}")
    supporters_path = TARGET / "supporters.json"
    if not supporters_path.is_file():
        print("нет supporters.json")
        return 1
    try:
        supporters = json.loads(supporters_path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        print(f"битый supporters.json: {exc}")
        return 1
    def supporter_name(item):
        if isinstance(item, str):
            return item.strip()
        if isinstance(item, dict):
            for key in ("name", "nick"):
                value = item.get(key)
                if isinstance(value, str) and value.strip():
                    return value.strip()
        return ""

    if not isinstance(supporters, list) or not all(supporter_name(x) for x in supporters):
        print("supporters.json: нужен JSON-массив ников (строки или {name, note})")
        return 1
    print(f"supporters: {len(supporters)}")
    icons_path = TARGET / "item_icons.db"
    try:
        with sqlite3.connect(f"file:{icons_path}?mode=ro", uri=True) as icon_con:
            cols = [row[1] for row in icon_con.execute("PRAGMA table_info(icons)")]
            if not all(col in cols for col in ("key", "name", "data")):
                print(f"item_icons.db: нужны колонки key/name/data, есть {cols}")
                return 1
            icons_n, png_n = icon_con.execute(
                "SELECT count(*), sum(CASE WHEN typeof(data)='blob' AND length(data)>8 "
                "AND substr(data,1,8)=X'89504E470D0A1A0A' THEN 1 ELSE 0 END) FROM icons"
            ).fetchone()
    except sqlite3.Error as exc:
        print(f"битый item_icons.db: {exc}")
        return 1
    if icons_n < 2000 or png_n != icons_n:
        print(f"item_icons.db: битые или неполные иконки ({png_n}/{icons_n})")
        return 1
    print(f"item_icons: {icons_n}")
    size_mb = sum(path.stat().st_size for path in TARGET.rglob("*") if path.is_file()) / 1024 / 1024
    print(f"portable: {size_mb:.1f} МБ")
    if size_mb > PORTABLE_TARGET_MB:
        print(f"ошибка: Portable {size_mb:.1f} МБ больше цели {PORTABLE_TARGET_MB:.0f} МБ")
        return 1
    zip_path = DIST / "LootTrack-portable.zip"
    if not zip_path.is_file():
        print(f"ошибка: нет архива {zip_path} (соберите с --zip)")
        return 1
    zip_mb = zip_path.stat().st_size / 1024 / 1024
    print(f"zip: {zip_mb:.1f} МБ")
    if zip_mb > ZIP_TARGET_MB:
        print(f"ошибка: zip {zip_mb:.1f} МБ больше цели {ZIP_TARGET_MB:.0f} МБ")
        return 1
    try:
        with zipfile.ZipFile(zip_path) as zf:
            zip_names = set(zf.namelist())
    except (OSError, zipfile.BadZipFile) as exc:
        print(f"ошибка: не удалось прочитать zip: {exc}")
        return 1
    missing_zip = [f"effects/{path.name}" for path in effects if f"effects/{path.name}" not in zip_names]
    if missing_zip:
        print("в zip нет эффектов: " + ", ".join(missing_zip[:5]))
        return 1
    if "supporters.json" not in zip_names:
        print("в zip нет supporters.json")
        return 1
    if "item_icons.db" not in zip_names:
        print("в zip нет item_icons.db")
        return 1
    for path in TARGET.rglob("*"):
        if not path.is_file():
            continue
        try:
            data = path.read_bytes()
        except OSError:
            continue
        for needle in (b".venv", b"C:\\prj\\lootTrack"):
            if needle in data:
                print(f"лишняя зависимость {needle!r}: {path}")
                return 1
    print("check: ok")
    print("проверка: OK")
    return 0


def make_zip() -> Path:
    target = DIST / "LootTrack-portable.zip"
    if target.exists():
        target.unlink()
    with zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
        for path in sorted(TARGET.rglob("*")):
            if path.is_file():
                archive.write(path, path.relative_to(TARGET).as_posix())
    print(f"[build] архив: {target} ({target.stat().st_size / 1024 / 1024:.1f} МБ)")
    return target


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--build", action="store_true", help="собрать UI (cargo build --release) и Portable")
    parser.add_argument("--check", action="store_true", help="проверить готовую папку")
    parser.add_argument("--zip", action="store_true", help="сделать zip для раздачи")
    args = parser.parse_args()
    if args.build:
        build_ui()
    if args.build or not args.check:
        assemble()
    if args.zip:
        make_zip()
    return check() if (args.check or not args.build) else 0


if __name__ == "__main__":
    sys.exit(main())
