<div align="center">

<img src="../../assets/logo-mark.svg" width="120" alt="SteamEdge">

# SteamEdge

**不必开启 Steam 客户端，也能收集集换式卡牌、累积游玩时数并管理成就。**

[![授权：AGPL v3](https://img.shields.io/badge/%E6%8E%88%E6%9D%83-AGPL_v3-A78BFA?style=for-the-badge&logo=gnu&logoColor=white)](../../LICENSE)
[![版本](https://img.shields.io/github/v/release/Miabeyefendi/SteamEdge?style=for-the-badge&color=F59E0B&label=%E7%89%88%E6%9C%AC)](https://github.com/Miabeyefendi/SteamEdge/releases/latest)
[![平台](https://img.shields.io/badge/Windows-1E293B?style=for-the-badge&logo=windows&logoColor=white)](#-安装)
[![状态](https://img.shields.io/badge/%E7%8A%B6%E6%80%81-%E7%BB%B4%E6%8A%A4%E4%B8%AD-22C55E?style=for-the-badge)](#)
[![作者](https://img.shields.io/badge/%E4%BD%9C%E8%80%85-Miabeyefendi-0EA5E9?style=for-the-badge&logo=github&logoColor=white)](https://github.com/Miabeyefendi)

[English](../../README.md) · [Türkçe](./README_TR.md) · [Deutsch](./README_DE.md) · [Español](./README_ES.md) · **简体中文** · [Русский](./README_RU.md)

[安装](#-安装) · [功能](./FEATURES_ZH.md) · [使用](#-快速开始) · [教程](./TUTORIAL_ZH.md) · [更新记录](../../CHANGELOG.md)

<a href="https://github.com/Miabeyefendi/SteamEdge/releases/latest">
  <img src="../../assets/btn-download.svg" height="52" alt="下载最新版本">
</a>
<a href="./TUTORIAL_ZH.md">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../../assets/btn-tutorial-dark.svg">
    <img src="../../assets/btn-tutorial.svg" height="52" alt="阅读教程">
  </picture>
</a>

<img src="../../design/screenshots/zh/Overview.webp" width="92%" alt="SteamEdge 在不使用 Steam 客户端的情况下收集卡牌、提升时数并管理成就">

</div>

---

<div align="center">

<img src="../../assets/security-banner.svg" width="100%" alt="安全：请先阅读">

</div>

## 🔐 安全与你的 Steam 登录

> [!WARNING]
> **SteamEdge 可以代你操作 Steam 账号：挂卡、挂时长、解锁成就、在市场上架物品。下面如实说明它如何处理你的登录、把登录信息存在哪里、会向网络发送什么，方便你判断自己是否放心使用。**

**简而言之：**密码从不写入磁盘，应用只与 Steam、其图片服务器和 GitHub 的公开版本列表通信，没有遥测、没有分析，也没有我的服务器。它保存什么、存在哪里，以及如何自行验证，见[隐私与安全](./PRIVACY_ZH.md)。

---

## ✨ 功能重点

- **卡牌掉落** - 让游戏显示为“游玩中”以掉落集换式卡牌。
- **时数提升** - 同时最多开启 32 款游戏，并可选择时数同步，把选定的游戏拉到相同的总时数。
- **成就管理** - 直接从 Steam 协议读取真实的锁定与解锁状态，然后批量解锁或重新锁定。
- **拟真模式** - 将一款游戏的成就由最常见到最稀有依次解锁，分散在真实玩家所需的时间里，让个人资料看起来像真的玩过。队列中的游戏可以同时运行，每次五款。
- **库存与市集** - 真实成交记录、挂单簿、批量平均价与出售，全部以你的钱包货币显示。
- **产品序号** - 粘贴一串序号，它们会在后台逐个兑换。
- **多账号** - 多个账号同时连接，各自在后台运行，切换时不会丢失进度。
- **任何屏幕** - 横屏、竖屏或手机大小的副屏：选择窗口形状，页面会自动重新排列。
- **不需要 Steam 客户端** - 直接使用 Steam 自己的网络协议。
- **安装版或免安装版** - 用 Setup 安装，或解压缩后直接运行。两种方式下数据都放在可执行文件旁边，“立即更新”会带来下一个版本。

**[查看全部功能 →](./FEATURES_ZH.md)**

---

## 📸 截图

<div align="center">

| | |
|:-:|:-:|
| <img src="../../design/screenshots/zh/CardFarming.webp" alt="卡牌掉落"><br><sub>卡牌掉落</sub> | <img src="../../design/screenshots/zh/HourBoostr.webp" alt="时数提升"><br><sub>时数提升</sub> |
| <img src="../../design/screenshots/zh/Achievements.webp" alt="成就"><br><sub>成就</sub> | <img src="../../design/screenshots/zh/RealisticMode.webp" alt="拟真模式"><br><sub>拟真模式</sub> |
| <img src="../../design/screenshots/zh/RealisticModeAdvanced.webp" alt="拟真模式，高级"><br><sub>拟真模式，高级</sub> | <img src="../../design/screenshots/zh/Market.webp" alt="库存与市集"><br><sub>库存与市集</sub> |
| <img src="../../design/screenshots/zh/Market2.webp" alt="市场，订单簿"><br><sub>市场，订单簿</sub> | <img src="../../design/screenshots/zh/Chat.webp" alt="Steam 聊天"><br><sub>Steam 聊天</sub> |
| <img src="../../design/screenshots/zh/SettingsGeneral.webp" alt="设置"><br><sub>设置</sub> |  |

</div>

---

## 📦 安装

### 系统需求

| | |
|---|---|
| 操作系统 | Windows 10 以上，64 位 |
| Steam 账号 | 已设置 Steam 两步验证，手机或电子邮件皆可 |
| 磁盘空间 | 解压缩或安装后约 300 MB |
| Steam 客户端 | 不需要，也不会使用 |

> [!WARNING]
> **4.4.0 之前的版本已停止支持。** 它们不再维护，也不会再修复。自 1.9.4 起，设置了自定义 Steam 个人资料地址的账号读取不到卡牌列表（Steam 现在会重定向这些账号的页面），因此挂卡无法更新队列。请升级到 4.4.0 或更高版本：在应用中点击**立即更新**，或从[发行页面](https://github.com/Miabeyefendi/SteamEdge/releases/latest)下载。

### 安装

两种方式，同一个程序：

**安装版。** 从[发行页面](https://github.com/Miabeyefendi/SteamEdge/releases/latest)下载 `SteamEdge-Electron-Setup-v<版本>.exe`。Setup 会显示许可协议，询问安装位置（默认为 Program Files，任何文件夹都可以）以及 SteamEdge 使用的语言。你的设置和账号与免安装版一样，保存在可执行文件旁边的 `settings` 和 `cache` 文件夹中，复制这两个文件夹即可在两种版本之间迁移。更新不会动它们。

**免安装版。** 下载 `SteamEdge-Electron-v<版本>-win-x64.rar`（或 `.zip`），解压缩到任意位置，运行 `SteamEdge.exe`。不会安装任何东西，也不会在该文件夹之外写入任何东西。

更新时，在更新窗口中点击“立即更新”：程序会从本项目的 GitHub 发布页下载新版本，校验其 SHA-256 后安装（安装版会运行新的 Setup，免安装版则就地替换文件；设置会保留）。早于 3.0.0 的副本无法自行更新：请把新版本解压到一个全新的空文件夹，再把旧文件夹中的 `settings/` 复制进去。

5.0.0 的修复发布在同一个版本中，不使用新的版本号，因此“立即更新”不会提示它们：获取方法见[常见问题](./FAQ_ZH.md)。

每个文件的 SHA-256 写在[英文 README](../../README.md#install) 和版本说明中。可在 PowerShell 中用 `Get-FileHash .\<文件名>` 校验。

### SteamEdge Rust

同一应用的第二个构建，用 Rust 编写，界面由 GPUI 绘制。页面、设置和功能都相同；只有一个 exe，不需要浏览器组件。上面的 Electron 构建仍是主程序。

| | Electron 5.0.0 | Rust 3.0.0 |
|---|---|---|
| 下载 | 132 MB zip | 10.8 MB zip，9.7 MB Setup |
| 磁盘占用 | 约 300 MB | 23.9 MB |
| 启动后内存（私有） | 约 143 MB | 约 96 MB |

在同一台电脑、相同设置下测量，两者都在托盘中启动。需要 64 位 Windows 10（1903 或更新）或 11，以及支持 DirectX 11 的显卡。

**安装版。** `SteamEdge-Rust-Setup-v3.0.0.exe` ([rust-3.0.0](https://github.com/Miabeyefendi/SteamEdge/releases/tag/rust-3.0.0))。安装到单独的文件夹（`SteamEdge Rust`），两者都有时与 Electron 构建并存。

**便携版。** 解压 `SteamEdge-Rust-v3.0.0-win-x64.zip` 并运行 `SteamEdge.exe`。

**从 Electron 构建迁移。** 把它的 `settings` 文件夹和 `cache\chromium\Local State` 文件复制到 Rust `SteamEdge.exe` 旁边的相同位置。账号会保持登录打开。

Rust 版本的源代码在 `main` 分支，Electron 版本的源代码在 [`electron`](https://github.com/Miabeyefendi/SteamEdge/tree/electron) 分支。

从 `rust/` 用 `cargo build --release -p steamedge` 构建，由 `node rust/package.js` 打包（Setup：Inno Setup，`rust/setup.iss`）。

`SteamEdge-Rust-Setup-v3.0.0.exe` 的 SHA-256：
`8444aad4b1f8221dd770cfa5f6d25fe2d82a435764a74bcd097360da9d217f4c`

`SteamEdge-Rust-v3.0.0-win-x64.zip` 的 SHA-256：
`e8c6c47bf52b250fc2976cc576db66c3a77058580bc707d9f2b98bdeb0f931e5`

---

## 🚀 快速开始

首次启动会出现登录画面。用 Steam 手机应用程序扫描 QR 码，或切换到密码标签页输入账号密码与 Steam 两步验证码。除了可执行文件旁 `settings/` 内的一组会话令牌之外，不会保存任何东西。

登录之后，“总览”会显示正在运行的工作与可用的功能。打开**卡牌掉落**，刷新列表，选择模式并按下开始。其余的可以等你读完[教程](./TUTORIAL_ZH.md)再说。

---

## 📖 文档

- [**功能**](./FEATURES_ZH.md) - 应用程序的全部功能
- [**教程**](./TUTORIAL_ZH.md) - 每项功能与每个设置的完整说明
- [**设置**](./SETTINGS_ZH.md) - 设置存放位置与值得了解的键
- [**隐私与安全**](./PRIVACY_ZH.md) - 它如何处理你的登录、网络上会发送什么
- [**常见问题**](./FAQ_ZH.md) - 封号、价格、无法解锁的成就、更新
- [**开发计画**](./ROADMAP_ZH.md) - 已完成与接下来的事项
- [**更新日志**](../../CHANGELOG.md) - 各版本的变更
- [**开发者**](./DEVELOPERS_ZH.md) - 代码结构、测试、习惯
- [**参与贡献**](./CONTRIBUTING_ZH.md) - 如何提交变更
- [**安全通报**](./SECURITY_ZH.md) - 如何私下通报漏洞

---

## 🤝 参与贡献

欢迎贡献。请先阅读 [CONTRIBUTING.md](./CONTRIBUTING_ZH.md) 与
[CODE_OF_CONDUCT.md](./CODE_OF_CONDUCT_ZH.md)。提交贡献即表示你同意以 AGPL-3.0
授权你的作品。

<div align="center">
<a href="https://github.com/Miabeyefendi/SteamEdge/issues/new?template=bug_report.yml">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../../assets/btn-report-bug-dark.svg">
    <img src="../../assets/btn-report-bug.svg" height="52" alt="报告问题">
  </picture>
</a>
<a href="https://github.com/Miabeyefendi/SteamEdge/stargazers">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="../../assets/btn-star-dark.svg">
    <img src="../../assets/btn-star.svg" height="52" alt="为这个仓库加星">
  </picture>
</a>
</div>

---

## 📜 授权

本项目采用 **GNU Affero 通用公共授权条款第 3 版（AGPL-3.0）**，并搭配
[NOTICE](../../NOTICE) 文件中的补充条款。摘要如下：

- 你可以免费使用、研究、修改、再散布本软件，甚至用它获利，**前提是**你必须
  依 AGPL-3.0 持续提供完整原始码，包含任何托管、SaaS 或网络场景的使用
  （AGPL 第 13 条），并保留下方的作者标示。
- 若要将本作品用于闭源或专有产品，或作为封闭的 SaaS 营运，你需要**另行取得
  书面商业授权**，该授权可能包含权利金或收入分成。详见 [NOTICE](../../NOTICE)
  第 8 节，并与我联系。

### 作者标示（必要）

依 AGPL-3.0 第 7(b) 条，下列标示必须在本项目的任何副本、分支或部署中，
以可见且未经修改的形式保留：

> **Miabeyefendi (Mustafa Ihsan Albayrak)** - https://github.com/Miabeyefendi

### 免责声明

本软件以“现状”提供，不附任何形式的保证。你完全自行承担运行风险，并须自行
负责一切使用行为，包括遵守本软件所互动之任何第三方平台的服务条款。Valve 与
Steam 与作者并无隶属关系，亦未为本项目背书；其名称与商标属于各自所有人。
在适用法律允许的最大范围内，作者对账号封锁、数据丢失或任何其他损害概不负责。
完整条款请见 [LICENSE](../../LICENSE) 与 [NOTICE](../../NOTICE) 文件。

---

## 📬 联系方式

- GitHub：[@miabeyefendi](https://github.com/Miabeyefendi)
- 商业授权或收入分成事宜，请通过我的 GitHub 个人文件与我联系。
