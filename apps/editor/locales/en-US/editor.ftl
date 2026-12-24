app-editor-name = Editor
app-editor-description = Edit plain-text files
app-editor-unsaved = Unsaved document
app-editor-confirm-close = Save your changes before closing the Editor?
app-editor-newer-edits = Saved an earlier version. Newer edits are not saved.
app-editor-read-only = This document is read-only
app-editor-close-cancelled = Close cancelled
app-editor-open-cancelled = Open cancelled
app-editor-new = New text document
app-editor-select-text = Select text before applying inline formatting
app-editor-rich-only = Markdown formatting is available in Rich mode
app-editor-link-inserted = Inserted a link placeholder. Edit its URL in Source mode.
app-editor-image-inserted = Inserted an image placeholder. Edit its path in Source mode.
app-editor-image-alt = image
app-editor-source-only = Use Source mode for this operation
app-editor-save-first = Save or close the current document first
app-editor-busy = Finish or cancel the active Editor file operation before creating a document
app-editor-recovered = Recovered an unsaved document
app-editor-detached-warning = { $warning }. The original file also changed. Use Save As.
app-editor-detached = The original file changed. Your recovered work is open as a draft. Use Save As to keep it.

app-editor-help-title = { app-editor-name }
app-editor-help-text = Edit text
app-editor-help-open-preview = Open a text file, image, PDF or Office document
app-editor-help-save = Save the document
app-editor-help-find = Find text
app-editor-help-find-next = Go to the next search match
app-editor-help-find-previous = Go to the previous search match
app-editor-help-indent = Indent or outdent
app-editor-help-menu = Open the document’s context menu
app-editor-help-focus = Move between the document and editor controls
app-editor-help-vim = Switch to Vim. Press again to return
app-editor-help-vim-help = In Vim, open Vim help
app-editor-help-preview = Reading and previews
app-editor-help-reload = Reload the current log
app-editor-help-scroll-picture = Page through a tall image or a Markdown reading view
app-editor-help-preview-ends = Jump to the start or end of a tall image or Markdown reading view
app-editor-help-zoom-picture = Zoom a standalone image in or out
app-editor-help-pan-preview = Pan the zoomed view
app-editor-help-settings = Editor settings
app-editor-help-controls = Move to the next or previous control
app-editor-help-number-save-all = Save settings
app-editor-help-settings-cancel = Cancel changes

app-editor-go-to-line = Go to Line
app-editor-go-to-file = Go to File
app-editor-about = About
app-editor-language = Language
app-editor-line-ending = Line Ending
app-editor-encoding = Encoding
app-editor-indentation = Indentation
app-editor-language-text = Plain text
app-editor-indent-spaces = { $count } spaces

app-editor-goto-help = Enter a line number or line:column (starting at 1).
app-editor-about-text = Tundra Editor
    Interface and controls based on Microsoft Edit (MIT).
    Alt+F/E/V/H menus · F10 menu focus · Ctrl+G go to line
    Ctrl+F find · Ctrl+R replace · Alt+Z word wrap
app-editor-language-auto = Auto detect
app-editor-indent-tabs = Tabs (width { $count })

app-editor-mixed = Mixed
app-editor-close = Esc Close
app-editor-apply = Apply

app-editor-pdf-page-invalid = Enter a page number from 1 to { $total }.
app-editor-pdf-page-number = Page number (1–{ $total })

app-editor-diagnostics-unsaved = The current Editor document has unsaved changes. Close it before opening Diagnostics.
app-editor-already-loading = another Editor document is already loading
app-editor-still-saving = The current Editor document is still saving.
app-editor-changed-externally = The file changed outside the Editor. Use Save As or reload it before saving.
app-editor-saved = Saved { $path }
app-editor-opened-read-only = Read-only: { $path }
app-editor-reloaded = Reloaded { $path }
app-editor-opened = Opened { $path }
app-editor-save-failed = Could not save { $path }: { $error }

app-editor-config-reload-definitions = Re-read service definitions. Reloading the running service is optional.
app-editor-config-reload-service = Also reload the running service
app-editor-config-read = Read configuration
app-editor-config-rebase = Read current version
app-editor-config-apply = Authorize save
app-editor-config-restore = Restore old version
app-editor-config-preview_restore = Preview old version
app-editor-config-result = Operation result
app-editor-config-conflict = Review external changes
app-editor-config-no-content-change = No content changes.
app-editor-config-original = Original
app-editor-config-candidate = Candidate
app-editor-config-diff-truncated = Preview truncated. Review the full file in the editor.
app-editor-config-properties-help = UID and GID identify the owner and group. Mode is octal, including special bits (0000–7777). Changes apply with the next save.
app-editor-config-no-service = No related service. Select a service in Services.
app-editor-config-finish-document = Save or close the current document first.
app-editor-config-absolute-path = Enter an absolute file path.
app-editor-config-conflict-help = The file changed outside the editor. Read its current version and review the difference before saving.
app-editor-config-no-history = No recovery copies for this file.
app-editor-config-draft-stale = File changed after the draft was prepared. Recreate the draft.
app-editor-config-loaded = Configuration loaded. Save opens a change preview.
app-editor-config-check-passed = Configuration check passed. Ready to authorize saving.
app-editor-config-check-failed = Configuration check failed. Continue editing; saving is blocked.
app-editor-config-unchecked = Not checked. Explicitly allow saving without validation to continue.
app-editor-config-allow-unvalidated = Save without validation
app-editor-config-saved = Content and file properties saved. The service has not been reloaded.
app-editor-config-find = Find text
app-editor-config-not-found = Text not found. Edit the search text.
app-editor-config-continue = Continue editing
app-editor-config-next = Next step
app-editor-config-restore-absence = This removes the file created in this session.
app-editor-config-content = Content
app-editor-config-applied = Saved
app-editor-config-unchanged = Unchanged
app-editor-config-compare = Compare candidate file

app-editor-config-replace = Find and replace
app-editor-config-replace-apply = Apply replacement preview
app-editor-config-path = Absolute path to the configuration file
app-editor-config-permissions = File permissions (octal, e.g. 0644)
app-editor-config-open-help = Enter the full path to a system configuration file, such as /etc/hosts. Review changes before saving and authorize them if prompted.
app-editor-config-submit-open = Open
app-editor-config-uid = Owner UID
app-editor-config-gid = Group GID
app-editor-config-no-newline = No newline at end of file

app-editor-search-text = Find
app-editor-search-regex = Regular expression
app-editor-search-case_sensitive = Case sensitive
app-editor-search-whole_word = Whole word
app-editor-search-backwards = Search backwards
app-editor-search-replacement = Replace with (empty deletes matches)
app-editor-search-scope = Replace scope
app-editor-search-all = All matches
app-editor-search-current = Current / next match
app-editor-search-help = { $next_key }: next · { $previous_key }: previous. Regex replacements support $1 and ${ "{" }name{ "}" }. Matches respect grapheme boundaries.
app-editor-search-preview-count = Matches to replace: { $count }. Confirm to apply or press Esc to cancel. Undo reverts all replacements at once.
app-editor-search-preview-truncated = Showing the first { $count } replacements. Apply includes all matches.
app-editor-search-count = Match { $current } / { $count } · { $next_key } / { $previous_key }
app-editor-search-working = Searching…
app-editor-search-preview-limit = The replacement preview exceeds 10,000 matches or 8 MiB. Narrow the query before applying.

app-editor-table-structure-needs-rich = Switch to Rich mode to edit table structure
app-editor-table-resize-needs-rich = Switch to Rich mode to resize table columns
app-editor-table-resizing = Resizing table column { $arg1 } ({ $width } cells)
app-editor-table-width = Table column { $arg1 } width: { $width }
app-editor-table-edited = Table column { $action } on the { $side }
app-editor-table-last-column = A table must keep at least one column
app-editor-table-added = added
app-editor-table-removed = removed
app-editor-table-left = left
app-editor-table-right = right

app-editor-recovery-read-failed = Could not read the Editor recovery: { $error }
app-editor-recovery-write-failed = Could not save recovery: { $error }
app-editor-recovery-clear-failed = Could not clear recovery: { $error }

app-editor-cursor-settings = Editor Settings
app-editor-cursor-explanation = Hold one direction to accelerate with a quadratic curve.
app-editor-cursor-read-only = Read-only: administrator permission is required to change these settings.
app-editor-cursor-acceleration = Cursor acceleration
app-editor-cursor-delay = Start delay
app-editor-cursor-ramp = Ramp to maximum
app-editor-cursor-horizontal = Horizontal maximum
app-editor-cursor-vertical = Vertical maximum
app-editor-cursor-reset = Reset
app-editor-cursor-save = Save
app-editor-cursor-cancel = Cancel
app-editor-cursor-milliseconds = { $count } ms
app-editor-cursor-cells = { $count ->
    [one] { $count } cell
   *[other] { $count } cells
    }
app-editor-cursor-lines = { $count ->
    [one] { $count } line
   *[other] { $count } lines
    }
