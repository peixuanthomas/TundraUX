app-logs-name = 日志
app-logs-description = 查看应用和系统日志
app-logs-file-absolute = 文件路径不完整。请输入绝对路径。
app-logs-invalid-service = 服务名称无效。请输入完整的 .service 名称。
app-logs-invalid-boot = 启动批次无效。请输入 0、-1 或 32 位批次 ID。
app-logs-invalid-invocation = 运行 ID 无效。请输入服务的 32 位运行 ID。
app-logs-level-or-higher = { $level }及以上
app-logs-filter-summary = 模块：{ $module } | 时间：{ $time } | { $context }
app-logs-level-trace = 跟踪
app-logs-level-debug = 调试
app-logs-level-info = 信息
app-logs-level-warning = 警告
app-logs-level-error = 错误
app-logs-level-critical = 故障
app-logs-phase-started = 已开始
app-logs-phase-succeeded = 成功
app-logs-phase-failed = 失败
app-logs-phase-retry = 重试
app-logs-phase-degraded = 已降级
app-logs-phase-recovered = 已恢复
app-logs-phase-cancelled = 已取消
app-logs-phase-repeated = 重复
app-logs-phase-incident = 故障事件
app-logs-phase-observed = 已记录
app-logs-all = 全部
app-logs-1-hour = 1 小时
app-logs-24-hours = 24 小时
app-logs-7-days = 7 天
app-logs-incident-id = 事件：{ $id }
app-logs-clear-filters = C 清除筛选
app-logs-source-filters = F 服务、启动批次或文件
app-logs-unit = 服务名称（.service；留空为全部）
app-logs-boot = 启动批次（0、-1 或批次 ID；留空为全部）
app-logs-invocation = 服务本次运行 ID（可选）
app-logs-scope = 服务范围
app-logs-file = 日志文件的绝对路径（可选）
app-logs-boot-id = 启动批次={ $id }
app-logs-service = { $scope }：{ $unit } · 启动批次={ $boot }{ $run }
app-logs-run = { " " }· 运行={ $id }

app-logs-help-title = { app-logs-name }
app-logs-help-list = 查看日志
app-logs-help-select = 选择日志
app-logs-help-open = 在编辑器中打开当前筛选出的日志
app-logs-help-follow = 暂停或继续跟随最新日志
app-logs-help-source = 切换 TundraUX 和 Linux 日志，并重置筛选
app-logs-help-refresh = 刷新日志
app-logs-help-folder = 在文件管理器中打开 TundraUX 日志目录
app-logs-help-more = 打开更多操作
app-logs-help-filters = 筛选日志
app-logs-help-filter = 打开筛选条件
app-logs-help-level = 切换要显示的最低日志级别
app-logs-help-module = 切换模块
app-logs-help-time = 切换时间范围
app-logs-help-clear = 清除筛选条件
app-logs-help-expert = 展开或收起专家选项
app-logs-help-incident = 打开相关故障报告
app-logs-help-events = 查看相关事件

app-logs-file-replaced = 日志已轮转或截断。正在跟随当前文件。
app-logs-buffer-limited = 日志太多，较早的记录已移出列表。缩小查询范围可查看。

app-logs-state-ready = 已就绪
app-logs-state-partial = 部分日志不可用。请查看详情。
app-logs-state-permission = 无权读取日志。请检查系统权限。
app-logs-state-unavailable = 日志不可用。请检查来源后刷新。
app-logs-state-unsupported = 不支持此来源。请选择其他日志。
app-logs-state-cancelled = 已取消查询。刷新可重新查询。
app-logs-file-missing = 文件不存在。请检查路径或等待轮转完成。
app-logs-file-denied = 无权读取文件。请检查文件权限。
app-logs-file-unreadable = 无法读取文件。请检查后刷新。
app-logs-file-tail = 正在显示文件末尾。
app-logs-file-unparsed = 文件中的时间和等级未知。请清除事件筛选。
app-logs-journal-denied = 无权读取系统日志。请检查日志访问权限。

app-logs-writer-health = { $notice } | 写入器：丢弃 { $dropped } 条，失败 { $failures } 次{ $error }
