<div align="center">
  <img src="docs/assets/logo.png" width="112" alt="HMH Desk frosted glass interwoven knot logo" />
  <h1>HMH Desk</h1>
  <p><strong>Track every project on one board. Decide when an agent can access a test site.</strong></p>
  <p>Manage projects and approve UAT credentials for Codex, Claude Code and Antigravity<br />in a native Windows 11 Mica app that shares its engine and data directory with hello-my-harness.</p>
  <p>
    <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="MIT License" /></a>
    <a href="https://github.com/Saktawdi/hmh-desk/releases/latest"><img src="https://img.shields.io/github/v/release/Saktawdi/hmh-desk?label=Latest%20Release" alt="Latest Release" /></a>
    <img src="https://img.shields.io/badge/Tauri_2-Rust-orange" alt="Tauri 2 + Rust" />
    <img src="https://img.shields.io/badge/Windows-11-0078D4" alt="Windows 11" />
  </p>
  <p><a href="README.md">简体中文</a> · <strong>English</strong></p>
  <img src="docs/screenshots/hero-demo.gif" width="100%" alt="Continuous live interaction: move a project, approve a site grant, inspect grant records and open the command palette" />
  <p><a href="https://github.com/Saktawdi/hmh-desk/releases/latest"><strong>Download for Windows →</strong></a> · <a href="#install-and-get-started">Get started</a> · <a href="https://github.com/Saktawdi/hello-my-harness">CLI and ecosystem</a></p>
</div>

## Install and get started

Download the package for your system from [GitHub Releases](https://github.com/Saktawdi/hmh-desk/releases/latest).

| Platform | Package | Approx. size | How to install |
| --- | --- | --- | --- |
| Windows x64 | `*-setup.exe` | 4.2 MB | Double-click the installer and follow the prompts. |
| macOS (Apple Silicon) | `.dmg` | 7.7 MB | Open the disk image and drag HMH Desk to the Applications folder. |
| Linux x64 | `.deb` (recommended) | 6.9 MB | On Debian, Ubuntu and related distributions, install it with your package manager. |
| Linux x64 | `.AppImage` (alternative) | 78.6 MB | Mark the file as executable in its properties, then double-click it to run. |

> If **macOS** blocks the app on first launch because it hasn’t been notarized, make sure you trust the download source. Then go to **System Settings → Privacy & Security** and click **Open Anyway**, or run `xattr -cr "/Applications/HMH Desk.app"` in Terminal and try again.

All update packages include a `.sig` signature and share one `latest.json` update manifest. On macOS, the signature covers the `.app.tar.gz` update package.

1. Open HMH Desk after installation.
2. **Existing CLI users don’t need to migrate any data.** HMH Desk shares `~/.hello-my-harness/` with the `hmh` CLI and automatically uses your existing projects, settings and local vault. On a fresh installation, follow the prompt to add a source, then add a project from the board.
3. Choose **By workflow** and drag a card to update its status. For user acceptance testing (UAT), open the vault to review the agent’s request, enter a credential or approve a site grant.

**The CLI runs 100% independently.** Every CLI workflow is available without the desktop. HMH Desk adds a graphical interface to `hmh-core`. [Install the CLI](https://github.com/Saktawdi/hello-my-harness/blob/main/README.en.md)

> All projects and approvals shown are fictional. The captures show the running app WebView on Windows 10 22H2 and exclude the DWM composition layer. [Capture notes](docs/screenshots/README.md)

## See which projects need attention

Drag cards across **To do / In progress / In review / Done**, or choose a status with the keyboard. Progress is saved in desktop preferences only. Project files and maturity levels stay intact. You can also group projects by health or governance mode.

- See instruction usage against the **32 KiB limit**, with color warnings and badges for unarchived journeys and pending UAT tasks.
- Compare template changes with local edits, then apply the upgrade in one click.
- Run a leak check before publishing. Copy a ready-to-use prompt to have your agent investigate flagged files.

![Light project board with four workflow columns, 32 KiB usage bars and unarchived badges](docs/screenshots/projects-light.png)

<details>
<summary>View the same board in dark mode</summary>

![Dark project board](docs/screenshots/projects-dark.png)

</details>

## A UAT vault with explicit approval

**The agent specifies the site and credential type. You enter the secret locally.** Check the target origin and requested type, then decide whether to approve the site request for this test.

- Credentials are encrypted locally, with the master key protected by the **OS keychain**. Plaintext entered in the desktop is not sent back into chat context.
- Each grant is limited to a test journey, site origin and browser debugging session (CDP). It **expires automatically after one hour**.
- Grant records show a live countdown and history, with one-click revocation. The listed site and journey define the scope you approve.

![UAT vault and grant records with Origin, type, countdown and revocation](docs/screenshots/uat-vault.png)

## Keep every host in sync

Review rules and skills for Codex, Claude Code and Antigravity on one page. Use symbolic links or copies for each host, or right-click the tray icon and choose **Sync global hosts** to sync all three at once. Conflicts preserve the original files. Open **Backups** to inspect and restore an earlier version.

![Multi-host sync page with the compact native tray popup](docs/screenshots/hosts-and-tray.png)

## A lightweight native desktop

Built with Rust and Tauri 2, HMH Desk uses the system WebView and supports English, Chinese, light and dark themes. The Windows 11 main window has a single title bar, native corners and Mica when transparency effects are enabled. Click the tray icon to check host status and pending work.

- **No local HTTP listening port.** The interface reaches the local engine through scoped IPC.
- The app opens supported reports only within registered projects’ UAT directories. It redacts and validates active text reports before opening them in the system default application.
- Credential entry, approval decisions and project operations have separate window permissions. When you accept an update, HMH Desk downloads it and verifies its signature with the built-in public key before installing it.

## Part of hello-my-harness

| Tool | Best for |
| --- | --- |
| [hello-my-harness](https://github.com/Saktawdi/hello-my-harness) | Standalone Rust CLI, Agents and scripts, shared engine, rules and templates |
| HMH Desk | Project boards, change previews, host sync, human credential entry and approval |

Both share `~/.hello-my-harness/` and the core contracts. The desktop does not need a background CLI process. Uninstalling it preserves CLI data; host changes can be restored from their backups.

## Run from source

Install Node.js, Rust 1.89+ and the [Tauri 2 platform prerequisites](https://v2.tauri.app/start/prerequisites/), then run from the repository root:

```sh
npm ci
npm run dev
```

The app builds static frontend assets before starting; it does not start a local development server. See [AGENTS.md](AGENTS.md) for checks and builds, and [ARCHITECTURE.md](ARCHITECTURE.md) for the architecture and security boundaries.

Current version: **v0.1.4 · MVP**. See [capture notes](docs/screenshots/README.md) and the [changelog](CHANGELOG.md).

[MIT License](LICENSE) · Copyright © Saktawdi
