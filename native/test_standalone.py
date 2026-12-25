"""Verify the same standalone EXE that users download, with an empty app cache."""
from pathlib import Path
import ctypes
import struct
import os
import shutil
import subprocess
import tempfile
import tomllib


def check_resources(path, icon, version):
    # Read resources as data. Do not run setup or install anything here.
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    ptr = ctypes.c_void_p
    kernel.LoadLibraryExW.restype = ptr
    kernel.FindResourceW.restype = ptr
    kernel.LoadResource.restype = ptr
    kernel.LockResource.restype = ptr
    module = ptr(kernel.LoadLibraryExW(str(path), None, 2))
    assert module.value, path

    def resource(kind, index):
        item = ptr(kernel.FindResourceW(module, index, kind))
        assert item.value, (path, kind, index)
        data = ptr(kernel.LoadResource(module, item))
        size = kernel.SizeofResource(module, item)
        return ctypes.string_at(kernel.LockResource(data), size)

    try:
        count = struct.unpack_from("<H", icon, 4)[0]
        assert resource(14, 1)[:6] == icon[:6]
        for i in range(count):
            size, pos = struct.unpack_from("<II", icon, 6 + 16*i + 8)
            assert resource(3, i+1) == icon[pos:pos+size]
        assert version.encode("utf-16le") in resource(16, 1)
    finally:
        kernel.FreeLibrary(module)


def main():
    here = Path(__file__).resolve().parent
    version = tomllib.loads((here / "Cargo.toml").read_text())["package"]["version"]
    source = here / "target" / "dist" / f"MyTextEditor-{version}-x64.exe"
    for path in [source, source.with_name("MyTextEditor-Setup-x64.exe")]:
        check_resources(path, (here / "MyTextEditor.ico").read_bytes(), version)
    print("App and setup version and icon resources passed.")
    with tempfile.TemporaryDirectory(prefix="MyTextEditor test ") as tmp:
        root = Path(tmp)
        app = root / "Downloads" / source.name
        app.parent.mkdir()
        shutil.copyfile(source, app)
        profile = root / "Local"
        cache = profile / "BillsWorkbench" / "MyTextEditor" / "runtime" / version
        sample = root / "sample.py"
        sample.write_bytes(b"def total(values):\n    return sum(values)\n")

        def launch():
            result = subprocess.run(
                [app, "--bench", sample],
                env={**os.environ, "LOCALAPPDATA": str(profile)},
                cwd=app.parent, capture_output=True, timeout=30,
            )
            assert result.returncode == 0, result.stderr
            fields = result.stdout.decode().strip().split(",")
            assert int(fields[2]) == sample.stat().st_size and fields[4] == "5"
            assert fields[-1] == "true"
            assert list(app.parent.iterdir()) == [app]
            for name in ("Scintilla.dll", "Lexilla.dll"):
                assert (cache / name).read_bytes() == (here / "target/release" / name).read_bytes()

        launch()
        launch()
        (cache / "Scintilla.dll").unlink()
        (cache / "Lexilla.dll").write_bytes(b"damaged runtime")
        launch()
        print("Standalone launch, reuse and repair passed.")


if __name__ == "__main__":
    main()
