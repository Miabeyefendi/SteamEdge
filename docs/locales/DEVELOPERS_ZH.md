# 🛠️ SteamEdge 开发者指南

[English](../DEVELOPERS.md) · [Türkçe](./DEVELOPERS_TR.md) · [Deutsch](./DEVELOPERS_DE.md) · [Español](./DEVELOPERS_ES.md) · **简体中文** · [Русский](./DEVELOPERS_RU.md)

[← 返回 README](./README_ZH.md)

代码如何组织、如何运行和测试，以及本项目遵循的习惯。关于如何提交变更（许可证、Pull Request），请先阅读[参与贡献](./CONTRIBUTING_ZH.md)。

## 两个版本，两个分支

| 分支 | 内容 |
|---|---|
| `main` | `rust/` 中的 Rust 版本、文档和截图 |
| `electron` | Electron 版本（5.0.0）及其测试、构建脚本和本页的单独副本 |

Rust 代码的注释会提到 `src/main/js/hours.js` 之类的文件：它们在 `electron` 分支上，Rust 版本遵循它们的规则。本页其余内容针对 `main`。Electron 版本：

```bash
git clone -b electron https://github.com/Miabeyefendi/SteamEdge.git
cd SteamEdge
npm install
npm start
```

## 准备

需要 Windows 10（1903）或更高版本、带 `x86_64-pc-windows-gnu` 工具链的 Rust 1.100，以及 `PATH` 中的 MinGW-w64（`gcc` 和 `windres`）。Node.js 和 Inno Setup 只在打包时需要。

```bash
git clone https://github.com/Miabeyefendi/SteamEdge.git
cd SteamEdge/rust
cargo run -p steamedge
```

| 命令（在 `rust/` 中） | 作用 |
|---|---|
| `cargo test` | 运行全部测试，包括比较五份词典的测试 |
| `cargo clippy --all-targets` | 静态检查 |
| `cargo fmt --check` | 格式 |
| `cargo build --release -p steamedge` | 发布用的 exe |
| `node package.js` | 把该 exe 打包到 `releases/`：文件夹、zip 和 Setup |

创建 pull request 之前，前三项必须通过。

## 结构

```
rust/steam-core/         不含窗口的 Steam 部分：登录、连接、挂卡、成就、市场、更新检查
rust/ui/src/             窗口（GPUI），每个页面一个文件：card.rs、hours_page.rs、inventory_page.rs...
  kit.rs, theme.rs       页面的公用部件和两个主题
  shell.rs, frame.rs     标题栏、顶栏、侧边菜单
  engine/                页面背后运行的部分：账号、任务、计划、存储、备份
rust/ui/lang/            五份词典
rust/ui/*.json           默认设置和已改名的键的旧名称
rust/ui/assets/, fonts/  图标、徽标、Geist
rust/vendor/             带四处改动的 steam-vent，改动写在 rust/Cargo.toml 中
rust/changelog/          版本说明
rust/package.js          打包，Setup 另用 setup.iss 和 setup-art/
assets/, design/         README 的徽章和按钮、截图
```

- **Steam 是唯一的数据来源。** 取不到的数字显示为短横线，绝不估算。
- **数据放在可执行文件旁边**（`settings/`、`cache/`、`logs/`），文件和键与 Electron 版本相同。
- **任务在引擎中按账号运行。** 页面只负责启动、停止和显示，所以窗口隐藏时任务仍会继续。

## 习惯

- **代码使用英语：** 标识符、注释、日志消息、设置键和文件名。注释说明为什么，而不是做了什么。
- **界面文本是例外。** 源语言是土耳其语，土耳其语文本就是 `rust/ui/lang/` 下五个文件（`en`、`de`、`es`、`zh`、`ru`）中条目的键。新文本需要在五个文件中都有条目，否则 `cargo test` 不通过。不要用简短而通用的词作键（它会把别处的同一个词也翻译掉）。
- **重命名已保存的数据。** 如果重命名了写入 `settings/` 或 `cache/` 的键，请把旧名称加入 `rust/ui/key-migration.json`，让旧版本的文件继续可用。
- **没有理由就不加依赖。** 添加之前先询问。
- **机密绝不进入会被提交的文件。** 令牌、cookie、密钥都不行，也不要写入日志。
- 界面改动要在两个主题下、窄窗口和宽窗口中各看一遍。

## 发布

每个版本在 `rust/changelog/<版本>.md` 中有一份说明（即发布页正文），在 `rust/Cargo.toml` 中有版本号，还有构建、打包以及 README 中各文件的 SHA-256。Rust 版本的标签为 `rust-<版本>`，Electron 版本只用版本号。改动通过已通过 CodeQL 的 pull request 进入 `main`。
