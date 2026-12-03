ui-editor-vim-toggle = VIM mode
ui-editor-vim-enabled = { " F8 VIM mode enabled " }
ui-editor-vim-off = { " F8 VIM mode disabled " }
ui-editor-vim-help = Vim help
vim-install-title = Install Vim engine
vim-install-checking = Looking for the matching prebuilt engine…
vim-install-downloading = Downloading the Vim engine…
vim-install-extracting = Download complete. Extracting the engine…
vim-install-verifying = Checking the engine version and runtime…
vim-install-percent = { $percent }%
vim-install-cancel = Esc Cancel
vim-install-cancelling = Cancelling. Waiting for temporary files to be removed…
vim-install-cancelled = Vim installation cancelled.
vim-install-not-published = The matching Vim engine package has not been published yet. Please try again after the project publishes it.
vim-install-unsupported = No prebuilt Vim engine is available for this system and architecture.
vim-install-worker-failed = The Vim installer stopped before it finished.
vim-install-invalid-checksum = The Vim package checksum file does not contain a valid SHA-256 checksum.
vim-install-damaged-download = The Vim download failed its SHA-256 or size check. Please try again.
vim-install-unsafe-archive = The Vim package contains an unsafe file path or symbolic link.
vim-install-mismatched-bundle = The Vim package does not match this application's pinned version.
ui-editor-vim-help-text =
    Press F1 or type :help in Vim to open its help.
    Use :write to save, :wq to save and quit, :quit to quit, or :quit! to discard changes and quit.
    Ctrl+W controls Vim windows. Press F8 to return to the regular editor and F8 again to resume Vim.
shell-vim-runtime-error = Vim could not continue: { $reason }. Your document remains in the editor.
shell-vim-startup-failed = Vim did not connect to the editor. A full Vim build with channel, eval, autocmd and timer support is required.
shell-vim-exited-unexpectedly = Vim stopped unexpectedly (exit { $code }). Unsaved text has been kept.
shell-vim-buffer-unavailable = The document for this Vim buffer is no longer available.
shell-vim-file-name-required = E32: No file name. Use :write with a path.
shell-vim-save-failed = The editor could not start this write. Your Vim changes are not saved yet.
shell-vim-save-cancelled = The configuration write was cancelled. Your Vim changes are not saved yet.
shell-vim-engine-missing = The bundled Vim engine is missing at { $path }. Build it with scripts/build-vim.py or use a complete portable package.
shell-vim-config-whole-write = Configuration files need a full write with preview, validation and authorization.
shell-vim-unsupported-editor-encoding = The regular editor cannot preserve { $encoding }. Continue in Vim or use :set fileencoding=utf-8 before F8.
shell-vim-save-suspended = Vim cannot write while the regular editor owns the document. Press F8 to resume Vim, then save.
shell-vim-config-text-write = Configuration validation supports UTF-8 text without a BOM only. Save other encodings as a regular file.
shell-vim-unsupported-editor-bom = The regular editor requires a BOM for UTF-16. Continue in Vim or use :set bomb before F8.
