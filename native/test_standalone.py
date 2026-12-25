"""Verify the same standalone EXE that users download, with an empty app cache."""
from pathlib import Path
import os
import shutil
import subprocess
import tempfile
import tomllib


def main():
    here = Path(__file__).resolve().parent
    version = tomllib.loads((here / "Cargo.toml").read_text())["package"]["version"]
    source = here / "target" / "dist" / f"MyTextEditor-{version}-x64.exe"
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
