<p align="center">
  <img src="public/mark.svg" width="84" height="84" alt="松灯自习室图标">
</p>

<h1 align="center">松灯自习室 · PineStudy</h1>

<p align="center"><strong>留一盏灯，安静地学习。</strong></p>

<p align="center">
  一个以像素微缩场景为中心的 Windows 本地学习与专注空间。<br>
  番茄钟、学习热力图、学习日历和记忆卡片，放在同一间小小的自习室里。
</p>

<p align="center">
  <img src="https://img.shields.io/badge/Windows-x64-426c56?style=flat-square" alt="Windows x64">
  <img src="https://img.shields.io/badge/version-0.4.4-80583f?style=flat-square" alt="v0.4.4">
  <img src="https://img.shields.io/badge/data-local%20first-426c56?style=flat-square" alt="本地优先">
  <img src="https://img.shields.io/badge/FSRS-6.0-426c56?style=flat-square" alt="FSRS 6.0">
  <img src="https://img.shields.io/badge/code-MIT-426c56?style=flat-square" alt="自研代码 MIT">
</p>

<p align="center">
  <img src="docs/screenshots/home.png" width="920" alt="松灯自习室：像素微缩书屋、25 分钟番茄钟与今日学习概览">
</p>

## 为什么做松灯？

备考时，我们需要的往往不是又一个复杂的任务管理器，而是一套能够长期使用的轻量工具：开始专注，记录学过的内容，在合适的时候复习，并看见自己日积月累的进步。松灯把计时、复习与学习记录组合在一起，又用一个会动的微缩场景保留桌面的温度。

不强制打卡，不用连续签到维持进度，也不要求登录账户。学习数据由本机保存。

## 功能一览

| 专注与时间 | 学习记录与计划 | 记忆与复习 | 桌面与场景 |
| :--- | :--- | :--- | :--- |
| 25 分钟番茄钟、5 分钟休息、自由计时 | 自定义学习计划和进度条 | 自制、导入及管理卡片 | 动态像素微缩场景 |
| 自定义科目、归档/恢复 | 按日记录知识点，在月历查看 | FSRS 四档评分与到期队列 | 透明桌面小窗、置顶、锁定 |
| 日/月/周统计、近一年热力图 | 学习记录的间隔复习提示 | 问答、填空、选择题、图文与公式 | 本地场景库、导入 ZIP |

### 01 · 专注，或者只留下桌面上的一盏灯

主窗口中可以选择番茄钟、自由计时或短休息。切换到桌面模式后，同一计时器仍然运行；可以移动小窗、锁定位置、暂停、继续或结束计时，双击回到自习室。

<div align="center">
  <img src="docs/screenshots/desktop-closed.png" width="170" alt="微缩海崖灯塔桌面悬浮窗口，显示剩余时间">
  &nbsp;&nbsp;&nbsp;
  <img src="docs/screenshots/desktop.png" width="170" alt="悬浮窗功能菜单：倍率、锁定、置顶、托盘">
  &nbsp;&nbsp;&nbsp;
  <img src="public/scenes/lamplight/loop.webp" width="190" alt="松灯书屋的动态像素场景">
</div>

> 左侧是导入海崖灯塔后的桌面测试示例；右侧是内置的松灯书屋动态素材。额外灯塔模型包并未随公开源码附带。

### 02 · 看见学习时间，也保留过去的努力

- 自动汇总每日、本周和本月已结束的专注时间；近一年热力图和本月学科统计帮助回顾习惯。
- 首页下拉菜单可新增与改名专注科目。归档只是隐藏，不会删除原来的时长和统计；有需要时可从科目回收站恢复。
- 计时中或暂停时锁定科目管理，避免同一次专注被意外改动；至少留一个可选科目。

| 归档确认 | 科目回收站 |
| :---: | :---: |
| <img src="docs/screenshots/archive.png" width="420" alt="归档科目二次确认"> | <img src="docs/screenshots/recycle-bin.png" width="420" alt="已归档科目列表和恢复按钮"> |

### 03 · 学习计划与日历

不必把每次学习拆成任务。可以用章节、题数、页数、小时或自定义单位记录长期目标，手动调整进度或快捷增加；学习日历则专注于“今天学了什么”，记录日期、主题与备注。系统会根据 FSRS 安排后续复习，首页只显示今天需要回顾的内容。

| 学习计划 · 进度可视化 | 学习日历 · 按天记录与下次复习 |
| :---: | :---: |
| <img src="docs/screenshots/plans.png" width="420" alt="学习计划与进度条"> | <img src="docs/screenshots/calendar.png" width="420" alt="学习日历中的知识点与下次复习日期"> |

### 04 · 记忆中心与 FSRS 间隔复习

在「记忆中心」创建和复习卡片。支持导入常见 Anki APKG 卡包，并转换为松灯自己的统一卡片格式；识别不了的复杂模板保留原始字段并提示检查，而非执行第三方脚本。

- 常见问答、填空、选择题及图片内容，支持 KaTeX 公式和代码片段。
- 使用 FSRS-6.0，根据每次回忆后的四档评分计算下次到期时间；可调整目标记忆率、暂停卡片、撤销最近评分。
- 卡片/卡组管理、搜索筛选、复习统计；支持原生 `.pinecards` 内容导入导出，以及受限的 Anki Basic 导出。

| 问答复习与四档评分 | 填空与代码片段 |
| :---: | :---: |
| <img src="docs/screenshots/review.png" width="420" alt="示例问答卡片和四个 FSRS 评分"> | <img src="docs/screenshots/cloze.png" width="420" alt="示例填空卡片揭晓答案"> |

> 它不是完整 Anki 客户端：插件、任意 HTML/CSS/JavaScript 模板及 AnkiWeb 同步未全面支持。卡包应由你依法取得，仓库不内置第三方题库。卡片内容导出不是数据库备份。

### 05 · 把微缩世界放到桌面

内置动态松灯书屋，暂停动画或设备无法解码时仍可显示书屋的原有正面预览。场景库也支持导入动态和静态场景，兼容符合 manifest 规范的 `.pinescene` / ZIP 场景包，预览后一键切换；支持暂停动画或关闭模型显示。场景是已渲染的轻量像素资源，不需要实时运行 3D 建模引擎。

<p align="center">
  <img src="docs/screenshots/scene-library-v0.4.4.png" width="840" alt="场景库、导入场景按钮及内置书屋预览">
</p>

### 06 · 制作你自己的桌面小世界

除了内置松灯书屋，Windows 下载包的 `场景包` 文件夹还附带 **海崖灯塔、雪夜书车、春町驿（樱花电车站）** 三个可选场景。先解压软件，再打开「场景库 → 导入场景」选择其中的 ZIP，即可使用。

想要自己的模型？可以用 [PixMint](https://github.com/zxdclyz/pixmint/blob/main/README.zh-CN.md) 建模，或使用自己的原创像素素材；松灯只需要最终渲染后的图片，不需要运行建模工具。

**创作流程：** 确定主题 → 建模/绘制 → 导出透明 PNG 与无损循环 WebP → 生成 manifest 并打包 → 场景库导入。

建议尺寸 240×192、固定等距视角、8 fps、10 秒循环，只加入轻缓的小动效。详细的 AI 建模提示词、打包脚本、许可要求和协议示例都在 **[自定义场景制作教程](docs/SCENE_GUIDE.md)**，按步骤操作即可。

## 使用方式

**运行条件：** Windows 10/11 x64、Microsoft Edge WebView2 Runtime。当前主要在 Windows 11 x64 实测，其他操作系统和多显示器/高 DPI 环境尚未全面验证。

从 [Releases](https://github.com/AmoL-NAVI/PineStudy/releases) 下载 Windows x64 压缩包，将整个包解压到普通文件夹，然后双击 `PineStudy.exe`。无需安装 Node.js 或 Rust。若系统缺少 WebView2，可从[微软官方页面](https://developer.microsoft.com/microsoft-edge/webview2/)获取 Evergreen Runtime。

1. 首页选择科目和计时模式，点击「开始专注」。
2. 使用桌面模式时，双击小窗可返回主界面；托盘也可恢复窗口。
3. 在学习记录页安排计划、记录主题，在首页查看今日复习提醒。
4. 使用前请在设置中创建备份；升级先从托盘「保存并退出」，避免多个版本同时使用同一个数据库。窗口右上角关闭按钮只会隐藏到托盘。

当前构建未签名，首次运行时如有系统安全提示，请先核对来源与哈希，不要关闭系统安全防护。

## 本地数据与隐私

数据默认保存在 `%LOCALAPPDATA%\local.pine.study`（SQLite 数据库及本地场景/媒体）。不要求登录，不内置云同步或默认上传学习内容。可以在设置里创建数据库备份；本地场景与媒体也建议按需另行归档。数据库本身未加密，请遵循操作系统账户权限并妥善保存个人备份。

## 从源码构建

使用 Tauri 2、Vue 3、TypeScript、Rust、SQLite 和 ts-fsrs；主窗口与桌面窗口共享 Rust 端唯一的计时权威和持久化服务。

安装 [Tauri 的 Windows 前置依赖](https://v2.tauri.app/start/prerequisites/)（Visual Studio C++ 桌面构建工具、Windows SDK、WebView2、Rust MSVC 工具链）和 Node.js。本项目使用 Node.js 22.12.0、npm 10.9.0、Rust 1.101.0 + x86_64-pc-windows-msvc 在 Windows 上构建测试。

```powershell
npm ci
npm test
npm run build
cargo test --locked --release --manifest-path src-tauri/Cargo.toml -- --test-threads=1
cargo build --locked --release --manifest-path src-tauri/Cargo.toml --features custom-protocol
```

开发模式：安装依赖后运行 `npm run desktop`。正式构建产物位于 `src-tauri/target/release/pine-study.exe`，本项目当前默认不构建安装器。发布预编译产物时同时保留各依赖的许可证与素材说明。部分需要历史夹具的测试默认跳过，仓库不包含这些数据库或原始卡包。

<details>
<summary>项目结构</summary>

```text
src/
  desktop/        主窗口、桌面小窗、设置
  focus/          专注页面与会话状态
  statistics/     时长统计及热力图
  study/          计划、学习日历、间隔复习
  memory/         记忆卡片、复习和安全渲染
  scene/          场景库和播放器
src-tauri/src/
  desktop.rs      窗口、托盘与应用命令
  focus.rs        计时、科目与会话状态机
  service.rs      事务与统一应用状态
  persistence.rs SQLite 与版本迁移
  study.rs        学习计划和记录
  anki/           APKG 适配
  native/         统一卡片格式
  scenes.rs       场景校验与导入
public/scenes/    内置场景与许可证
tests/            前端回归测试
docs/screenshots/ 隔离演示数据的真实软件截图
```

</details>

## 当前阶段

v0.4.4 是 Windows 本地内测版本。此版本移除了旧版用于验证的书屋背面静态场景；曾选择该场景的旧配置将自动回到松灯书屋，已有导入场景和学习数据不受影响。基础专注、学习记录、FSRS 复习及场景功能已完成；仍需扩大跨机器、长时间运行和真实用户场景验证。知识库入口目前为预留，**Obsidian 尚未接入**；云同步、移动端与 macOS/Linux 不是当前已交付功能。

欢迎提出 Issue，描述系统版本、重现步骤和预期行为。提交截图前请自行移除私人学习记录、卡片内容或账号信息。

## 许可与致谢

自研代码采用 [MIT License](LICENSE)（© 2026 AmoL-NAVI）。此授权不覆盖第三方素材、第三方依赖、PixMint 场景及其衍生截图；它们继续适用各自许可。特别是内置场景素材及含有它们的截图遵循 PixMint 特殊许可，**不是标准 MIT，也不等同于限制商业用途**；详见 [第三方许可与素材说明](THIRD_PARTY_NOTICES.md)。引用或再分发时请保留适用的版权声明和许可证。

- [PixMint](https://github.com/zxdclyz/pixmint) · 微缩场景建模和渲染；原项目著作权 © 2026 Yuze Li。
- [ts-fsrs](https://github.com/open-spaced-repetition/ts-fsrs) · 间隔复习算法。
- [Tauri](https://tauri.app/) · Windows 桌面应用框架。
- [Vue](https://vuejs.org/)、[SQLite](https://sqlite.org/)、[KaTeX](https://katex.org/)、[Lucide](https://lucide.dev/) 等。

<sub>页面截图取自隔离测试环境中的实际程序，展示合成学习数据；部分场景与记忆中心截图为功能验收时的早期版本，不包含个人数据。场景截图适用的许可见 <a href="docs/screenshots/LICENSE-PixMint.txt">PixMint 许可全文</a>。</sub>
