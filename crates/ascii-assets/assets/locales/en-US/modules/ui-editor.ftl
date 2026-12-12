# UI editor messages.

ui-editor-normal = Normal
ui-editor-new-padded = { " " }New{ " " }
ui-editor-open-padded = { " " }Open{ " " }
ui-editor-save-padded = { " " }Save{ " " }
ui-editor-undo-padded = { " " }Undo{ " " }
ui-editor-redo-padded = { " " }Redo{ " " }
ui-editor-normal-padded = { " " }Normal{ " " }
ui-editor-code-padded = { " " }Code{ " " }
ui-editor-bullets-padded = { " " }Bullets{ " " }
ui-editor-numbered-padded = { " " }Numbered{ " " }
ui-editor-quote-padded = { " " }Quote{ " " }
ui-editor-link-padded = { " " }Link{ " " }
ui-editor-image-padded = { " " }Image{ " " }
ui-editor-table-padded = { " " }Table{ " " }
ui-editor-find-padded = { " " }Find{ " " }
ui-editor-more-padded = { " " }More{ " " }
ui-editor-file = File
ui-editor-edit = Edit
ui-editor-insert = Insert
ui-editor-format = Format
ui-editor-view = View
ui-editor-settings = Settings
ui-editor-new = New
ui-editor-open = Open
ui-editor-save = Save
ui-editor-undo = Undo
ui-editor-redo = Redo
ui-editor-normal-text = Normal text
ui-editor-bold = Bold
ui-editor-italic = Italic
ui-editor-strikethrough = Strikethrough
ui-editor-inline-code = Inline code
ui-editor-bulleted-list = Bulleted list
ui-editor-numbered-list = Numbered list
ui-editor-quote = Quote
ui-editor-link = Link
ui-editor-image = Image
ui-editor-table = Table
ui-editor-find = Find
ui-editor-more = More
ui-editor-rich-view = Rich view
ui-editor-source-view = Source view
ui-editor-rich = Rich
ui-editor-source = Source
ui-editor-markdown-read = Read
ui-editor-markdown-edit-source = Edit source
ui-editor-editor-settings-padded = { " " }Editor Settings{ " " }
ui-editor-hold-one-direction-to-accelerate-with-a-quadratic-curve = Hold one direction to accelerate with a quadratic curve.
ui-editor-read-only-administrator-permission-is-required-to-change-these-settings = Read-only: administrator permission is required to change these settings.
ui-editor-cursor-acceleration-padded = { " " }Cursor acceleration
ui-editor-start-delay-padded = { " " }Start delay
ui-editor-ramp-to-maximum-padded = { " " }Ramp to maximum
ui-editor-horizontal-maximum-padded = { " " }Horizontal maximum
ui-editor-vertical-maximum-padded = { " " }Vertical maximum
ui-editor-on-button = { "[" }T On]
ui-editor-off-button = { "[" }T Off]
ui-editor-restore-defaults-button = { "[" }R Reset]
ui-editor-save-button = { "[" }Ctrl+S Save]
ui-editor-cancel-button = { "[" }Esc Cancel]
ui-editor-image-detecting = image:detecting
ui-editor-image-fallback = image:fallback
ui-editor-image-terminal = image:terminal
ui-editor-bytes-0-of-0 = Bytes 0 of 0
ui-editor-read-only = Read only
ui-editor-ready = Ready

ui-editor-milliseconds = { $count } ms

ui-editor-cells = { $count ->
    [one] { $count } cell
   *[other] { $count } cells
    }

ui-editor-lines = { $count ->
    [one] { $count } line
   *[other] { $count } lines
    }

ui-editor-byte-window = Bytes { $start }-{ $end } of { $total }


ui-editor-status = { $mode }  Ln { $line }, Col { $column }  { $count ->
    [one] { $count } word
   *[other] { $count } words
    }  { $encoding }/{ $line_ending }  { $protocol }{ $window }

ui-editor-read-only-title = { $title } [read-only]
editor-pdf-invalid = This PDF is damaged or cannot be read.
editor-pdf-encrypted = This PDF is protected by a password or uses unsupported encryption.
editor-pdf-no-pages = This PDF has no pages to preview.
editor-pdf-render-error = Could not display PDF page { $page }.
ui-editor-video-back = −5 s
ui-editor-video-forward = +5 s
ui-editor-video-slower = Slower
ui-editor-video-faster = Faster
ui-editor-video-replay = Replay
ui-editor-video-retry = Retry
ui-editor-video-silent = No audio track
ui-editor-video-no-output = Audio unavailable
ui-editor-video-loading = Loading video…
ui-editor-video-missing = Install FFmpeg and make sure ffmpeg and ffprobe are on PATH, then open the video again.
ui-editor-video-read = Could not read this video. Check the file and read permissions.
ui-editor-video-unsupported = This file has no supported video track or duration. Check the file and the FFmpeg installation.
ui-editor-video-failed = Could not decode the video. Retry or open another file.
ui-editor-pdf-open = Open
ui-editor-pdf-previous = Previous page
ui-editor-pdf-next = Next page
ui-editor-pdf-jump = Go to page
ui-editor-pdf-page-number = Page number (1–{ $total })
ui-editor-pdf-page-invalid = Enter a page number from 1 to { $total }.
ui-editor-pdf-rotate = Rotate
ui-editor-preview-zoom-out = Zoom out
ui-editor-preview-zoom-in = Zoom in
ui-editor-preview-zoom-percent = { $percent }%
ui-editor-preview-image-zoom = Zoom in ({ $percent }%)
ui-editor-pdf-position = Page { $page } of { $total }
ui-editor-pdf-rendering = Rendering page…

ui-editor-tail-title = { $title } [tail]

ui-editor-replace = Replace
ui-editor-wrap = Toggle soft wrap
ui-editor-format-json = Format JSON
editor-search-stale-preview = The document changed. Create a new replacement preview.
editor-search-invalid-range = Replacement ranges are invalid or no longer match the document.
config-editor-replace = Find and replace
config-editor-replace-apply = Apply replacement preview
editor-search-text = Find
editor-search-regex = Regular expression
editor-search-case_sensitive = Case sensitive
editor-search-whole_word = Whole word
editor-search-backwards = Search backwards
editor-search-replacement = Replace with (empty deletes matches)
editor-search-scope = Replace scope
editor-search-all = All matches
editor-search-current = Current / next match
editor-search-help = F3: next · Shift+F3: previous. Regex replacements support $1 and ${ "{" }name{ "}" }. Matches respect grapheme boundaries.
editor-search-preview-count = Matches to replace: { $count }. Confirm to apply or press Esc to cancel. Undo reverts all replacements at once.
editor-search-preview-truncated = Showing the first 40 replacements. Apply includes all matches.
editor-search-count = Match { $current } / { $count } · F3 / Shift+F3

editor-search-working = Searching…
editor-search-preview-limit = The replacement preview exceeds 10,000 matches or 8 MiB. Narrow the query before applying.
editor-wrap-working = Preparing wrapped lines…

ui-editor-help = Help
ui-editor-save-as = Save As
ui-editor-close = Close File
ui-editor-exit = Exit Editor
ui-editor-cut = Cut
ui-editor-copy = Copy
ui-editor-paste = Paste
ui-editor-select-all = Select All
ui-editor-go-to-line = Go to Line
ui-editor-go-to-file = Go to File
ui-editor-focus-status = Focus Status Bar
ui-editor-about = About
ui-editor-language = Language
ui-editor-line-ending = Line Ending
ui-editor-encoding = Encoding
ui-editor-indentation = Indentation

ui-editor-goto-help = Enter a line number or line:column (starting at 1).
ui-editor-about-text = Tundra Editor
    Interface and controls based on Microsoft Edit (MIT).
    Alt+F/E/V/H menus · F10 menu focus · Ctrl+G go to line
    Ctrl+F find · Ctrl+R replace · Alt+Z word wrap

ui-editor-search-previous = Shift+F3 Previous
ui-editor-search-next = F3 Next
ui-editor-search-replace = Enter Replace
ui-editor-search-replace-all = Ctrl+Enter Replace All
ui-editor-search-close = Esc Close

ui-editor-language-auto = Auto detect
ui-editor-language-text = Plain text
ui-editor-indent-spaces = { $count } spaces
ui-editor-indent-tabs = Tabs (width { $count })
config-editor-path = Absolute path to the configuration file
config-editor-permissions = File permissions (octal, e.g. 0644)
config-editor-open-help = Enter the full path to a system configuration file, such as /etc/hosts. Review changes before saving and authorize them if prompted.
management-form-apply = Apply
management-value-yes = Yes
management-value-no = No

ui-editor-reload = R Reload
