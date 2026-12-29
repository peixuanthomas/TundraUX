# Editor and script workspace

The built-in editor handles multiple documents, syntax highlighting, search and replace, soft wrapping, JSON formatting, and a real Vim mode. The Linux script workspace reuses the same editor and adds Bash execution and debugging.

To open your first file, use Editor from Launcher and choose **File → Open**, or open a supported file from Explorer. **File → Save** writes the current document. If it has no path, the save picker asks for a directory and filename. Browsing and picker controls are in [File Explorer and saving](user-guide.md#browse-and-edit-files).

## Reading Markdown

Markdown files (`.md`, `.markdown`, `.mdown`, and `.mkd`) open in the source editor. Select **Read** in the top bar to preview your current draft, including unsaved edits. From the document, you can also press F6 twice and then Enter. **Edit source** returns to your selection and scroll position with the same undo history. In Vim, press F8 to return to the standard editor first.

The reader shows formatted text first. You can scroll and select it while local pictures, LaTeX formulas and fenced Mermaid diagrams render in the background. These graphics work with Kitty, Sixel and iTerm2. Write inline math between `$` delimiters and display math between `$$` delimiters or in a fenced `math` block. Headings use the terminal's text scaling when available. On text terminals, pictures use color blocks and formulas and diagrams show their source.

Relative image paths start in the Markdown file's directory. A missing file or a network image shows its description or address. Word and Excel open directly in this read-only layout with their embedded pictures.

## Documents and images

Double-click a supported document or image in Explorer, select it and press Enter, or choose **File → Open** in Editor. These previews are read-only. Word shows headings, paragraphs and tables, Excel groups values by worksheet, and PowerPoint shows slides in sequence. Macro-enabled files show their content without running VBA.

| Preview | Supported file extensions |
| --- | --- |
| Word documents and templates | `.doc`, `.dot`, `.docx`, `.docm`, `.dotx`, `.dotm` |
| Excel workbooks, templates and add-ins | `.xls`, `.xlt`, `.xla`, `.xlsx`, `.xlsm`, `.xltx`, `.xltm`, `.xlam`, `.xlsb` |
| PowerPoint presentations, templates and shows | `.ppt`, `.pot`, `.pps`, `.pptx`, `.pptm`, `.potx`, `.potm`, `.ppsx`, `.ppsm` |
| Raster images | `.png`, `.jpg`, `.jpeg`, `.jfif`, `.gif`, `.webp`, `.bmp`, `.tif`, `.tiff`, `.ico`, `.heic` |

Embedded pictures and standalone images are decoded in the background when the file opens. The editor fits them to the available space, uses the first frame of an animation, and draws color blocks on text terminals. Scrolling reuses the prepared pixels. Office previews use the document’s reading order. Legacy Word and Excel pictures follow the document or worksheet text. Legacy PowerPoint pictures follow the text of their slide. A linked picture shows its description without contacting the link target.

Standalone photos can retain up to 4096 pixels on the longest side for zooming. HEIC still photos up to the nominal 48 MP size open as smaller previews, using a suitable embedded thumbnail when available.

Tall PNGs open at a readable width. Scroll with the mouse wheel, the scrollbar, or the Up and Down keys. Page Up and Page Down move one screen. Home jumps to the top and End to the bottom.

For a standalone image, use **Zoom in** and **Zoom out** in the footer or press `+` and `-`. Zoom starts at the center of the image. Use the arrow keys, wheel or scrollbars to move around the enlarged image. On graphics terminals the previous image stays visible while the new crop is prepared.

Markdown, CSV, TSV, HTML, XML and SVG open as editable source. RTF and OpenDocument (`.odt`, `.ods`, `.odp` and their templates) use different document structures. They are candidates for separate readers, alongside WPS native formats (`.wps`, `.et`, `.dps`), iWork (`.pages`, `.numbers`, `.key`), EPUB and XPS. The rich preview currently supports the Office families listed above. [Microsoft’s file format reference](https://learn.microsoft.com/en-us/office/compatibility/office-file-format-reference)

## Video playback

Open a local video with Enter or a double click in Explorer, or launch **Video Player** and press **O**. Selecting several videos starts a queue in display order. Opening a new selection replaces the queue in the same window. TundraUX uses an existing FFmpeg and FFprobe installation when available. Otherwise it unpacks the built-in pair into your cache on first use. This works offline. The built-in decoder supports common formats such as H.264, HEVC and VP9. Some formats, including AV1, require a system installation that supports them.

Default associations include `.mp4`, `.m4v`, `.mov`, `.mkv`, `.webm`, `.avi`, `.mpg`, `.mpeg`, `.wmv`, `.flv`, `.3gp`, `.mts`, `.m2ts` and `.ogv`. Choose **Video Player** for a video extension in [Settings → Default apps](user-guide.md#choose-default-apps).

| Action | Controls |
| --- | --- |
| Previous or next video | Use the header buttons or Page Up and Page Down. |
| Play, pause or replay | Click the picture or playback button, press Space or K, or use the media keys |
| Seek | Click or drag the timeline. Left and Right move 5 seconds, J and L move 10. Home jumps to the start and End pauses on the last frame. |
| Speed | Use Slower and Faster, `[` and `]`, or `<` and `>` for 0.5× through 2× in 0.25× steps. |
| Sound | Drag the volume bar or use Up, Down, `+` or `-`. Left and Right change volume when the volume bar has focus. M toggles mute. |
| Navigation | Tab or Shift+Tab selects controls, Enter activates, F1 shows help, Ctrl+Q closes the window. |

Minimizing the window keeps the video playing. Click the header status to seek, pause, resume, switch videos or restore the window. The panel follows the last player to start or resume. Closing the window stops playback. If the audio device is unavailable the picture keeps playing. Kitty, Sixel and iTerm2 graphics show image frames. Other terminals use color blocks.

## PDF preview

Open a PDF with Enter or a double click in Explorer, or choose it with **File → Open** in Editor. Editor displays PDFs in a read-only preview. Use **Previous page** and **Next page** or Page Up and Page Down to move through the document. At 100% zoom the current page fits the window automatically as its size changes.

Choose **Go to page** or press Ctrl+G to enter a page number. **Rotate** or `R` turns the preview 90° clockwise. Use **Zoom in** and **Zoom out** or press `+` and `-` to change the zoom. The preview starts at the center after each zoom change. Use the arrow keys to inspect the edges of the enlarged page.

The first page appears as soon as it is ready. The editor then prepares pages in the background, keeping the whole document when it fits its cache and nearby pages for longer files. This also works with scanned pages. Terminals with Kitty, Sixel or iTerm2 graphics show the page image. Other terminals use prepared color blocks. A damaged or password-protected PDF reports an error inside the workspace.

## Standard editor

The interface follows [Microsoft Edit](https://github.com/microsoft/edit/tree/cb6de0a8966aecd01d19a3541dab1829d0e679ca/crates/edit/src/bin/edit), with File, Edit, View, and Help menus. Find and Replace bars sit above the document; language, line endings, encoding, indentation, line/column position, and document switching controls sit at the bottom.

- Ctrl+N creates a document, Ctrl+O opens a file, and Ctrl+P shows the document list.
- Ctrl+Tab / Ctrl+Shift+Tab switches documents, Ctrl+W closes the current one, and Ctrl+Q closes the focused workspace window and prompts for unsaved documents. Vim keeps its native Ctrl+Q.
- Each document keeps its own undo history, cursor, search options, file tasks, and recovery draft.
- F10 focuses the menu, Alt+F/E/V/H opens the matching menu, and Esc returns to the document.
- Ctrl+F10 opens Linux system configuration files; saving goes through a diff preview, configuration validation, authorization, and backup.
- Green, yellow, and red marks beside line numbers mean additions, changes, and deletions. They clear after saving.

Text is stored in `ropey::Rope`. UI positions and editing boundaries use Unicode grapheme clusters; search and syntax tokens use UTF-8 byte ranges.

## Common operations

| Operation | Entry point | Notes |
| --- | --- | --- |
| Find | Ctrl+F / Edit → Find | Supports plain strings, regex, case sensitivity, whole words, and backward search |
| Next / previous match | F3 / Shift+F3 | Cycles through matches, including zero-width regex matches |
| Replace | Ctrl+R, Ctrl+H / Edit → Replace | Enter replaces one match; Ctrl+Enter replaces all. An empty replacement deletes the matched text |
| Close Find bar | Esc / Close button | Preserves the query, replacement text, and options |
| Go to line | Ctrl+G / View → Go to Line | Enter a 1-based line number or `line:column` |
| Line endings and encoding | Bottom buttons | Supports LF/CRLF/CR and UTF-8, UTF-8 BOM, UTF-16LE, UTF-16BE |
| Indentation | Bottom button / Tab, Shift+Tab | Sets spaces or tabs and their width; supports adjusting indentation on multiple lines |
| Soft wrap | Alt+Z / View menu | Wraps to the display width, marks continuation lines with `↪`, and leaves the file unchanged |
| Format JSON | Ctrl+Shift+J | Uses two-space indentation and can be reverted with one undo |

Regular expressions use Rust `regex` syntax with multiline anchors on by default; use `(?s)` to match across lines. Replacements support `$0`, `$1`, `${name}`, and `$$`. Matches that would split combining characters, emoji, or CRLF are skipped.

Replacements run in the background. Before applying them, the editor checks the document ID, revision, and original text; the whole batch becomes one undo operation. One replacement operation handles at most 10,000 matches or 8 MiB of data. System configuration replacement previews show the first 40 matches and apply the full result after confirmation.

JSON formatting validates the whole document first, then adjusts whitespace outside strings while preserving field order, duplicate keys, number notation, string escapes, and BOM. Invalid JSON reports its location and leaves the original text intact.

## Real Vim mode

F8 or the Vim button switches to the bundled real Vim. The editing area shows Vim's mode, selections, registers, macros, windows, command line, search, errors, and `:help` directly; Vim handles the keys.

| Operation | Behavior |
| --- | --- |
| F8 while Vim is active | Synchronizes unsaved content and returns to the standard editor without writing the file |
| Press F8 again | Synchronizes changes from the standard editor and resumes the same Vim process |
| `:w`, `:write filename` | Writes through the host save task and confirms after success |
| `:wq` | Exits after a successful save; retains changes on failure |
| `:q`, `:q!`, `:qa!` | Follows Vim's window, buffer, and discard rules |

Vim writes reuse the host's asynchronous saving, external-change checks, and permission workflow. System configuration still goes through diff review, validation, authorization, and backup; protected configuration accepts full-document UTF-8 writes without a BOM.

The standard editor supports UTF-8 and UTF-16. If you set another `fileencoding` in Vim, convert to a host-supported encoding before returning to the standard editor. Normal operation loads the user's Vim configuration and plugins.

Portable builds place the full engine in `vim/` beside Shell. If it is missing, the installation dialog can download a prebuilt package from the project's Release. For development builds:

```sh
python3 scripts/build-vim.py --output target/debug/vim
```

`TUNDRA_VIM` selects a different full Vim; `TUNDRA_VIM_CLEAN=1` isolates personal configuration and plugins. See [bundled Vim](packaging/vim.md) for build and release details, and [real Vim regression tests](testing.md#real-vim-regression-tests) for test entry points.

## Linux script workspace

Open Script Editor from Launcher, or choose Script → Script Workspace in a script document. New scripts use `#!/usr/bin/env bash`.

Run settings can specify the interpreter, arguments, and working directory. When the interpreter is blank, it is read from the script's first line; `.bash` defaults to Bash, and other scripts without a declaration default to `/bin/sh`. Argument parsing handles quotes and escapes without command substitution or variable expansion. Breakpoint debugging needs Bash 5.2 or newer and uses the bundled bashdb debugger.

| Operation | Shortcut |
| --- | --- |
| Run / debug or continue | Ctrl+F5 / F5 |
| Step over / into / out | F7 / F11 / Shift+F11 |
| Stop / toggle breakpoint | Shift+F5 / F9 |
| Next / previous region | F6 / Shift+F6 |
| Actions within a region / editor menu | Tab, Enter / F10 |
| Evaluate expression / execute Bash command | Enter / Ctrl+Enter |

- Modified scripts start only after a successful save; the current document is read-only during execution.
- The interface has source, output, variables, call stack, expressions, and breakpoints regions, with a clickable button for every operation.
- Expressions are evaluated while paused; Execute Command can change variables in the debugged program. The output region takes script key and paste input directly.
- Function-call and breakpoint lists can navigate to files included with `source`. Hitting a breakpoint in the background leaves execution paused, and a notification provides a way back.
- Scrollable output stays after execution ends. Closing the page offers continuing in the background, stopping and closing, or staying on the page.
- Breakpoints and expression history belong to the current document page. Invalid breakpoints appear as Not active; validity is confirmed when they are actually hit.

## Implementation structure

Code ownership and targeted tests are in the [document engine](../crates/document-engine/README.md#editor-and-previews), [Vim runtime](../crates/vim-runtime/README.md), and [script runtime](../crates/script-runtime/README.md).

- `crates/document-engine/src/syntax.rs` feeds line-by-line text to LSH, keeps state across lines, and caches token types and byte ranges.
- `TundraTheme::syntax_style` in `crates/ui/src/theme/mod.rs` maps tokens to theme colors.
- `crates/document-engine/src/search.rs` implements a standalone search engine; replacements are committed together through a Source transaction.
- `crates/document-engine/src/soft_wrap.rs` builds mappings between logical and display lines, shared by the cursor, mouse, scrolling, and line numbers.
- LSH uses the MIT-licensed component from [Microsoft Edit](https://github.com/microsoft/edit/tree/1be69c85a63bcd475a0b397196d0be3dbed60023/crates/lsh), with source in `third_party/lsh`.

## Validation

```sh
cargo test --locked -p document-engine -p ui -p shell --test editor --test editor_advanced
cargo test --locked -p shell --lib controller::management::config_editor::tests
cargo build --locked -p shell
python3 scripts/build-vim.py --output target/debug/vim
TUNDRA_TEST_VIM="$PWD/target/debug/vim/vim" cargo test --locked -p vim-runtime --features native-tests --test real_vim -- --ignored
```

On Linux, check the complete editor workflow through the desktop PTY.

```sh
python3 scripts/tests/editor-vim-smoke.py target/debug/tundra-shell target/debug/vim/vim
```
