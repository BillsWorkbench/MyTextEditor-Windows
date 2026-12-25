"""Write Win32 .res inputs for the package linker. No SDK or third-party modules."""
from pathlib import Path
from struct import pack, unpack_from
import tomllib

ROOT = Path(__file__).resolve().parent
VERSION = tomllib.loads((ROOT / "Cargo.toml").read_text())["package"]["version"]


def pad(data):
    return data + bytes(-len(data) % 4)


def wide(text):
    return (text + "\0").encode("utf-16le")


def record(kind, number, data):
    header = pack("<IIHHHHIHHII", len(data), 32, 0xffff, kind, 0xffff, number,
                  0, 0x30 if kind else 0, 0x409 if kind else 0, 0, 0)
    return header + pad(data)


def block(key, is_text, value=b"", *children):
    length = len(value) // (2 if is_text else 1)
    buf = pad(pack("<HHH", 0, length, is_text) + wide(key)) + value
    for child in children:
        buf = pad(buf) + child
    return pack("<H", len(buf)) + buf[2:]


def version_info(setup):
    major, minor, patch = map(int, VERSION.split("."))
    ms, ls = major << 16 | minor, patch << 16
    fixed = pack("<13I", 0xfeef04bd, 0x10000, ms, ls, ms, ls, 0x3f, 0,
                 0x40004, 1, 0, 0, 0)
    name = "MyTextEditor Setup" if setup else "MyTextEditor"
    values = dict(CompanyName="BillsWorkbench", FileDescription=name,
                  FileVersion=VERSION, InternalName=name, ProductName="MyTextEditor",
                  OriginalFilename="MyTextEditor-Setup-x64.exe" if setup else "MyTextEditor.exe",
                  ProductVersion=VERSION)
    strings = [block(k, True, wide(s)) for k, s in values.items()]
    table = block("040904B0", True, b"", *strings)
    lang = block("Translation", False, pack("<HH", 0x409, 1200))
    return block("VS_VERSION_INFO", False, fixed,
                 block("StringFileInfo", True, b"", table),
                 block("VarFileInfo", True, b"", lang))


def build():
    ico = (ROOT / "MyTextEditor.ico").read_bytes()
    reserved, kind, count = unpack_from("<HHH", ico)
    if reserved or kind != 1 or not count:
        raise ValueError("Invalid icon")
    data = record(0, 0, b"")
    group = ico[:6]
    for i in range(count):
        start = 6 + 16*i
        size, offset = unpack_from("<II", ico, start+8)
        group += ico[start:start+12] + pack("<H", i+1)
        data += record(3, i+1, ico[offset:offset+size])
    data += record(14, 1, group)
    for name in ["editor", "setup"]:
        dest = ROOT / "target" / (name + ".res")
        dest.write_bytes(data + record(16, 1, version_info(name == "setup")))


if __name__ == "__main__":
    build()
