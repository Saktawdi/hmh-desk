# 产品素材 · Capture notes

[简体中文](../../README.md) · [English](../../README.en.md)

这些画面来自 Windows 10 22H2 上运行的 HMH Desk v0.1.4 前端。WebView2 只接收隔离的虚拟项目、站点和审批数据。`~/projects/acme-web` 和 `.example` 站点都是示例，保险箱中只展示字段名和状态。演示审批只改变内存中的示例记录。

The captures show the HMH Desk v0.1.4 interface running in WebView2 on Windows 10 22H2. An isolated data source supplied fictional projects, paths, sites and approvals. The vault shows field names and status only. Approving a request in the demo updates an in-memory record.

| 文件 · File | 画面 · View | 像素 · Pixels | 时长 · Duration | 字节 · Bytes |
| --- | --- | --- | --- | ---: |
| [projects-light.png](projects-light.png) | 浅色看板 · Light board | 1560 × 920 | — | 82,921 |
| [projects-dark.png](projects-dark.png) | 深色看板 · Dark board | 1560 × 920 | — | 82,302 |
| [uat-vault.png](uat-vault.png) | 站点授权与倒计时 · Site grants and countdown | 1560 × 920 | — | 112,136 |
| [hosts-and-tray.png](hosts-and-tray.png) | 宿主同步与托盘 · Host sync and tray | 1560 × 920 | — | 59,900 |
| [hero-demo.gif](hero-demo.gif) | 连续演示 · Continuous demo | 1280 × 756 | 11.52 s | 2,262,393 |

## 画面范围 · What the captures show

录屏从拖动 `acme-web` 开始，接着在 UAT 保险箱批准一次站点请求、查看授权记录，最后按 `Ctrl+K` 打开命令面板。指针和点击环跟随真实界面事件。整段连续采集，结尾停留约 2.2 秒。宿主与托盘的**静态图**将两个独立窗口的截图放在一起，方便对照。

The recording follows one continuous interaction. It moves `acme-web` across the board, approves a site request in the UAT vault, opens the grant history and finishes with `Ctrl+K`. The pointer and click rings follow input events. The command palette stays visible for about 2.2 seconds. The **static** host illustration places separate captures of the host page and tray popup together.

采集只覆盖应用内容，视频为透明区域添加了浅色底。Windows 11 的 DWM Mica、原生圆角与实际拖窗流畅度需在 Windows 11 上单独验证。

Only the application content was captured. The recording uses a light background behind transparent areas. Windows 11 DWM Mica, native corners and window movement require a separate check on Windows 11.

## 编码 · Encoding

GIF 循环播放，共 288 帧。FFmpeg 两遍转码使用 `palettegen=stats_mode=diff` 和 `paletteuse=dither=bayer:bayer_scale=3`。本地 MP4 源文件和采集脚本均排除在 Git 之外。

The looping GIF contains 288 frames at 25 fps. The local MP4 source uses H.264, `yuv420p` and `+faststart` at 1280 × 756, 30 fps, 11.50 s and 509,823 bytes. The recording scripts and MP4 are excluded from Git.
