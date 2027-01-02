<div align="center">
  <img src="docs/assets/logo.png" width="112" alt="HMH Desk 磨砂玻璃交织结 Logo" />
  <h1>HMH Desk</h1>
  <p><strong>一块看板管好多个项目，Agent 申请验收权限，由你批准。</strong></p>
  <p>面向 Codex、Claude Code 和 Antigravity 的多项目治理与 UAT 凭据审批桌面端，<br />支持 Windows 11 原生 Mica 毛玻璃，与 hello-my-harness 共享引擎和数据目录。</p>
  <p>
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="MIT License" /></a>
    <a href="https://github.com/Saktawdi/hmh-desk/releases/latest"><img src="https://img.shields.io/github/v/release/Saktawdi/hmh-desk?label=Latest%20Release" alt="Latest Release" /></a>
    <img src="https://img.shields.io/badge/Tauri_2-Rust-orange" alt="Tauri 2 + Rust" />
    <img src="https://img.shields.io/badge/Windows-11-0078D4" alt="Windows 11" />
  </p>
  <p><strong>简体中文</strong> · <a href="README.en.md">English</a></p>
  <img src="docs/screenshots/hero-demo.gif" width="100%" alt="连续真实交互：拖动项目、批准一次站点授权、查看授权记录并打开命令面板" />
  <p><a href="https://github.com/Saktawdi/hmh-desk/releases/latest"><strong>下载安装包 →</strong></a> · <a href="#安装与上手">安装与上手</a> · <a href="https://github.com/Saktawdi/hello-my-harness">CLI 与母库</a></p>
</div>

## 安装与上手

从 [GitHub Releases](https://github.com/Saktawdi/hmh-desk/releases/latest) 下载适合你系统的安装包。

| 平台 | 安装包 | 大小（约） | 安装方式 |
| --- | --- | --- | --- |
| Windows x64 | `*-setup.exe` | 4.2 MB | 双击安装包，按提示完成安装。 |
| macOS（Apple Silicon） | `.dmg` | 7.7 MB | 打开磁盘映像，将 HMH Desk 拖到「应用程序」文件夹。 |
| Linux x64 | `.deb`（首选） | 6.9 MB | 在 Debian、Ubuntu 等发行版上用软件包管理器安装。 |
| Linux x64 | `.AppImage`（备选） | 78.6 MB | 在文件属性中允许作为程序执行，然后双击运行。 |

> 首次打开时，若 **macOS** 因应用未经公证而阻止启动，请先确认下载来源可信。然后在 **「系统设置」→「隐私与安全性」** 中点击 **「仍要打开」**，或在终端运行 `xattr -cr "/Applications/HMH Desk.app"` 后重试。

所有平台的更新包均附带 `.sig` 签名，并共用一份 `latest.json` 更新清单。macOS 的签名对应 `.app.tar.gz` 更新包。

1. 安装后打开 HMH Desk。
2. **已有 CLI 用户零迁移。** HMH Desk 与 `hmh` CLI 共享 `~/.hello-my-harness/`，自动沿用项目登记、配置和本地保险箱。全新安装时，先按引导添加母库源，再在「项目雷达」点「接入项目」。
3. 在看板上选 **「按工作流」**，拖动卡片更新进度。需要验收时，打开「UAT 保险箱」核对 Agent 提案，录入凭据或批准本次站点请求。

**纯 CLI 100% 独立可用。** 全部 CLI 工作流都可单独运行，桌面端通过 `hmh-core` 提供图形界面。[安装 CLI](https://github.com/Saktawdi/hello-my-harness#快速开始)

> 图中项目和授权均为隔离演示数据。画面采自 Windows 10 22H2 上运行的应用 WebView，不含系统 DWM 合成层。[查看采集说明](docs/screenshots/README.md)

## 多项目治理雷达

在「待处理 / 进行中 / 待验收 / 已完成」四列之间拖动项目，或用键盘选择状态。进度只保存在桌面偏好中，不会修改项目文件或成熟度。也可按治理健康态、接入模式查看项目。

- 卡片显示**指令用量与 32 KiB 上限**，颜色提示用量增长，角标列出未归档旅程和 UAT 待办。
- 先预览模板差异，核对本地改动，再一键升级。
- 开源前运行防泄露预检，一键复制 Agent 排查提示词，逐项复核候选风险。

![浅色项目看板：四列工作流、32 KiB 体积条和未归档角标](docs/screenshots/projects-light.png)

<details>
<summary>查看同一看板的深色模式</summary>

![深色项目看板](docs/screenshots/projects-dark.png)

</details>

## UAT 凭据保险箱与单次审批

**Agent 说明要访问哪个站点、需要哪种凭据，你只在本机填入秘密。** 先核对目标 Origin 和凭据类型。收到站点授权请求后，再决定是否批准本次验收。

- UAT 凭据在本地加密，主密钥由 **OS 钥匙串**保管。桌面录入的明文不会回传到聊天上下文。
- 站点授权绑定旅程、目标 Origin 与 CDP 会话，批准后 **1 小时自动过期**。
- 授权记录展示剩余时间与历史，随时一键吊销。批准的范围应以界面所列站点和旅程为准。

![UAT 保险箱与授权记录：Origin、类型、倒计时和吊销操作](docs/screenshots/uat-vault.png)

## 多宿主统一同步

在「全局宿主」页分别检查 Codex、Claude Code 和 Antigravity 的规则与技能，选择软链接或复制。也可以右键托盘图标，点「同步全局宿主」一次同步三者。发现冲突时会保留原文件，可在「备份时光机」中查看并恢复备份。

![多宿主同步页与原生紧凑托盘浮窗](docs/screenshots/hosts-and-tray.png)

## 原生轻量与安全边界

Rust + Tauri 2 使用系统 WebView，支持中英双语与浅深主题。Windows 11 启用系统透明效果时，主窗使用原生 Mica、圆角和单标题栏。单击托盘图标即可查看同步状态和待办。

- 应用界面通过受限 IPC 调用本地核心，**不监听本地 HTTP 端口**。
- 只能打开已登记项目验收目录中的受支持文件。进行中的 UAT 文本报告先脱敏并校验，再交给系统默认应用。
- 凭据录入、授权决策、项目操作按窗口划分权限。桌面端在你确认更新后下载安装包，使用内置公钥验签，通过后才安装。

## 与 hello-my-harness 一起工作

| 工具 | 适合做什么 |
| --- | --- |
| [hello-my-harness](https://github.com/Saktawdi/hello-my-harness) | 独立 Rust CLI、Agent 与脚本调用、共享核心引擎、规则和模板 |
| HMH Desk | 项目看板、差异预览、宿主同步、人工凭据录入与授权审批 |

两者共享 `~/.hello-my-harness/` 和核心契约，桌面端不要求 CLI 进程常驻。卸载桌面端保留 CLI 数据；宿主改动可从对应备份恢复。

## 从源码运行

需要 Node.js、Rust 1.89+ 和 [Tauri 2 平台依赖](https://v2.tauri.app/start/prerequisites/)。在仓库根目录执行：

```sh
npm ci
npm run dev
```

本项目构建静态前端资源后启动桌面，不启用本地开发服务器。检查与构建命令见 [AGENTS.md](AGENTS.md)，分层和安全边界见 [ARCHITECTURE.md](ARCHITECTURE.md)。

当前版本 **v0.1.4 · MVP**。产品素材采集说明见 [screenshots](docs/screenshots/README.md)，版本变更见 [CHANGELOG.md](CHANGELOG.md)。

[MIT License](LICENSE) · Copyright © Saktawdi
