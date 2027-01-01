# HMH Desk 架构

目标是从桌面安全地操作 CLI 已管理的项目，复用同一数据与密钥契约。单进程、两个 WebView、零 HTTP 监听。版本源为 `package.json`，独立于母库版本。

## 系统分层与依赖方向

| 层 | 责任和唯一入口 | 禁止 |
|---|---|---|
| `src/pages`、`src/components` | 视图 → `src/lib/ipc.ts` 和更新适配器，语言包插值 `code,params` | 文件、Shell、远程页面、持久化秘密 |
| `src-tauri/src/commands.rs` | AppManifest 清单 → 按窗口控权 → 参数与项目归属 → 阻塞线程 → `Engine` | 传入任意命令、读写整份配置、回传密钥 |
| `access.rs`、`mcp.rs` | 原生目录选择按用途授权，限制报告子树、格式、大小与链接。MCP 仅返回状态和修订摘要 | 越权路径、无备份覆盖、信任过期预览 |
| `hmh-core` Git `v0.1.4` | `Engine::new(home)` 管理 CLI 共享契约，数据位于 `~/.hello-my-harness/`，桌面偏好用 `hmh_desk` 扩展 | 复制母库、另建注册表或绕过核心事务 |

## 数据与平台边界

- 声明式窗口可能早于 Tauri 的 `setup` 发起 IPC。`Builder` 先注册 `DesktopCore`，阻塞任务经 `engine()` 共享一次初始化。启动菜单先用系统语言，后台读取配置后再更新原生控件。项目状态至多两项并行，保持注册表顺序。
- 主窗按原配置隐藏创建，材质和首屏内容均就绪后只自动显示一次。配置读取超过 2.5 秒时显示错误。若 3 秒内仍未成功显示，独立的原生对话框提供重载或退出。手动隐藏后不再触发启动兜底。
- Windows 非透明主窗保留原生窗口帧，禁用 Tao 阴影留边。最大化以显示器工作区为准。Windows 11 由 DWM 提供圆角、阴影与主题细边框；Windows 10 仅在还原时使用圆角区域。弹窗使用自身遮罩，不切换整窗材质。托盘不启用原生阴影或 Windows 整窗材质，以 CSS 圆角卡片和四周 8 像素透明边距绘制阴影；原生自适应尺寸在卡片测量值外增加 16 像素。
- 本地 UAT 忽略规则写入结束即释放文件锁，再调用 `uat_status` 复验。若需改写另一处规则，重新取锁并复核登记、模式和跟踪情况。
- 项目注册表由核心独占写入。`project_edit` 比对修订摘要后，向 `Engine::project_update` 提交预期项目快照、模式、成熟度和版本来源。`project_store.rs` 保留摘要计算和本地 UAT 忽略规则修复，修复只写相应的忽略文件。
- 核心没有仅取消登记的接口。桌面隐藏通过 `Engine::update_config` 写 `hmh_desk.hidden_projects`，不更改项目文件或 CLI 登记。重新选择同一路径并核对快照可恢复显示。隐藏不影响核心按注册表收集飞轮经验。纯 Guest 书签只保存在偏好中。已登记的 Guest 项目须先切回管理模式才能操作 UAT 或卸载。
- 主程序 `deny(unsafe_code)`。仅 Windows 编译的 `native/windows.rs` 封装 DWM 属性与双击时间查询，文件内逐处说明 FFI 安全条件。静态门禁只允许该文件使用 `unsafe`。

## 公共入口和业务域

- 项目看板保留健康态和接入模式视图，另提供四列工作流。拖拽与键盘可操作的状态选择共用 `update_config`，只写 `hmh_desk.workflow` 桌面偏好。后端限定状态枚举并复核项目登记或 Guest 书签，按项目合并保存，不改 CLI 注册表、成熟度或项目文件。Windows 主窗关闭原生文件拖放拦截以启用 HTML5 卡片拖拽；没有文件拖入入口。
- `commands.in` 同时生成 ACL 和调用注册表。主窗的只读、常规写入、凭据操作分开授权。主窗和托盘共用批准、拒绝两项权限，吊销生效授权与手动补录只在主窗可用。项目接入时复验探测结果，升级前复验差异，覆盖与卸载须确认。预检候选行不作精确定位。
- UAT 和 PAT 用不受控输入框，调用时清空，Rust `Zeroizing` 移交核心。`uat_status` 的状态与受限读取的请求 schema 对照，展示类型与规范化来源。缺失和不一致时显示 Agent 提议值，仅在已就绪且明确指定来源时显示为绑定来源。提交前核对请求，修改元数据经 `uat_key_update` 保留原凭据值。
- 站点授权卡片展示旅程、目标 Origin、CDP 和一小时期限。单击批准即为唯一确认，核心复验完整待批快照。拒绝与吊销按请求 ID 和当前状态区分。授权记录展示倒计时、审计历史，底部折叠手动补录。
- 档案按 `active/<journey>` 和 `archive/<bucket>` 分桶。归档展示整个活动旅程清单，确认前复核路径、大小与修改时间摘要，核心检查敏感内容，成功后关闭相关授权和待批请求。`open_uat_file` 只打开已注册项目验收目录内的文本报告或受支持图片。活动文本在 Rust 内经核心脱敏并校验后打开，正文和校验凭证不跨 IPC。`reveal_uat_path` 只定位同一受限子树，其他文件仅能定位。前端没有通用 Shell 或 opener 权限。
- 经验飞轮通过 `flywheel_preview` 只读预览脱敏候选。导出或应用仅提交本次选中的候选 ID，直接应用另由核心校验预览摘要。公开源和内部缓存只允许导出，独立本地可写源可直接应用，私有远端须选取匹配的独立检出目录。
- `watcher.rs` 非递归监听注册表、配置、请求 schema、保险箱、授权和验收目录，按 200 ms 尾沿合并变化。启动时同步托盘状态，之后仅对新增待办发送通知。红点包括缺失、损坏、元数据不匹配的 Key 和待审批请求。全局快捷键先试注册，失败保留旧键。
- 根目录 `app-icon.png` 是正式母图。用 `npx tauri icon app-icon.png` 生成 `src-tauri/icons/` 下的桌面资源。前端 `ProductIcon` 复用 128 像素 PNG，`native/tray.rs` 从 64 像素 PNG 的透明通道生成单色轮廓。`native::badge` 只更新红点，主题变化只更新底色对应的图标颜色，两者在主线程合并。
- Windows 每两秒读取任务栏的系统颜色偏好，允许应用窗口与任务栏采用不同主题。macOS 常态使用系统模板，显示红点时切换到保留颜色的图标。Linux 监听 GTK 主题，面板独立配色可能与 GTK 不同，支持 AppIndicator 菜单入口。
- 托盘左键按系统双击间隔延后判定，双击取消单击并恢复主窗口，右键仅显示原生菜单。托盘 WebView 可订阅事件、读摘要、导航、调整浮窗高度和处理待审批请求。全局同步由原生菜单调用核心公开接口，冲突保留原文件并引导回宿主页。
- `audit.rs` 在阻塞任务内分配请求和链路 ID。变更写 business，异常和超过 1 秒的交互写 system，限定 128 条内存记录，正常读静默。仅记操作、耗时、结果码与时间，不含参数、路径和 URL。例 `business / project_init / OK`。设置 `HMH_DESK_STARTUP_TRACE=1` 可向标准错误输出脱敏的启动阶段、UTC 时间、单调耗时和结果码。诊断队列有界，默认关闭。

## 三层更新与回退

1. 桌面端固定 HTTPS 清单，配置公钥后延时检查，用户点击才下载。插件验签后安装、重启。各平台本地构建关闭签名产物，CI 用 `release.conf.json` 启用。密钥不进工作树。
2. `cli.rs` 只探测受信 bin 中的 `hmh --version`。固定仓库、平台和版本，互斥下载及校验 SHA256SUMS。Unix 同目录 0755 替换，Windows 先保留旧文件，换名失败回滚，下轮清理。校验摘要与发行文件同源，信任边界为上游发布账户。
3. 母库使用 `source_test` / `source_sync`，按选定源和引用操作，不改变桌面内嵌核心版本。升级固定核心时重新核对序列化字段、错误枚举、锁文件与回归测试。

## 机械门禁

从根目录 `npm ci`、`npm run build` 后执行 `npm run typecheck`、`npm run i18n`、`npm run audit:desk`。在 `src-tauri` 执行 `cargo fmt --check`、`cargo clippy --all-targets -- -D warnings`、`cargo test`。根目录 `npx tauri build`。首次运行依赖系统 WebView、Git 和 OS 钥匙串。核对失败时保留上一安装版，不自动发布。

依据为 [母库公开契约](https://github.com/Saktawdi/hello-my-harness/tree/v0.1.4/crates/hmh-core/src)、[Tauri 2 权限](https://v2.tauri.app/security/capabilities/)、[Updater](https://v2.tauri.app/plugin/updater/) 与 [window-vibrancy](https://github.com/tauri-apps/window-vibrancy)。使用系统材质并保留 CSS 降级，不使用本地开发服务器。
