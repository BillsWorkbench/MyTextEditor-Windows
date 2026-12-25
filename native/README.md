# MyTextEditor for Windows · Rust 0.3.0

A native x64 Windows editor built with Rust, Win32, Scintilla and Lexilla. This branch contains the first three phases of the Rust editor. The WinUI 3 project remains available in the repository root.

## Try it

Extract the entire portable ZIP and run **MyTextEditor.exe**. Keep both DLLs next to the executable. Alternatively run **MyTextEditor-Setup-x64.exe** to add a Start menu shortcut and enable release updates. Both editions use the same local settings. Use one editor window at a time. Drop files on it or use Ctrl+O to add tabs.

Double-click a word to see all its case-sensitive whole-word matches in gold. The strip beside the scrollbar maps them across the document. Blue marks your current selection. Click a marker to jump there, or click again to cycle through matches sharing a marker. Click in the text to clear highlights. A single-line selection of up to 4,096 UTF-8 bytes also works.

### Phase 1 · Documents

| Action | Shortcut |
| --- | --- |
| New tab, open files, close tab | Ctrl+N, Ctrl+O, Ctrl+W |
| Save, Save As, Save All | Ctrl+S, Ctrl+Shift+S, Ctrl+Alt+S |
| Next or previous tab | Ctrl+Tab, Ctrl+Shift+Tab |
| Undo, redo | Ctrl+Z, Ctrl+Y or Ctrl+Shift+Z |
| Find, replace | Ctrl+F, Ctrl+H |
| Next or previous match | F3, Shift+F3 |

A dot marks unsaved changes on each tab. The folder browser shows unsaved files in bold until you save them or undo back to the saved version. The File menu remembers up to twelve recent files. Find and replace use literal text with case and whole-word options. Tab moves between the two fields. Escape closes the search bar.

**Format** can convert line endings and encodings. The editor detects UTF-8 with or without a BOM and BOM-marked UTF-16 and UTF-32 in both byte orders. Other input falls back to Windows-1252 when it round-trips. Unsupported control characters and lossy Windows-1252 conversions are rejected. Mixed line endings are preserved until explicitly converted. Saves use a temporary file in the same directory and check for external changes before replacing an existing document.

### Phase 2 · Folders and code

| Action | Shortcut |
| --- | --- |
| Open folder, toggle browser | Ctrl+Shift+O, Ctrl+B |
| Search or replace in folder | Ctrl+Shift+F, Ctrl+Shift+H |
| Add next match, edit all matches | Ctrl+D, Ctrl+Shift+L |
| Toggle line comment | Ctrl+/ |
| Toggle formatted preview | Ctrl+Shift+V |

Double-click browser entries and search results to open them. Folder search reads files on disk. Review **Preview changes** before **Apply changes**. The editor skips open, read-only and externally changed documents during replacement. Each successful replacement keeps the original alongside the file with a timestamp and .mte-bak suffix. The operation can partially succeed. Check the summary and keep backups until you have reviewed the results.

Folder search skips hidden and system entries, reparse points, common build directories, backups, detected binary files and files over 16 MiB. Results stop at 5,000 matches. Replacement requires complete results and at most 500 eligible files.

Syntax highlighting covers Python, PowerShell, C/C++, C#, Java, JavaScript, TypeScript, Rust, PHP, SQL, JSON, YAML, XML, HTML, Markdown, CSS, shell scripts and INI files. Preview uses a read-only, formatted text pane for HTML and Markdown up to 2 MiB. It does not run scripts, apply CSS or fetch images. Untitled tabs use Markdown preview.

### Phase 3 · Preferences, recovery and updates

Ctrl+Shift+T switches between light and dark. Settings includes current-line highlighting, visible whitespace, indentation width, tabs, session restoration and automatic updates. Ctrl+plus and Ctrl+minus adjust zoom. Ctrl+0 returns to Consolas 12 pt.

**Recovery** stores unsaved text in plain text alongside your settings and recent paths in `%LOCALAPPDATA%\BillsWorkbench\MyTextEditor\session.json`. Changes are checkpointed about 1.3 seconds after editing begins and at exit. Turning off **Restore tabs on launch** still protects unsaved drafts. Closing a tab and selecting **No** discards its draft. Exiting the whole application and selecting **No** keeps drafts for the next launch. Use Save for a durable copy of your document.

**Installed edition** lives under `%LOCALAPPDATA%\Programs\MyTextEditor\<version>`. It checks this repository's latest public stable GitHub release at startup by default. You can disable automatic checks or check manually under Settings. Checks do not send document contents. A newer compatible installer with a matching GitHub SHA-256 digest installs beside the current version. After closing your current session, use the Start menu to launch the new version. Older versions are retained. Portable builds do not self-update.

To remove the installed edition, close the app, remove its Start menu shortcut and remove the version folders under the installation directory. Keep the separate recovery directory until you have saved all drafts.

## Build and test

Use current stable Rust for Windows x64 with its matching linker, and PowerShell. From the native directory run

~~~powershell
.\dependencies.ps1
cargo build --release --locked
cargo test --release --locked
.\target\release\mytexteditor-native.exe
~~~

The dependency script verifies the SciTE 5.7.0 archive before extracting Scintilla and Lexilla locally. To supply an existing archive, use the -Archive parameter. The tests load these DLLs from target/release. Optional startup and syntax checks use Python 3 and `python benchmark.py --runs 5`. The checked-in baseline CSV records the original prototype.

### Packaging

~~~powershell
.\package.ps1
& .\target\dist\MyTextEditor-Setup-x64.exe --verify | Out-String
if ($LASTEXITCODE) { throw 'Installer verification failed' }
~~~

The script produces the installer and MyTextEditor-Rust-x64.zip under target/dist. It includes third-party license notices. Verification extracts into a temporary directory, compares the payload and exercises shortcut creation and replacement there. The installer uses Windows PowerShell and WScript.Shell to create the shortcut.

For a release, increment the version in Cargo.toml, refresh Cargo.lock, test and package. The updater expects a newer vX.Y.Z stable release in BillsWorkbench/MyTextEditor-Windows with an asset named MyTextEditor-Setup-x64.exe and its GitHub SHA-256 digest. Pushing this branch does not publish a release. The build script produces unsigned binaries. The digest verifies the downloaded bytes against GitHub metadata and does not establish publisher identity.
