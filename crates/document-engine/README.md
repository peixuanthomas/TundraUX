# document-engine

The [Editor](../shell/src/components/editor/README.md), [Script Editor](../shell/src/components/script_editor/README.md) and read-only viewers share revision tracking, editing, search, preview, recovery and file I/O. The two Shell components decide which actions to offer. The engine re-exports the [SDK types](../sdk/src/document/text.rs) for text encoding, line endings and table column edits. Their [document requests](../sdk/src/document.rs) go to a host that owns the clipboard and file permissions.

The search engine uses [SDK search types](../sdk/src/document/search.rs) and checks byte ranges against the unchanged document before making an edit. Editor supplies the scope, preview text and revision checks.

## Editor and previews

Document previews cover images, Office files and PDFs. [Video Player](../../apps/video/README.md) handles local videos independently.

| Modules under [`src/`](src/) | Responsibility |
| --- | --- |
| `document`, `state`, `controller` | Own the document and its metadata, open-document state, and editor commands and effects |
| `pdf_preview` | Parse PDFs with hayro and render pages at the requested size and rotation directly into shared RGBA buffers. Page batches reuse fonts and image resources. |
| `source_buffer`, `source_changes`, `line_changes` | Store source text and history; represent changed line ranges for incremental work and compare against saved text for line markers |
| `syntax`, `search`, `soft_wrap`, `json_format` | Compute LSH highlighting for visible lines, search matches, visual row mapping, and JSON formatting |
| `background`, `recovery` | Run revision-tagged computations and I/O away from the UI loop; persist and claim recoverable drafts separately |
| `rich_document`, `rich_edit`, `markdown_codec`, `markdown_reading` | Parse, edit and serialize structured Markdown and prepare read-only views of source drafts. |
| `reading_media` | Prepare local images, heading glyphs, LaTeX formulas and Mermaid diagrams for the Markdown reader. |
| `office_preview`, `preview_image` | Read binary and Open XML Word, Excel and PowerPoint files, including templates and Excel binary workbooks. Decode embedded and standalone pictures into bounded previews and shared thumbnails. |

The editor handles user-visible characters as graphemes, using save snapshots tied to an exact revision and separate recovery records. Bytes written externally by Vim enter the same atomic save workflow through `SaveSnapshot::external_bytes`, without re-encoding or changing line endings.

Explorer renders HTML in a web view by default. Opening the source in Editor still uses the HTML syntax definition.

Ordinary Markdown opens as editable source. A worker prepares a snapshot of the current draft and the positions used to navigate and select rendered text. Saving and recovery still use the source buffer, and switching back restores its cursor, selection, scroll position, and edit history.

Opening a text file counts its line endings once and measures terminal widths directly from the text chunks. When the editor imports rich text, it indexes source lines once for all paragraphs, tables, and code blocks. Shell builds rich text views from `RichProjection`. Office previews reuse the same projection for the first frame and word count.

The tall PNG decoder writes each sampled scanline into RGBA strips of up to 512 display pixels in height. The preview applies image orientation, supports interlacing and the first animation frame, and scales very large inputs to keep up to 32 megapixels of preview data. Enlarged color-block previews sample the prepared RGBA pixels directly.

Office tables use the rich editor's table model. Word cell paragraphs and explicit line breaks display on separate lines, and nested table text stays inside its containing cell. Superscript and subscript digits and common operators use Unicode glyphs. Other text in superscript or subscript runs is displayed on the baseline.

Standalone raster previews retain up to 4096 pixels on the longest side. Tall PNGs use their separate strip decoder and keep up to 4096 pixels across the reading width. Embedded document pictures retain their smaller shared budget.

HEIC still photos support nominal 48 MP originals up to 8064 × 6048 pixels by area. Large HEICs use a suitable embedded thumbnail when present, otherwise the bundled Rust decoder applies the primary image's crop, rotation, and mirroring before downsampling to a 1536-pixel preview.

`build.rs` compiles the syntax definitions under `third_party/lsh`. Background jobs use [platform](../platform/README.md) to notify the host and drop obsolete results. See [Editor and script workspace](../../docs/source-editor.md).

Run `cargo test --locked -p document-engine`.
