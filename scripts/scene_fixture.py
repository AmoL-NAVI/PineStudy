"""Create a separate, local protocol fixture from already licensed bytes. No new art."""
from pathlib import Path
import json
import zipfile

root = Path(__file__).resolve().parents[1]
out = root / ".measure" / "fixture.pinescene"
out.parent.mkdir(exist_ok=True)
scene = json.loads((root / "src/scene/packs/lamplight.json").read_text(encoding="utf-8"))
scene.update(sceneId="independent-fixture", sceneVersion="1.0.0", name="协议夹具 · 书屋", safe=[4, 4, 4, 4], anchor=[0.5, 0.5])
scene.pop("authoring", None)
with zipfile.ZipFile(out, "w", compression=zipfile.ZIP_DEFLATED) as z:
    z.writestr("manifest.json", json.dumps(scene, ensure_ascii=False).encode())
    for name in ["forest.png", "loop.webp", "LICENSE-PixMint.txt"]:
        z.write(root / "public/scenes/lamplight" / name, name)
print(out)
