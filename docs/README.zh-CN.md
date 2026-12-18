# TundraUX

[English](../README.md) | 简体中文 · [下载与运行](#run) · [使用指南](user-guide.md) · [文档索引](README.md)

TundraUX 可以把一个终端分成最多四个窗口，方便你一边查资料，一边整理文件、记笔记。

![Linux 终端四分屏，同时显示文件管理器、音乐、观测笔记和网页](screenshots/zh-CN/workspace.png)

## 把常用应用放到桌面

给桌面上的五个默认快捷方式换上「图像图标」，再从启动器添加常用应用，拖到顺手的位置。

![Linux 桌面上的五个图像图标，依次为文件管理器、启动器、浏览器、设置和软件包](screenshots/zh-CN/home.png)

## 一边整理文件，一边看笔记

切换到阅读模式查看 Markdown 笔记里的表格和链接，也可以直接预览照片、PDF 和 Office 文档。

![上方是文件列表，下方是排版后的观测笔记、表格和链接](screenshots/zh-CN/notes.png)

## 浏览网页

从笔记里的链接打开网页，用多个标签页对照资料，下载时在文件管理器里选择保存位置。

![浏览器在两个标签页中打开 NASA 的月球和地球介绍页](screenshots/zh-CN/browser.png)

## 继续浏览上次的网页

在浏览器设置里打开「自动恢复上次的标签页」，下次启动浏览器就能接着看。

![浏览器设置中的「自动恢复上次的标签页」已开启](screenshots/zh-CN/tabs.png)

## 让音乐在后台播放

随机播放整个文件夹里的歌曲，最小化音乐窗口后，仍能在通知面板里暂停、切歌或拖动进度条。

![音乐播放器正在随机播放本地歌单中的《北极光》](screenshots/zh-CN/music.png)

## 播放本地视频

打开 [NASA 的月相动画](https://svs.gsfc.nasa.gov/5415/)，把进度条拖到想看的片段，再用半速播放看细节。

![编辑器中暂停的月相动画，下方是进度条和播放速度控件](screenshots/zh-CN/video.png)

## 边输入边看命令提示

输入 `/config set motion r`，按 **Tab** 键就能把 `r` 补全为提示里的 `reduced`。

![命令行里 rolltext 和 rainbowtext 显示的彩色文字、动效选项和补全提示](screenshots/zh-CN/command-line.png)

## 查找软件包

按名称筛选已安装的软件包，选中一项就能在右侧查看版本和简介。

![用 alsa 筛选软件包，右侧显示 alsa-utils 的版本和简介](screenshots/zh-CN/packages.png)

## 在 Linux 上安排定时任务

安排每周一次的软件更新，保存前就能预览接下来五次的执行时间。

![定时任务预览列出未来五个周一上午的更新时间](screenshots/zh-CN/schedule.png)

## 选择喜欢的外观

首次启动时可以预览主题和窗口边框，以后想换配色、图标或动效，随时可以在设置里调整。

![首次设置中预览紫色主题和圆角窗口边框](screenshots/zh-CN/setup.png)

<a name="run"></a>

## 运行 TundraUX

[下载对应系统的压缩包](https://github.com/peixuanthomas/TundraUX/releases)，解压后在该目录中打开终端。窗口至少需要 **108 列 × 20 行**。

| 系统 | 运行命令 |
| --- | --- |
| Linux 或 macOS | `./tundra-shell` |
| Windows（PowerShell） | `.\tundra-shell.exe` |

截图来自 Linux 开发版，有些新功能可能尚未发布。部分系统工具仅在 Linux 上提供。

从源码运行时，在项目目录执行 `cargo run --locked -p shell --bin tundra-shell`。运行环境和可选功能的安装方法见[技术指南](README-TECHNICAL.md#building-and-running)。

项目代码采用 [GPL-3.0-only](../LICENSE) 许可证，随包提供的第三方组件保留各自的许可证。

---

正在开发的 [QEMU 分支](https://github.com/peixuanthomas/TundraUX/tree/codex/ubuntu-qemu) 让 Ubuntu 虚拟机开机就进入 TundraUX，从首次设置、登录到桌面操作都在里面完成。
