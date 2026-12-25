# MyTextEditor for Windows

> **Rust branch** | [MyTextEditor 0.4.1 for Windows x64](native/README.md) includes pinned tabs, draft recovery, code folding, folder search, previews and File Explorer integration. See the guide for build instructions and shortcuts.

## Original WinUI project

Native WinUI 3 counterpart to [MyTextEditor for macOS](https://github.com/BillsWorkbench/MyTextEditor).

## Milestone 3 development build

C#, .NET 10 LTS, Windows App SDK 2.7.2 and WinUIEdit (Scintilla-based native WinUI control, currently prerelease). No WPF, WinForms or browser-based editing surface.

- Tabs, pin/unpin, duplicate, close others, close all unpinned, save all, revert; unsaved changes prompt.
- Native line numbers, syntax colors, word highlights/overview marks, multiple selections, column selection, bracket navigation, indentation, line comments and zoom.
- Folder browser with filtering and file/folder creation, rename, duplicate and Recycle Bin actions.
- Find/replace with case and whole-word options, folder search, preview-and-confirm folder replacement with backups.
- Native simplified Markdown split preview and side-by-side line comparison.
- Built-in lexers: C/C++, C#, JavaScript/TypeScript, JSON, HTML/XML, YAML. Supplemental lightweight highlighting: PowerShell, PHP, Python, Swift and Markdown (limited to 512 KB).
- UTF-8 and BOM-marked UTF-16/32 reads; preserves detected encoding and line ending when saving. Unsupported or unreadable files are skipped; full encoding controls and recovery are milestone 4.

Folder search skips inaccessible/hidden files, reparse points and files over 16 MiB; returns at most 5,000 results. Folder replacement excludes open documents, previews up to 500 files and makes a backup before overwriting. Very large comparisons use positional alignment. Markdown preview handles common headings, code fences, lists, quotations, emphasis and inline links as text; it is not a full Markdown renderer.

## Build and run

```powershell
dotnet build .\MyTextEditor.csproj -c Release -p:Platform=x64
.\bin\x64\Release\net10.0-windows10.0.19041.0\win-x64\MyTextEditor.exe
```

Run with `--smoke-test` for native editor checks; inspect `smoke-test.txt` in the executable folder.

The Release build passed all 21 automated tests, including Unicode/CRLF, multi-selection, replace/undo, indentation/comments, Markdown, encoding and a 2.88 MB native buffer. This is a development build; interactive testing of all new dialogs and full startup/disk benchmarks are still pending. Use copies for important files.

