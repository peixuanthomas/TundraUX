startup-time-sync-fallback = { $reason }。将使用上次校准的时间，未校准时使用系统时间。可在“设置 → 日期与时间”中重试。
startup-update-error-explanation = { $details }
startup-account-source = 账户来源
startup-check-pass = 通过/PASS
startup-check-warning = 警告/WARN
startup-check-fail = 失败/FAIL
startup-diagnostics-status-explanation = 状态说明：PASS/Pass 表示通过；WARN 表示可选功能受限；FAIL 表示必要检查失败；Unavailable 表示当前环境无法使用该功能或数据源。
startup-temperature-unavailable = 温度不可用：未检测到传感器
startup-battery-unavailable = 电池不可用：未检测到电池
launch-missing-value = { $flag } 缺少参数值。
launch-invalid-flag = 启动选项 { $flag } 重复。
launch-invalid-user = 用户名不能包含控制字符。
launch-setting-syntax = 请使用 --set 字段=值。
launch-unknown-setting = 未知配置字段 { $field }。
launch-invalid-setting = 配置字段 { $field } 的值无效。
launch-invalid-file-command = 请检查 { $field } 中的程序名和引号。{ $slot } 最多出现一次，需作为独立参数。命令中不能含控制字符。
launch-config-too-large = 配置文件超过 { $limit } 字节的大小限制。
launch-config-parse-error = TOML 第 { $line } 行第 { $column } 列有误。{ $reason }
launch-config-schema-error = schema_version 为 { $found }，当前支持的版本是 { $supported }。
launch-linux-only = { $field } 仅适用于 Linux。
launch-locked = 由启动参数指定
launch-locked-setting = 启动参数 --set 已锁定配置字段 { $field }，请保留原值。
cli-startup-summary = 不指定命令时打开桌面。启动时，守护进程启动 Shell、共享服务和各窗口的应用进程。
    Shell 处理终端输入并合成画面，共享服务管理配置和状态，应用进程负责各自的界面。
launch-shell-help = 用法：tundra-shell [选项]
    { cli-startup-summary }
    --user <名称>        选择独立的用户数据，默认沿用系统账户的数据
    --config <文件>      读取已有的 TOML 配置
    --set <字段>=<值>    为本次运行固定设置，可重复使用
    -h, --help 查看帮助    -V, --version 查看版本
startup-cli-help = TundraUX 命令行
    用法：tundra-shell <命令> [选项]。启动选项写在命令前。
    config      查看或修改设置                launcher    管理启动器快捷方式
    logs        查看或导出日志                doctor      检查运行环境
    ui          操作运行中的桌面              watchdog    查看或强制结束进程
    debug       诊断工具和预览                cls         清空终端
    reset       立即清除已保存的数据          repl        进入交互命令行
    help [命令 ...]    查看指定命令的帮助，也可以在命令后加 --help 或 -h。
    单独输入命令组可查看子命令。示例为 tundra-shell config set motion。
startup-cli-debug-help = 用法：{ $command } <子命令>
    { cli-startup-summary }
    { "  " }ui-test  { ui-test-summary }
    rolltext [--color 颜色] <字符串>：原地滚动字符，默认使用主题重点色。
    rainbowtext <字符串>：原地显示变色的彩虹字，按任意键退出。
    screen-keyboard：试用英文 QWERTY 屏幕键盘，文字仅临时保存。
    clear-logs <all|TYPE|--type TYPE|--file PATH> [--yes]：预览或清理运行、故障、快照及旧日志。
    asset：输出测试资源或原始资源文件。
    paths：输出已配置和已解析的应用路径。
    test-frost：预览启动时的冰霜横幅动画。
    test-watchdog-error / test-watchdog-critical：主动生成错误或严重错误报告。
    test-watchdog-panic：触发真实 panic，丢弃当前会话。
startup-cli-config-help = 用法：{ $command } <get|set|reset|options> [字段] [值]
    { $command } get [字段]        读取一个字段或全部设置
    { $command } set <字段> <值>   写入设置，省略值可查看可选值
    { $command } reset <字段>      将一个字段恢复为默认值
    { $command } options [字段]    列出字段与取值
    示例：{ $command } set animation-speed 125
    address 设置时区，weather-location 只更改天气地点。
startup-cli-doctor-help = 用法：{ $command }
    检查终端、权限、路径、存储和资源。
    存储检查可能创建或恢复应用文件。退出码：0 通过，1 失败。
startup-cli-repl-help = 用法：{ $command }
    直接按回车、输入 / 或 /help 查看命令列表。
    输入 /config set motion 查看可选值。按 Tab 接受灰色补全。
    exit   退出（或 EOF）
startup-cli-launcher-help = 用法：{ $command } <list|pin|unpin>
    { $command } list          列出已保存的快捷方式
    { $command } pin <路径>    添加可执行文件
    { $command } unpin <ID>    移除快捷方式，保留文件
startup-cli-screen-keyboard-help = 用法：{ $command }
    在外部交互终端中预览屏幕键盘和 AA 输入。
    Tab/方向键选择，Enter/空格执行，Esc 退出。
startup-brand-doctor = TundraUX 诊断
startup-brand-storage-reset = TundraUX 存储重置
startup-brand-config-saved = 已保存。请重启正在运行的 TundraUX 界面以应用设置。
startup-brand-launcher-restart = 请重启 TundraUX 以刷新正在运行的启动器。
startup-brand-reset-requested = 已请求重置 TundraUX，正在返回启动器。
startup-brand-reset-help = 用法：{ $command }
    清除已保存的 TundraUX 配置和状态并恢复默认值。外部命令会立即执行，在交互式命令行中需要输入 RESET 确认。
    请先使用 debug paths 备份显示的配置和状态目录。只重置单个设置时，可使用 config reset <field>。
startup-brand-reset-cancelled = 已取消重置。
startup-brand-reset-prompt = 输入 RESET 清除 TundraUX 数据，或按回车取消：
startup-brand-smoke = TundraUX Shell 初步测试
startup-brand-shell = TundraUX Shell
startup-brand-macos-trash = TundraUX 文件管理器需要访问系统废纸篓。请在“系统设置 > 隐私与安全性 > 完全磁盘访问权限”中启用 TundraUX，然后退出并重新打开应用。
startup-brand-macos-access-title = TundraUX 需要完全磁盘访问权限
startup-brand-macos-access-message = 文件管理器需要完全磁盘访问权限才能列出、恢复和清空 macOS 废纸篓。请在系统设置中添加并启用 TundraUX，然后退出并重新打开应用。
