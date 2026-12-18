
shell-command-line-close-title = 关闭命令行？
shell-command-line-close-message = 关闭后会终止这个终端及其启动的所有进程，然后返回上一页。
shell-command-line-close-continue = 继续使用
shell-command-line-close-confirm = 终止并返回
shell-command-line-close-failed = 无法终止命令行：{ $reason }
shell-command-line-suggestions = 候选命令
shell-command-line-accept = { $suffix }（按下 Tab 接受）
shell-command-line-did-you-mean = 你想输入的是
shell-command-line-cycle-more = { " | ...（右方向键循环切换）" }
shell-command-line-startup-hint = /help 查看 TundraUX 帮助 · exit 退出
shell-command-line-shell-missing = 找不到 { $program }。请将它加入 PATH 后重启 TundraUX，或在设置中选择其他命令解释器。
shell-lifecycle-help = 当前 TundraUX 会话：
    /shutdown [--delay SECONDS]  关闭 TundraUX
    /reboot [--delay SECONDS] [启动参数]  重启 TundraUX
    使用 /shutdown --help 或 /reboot --help 查看详情。
shell-lifecycle-shutdown-help = 用法：/shutdown [--delay SECONDS]
    关闭当前 TundraUX 会话。延迟以整秒计，默认为 0。等待期间关闭命令行可取消操作。
shell-lifecycle-reboot-help = 用法：/reboot [--delay SECONDS] [--user NAME] [--config FILE] [--set FIELD=VALUE]...
    重启当前 TundraUX 会话。延迟以整秒计，默认为 0。等待期间关闭命令行可取消操作。
    未指定启动参数时沿用当前参数。指定启动参数后，下次启动使用新参数。使用 /reboot -- 可按默认参数启动。
shell-lifecycle-invalid-delay = --delay 需要 0 到 4294967295 之间的整数秒数。
shell-lifecycle-duplicate-delay = --delay 只能指定一次。
shell-lifecycle-unexpected-argument = /{ $command } 收到了多余或不支持的参数。请使用 /{ $command } --help 查看选项。
shell-lifecycle-unavailable = 当前命令行没有连接到 TundraUX 会话。
shell-lifecycle-request-failed = 无法请求更改 TundraUX 会话。{ $reason }
shell-lifecycle-shutdown-delayed = 将在 { $seconds } 秒后关闭 TundraUX。关闭命令行可取消操作。
shell-lifecycle-reboot-delayed = 将在 { $seconds } 秒后重启 TundraUX。关闭命令行可取消操作。
