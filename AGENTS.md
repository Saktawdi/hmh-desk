# 项目协作约定

## 成熟度档位

当前档位 `MVP`（Prototype / MVP / Production）。`Git Commit Mode: confirm`，按实际分支约定填写 `git_commit_mode`。

## 版本单一事实来源（Version SSoT）

`package.json`。Monorepo 标明统一或独立发版，按单元填写。清单 `X.Y.Z`，Tag 和对外 `vX.Y.Z`。来源待核实时先不改号。

## 外部 PR 贡献者约束（可选）

遵守上游规范和 `CONTRIBUTING.md`。只改 PR 范围，不注入个人配置、修改忽略项或擅改版本，所有分支 `confirm`。公开内容先脱敏。

## 真实命令

| 任务 | 执行目录 | 已核实的命令或手工步骤 |
| --- | --- | --- |
| 开发 | 根目录 | `npm ci` 后 `npx tauri dev --no-dev-server`，使用静态资源 |
| 类型检查 | 根目录 | `npm run typecheck` |
| 静态检查 | src-tauri | `cargo fmt --check` 和 `cargo clippy --all-targets -- -D warnings` |
| 构建 | 根目录 | `npm run build` 后可检查 Rust。打包用 `npx tauri build` |
| 冒烟 | 根目录 | `npm run i18n`，`npm run audit:desk`，`cargo test --manifest-path src-tauri/Cargo.toml` |

从现有脚本、清单或 CI 核实命令。缺项标待核实。

## 全局架构红线

- **禁止跨层直连**。按允许的依赖方向经公开入口调用，禁止绕过契约访问内部实现。
- **禁止重复造轮子**。新增公共能力前核对现有标准入口，确认缺口后再提出扩展或新增。
- **分层日志**。分离 `business` 与 `system` 通道，统一入口切面、`request_id` / `trace_id` 透传与脱敏，探活与静态资源静默。 禁止逐条 URL 刷屏、散落调试输出和明文敏感信息。
- **存量隔离**。新改动通过既有公开契约或隔离适配层接入存量模块，禁止新增对内部细节的依赖或顺带扩大重构。

## 大改动前置体检

跨模块、改公开契约或核心依赖、迁移存量前，用 Serena 或 IDE 的符号索引追踪上游调用方、下游实现及依赖。对照注册与配置补查动态入口，标出未核实项。

先交付 **10 行以内的《改动前体检单》**，可附在 Plan 中。经用户确认后再写码。

1. `<目标与 Non-goals>`
2. `<目标符号、上游调用方与引用证据>`
3. `<下游依赖、契约与未核实项>`
4. `<复用入口、分层影响与存量隔离>`
5. `<涉及目录、验证与回退>`

## 按需查阅

涉及子目录时，沿项目根到目标目录主动读取适用的 `AGENTS.md`，同目录优先 `AGENTS.override.md`。

- 规格 → `未启用`
- 架构 → `ARCHITECTURE.md`
- 踩坑 → `LESSONS.md`
- 变更日志 → `CHANGELOG.md`

公开仓库只分享脱敏内容。个人踩坑、变更草稿和 `uat-report/` 保持本地忽略，核对未被 Git 跟踪。
