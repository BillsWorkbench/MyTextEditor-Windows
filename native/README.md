# MyTextEditor for Windows — Rust experiment

A single-document, x64 Win32 benchmark. Use Ctrl+O or pass a filename.
UTF-8 text only. Python uses Lexilla. Other extensions open as plain text.
Double-click a word to highlight case-sensitive whole-word matches in gold.
The strip next to the scrollbar shows their positions throughout the file.
Blue marks the current selection. Click a mark to jump to that match, or
click again to cycle through matches sharing a mark. Click in the text to
clear highlights. A single-line selection of up to 4096 UTF-8 bytes also
shows matches. The status bar counts matches as the scan progresses.

Use Ctrl+Shift+L with a word selected or the caret inside a word to edit all
matches together. Ordinary highlighting keeps just one editable selection.
Ctrl+Z undoes edits. Closing or opening another file prompts before discarding
changes. Copy edits elsewhere to preserve them. This build cannot save files.

## Build

Use stable Rust for Windows x64 and its linker. From this directory run

~~~powershell
.\dependencies.ps1
cargo build --release --locked
cargo test --release --locked
.\target\release\mytexteditor-native.exe
~~~

The script extracts two DLLs from the official x64 SciTE 5.7.0 archive after
checking its SHA-256. An offline copy can be passed with -Archive.
Keep Scintilla.dll, Lexilla.dll and both license files beside the executable.
The Cargo tests use this release DLL directory even for debug tests.

## Benchmark

~~~powershell
python benchmark.py --runs 5 > results.csv
python benchmark.py --runs 5 "C:\path\to\functiontest.py" > with-real-file.csv
~~~

The harness opens a visible Win32 window in the launching session for every
run. Each new process reads a generated fixture, requests focus and exits after
the first Scintilla paint notification and diagnostic checks. Use a test copy
for personal inputs. Extra files are opened as text and never executed.

- paint_us measures Rust main entry to the first Scintilla paint notification.
  It includes window creation and any requested file load. It excludes process
  creation before main, presentation by the desktop compositor and input latency.
- open_us measures file read, validation and editor setup before presentation.
- process_us includes process launch, diagnostics and exit.
- working_set and private_bytes are sampled after the paint notification and
  before the diagnostic render. They are bytes, not peak memory.
- end_styled measures how far Scintilla has styled. A first paint does not
  require full-document styling. first_style is the first byte's style ID.
- colors counts three expected text colors in a separate in-memory GDI render
  of the editor client. The automated assertion applies only to the generated
  Python input. This checks rendered pixels, not the physical desktop.
- focus is Win32 keyboard focus at sampling time. Confirm actual typing,
  scrolling, file picker focus and multiple cursors in an interactive session.

## Initial local results

Five warm processes per case on Windows 11 x64, Release, Rust 1.101.0 GNU,
Scintilla 5.7.0 and Lexilla 5.6.0. Medians only. See baseline.csv for the data.

| Fixture | First paint | Load | Working set |
|---|---:|---:|---:|
| Blank | 41.8 ms | — | 15.7 MiB |
| 552,000 bytes | 46.7 ms | 13.2 ms | 17.8 MiB |
| 8,388,652 bytes | 63.6 ms | 30.1 ms | 34.8 MiB |
| 10,485,792 bytes | 69.7 ms | 34.5 ms | 39.3 MiB |

The comparison WinUI smoke test times full styling of a generated file in
an existing process. It has a different endpoint. Do not compute a speedup
from the two numbers. The prototype also has far fewer UI features.
File loading is synchronous. Test network files, very long lines and
large match counts separately before drawing conclusions about responsiveness.
