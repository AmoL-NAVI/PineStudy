# 第三方许可与素材来源

## 自研软件与第三方资源分开授权

自研代码由 AmoL-NAVI（© 2026）按根目录 [MIT License](LICENSE) 授权。该许可仅覆盖项目自研软件及相应自研文档，不覆盖第三方依赖、第三方素材、PixMint 场景、基于这些场景的描述与衍生截图。第三方的版权声明和条款仍有效。

### PixMint 微缩场景

来源：[PixMint](https://github.com/zxdclyz/pixmint)，松灯书屋 V2 原包声明基于提交 [24bdc7d](https://github.com/zxdclyz/pixmint/tree/24bdc7d57b5dbcdc7216efb8836998327cf90867)，原项目著作权 © 2026 Yuze Li。授权文本见 [原始许可](https://github.com/zxdclyz/pixmint/blob/24bdc7d57b5dbcdc7216efb8836998327cf90867/LICENSE)，以及本仓库保留的 [LICENSE-PixMint.txt](public/scenes/lamplight/LICENSE-PixMint.txt)。

以下文件与衍生展示保留 **MIT + NO CLAUDE License (MITNC-1.0)**，SPDX 标识 LicenseRef-MITNC-1.0：

| 文件 | 说明 |
| --- | --- |
| public/scenes/lamplight/forest.png、loop.webp | 松灯书屋 V2 静态预览与动态循环 |
| public/scenes/quiet/view.png | 同一书屋的静态侧视角 |
| src/scene/packs/lamplight.json、quiet.json | 内置场景描述，保留署名和许可标识 |
| docs/screenshots/home.png、archive.png、recycle-bin.png、scene-library.png、desktop.png、desktop-closed.png | 含 PixMint 场景的实际软件截图；海崖灯塔是单独的场景验收示例，不含其独立模型包 |

这项许可允许满足条件的公开仓库托管，保留原作者声明，并要求适用的再分发或衍生作品继续遵守其除外条款。MITNC 中的 NC 指 No Claude，**不是 NonCommercial**。该许可不是 OSI 标准 MIT，不能把上述文件改标为无条件 MIT；定义的除外对象和范围以原文为准。另附 [静态场景许可](public/scenes/quiet/LICENSE-PixMint.txt) 与 [含场景截图许可](docs/screenshots/LICENSE-PixMint.txt)。

### 库与运行时依赖

项目通过 package-lock.json 与 src-tauri/Cargo.lock 固定依赖版本，不将 npm、Cargo 缓存复制到公共源码仓库。主要依赖包括 Tauri、Vue、ts-fsrs、SQLite（rusqlite）、KaTeX、Lucide、parse5 及 ZIP/压缩等库；各自许可见其上游仓库及包内 NOTICE/LICENSE。预编译发布包应一并提供适用的许可证和版权声明，不将依赖重新授权为自研代码的许可证。

本项目实现常见 Anki 卡包格式的导入适配，不包含 Anki 客户端、其插件、AnkiWeb 服务或第三方题库。Anki 是其权利人的项目，本项目并非官方 Anki 客户端。公开截图使用隔离测试中的合成内容。

### README 截图

docs/screenshots 中的摘录是程序实际运行时拍摄的窗口截图，不是原始用户桌面/笔记数据。其中含 PixMint 像素场景的截图按上述 MITNC 条款保留许可。其他截图仅展示合成测试内容与应用 UI。其独立第三方资源仍遵守各自许可。
