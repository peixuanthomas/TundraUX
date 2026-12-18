cli-interactive-help = TundraUX 命令行
    系统命令直接输入，TundraUX 命令以 / 开头。输入 exit 退出命令行。
    /config      查看或修改设置          /launcher    管理启动器快捷方式
    /logs        查看或导出日志          /doctor      检查运行环境
    /ui          操作运行中的桌面        /watchdog    查看或强制结束进程
    /debug       诊断工具和界面预览      /cls         清空终端
    /reset       确认后清除已保存的数据
    /help [命令 ...]   可依次输入 /config、/config set、/config set motion 查看各步用法。
    按右方向键切换候选，按 Tab 接受灰色补全。
cli-help = 用法：{ $command } [命令 ...]
    输入命令组或子命令查看参数。也可以在命令后加 --help 或 -h。
cli-config-get = 用法：{ $command } [字段]
    不指定字段时显示所有设置。用 { $prefix }config options 查看字段名称。
cli-config-set = 用法：{ $command } <字段> <值>
    只输入字段名可查看可选值。用 { $prefix }config options 查看全部字段。
    { $command } motion reduced
    { $command } animation-speed 125
    TOML 数组和表请用引号括起。已运行的桌面需重启才能应用更改。
cli-config-value = 用法：{ $command } <值>
    可选值：{ $values }
cli-config-reset = 用法：{ $command } <字段>
    将一个字段恢复为默认值。用 { $prefix }config options 查看字段名称。
cli-config-options = 用法：{ $command } [字段]
    列出字段的类型和可选值，也可以指定 language 或 timezone 等字段。
cli-value-language = 已安装的语言代码，如 zh-CN 或 en-US。用 { $prefix }config options language 查看。
cli-value-timezone = 时区 ID 或城市名，如 Asia/Shanghai。用 { $prefix }config options timezone 查看。
cli-value-weather = 英文地址（最多 120 个字符），或用 auto 跟随时区位置
cli-value-speed = { $choices }（百分比，默认 100）
cli-value-update = { $choices }（仅 Linux）
cli-value-read-only = 此字段只读。请在外观设置中选择配色方案。
cli-launcher-list = 用法：{ $command }
    查看已保存快捷方式的 ID、路径和可用状态。
cli-launcher-pin = 用法：{ $command } <路径>
    为可执行文件添加快捷方式。路径含空格时请加引号。不支持符号链接。
cli-launcher-unpin = 用法：{ $command } <ID>
    使用 { $prefix }launcher list 中的 ID。移除快捷方式会保留应用文件。
cli-logs = 用法：{ $command } <query|follow|incidents|export> [选项]
    { $command } query                     查看最近的事件
    { $command } follow                    持续显示新事件，按 Ctrl+C 停止
    { $command } incidents                 查看故障报告
    { $command } export --output 目录      在新目录中创建私有诊断包
    在子命令后加 --help 查看筛选选项。
    退出码：0 完成，1 失败或结果不完整，2 参数错误，3 权限不足，4 不支持，130 已取消。
cli-logs-query = 用法：{ $command } [筛选选项] [--format text|jsonl] [--json]
    查看最近的事件。使用 --json 每行输出一条 JSON。
cli-logs-follow = 用法：{ $command } [筛选选项] [--format text|jsonl] [--json]
    文件轮换后仍会继续显示新记录。按 Ctrl+C 停止。
cli-logs-incidents = 用法：{ $command } [--incident-id ID] [--limit 条数] [--format text|jsonl] [--json]
    查看 TundraUX 故障报告。只支持 ux 来源。
cli-logs-export = 用法：{ $command } --output 新目录 [筛选选项]
    创建私有诊断包。请指定尚不存在的目录。
cli-log-filters = --source ux|linux    默认为 ux，系统日志需要 Linux。
    --since RFC3339  --until RFC3339  --limit 1..10000（默认 200）
    --level trace|debug|info|warning|error|critical  --module 名称
    --run-id ID  --operation-id ID  --task-id ID  --incident-id ID
    --unit 名称.service  --scope system|user
    --boot -10000..0|启动ID  --invocation ID  两种 ID 均为 32 位十六进制数。
    --file 绝对路径  读取指定文件，不能同时按系统日志或关联 ID 筛选。
    --yes --non-interactive  在 Linux 脚本中确认启动。
cli-watchdog-list = 用法：{ $command }
    以 JSON 列出运行实例及其进程。执行 kill 时需使用其中的运行 ID 和应用会话编号。
cli-watchdog-kill = 用法：{ $command } --run 运行ID (--session 编号 | --shell)
    使用 { $prefix }watchdog list 返回的 32 位十六进制运行 ID。只能选择一个目标。
    强制结束可能丢失未保存的内容。--shell 会结束该实例的所有应用和服务。
cli-ui-common = 通用选项：--session 会话ID  --snapshot 快照编号  --timeout 毫秒（默认 5000）
    有多个会话时请指定会话。手动操作后需重新获取快照。
cli-ui-sessions = 用法：{ $command }
    列出已开启 Shell UI 指令的会话。此命令不接受选项。
cli-ui-snapshot = 用法：{ $command } [选项]
    以 JSON 读取屏幕、控件 ID 和快照编号。
cli-ui-wake = 用法：{ $command } [选项]
    关闭空闲天气界面并返回新快照。
cli-ui-click = 用法：{ $command } (--id ID | --x 列 --y 行) [选项]
    --button left|right|middle（默认 left）  --double 双击  坐标从 (0,0) 开始。
cli-ui-move = 用法：{ $command } (--id ID | --x 列 --y 行) [选项]
    将指针移动到控件或单元格。坐标从 (0,0) 开始。
cli-ui-drag = 用法：{ $command } (--from-id ID | --from-x 列 --from-y 行)
    (--to-id ID | --to-x 列 --to-y 行) [选项]
    --duration 16..10000（默认 300 毫秒）  --button left|right|middle
cli-ui-scroll = 用法：{ $command } (--id ID | --x 列 --y 行) --direction up|down|left|right [选项]
    --count 1..1000（默认 1）
cli-ui-key = 用法：{ $command } 按键 [--modifiers 列表] [--phase press|repeat|release] [选项]
    输入单个字符、F1..F24 或 enter 等键名。多个修饰键用逗号分隔。
    可选修饰键：ctrl、alt、shift、super、hyper、meta
cli-ui-text = 用法：{ $command } [选项] (文本 | --stdin)
    向当前焦点输入文本。以短横线开头的文本前请加 --。
cli-ui-wait = 用法：{ $command } --id ID [--state present|absent|actionable] [选项]
    等待控件达到指定状态。默认为 actionable（可操作）。
cli-ui-run = 用法：{ $command } SCRIPT.py [--session 会话ID] [-- 参数...]
    使用 Python 3.7 或更高版本运行可导入 tundra_ui 的脚本。-- 后的参数传给脚本。
cli-asset = 用法：{ $command } <名称> [-a | --<条目>]
    默认显示所有条目，-a 输出原文件。也可指定单个条目，例如 explorer_icons --folder。
    可用资源：
cli-clear-logs = 用法：{ $command } <all|类型|--type 类型|--file 路径> [--yes]
    类型有 runtime、incidents、snapshots、legacy。文件必须位于配置的日志目录内。
    默认仅预览匹配文件。加 --yes 会永久清除所选日志，包括正在写入的日志内容。
    系统日志、导出的诊断包、配置和看门狗状态会保留。
cli-ui-style = 用法：{ $command } <1|2|3>
    F1–F3 切换样式，F4 开关动效，F5 重播，Tab 移动焦点，Esc 退出。
    预览使用示例数据，不会修改设置。
cli-paths = 用法：{ $command }
    显示配置、数据、状态、日志、缓存和临时文件的实际路径。
cli-animation = 用法：{ $command }
    在终端中预览启动动画，不会修改设置。
cli-aa-style = 用法：{ $command }
    预览 AutoAdmin 警告，不执行操作。按 C、R、F 切换阶段。
    B 切换背景明暗，Tab 或方向键选择按钮，Enter 确认，Esc 退出。
cli-watchdog-test = 用法：{ $command }
    主动写入测试故障报告并显示 JSON 和文本文件路径。
cli-watchdog-panic = 用法：{ $command }
    触发真实崩溃。在内置命令行中执行会丢弃整个桌面会话。
cli-cls = 用法：{ $command }
    清除终端画面和回滚历史，保留已保存的日志。
cli-error = 错误：{ $reason }
cli-unknown-command = 未知命令：{ $name }
cli-unknown-debug = 未知的 debug 子命令：{ $name }
cli-unknown-config = 未知的 config 子命令：{ $name }
cli-unknown-subcommand = 未知子命令：{ $name }
cli-unknown-field = 不支持的配置字段：{ $name }
cli-unknown-option = 未知选项
cli-extra-argument = 多余的参数
cli-missing-argument = 缺少参数：{ $argument }
cli-missing-value = 缺少选项值
cli-duplicate-option = 重复的选项
cli-invalid-value = 参数值无效
cli-invalid-syntax = 引号未闭合或转义符不完整
cli-conflict = 参数冲突。{ $reason }
cli-journal-source = 系统日志筛选需要 --source linux。
cli-incident-source = 故障报告需要 --source ux。
cli-file-filters = --file 不能与系统日志或关联 ID 筛选条件一起使用。
cli-date-order = --since 不能晚于 --until。
cli-log-target = 只能选择一个日志清理目标。
cli-watchdog-target = --session 和 --shell 只能选择一项。
cli-argument-number = 第 { $number } 个参数：{ $reason }
cli-nested-repl = 交互命令行内不能再次启动 repl。
cli-external-keyboard = 屏幕键盘预览需要独立终端。请在外部运行 tundra-shell debug screen-keyboard。
cli-system-command = 这可能是系统命令。请去掉开头的 /，输入 { $command }
cli-ux-command = 这可能是 TundraUX 命令。请在开头加 /，输入 /{ $command }
cli-root-usage = 用法：tundra-shell <命令> [选项]。运行 tundra-shell help 查看命令列表。
cli-interactive-usage = 用 /help 查看命令列表。
cli-unknown-shortcut = 快捷方式 ID 无效。请使用 { $prefix }launcher list 列出的 ID。
cli-start-linux = 系统命令使用默认 Shell。输入 /help 查看 TundraUX 帮助，help 查看 Shell 帮助（如支持），exit 退出。
cli-start-windows = 系统命令使用 cmd.exe。输入 /help 查看 TundraUX 帮助，help 查看 cmd 帮助，exit 退出。
cli-start-unix = 系统命令使用 /bin/sh。输入 /help 查看 TundraUX 帮助，exit 退出。
cli-unknown-asset = 未知资源 { $name }
cli-ambiguous-asset = 资源名称 { $name } 匹配了多项，请从 { $matches } 中选择。
cli-unknown-item = 资源 { $asset } 中没有条目 { $item }。可用条目：{ $available }
cli-text-asset = 资源 { $asset } 是文本文件，不支持指定条目 --{ $item }
