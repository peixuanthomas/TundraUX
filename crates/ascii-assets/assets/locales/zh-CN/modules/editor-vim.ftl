ui-editor-vim-toggle = VIM模式
ui-editor-vim-enabled = { " F8 VIM模式已启用 " }
ui-editor-vim-off = { " F8 VIM模式未启用 " }
ui-editor-vim-help = Vim 帮助
vim-install-title = 安装 Vim 引擎
vim-install-checking = 正在查找对应版本的预编译引擎…
vim-install-downloading = 正在下载 Vim 引擎…
vim-install-extracting = 下载完成，正在解压引擎…
vim-install-verifying = 正在检查引擎版本和运行文件…
vim-install-percent = { $percent }%
vim-install-cancel = Esc 取消
vim-install-cancelling = 正在取消，等待临时文件清理完成…
vim-install-cancelled = 已取消 Vim 安装。
vim-install-not-published = 对应版本的 Vim 引擎包尚未发布，请在项目发布后重试。
vim-install-unsupported = 暂无适用于当前系统和处理器的预编译 Vim 引擎。
vim-install-worker-failed = Vim 安装任务未能完成。
vim-install-invalid-checksum = Vim 安装包的校验文件没有有效的 SHA-256 校验值。
vim-install-damaged-download = Vim 下载内容的 SHA-256 或大小校验失败，请重试。
vim-install-unsafe-archive = Vim 安装包包含不安全的文件路径或符号链接。
vim-install-mismatched-bundle = Vim 安装包与程序要求的固定版本不符。
ui-editor-vim-help-text =
    在 Vim 中按 F1 或输入 :help 查看帮助。
    :write 保存，:wq 保存并退出，:quit 退出，:quit! 放弃更改并退出。
    用 Ctrl+W 操作 Vim 的分窗口。按 F8 回到普通编辑器，再按一次回到 Vim。
shell-vim-runtime-error = Vim 无法继续：{ $reason }。文档仍保留在编辑器中。
shell-vim-startup-failed = Vim 未连接到编辑器。需要包含 channel、eval、autocmd 和 timer 支持的完整 Vim。
shell-vim-exited-unexpectedly = Vim 意外停止（退出码 { $code }）。未保存的内容已保留。
shell-vim-buffer-unavailable = 此 Vim 缓冲区对应的文档已不可用。
shell-vim-file-name-required = E32：没有文件名。请使用 :write 指定路径。
shell-vim-save-failed = 编辑器无法启动此次写入，Vim 中的修改尚未保存。
shell-vim-save-cancelled = 已取消配置写入，Vim 中的修改尚未保存。
shell-vim-engine-missing = 未找到随程序提供的 Vim 引擎：{ $path }。请使用 scripts/build-vim.py 构建，或使用完整便携包。
shell-vim-config-whole-write = 配置文件需要整份写入，并经过预览、检查和授权。
shell-vim-unsupported-editor-encoding = 普通编辑器无法保留 { $encoding } 编码。请继续使用 Vim，或先执行 :set fileencoding=utf-8 再按 F8。
shell-vim-save-suspended = 普通编辑器接管文档时，Vim 无法写入。请按 F8 恢复 Vim 后再保存。
shell-vim-config-text-write = 配置检查只支持不带 BOM 的 UTF-8 文本。如需其他编码，请保存为普通文件。
shell-vim-unsupported-editor-bom = 普通编辑器要求 UTF-16 带 BOM。请继续使用 Vim，或先执行 :set bomb 再按 F8。
