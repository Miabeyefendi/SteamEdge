# 🛠️ SteamEdge 开发者指南

[English](../DEVELOPERS.md) · [Türkçe](./DEVELOPERS_TR.md) · [Deutsch](./DEVELOPERS_DE.md) · [Español](./DEVELOPERS_ES.md) · **简体中文** · [Русский](./DEVELOPERS_RU.md)

[← 返回 README](./README_ZH.md)

代码如何组织、如何运行和测试，以及本项目遵循的习惯。关于如何提交变更（许可证、Pull Request），请先阅读[参与贡献](./CONTRIBUTING_ZH.md)。

## 准备

需要 Node.js 20 或更高版本（本项目使用 Node 24 和 npm 11 开发），打包版本需要 Windows 10 或更高版本。

```bash
git clone https://github.com/Miabeyefendi/SteamEdge.git
cd SteamEdge
npm install
npm start
```

| 命令 | 作用 |
|---|---|
| `npm start` | 从源代码文件夹运行应用 |
| `npm test` | 运行全部测试：`tests/unit` 中的 Node 测试和 `tests/integration` 中的 Electron 测试（用 `npm test -- unit`、`npm test -- integration` 或文件名的一部分来减少范围） |
| `npm run verify` | 静态检查：缺失和重复的元素 id、未闭合的标签、没有对应方的 IPC 通道、长破折号、失效的设置键 |
| `npm run lang` | 检查五份界面词典（缺失的条目、占位符、带有 HTML 的键） |
| `npm run build` | 将 Windows x64 免安装版打包到 `releases/` |
| `npm run changelog` | 把 `build/changelog/<版本>.md` 中尚未收录的说明加入 `CHANGELOG.md` |

创建 Pull Request 之前，`npm run verify` 和 `npm run lang` 都必须通过。

## 结构

```
main.js                  主进程：窗口、Steam 连接、IPC 处理程序、任务
preload.js               桥梁：页面中的 window.imu.*，每个 IPC 通道一个函数
src/core/                不含页面的逻辑
  steamEngine.js         Steam 连接：登录、库存、市集、成就、聊天
  farmController.js      卡牌掉落的运行（模式、队列、位置）
  realisticPlan.js       拟真模式：目标、时长、解锁时间
  resumeJobs.js          应用结束时正在运行的内容，以及如何重新启动
  windowFit.js           页面如何适应窗口和界面缩放
  inventorySources.js    其他游戏的库存
  localProxy.js          让窗口能使用 SOCKS5 代理的小型本地代理
  keyMigration.js        旧的设置名、键名和文件名到新名称的转换
  logger.js              logs/ 下的日志：事件、Steam 连接历史、崩溃
  translation.js         主进程中生成的文本的翻译
src/services/            登录、市集手续费脚本、更新检查
src/utils/               csv.js（库存导出）、quickNav.js（命令面板排序）
src/main/                界面：main.html、pages/、js/、style/、fonts/
src/login/               登录画面
src/main/js/lang/        五份词典
build/                   build.js、verify.js、lang.js、changelog.js、changelog/（版本说明）
tests/                   unit/、integration/、run.js
assets/、design/         README 的徽章和按钮、截图
```

- **一个窗口，普通脚本。** 界面由 HTML 和普通脚本构成，没有打包工具。各页面共享同一个全局作用域，因此 `common.js` 中的函数可以在 `settings.js` 中调用。需要其他页面内容的脚本会先检查 `typeof fn === 'function'`。
- **加载顺序很重要。** `main.html` 先加载 `theme.js`、`i18n.js` 和 `common.js`（标签页与公共辅助函数），再加载从中拆分出的公共部分（处理金额和日期的 `format`，`modules`、`keyboard`、`rail`、`tooltip`，以及负责短提示和桌面通知的 `notify`），然后是每个页面都会用到的窗口部分（`sounds`、`profile`、`update`、`topbar`、`connection`、`accounts`），最后每个页面一个脚本。页面可以有自己的辅助脚本，在它之前（库存的 `prices.js` 和 `sell.js`）或之后（`realistic-options.js`）加载。脚本加载时运行的代码只能使用之前脚本声明的内容；函数或事件处理程序中的代码可以使用任何内容。
- **主进程也以同样方式拆分。** `main.js` 准备数据文件夹，并连接 `src/backend/` 下的模块，每个领域一个（负责各账号运行内容的 `accountjobs`，以及 `cardfarm`、`connectionstate`、`hours`、`realistic`、`inventory`、`profile`、`achievements`、`market`、`sell`、`auth`、`system`、`settingsipc` 等）。每个模块都是一个函数，通过 `ctx` 接收所需内容，并返回其他模块要用的内容。
- **页面从不接触 Node。** 上下文隔离已开启，Node 集成已关闭，并由 Content Security Policy 限制可加载的内容。页面能做的每件事都是 `preload.js` 中的一个通道加上主进程中的处理程序；任何一方缺少对应方时，`npm run verify` 都会失败。
- **Steam 是唯一的事实来源。** 无法获取的数字显示为横线，绝不估算。
- **数据放在可执行文件旁边**（`settings/`、`cache/`、`logs/`）。每个 JSON 文件都先写入临时文件并落盘，再重命名覆盖旧文件，最后一份完好的副本保留为 `.bak`。
- **任务在主进程中按账号运行：** 卡牌掉落（`farmController`）、时数提升、拟真模式、序号兑换。页面只负责启动、停止和显示，因此隐藏窗口后任务仍会继续。

## 习惯

- **代码使用英语：** 标识符、注释、日志消息、元素 id、IPC 通道、设置键和文件名。注释说明为什么，而不是做了什么。
- **界面文本是例外。** 其源语言是土耳其语，土耳其语文本本身就是 `src/main/js/lang/` 下五个文件（`en`、`de`、`es`、`zh`、`ru`）中的词典键。新文本需要在五个文件中都有条目，然后运行 `npm run lang`。不要用简短笼统的词作为键（它会把别处的同一个词也翻译掉）。
- **重命名已保存的数据。** 如果重命名了会写入 `settings/` 或 `cache/` 的键，请把旧名称加入 `src/core/keyMigration.js`，让旧版本的文件继续可用。
- **没有理由就不加依赖。** 运行时只需要 `steam-user`、`steam-session` 和 `qrcode`。添加之前请先询问。
- **机密绝不写进会提交的文件。** 令牌、Cookie、密钥都不行，也绝不写入日志。
- **进入界面的文本要转义。** 来自 Steam 的一切内容（名称、消息、错误）在放入 HTML 之前都要经过 `esc()`。

## 测试

`npm test` 会运行全部测试，需要几分钟。

- **`tests/unit`** 在 Node 中运行，覆盖纯逻辑（卡牌掉落、拟真模式计划、恢复文件、市集和序号队列、对接虚拟连接的 Steam 引擎）以及主进程的一部分：测试会截取标记注释之间的代码块，用替身对象运行。
- **`tests/integration`** 用根据 `preload.js` 构建的虚拟 IPC 层启动 Electron，在从不显示的窗口中打开真实页面，然后点击、输入并读取页面。需要目视检查的测试可以保存截图（`SHOTS=<文件夹>`）并显示窗口（`SHOW=1`）。布局会以多种界面语言检查，因为较长的单词最先放不下。
- 对界面的修改要在其中一个测试里附带检查。数字可能骗人，截图不会：请亲眼看一看。

## 发布

每个版本都有一份 `build/changelog/<版本>.md` 说明（它会成为发布文本和 `CHANGELOG.md` 条目）、用 `npm version` 提升的版本号、一次构建，以及写在 README 和说明中的每个发布文件的 SHA-256。变更通过 CodeQL 检查合格的 Pull Request 进入 `main`。
