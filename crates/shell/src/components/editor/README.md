# Shell Editor

Editor selects the [document template](../../../../sdk/src/document.rs). It tracks the current document generation and decides whether to save, open the next file or close. The document template exposes the revision, preview type and available editing actions. Editor declares which file extensions and interpreter headers can switch to script editing. It also decides how to explain a draft recovered from a changed file. Both document components share the SDK request rules for Save As, unsaved changes and clipboard access. The host obtains a revision snapshot from the document engine only after the component requests a write or a save picker. It supplies the text buffer, file picker, recovery store, Vim session and previews. Settings reads cursor options from `PREFERENCES`. The Default apps page manages file associations separately. No terminal or user files are required for the component tests.

Both document workspaces call the same file checks, dialog definitions and search functions. [Search](search.rs) supplies options and stable IDs for the replacement scope for the inline bar and configuration forms. The document page provides option labels. Match counts and help use the same Find Next and Find Previous bindings. UI handles the input and focus order. It tracks the document generation and revision for replacement requests. Editor supplies up to 40 complete replacements for preview. The host formats each row. The document engine checks all replacement ranges before applying them together.

[System configuration](config.rs) owns the review workflow. While a configuration is open, it blocks New, Open and Save As. Saving the active path opens review. A Vim write to a separate file leaves the configuration in place. It shows content and file property differences, checks the reviewed text before saving, detaches edited recovery copies and selects the related service. The host sends private candidates to the platform for validation and authorized writes.

[Table feedback](table.rs) reports the width supplied by the host, which side changed and why the last column cannot be removed.

[File handling](files.rs) selects read-only previews, log reloads and the protected configuration editor. UI keeps the reading position when a log reloads and follows its end if already visible. Save conflicts use the same reason for foreground, background and Vim writes.

Use Editor's Open command to edit HTML source. Selecting **Built-in editor** for `.html` or `.htm` in **Settings → Default apps** also opens that suffix as source from Explorer.

**Settings → System → Open configuration file** opens the active TundraUX TOML file in Editor. The [save worker](../../session/controller/editor/config_file.rs) validates the draft, checks the original file fingerprint and preserves the current document on errors.

Editor declares the [cursor settings form](cursor.rs), including its fields, units and local shortcuts. The [SDK preferences](../../../../sdk/src/document/cursor.rs) define the ranges shared by Editor and Settings. UI calculates movement for held keys. The delay, ramp and horizontal and vertical limits travel together. The host supplies timestamps and preserves unrelated file associations and Vim preferences when saving.

The [recovery schedule](recovery.rs) tells the host when to write, retry or clear a draft. Undoing a saved draft back to the original document clears the stale copy. If edits arrive during a save, Editor requests an immediate write of the newer draft. The host keeps the file lease and can flush on exit.

[Document dialogs](dialog.rs) define the choices for language, encoding, line endings and indentation. Editor parses line and column numbers, uses document IDs for the file list and supplies syntax highlighting paths for explicit language choices. The host supplies file names and unsaved markers for display. Neither a duplicate name nor a translated label changes which document is selected.

[PDF navigation](pdf.rs) validates one-based page numbers and orders prefetch requests under the page and memory limits. The renderer estimates image sizes and stores the results.

[Video controls](video.rs) decide how to seek, replay, pause and change speed or audio levels. They request a new decoder position only when needed. The host owns frame delivery and the audio output.

Run `cargo test --locked -p shell --lib components::editor::`.

[Keyboard help](help.rs) covers editing text, reading previews and changing editor settings. Toolbar actions, menus and shortcuts share the [document commands](../../../../sdk/src/document/commands.rs). Search buttons, result counts and keyboard help use the same next and previous match bindings. Editor and Script Editor use the same command labels in their menus and help. The configuration menu shortcut is available on Linux. The host checks the current document mode and permissions on each action.

Editor supplies shared functions for PDF cache planning, video controls, table feedback and recovery timing. The host supplies page-size estimates, schedules the decoder and holds file leases. The component chooses page priority, playback changes and recovery actions.

Configuration review uses the SDK workflow contract. Editor still chooses the forms, builds the diff and checks the candidate against the reviewed text. The host keeps the operation and its permission checks.
