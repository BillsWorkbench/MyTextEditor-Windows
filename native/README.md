# MyTextEditor for Windows · Rust 0.6.0

A native x64 Windows editor built with Rust, Win32, Scintilla and Lexilla. This branch contains the first six phases of the Rust editor. The WinUI 3 project remains available in the repository root.

## Try it

Download and run **MyTextEditor-0.6.0-x64.exe**. You can move or rename this standalone file. It includes Scintilla, Lexilla and their license notices. On startup the editor verifies the runtime files under %LOCALAPPDATA%\BillsWorkbench\MyTextEditor\runtime\0.6.0 and restores missing or damaged copies from the executable. This works offline. Nothing needs to be installed beside the EXE.

The optional ZIP includes the same executable under the name MyTextEditor.exe, this guide and separate license notices. Alternatively run **MyTextEditor-Setup-x64.exe** to add a Start menu shortcut and enable release updates. Both editions use the same local settings. Close earlier builds before trying 0.6.0. Subsequent launches of the same executable forward files and folders to the existing window. Drop files on it or use Ctrl+O to add tabs.

Double-click a word to see all its case-sensitive whole-word matches in gold. The strip beside the scrollbar maps them across the document. Blue marks your current selection. Click a marker to jump there, or click again to cycle through matches sharing a marker. Click in the text to clear highlights. Drag to select a phrase or multiple lines to highlight the same text elsewhere. The limit is 65,536 UTF-8 bytes.

Single-click a file in the folder tree to open it or return to its existing tab. The tabs stay above the editor when the folder tree or Markdown preview is open.

Type a double quote, single quote, parenthesis, square bracket, brace or angle bracket to insert a pair with the caret between them. Typing the existing closer moves past it. An opening delimiter wraps selected text. Automatic pairing is off for .txt and .md files. In any file, select a delimiter or click just after it to highlight its mate and see the matching line and column in the status bar. Quote matching checks the current line first, then up to 64 KiB on each side for multiline strings.

### Phase 1 · Documents

| Action | Shortcut |
| --- | --- |
| New tab, open files, close tab | Ctrl+N, Ctrl+O, Ctrl+W |
| Save, Save As, Save All | Ctrl+S, Ctrl+Shift+S, Ctrl+Alt+S |
| Next or previous tab | Ctrl+Tab, Ctrl+Shift+Tab |
| Undo, redo | Ctrl+Z, Ctrl+Y or Ctrl+Shift+Z |
| Find, replace | Ctrl+F, Ctrl+H |
| Next or previous match | F3, Shift+F3 |

A dot marks unsaved changes on each tab. The folder browser shows unsaved files in bold until you save them or undo back to the saved version. The File menu remembers up to twelve recent files. Find and replace default to literal text with case and whole-word options. Tab moves between the two fields. Escape closes the search bar.

**Format** can convert line endings and encodings. The editor detects UTF-8 with or without a BOM and BOM-marked UTF-16 and UTF-32 in both byte orders. Other input falls back to Windows-1252 when it round-trips. Unsupported control characters and lossy Windows-1252 conversions are rejected. Mixed line endings are preserved until explicitly converted. Saves use a temporary file in the same directory and check for external changes before replacing an existing document.

### Phase 2 · Folders and code

| Action | Shortcut |
| --- | --- |
| Open folder, toggle browser | Ctrl+Shift+O, Ctrl+B |
| Search or replace in folder | Ctrl+Shift+F, Ctrl+Shift+H |
| Add next match, edit all matches | Ctrl+D, Ctrl+Shift+L |
| Toggle line comment | Ctrl+/ |
| Toggle formatted preview | Ctrl+Shift+V |

Single-click files in the tree. Double-click folders to expand or collapse them and search results to open them. Folder search reads files on disk. Review **Preview changes** before **Apply changes**. The editor skips open, read-only and externally changed documents during replacement. Each successful replacement keeps the original alongside the file with a timestamp and .mte-bak suffix. The operation can partially succeed. Check the summary and keep backups until you have reviewed the results.

Folder search skips hidden and system entries, reparse points, common build directories, backups, detected binary files and files over 16 MiB. Results stop at 5,000 matches. Replacement requires complete results and at most 500 eligible files.

Syntax highlighting covers Python, PowerShell, C/C++, C#, Java, JavaScript, TypeScript, Rust, PHP, SQL, JSON, YAML, XML, HTML, Markdown, CSS, shell scripts and INI files. Preview uses a read-only, formatted text pane for HTML and Markdown up to 2 MiB. It does not run scripts, apply CSS or fetch images. Untitled tabs use Markdown preview.

### Phase 3 · Preferences, recovery and updates

Ctrl+Shift+T switches between light and dark. Settings includes current-line highlighting, visible whitespace, indentation width, tabs, session restoration and automatic updates. Ctrl+plus and Ctrl+minus adjust zoom. Ctrl+0 returns to Consolas 12 pt.

**Recovery** stores unsaved text in plain text alongside your settings and recent paths in `%LOCALAPPDATA%\BillsWorkbench\MyTextEditor\session.json`. Changes are checkpointed about 1.3 seconds after editing begins and at exit. Turning off **Restore tabs on launch** still protects unsaved drafts. Closing a tab and selecting **No** discards its draft. Exiting the whole application and selecting **No** keeps drafts for the next launch. Use Save for a durable copy of your document.

**Installed edition** lives under `%LOCALAPPDATA%\Programs\MyTextEditor\<version>`. It checks this repository's latest public stable GitHub release at startup by default. You can disable automatic checks or check manually under Settings. Checks do not send document contents. A newer compatible installer with a matching GitHub SHA-256 digest installs beside the current version. After closing your current session, use the Start menu to launch the new version. Older versions are retained. Portable builds do not self-update.

To remove the installed edition, close the app, remove its Start menu shortcut and remove the version folders under the installation directory. Keep the separate recovery directory until you have saved all drafts.

### Phase 4 · Everyday editing

| Action | How |
| --- | --- |
| Go to a line, even inside a folded block | Ctrl+G, enter the line number, then Enter |
| Toggle a fold | Click a triangle beside a line number or press Ctrl+Shift+[ |
| Fold or expand the whole file | View → Fold all or Ctrl+Shift+] to expand all |
| Duplicate the current line | Ctrl+Shift+D |
| Match brackets | Put the caret next to a parenthesis, square bracket or brace |
| Pin or unpin a tab | Right-click its label or press Ctrl+Shift+P |
| Reorder tabs | Drag a label onto another tab in its group |
| Expand or collapse a folder | Double-click the folder or select it and press Enter |
| Reload the current file | File → Reload from disk or Ctrl+Shift+R |

Folding follows the language lexer. Plain text has no folding gutter. Enter keeps indentation and adds one level after common code block openings, including a Python colon. Settings → Automatic indentation toggles it. A diamond identifies a pinned tab. Pins stay on the left and reopen even when ordinary tab restoration is off. Closing a pinned tab explicitly removes the pin. The editor remembers window size and maximization, the active tab, cursor and scroll positions, folder visibility and expanded directories.

**External changes** are checked for the active file about every three seconds using file size and modification time. When those change, the editor compares file contents. A reload prompt lets you keep your text or read the new version. Choose No and then Save As to preserve both copies. Normal saves also compare the original content hash before replacing the file.

**Network files** on UNC paths and mapped network drives open in the background. While loading, the tab is read-only. Ctrl+S on an existing network file checkpoints the draft locally and writes in the background. Edits made during the write remain unsaved. Save As, Save All and save-on-exit can wait on Windows for a slow share. Offline documents retry while active. Use the refresh button for unavailable folders.

**Recovery** also keeps the previous checkpoint in session.previous.json. Both session files can contain plain-text drafts. A damaged session file is set aside and the editor tries the prior checkpoint. A recent edit can be missing after a crash. Recovery is separate from saving your files.

**Explorer** is optional. Put the editor in its intended location first. Enable Settings → Open with MyTextEditor in File Explorer and confirm. Right-click a file or directory and look under Show more options on Windows 11. This adds per-user commands only. Your default apps stay unchanged. Disable the setting before moving or deleting the editor. If you change executable locations, enable it again from the new build.

### Phase 5 | Comparing files and working with folders

| Action | Where to find it |
|---|---|
| Resize a panel | Drag the grip beside the folder tree, beside the preview, or above search results. The app remembers the sizes. |
| Restore default layout | View > Reset pane sizes |
| Create a file or folder | Right-click the parent folder or empty space in the tree. On a file, creation uses its containing folder. |
| Rename | Right-click the item or press F2 with focus in the tree. Enter confirms and Esc cancels. |
| Delete | Right-click the item or press Delete with focus in the tree. Review the path before confirming. |
| Compare files | Edit > Compare files. Select two files together or choose the left file, then the right file. |
| Move between changes | F7 for next and Shift+F7 for previous. Press Esc to close the comparison. |
| Toggle regex | Choose Search > Use regular expressions or click the `.*` button in the search bar. |
| Create a Quick Note | File > New Quick Note or Ctrl+Alt+N |
| See a command hint or full tab path | Hover over the button or tab and read the status bar. |

**Folder safety.** Renaming a file or parent folder updates the open tabs and recent paths, including any unsaved edits. Renaming cannot overwrite a different file. Deletion closes affected clean tabs. Save or close affected drafts first and let pending transfers finish. Windows uses the Recycle Bin where supported. Deletion can be permanent on network shares or if Windows cannot recycle an item. Manage links and junctions in File Explorer.

**Compare.** This read-only window compares the files saved on disk. Save edits first if you want them included. Red and green highlights with minus and plus signs identify the left and right versions of changed lines. Empty shaded rows keep the original line numbers aligned. Scroll either side vertically or drag the center divider. The comparison ignores line-ending style and treats a missing final newline as a difference. It supports up to 16 MiB and 100,000 lines per file. Very large repeated blocks without distinct lines may be grouped together.

**Regex.** In Ctrl+H, switch on `.*` and try finding `^([A-Z]+)-(\d+)$` with **Aa** enabled. Replacing with `$2-$1` changes `BILL-42` to `42-BILL`. The same controls work with Ctrl+Shift+H. The folder preview shows each proposed replacement before you apply it. The Rust regex engine supports numbered and named capture groups, multiline anchors and inline flags. Use `$$` for a literal dollar sign. Lookaround and backreferences inside the search pattern are unsupported. Switch `.*` off for literal text.

**Quick Notes.** Each note opens in its own plain-text draft tab. Ctrl+S saves it as a normal file. If you exit and choose to keep drafts, the usual local session recovery restores the note. To use Ctrl+Alt+N from another app while MyTextEditor is running, enable Settings > Global Quick Note shortcut. The shortcut is local by default.

### Phase 6 | Performance and recovery

The editor reuses the UTF-8 input buffer, avoids repeatedly resolving all open paths, and caches the visible page during scrolling. For documents over 2 MiB, syntax colors can take a moment to catch up after a long jump. Slow folder listings run in the background. Large search previews still verify the original file contents before replacing anything. The editor streams recovery data into a temporary file before rotating the previous checkpoint. A loaded document that becomes unavailable is included in recovery even with **Restore tabs on launch** turned off.

Window placement follows the previous monitor when available and stays inside the work area when a display is disconnected. Moving between displays refreshes the control fonts, row heights and margins. Zoom and whitespace changes no longer rebuild every syntax lexer.

When Windows blocks an unsigned build, leave Application Control enabled. Use a trusted, approved build for everyday files. The editor and installer include the application's icon and version. These resources do not constitute a code signature.

### Windows 0.6.0 test checklist

Use disposable copies of a Python file, a Markdown file and a second file in a nested folder. There is no need to execute the code.

1. Open the parent folder with Ctrl+Shift+O. Expand two levels and open three tabs. Pin one, drag the others into a new order and resize the window.
2. Edit a file. Confirm a tab dot and bold filename, undo, redo and save. Double-click a repeated word, jump via a scrollbar marker, then use Ctrl+Shift+L and undo a multi-cursor edit.
3. In Python, put the caret after a function header ending in a colon and press Enter. Duplicate the new line. Check paired and unmatched brackets. Try quotes with and without a selection, then check that .txt and .md accept single characters. Collapse a function, then use Ctrl+G to jump inside it.
4. Try Ctrl+F and Ctrl+H. Search the folder with Ctrl+Shift+F. Preview a replacement with Ctrl+Shift+H. Open files should be excluded from bulk writes. Confirm backups next to any changed copies. Check Markdown preview with Ctrl+Shift+V in each theme.
5. Edit a clean, active file in another editor and save there. Accept the reload. Repeat with local unsaved text and decline the reload. Use Save As to keep both copies.
6. Leave a draft open, exit the entire editor and choose No to keep drafts. Reopen 0.6.0 and check the draft, tab order, pin, caret, expanded folders and window size. Closing an individual tab with No discards that draft.
7. With a disposable network copy, save and continue typing. Check the file contents and dirty indicator. If the share is unavailable, keep the local draft and try Save As to a local path.
8. Optionally enable the Explorer command, open a file and then a folder from Explorer, confirm the existing window receives both, and toggle the command off to remove it.
9. Right-click to create a test folder and a file under it. Edit the file and rename its parent folder. Save and verify the new path. Test Delete on a disposable local copy only.
10. Compare two copies with an inserted line, a removed line and a modified line. Navigate with F7 and Shift+F7. Verify both files on disk are unchanged.
11. Run the regex example above in an open tab and undo with Ctrl+Z. Preview it on closed test files in a disposable folder. Verify the proposed replacements and backups.
12. Create a Quick Note, type a sentence and resize the panes. Keep drafts at exit and check the note and sizes on restart. Try View > Reset pane sizes.
13. With two displays at different scales, move the editor and comparison window between them. Check toolbar text, folder rows, modified filenames, margins and resizing. Exit on the second screen and relaunch after disconnecting it.
14. Test a disposable network share. Disconnect after opening a copy, edit, attempt a save, reconnect, then retry. Change the original elsewhere and confirm the editor refuses to overwrite it.
15. On a clean Windows account, verify first launch, setup, shortcut replacement and manual removal. Test automatic updates only after a compatible stable release exists.

## Build and test

Use current stable Rust for Windows x64 with its matching linker, PowerShell and Python 3.11 or newer. From the native directory run

~~~powershell
.\dependencies.ps1
cargo build --release --locked
cargo test --release --locked
.\target\release\mytexteditor-native.exe
~~~

The dependency script verifies the SciTE 5.7.0 archive before extracting Scintilla and Lexilla locally. To supply an existing archive, use the -Archive parameter. All builds embed the editor DLLs and license notices. Run the dependency script again after cargo clean. Optional startup and syntax checks use Python 3 and `python benchmark.py --runs 5`. The checked-in baseline CSV records the original prototype. Use **--stress** for the 50 MiB and 100 MiB cases and a 50-tab launch. Add **--scroll** to time five jumps and repaints after first paint. Pass **--exe** to measure a packaged binary. Compare repeated runs on the same machine.

The Windows validation workflow runs on Rust branch pushes that change native code or the workflow. It uses a fresh GitHub-hosted Windows runner. It has read-only repository access and does not publish builds. Tests use temporary profiles, simulated disconnects and update fixtures. They do not cut network access, install to the real Start menu or publish a release.

### Packaging

~~~powershell
.\package.ps1
& .\target\dist\MyTextEditor-Setup-x64.exe --verify | Out-String
if ($LASTEXITCODE) { throw 'Installer verification failed' }
~~~

The script refreshes license notices, uses resources.py to embed the five original icon sizes and version metadata, and produces MyTextEditor-0.6.0-x64.exe, the installer and MyTextEditor-Rust-x64.zip under target/dist. Run python test_standalone.py with Python 3.11 or newer to check the exact distributed file in a fresh profile and verify cached DLL repair. It includes third-party license notices. Verification creates a temporary prior installation, upgrades its shortcut, compares the payload, and exercises manual removal while checking that an unrelated draft and prior version survive. The installer uses Windows PowerShell and WScript.Shell to create the shortcut.

For a release, increment the version in Cargo.toml, refresh Cargo.lock, test and package. The updater expects a newer vX.Y.Z stable release in BillsWorkbench/MyTextEditor-Windows with an asset named MyTextEditor-Setup-x64.exe and its GitHub SHA-256 digest. Pushing this branch does not publish a release. The build script produces unsigned binaries. The digest verifies the downloaded bytes against GitHub metadata and does not establish publisher identity.
