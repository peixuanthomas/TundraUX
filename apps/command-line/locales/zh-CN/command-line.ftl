app-command-line-name = 命令行
app-command-line-description = TundraUX 命令行及操作系统命令
app-command-line-wait-for-enter = 程序已退出，退出码 { $code }。按回车返回。
app-command-line-close-title = 关闭命令行？
app-command-line-close-message = 关闭后会终止这个终端及其启动的所有进程，然后返回上一页。
app-command-line-close-program-title = 关闭终端应用？
app-command-line-close-program-message = 终止 { $program } 及其子进程并返回？
app-command-line-cancel = 继续使用
app-command-line-terminate = 终止并返回

app-command-line-help-title = { app-command-line-name }
app-command-line-help-actions = 本页操作
app-command-line-help-close = 关闭命令行窗口
app-command-line-help-interrupt = 在内置命令行中，未选中文字时中断当前命令
app-command-line-help-terminal-native = F1 和 Esc 交给终端里的程序

app-command-line-lifecycle-help = 当前 TundraUX 会话：
    /open <appname>  在新窗口中打开应用
    /shutdown [--delay SECONDS]  关闭 TundraUX
    /reboot [--delay SECONDS] [启动参数]  重启 TundraUX
    在命令后加 --help 查看详情。
app-command-line-open-help = 用法：/open <appname>
    输入应用 ID 或分屏列表中的完整名称，例如 /open editor 或 /open 命令行。
    如果浏览器或音乐已经打开，会切回原窗口。
app-command-line-open-unknown = 找不到匹配的可用应用，请检查分屏列表中的名称。
app-command-line-open-ambiguous = 有多个同名应用，请输入应用 ID，或在启动器中修改名称。
app-command-line-shutdown-help = 用法：/shutdown [--delay SECONDS]
    关闭当前 TundraUX 会话。延迟以整秒计，默认为 0。等待期间关闭命令行可取消操作。
app-command-line-reboot-help = 用法：/reboot [--delay SECONDS] [--user NAME] [--config FILE] [--set FIELD=VALUE]...
    重启当前 TundraUX 会话。延迟以整秒计，默认为 0。等待期间关闭命令行可取消操作。
    未指定启动参数时沿用当前参数。指定启动参数后，下次启动使用新参数。使用 /reboot -- 可按默认参数启动。
app-command-line-invalid-delay = --delay 需要 0 到 4294967295 之间的整数秒数。
app-command-line-duplicate-delay = --delay 只能指定一次。
app-command-line-unexpected-argument = /{ $command } 收到了多余或不支持的参数。请使用 /{ $command } --help 查看选项。
app-command-line-shutdown-delayed = 将在 { $seconds } 秒后关闭 TundraUX。关闭命令行可取消操作。
app-command-line-reboot-delayed = 将在 { $seconds } 秒后重启 TundraUX。关闭命令行可取消操作。
app-command-line-missing-value = { $flag } 缺少参数值。
