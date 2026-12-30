# 制作自己的松灯场景

你可以把小岛、猫咪书店、雨夜车站或者任何自己创作的微缩世界放到桌面。PineStudy 负责播放场景，而不是在运行时执行建模代码；所以你可以使用 PixMint，也可以使用其他能导出透明像素图片的工具。

## 1. 先确定场景的样子

建议从一个明确的主体开始：固定等距视角、小块长方体地基、克制的统一配色。以 240 × 192 原生像素为起点，不靠大图缩放或后期模糊制造像素感。动画可以只动一个细节，例如蒸汽、飘雪、溪水、风车或灯光。让循环起点与终点衔接自然，保持镜头和地基稳定。

## 2. 使用 PixMint 或自己的绘图工具

- PixMint 的 [中文文档](https://github.com/zxdclyz/pixmint/blob/main/README.zh-CN.md)、[在线 Playground](https://zxdclyz.github.io/pixmint/) 和 [Agent Skill](https://github.com/zxdclyz/pixmint/blob/main/skill/SKILL.md) 可作为入门材料。它是基于 TypeScript/SDF 的建模与像素渲染工具。
- 若想在本地建模，克隆原项目并按其文档安装依赖；可用 `npm run cli -- list` 查看示例，也可以用其 `audit` 命令检查模型。动画帧需要按你的场景编写渲染流程，不能把 8 方向精灵导出当成动画。
- 如果使用 Codex 等编程助手，让它读取原项目的 Skill 和本文的场景协议，再进行建模、渲染和打包。使用 PixMint 前请确认其 [原始许可](https://github.com/zxdclyz/pixmint/blob/main/LICENSE) 对你所用工具和用途的限制。
- 如果你已经有自己的原创 PNG 或 WebP，也可以跳过建模。松灯不要求 PixMint 专有模型文件。

### 可直接复制给编程助手的创作提示词

```text
你是一名微缩像素场景设计师。为松灯自习室 PineStudy 制作一个可导入的原创场景，
主题为【填写主题，例如雨夜猫咪书店，窗内暖灯，屋檐轻微滴雨】。
先阅读 PixMint 的建模文档（如使用 PixMint，须遵守其适用许可），
以及 PineStudy 的 docs/SCENE_GUIDE.md，检查实际使用的场景协议。

采用固定等距正面视角、长方体地基、清晰的像素轮廓和统一配色。
原生画布 240×192，透明背景；模型完整落在画布内，底部居中。
选择一到两种轻缓动态效果，不晃动整个场景。8 fps、10 秒循环、80 帧。
输出 preview.png（同尺寸 RGBA8 静态正面预览）和 loop.webp（透明无损动画、
无限循环、125 ms 等时长帧、无 EXIF/ICC/XMP 等附加块）。
使用本文规定的 manifest.json、真实作者与适用许可证，计算两项 SHA256，
生成独立 .pinescene 或 ZIP，manifest 和运行时资源位于压缩包根目录。
不得执行外部素材中的任意脚本或混入未获许可的素材。
同时保留建模源码供继续编辑，但把它与精简的松灯运行包分开。
检查静图尺寸、全部帧、透明背景、循环衔接、许可和包结构；如能运行 PineStudy，
实际进行导入与桌面模式预览。不要把未经测试的包称为已经验证。
```

## 3. 场景包结构与格式

```text
my-scene.pinescene (标准 ZIP 压缩格式，也可直接使用 .zip)
├── manifest.json
├── preview.png
├── loop.webp        # 静态场景不需要
└── LICENSE.txt      # 真实适用的许可全文
```

V1 的预览图和静态降级图必须是同一张 RGBA8 PNG。动态 WebP 必须带透明通道，使用无损 VP8L 动画帧、无限循环，尺寸与预览一致；不要附加 EXIF/ICC/XMP 或其他元数据。若两帧完全相同被编码器合并，实际帧数/帧时长可能不再符合必需的等时长约束，请重新检查动画并导出。

| 项目 | 约束 |
| --- | --- |
| 尺寸 | 1–1024 像素；建议 240×192 |
| 预览 PNG | RGBA8 静态 PNG，≤ 2 MiB |
| 动画 WebP | 2–240 帧、1–24 fps，≤ 8 MiB；宽 × 高 × 帧数 ≤ 33,554,432 |
| 时长 | durationMs × fps = frames × 1000；建议 80 帧 × 125 ms |
| 压缩包 | 标准 ZIP，≤ 32 MiB，不加密、不使用 ZIP64、不带 ZIP 注释；运行文件在包根目录 |
| ID | 1–48 位，以小写英文字母起始，仅小写字母、数字、短横线，不能用 `lamplight` 或 `quiet` |
| 本地场景 | 目前最多 32 个导入场景；相同 ID 不会覆盖已有版本 |

### Manifest 示例

以下为 240×192、10 秒动态场景示例。名称、ID、作者、许可需要按作品实际信息修改，两个摘要由下一步计算。静态场景删除整个 `animation` 字段即可。

```json
{
  "schema": 1,
  "sceneId": "my-rainy-bookshop",
  "sceneVersion": "1.0.0",
  "name": "雨夜书店",
  "preview": "preview.png",
  "fallback": "preview.png",
  "width": 240,
  "height": 192,
  "anchor": [0.5, 1],
  "safe": [0, 0, 0, 0],
  "scale": [1, 2, 3],
  "credit": "你的作者名",
  "license": "填写实际许可标识",
  "sha256": "打包时计算",
  "theme": {
    "paper": "#f8f7f0",
    "mist": "#e6eee5",
    "ink": "#2e453c",
    "accent": "#426c56"
  },
  "animation": {
    "file": "loop.webp",
    "frames": 80,
    "fps": 8,
    "durationMs": 10000,
    "loop": true,
    "sha256": "打包时计算"
  }
}
```

- `anchor` 是归一化锚点，`[0.5, 1]` 为底部居中；`safe` 为上、右、下、左的安全边距。
- `scale` 必须从 1 开始并严格递增，最大 8；四个主题色使用六位十六进制值。
- `sceneVersion` 使用三段数字（例如 1.0.0）。想保留多个变体，请使用不同 ID。
- 素材必须有合法授权。若使用 `LicenseRef-MITNC-1.0`，请附 PineStudy 对应的 [原始 PixMint 许可证全文](../public/scenes/lamplight/LICENSE-PixMint.txt)，保留原作者署名与适用限制；不得更改许可证原始字节。自己的其他原创作品则应填写所选真实许可并附其全文。

## 4. 计算摘要与打包（Python 3，无需额外依赖）

把填好的 manifest.json、图片和许可放在同一目录，再在此目录创建 `pack_scene.py`，复制以下代码。此脚本打包时只写入运行所需文件，不会把建模源码或其它目录塞进 ZIP，也不会替换已经生成的同名包。

```python
import hashlib
import json
import re
from pathlib import Path
from zipfile import ZIP_STORED, ZipFile

root = Path(".")
manifest = json.loads((root / "manifest.json").read_text(encoding="utf-8-sig"))
scene_id = manifest["sceneId"]
if not re.fullmatch(r"[a-z][a-z0-9-]{0,47}", scene_id) or scene_id in {"lamplight", "quiet"}:
    raise ValueError("Invalid or reserved sceneId")
if not re.fullmatch(r"[A-Za-z0-9_-]{1,64}\.png", manifest["preview"]) or manifest["preview"] != manifest["fallback"]:
    raise ValueError("Preview and fallback must be the same PNG in the package root")
if "animation" in manifest and not re.fullmatch(r"[A-Za-z0-9_-]{1,64}\.webp", manifest["animation"]["file"]):
    raise ValueError("Animation must be a WebP in the package root")

def digest(name):
    return hashlib.sha256((root / name).read_bytes()).hexdigest()

manifest["sha256"] = digest(manifest["preview"])
files = [manifest["preview"]]
if "animation" in manifest:
    motion = manifest["animation"]
    motion["sha256"] = digest(motion["file"])
    files.append(motion["file"])

notices = [
    name for name in ("LICENSE.txt", "LICENSE-PixMint.txt",
                     "PIXMINT-LICENSE.txt", "NOTICE.txt")
    if (root / name).is_file()
]
if not any(name != "NOTICE.txt" for name in notices):
    raise ValueError("需要提供实际适用的许可证全文")

output = root / (manifest["sceneId"] + ".pinescene")
with ZipFile(output, "x", ZIP_STORED, allowZip64=False) as archive:
    archive.writestr("manifest.json", json.dumps(
        manifest, ensure_ascii=False, indent=2).encode("utf-8"))
    for name in dict.fromkeys(files + notices):
        archive.write(root / name, name)
print(output.resolve())
```

执行：

```powershell
python pack_scene.py
```

注意：脚本只完成摘要计算和归档，并不替代图片编码验证。使用 PineStudy 的导入校验作为最终检查；如果报错，检查像素格式、真实帧数、时长、摘要、文件名和许可，不要尝试绕过校验。

## 5. 导入、预览和使用

1. 从 [Releases](https://github.com/AmoL-NAVI/PineStudy/releases/latest) 下载并解压 PineStudy。
2. 进入左侧「场景库」，点击右上角「导入场景」，选择生成的 .pinescene 或 ZIP。
3. 在预览区域播放和暂停动画，确认定格时显示的是正面静态图。
4. 点「使用此场景」，切到桌面模式，检查 1×、2×、3× 的显示效果。确认没有裁切、跳动、背景色块或过于抢眼的动效。

![场景库中的导入场景按钮](screenshots/scene-library-v0.4.4.png)

你也可以先从 Release 里的 `场景包` 文件夹导入海崖灯塔、雪夜书车与春町驿（樱花电车站），了解可用场景包的结构。它们是选装场景，不需要安装任何建模工具。
