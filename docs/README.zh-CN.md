# TundraUX

[English](../README.md) | 简体中文 · [下载与运行](#run) · [使用指南](user-guide.md) · [文档索引](README.md)

TundraUX 把文件、日常应用和系统工具放在同一个终端里。用键盘或鼠标就能分屏，最多同时显示四个窗口，方便你边查资料边记笔记。

![Linux 终端四分屏，同时显示文件管理器、音乐、观测笔记和网页](screenshots/zh-CN/workspace.png)

## 把常用应用放到主页

在启动器里找到常用应用，添加到主页，再拖到顺手的位置。也可以把自己的程序加进来。

![自定义主页，浏览器、音乐和 Linux 系统工具排在一起](screenshots/zh-CN/home.png)

## 一边整理文件，一边看笔记

从文件管理器打开笔记，切换到阅读模式，就能看到草稿排版后的样子。照片、PDF 和 Office 文档也可以直接预览。

![上方是文件列表，下方是排版后的观测笔记、表格和链接](screenshots/zh-CN/notes.png)

## 浏览网页

点击笔记里的链接，就能打开网页。用多个标签页对照资料，下载时直接在文件管理器里选择保存位置。

![浏览器在两个标签页中打开 NASA 的月球和地球介绍页](screenshots/zh-CN/browser.png)

## 让音乐在后台播放

把整个文件夹的歌曲加入播放队列。最小化音乐窗口后，仍然可以在通知面板里暂停、切歌或拖动进度条。

![音乐播放器正在随机播放本地歌单中的《北极光》](screenshots/zh-CN/music.png)

## 播放本地视频

从文件管理器打开视频，拖动进度条找到想看的片段，还可以放慢速度看细节。图中播放的是 [NASA 科学可视化工作室制作的月相动画](https://svs.gsfc.nasa.gov/5415/)。

![编辑器中暂停的月相动画，下方是进度条和播放速度控件](screenshots/zh-CN/video.png)

## 管理 Linux 设备

即使没有图形桌面，也能查看服务、管理软件和安排定时任务。设置每周更新软件时，保存前就能看到接下来五次的执行时间。

![定时任务预览列出未来五个周一上午的更新时间](screenshots/zh-CN/schedule.png)

## 选择喜欢的外观

首次启动时可以预览配色和窗口边框。以后想换主题、图标或动效，随时可以在设置里调整。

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
