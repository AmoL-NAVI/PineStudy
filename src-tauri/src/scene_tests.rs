use crate::scenes::SceneCatalog;
use anyhow::{ensure, Result};
use serde_json::{json, Value};
use std::{
    fs,
    io::{Cursor, Write},
    path::{Path, PathBuf},
};
use zip::{write::SimpleFileOptions, ZipWriter};
const PNG: &[u8] = include_bytes!("../../public/scenes/lamplight/forest.png");
const WEBP: &[u8] = include_bytes!("../../public/scenes/lamplight/loop.webp");
const LICENSE: &[u8] = include_bytes!("../../public/scenes/lamplight/LICENSE-PixMint.txt");
fn fixture() -> Value {
    let mut v: Value =
        serde_json::from_str(include_str!("../../src/scene/packs/lamplight.json")).unwrap();
    v["sceneId"] = json!("catalog-fixture");
    v
}
fn pack(v: &Value, png: &[u8], webp: &[u8], extra: &str) -> Result<Vec<u8>> {
    let mut archive = ZipWriter::new(Cursor::new(vec![]));
    let mut add = |name: &str, data: &[u8]| -> Result<()> {
        archive.start_file(
            name,
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored),
        )?;
        archive.write_all(data)?;
        Ok(())
    };
    add("manifest.json", &serde_json::to_vec(v)?)?;
    if !png.is_empty() {
        add("forest.png", png)?;
    }
    if !webp.is_empty() {
        add("loop.webp", webp)?;
    }
    if extra != "no-license" {
        add("LICENSE.txt", LICENSE)?;
    }
    if !extra.is_empty() {
        add(extra, b"throw new Error('must never run')")?;
    }
    Ok(archive.finish()?.into_inner())
}
fn root(name: &str) -> Result<PathBuf> {
    let p = std::env::temp_dir().join(format!(
        "pine-m3-{name}-{}-{}",
        std::process::id(),
        crate::focus::Clock::now().utc
    ));
    fs::create_dir(&p)?;
    Ok(p)
}
#[test]
fn install_reopen_conflict_damage_and_publish_failure() -> Result<()> {
    let dir = root("install")?;
    let input = dir.join("x.zip");
    let mut v = fixture();
    fs::write(&input, pack(&v, PNG, WEBP, "source/plugin.js")?)?;
    let mut catalog = SceneCatalog::open(&dir);
    let id = catalog.install(&input)?.scene_id;
    let dest = dir.join("scenes-v1/scene-catalog-fixture.pinescene");
    let data = fs::read(&dest)?;
    let z = zip::ZipArchive::new(Cursor::new(&data))?;
    assert_eq!(z.len(), 4);
    assert!(z.index_for_name("source/plugin.js").is_none());
    let mut reloaded = SceneCatalog::open(&dir);
    assert!(reloaded.install(&input).is_err());
    assert_eq!(reloaded.asset(&id, true)?, WEBP);
    assert_eq!(reloaded.asset(&id, false)?, PNG);
    assert!(reloaded.asset("../other", false).is_err());
    v["sceneVersion"] = json!("7.0.0");
    fs::write(&input, pack(&v, PNG, WEBP, "")?)?;
    assert!(reloaded.install(&input).is_err());
    assert_eq!(data, fs::read(&dest)?);
    fs::write(&dest, b"broken")?;
    assert!(reloaded.asset(&id, true).is_err());
    let mut damaged = SceneCatalog::open(&dir);
    assert_eq!(damaged.skipped, 1);
    assert!(damaged.install(&input).is_err());
    assert!(damaged.list().is_empty());
    assert_eq!(fs::read(&dest)?, b"broken");
    assert_eq!(fs::read_dir(dir.join("scenes-v1"))?.count(), 1);
    fs::remove_dir_all(dir)?;
    Ok(())
}
#[test]
fn rejects_hostile_packs_before_install() -> Result<()> {
    let dir = root("reject")?;
    let mut catalog = SceneCatalog::open(&dir);
    let input = dir.join("x.zip");
    let mut reject = |case: &str, bytes: Vec<u8>| -> Result<()> {
        fs::write(&input, bytes)?;
        let err = catalog
            .install(&input)
            .err()
            .ok_or_else(|| anyhow::anyhow!("accepted {case}"))?;
        println!("scene rejected {case} {err}");
        ensure!(catalog.list().is_empty() && !dir.join("scenes-v1").exists());
        Ok(())
    };
    for case in [
        "builtin",
        "id",
        "schema",
        "version",
        "theme",
        "credit",
        "anchor",
        "safe",
        "scale",
        "digest",
        "dimensions",
        "preview",
        "frames",
        "duration",
        "fps",
        "animationFile",
        "animationHash",
        "markup",
    ] {
        let mut v = fixture();
        match case {
            "builtin" => v["sceneId"] = json!("lamplight"),
            "id" => v["sceneId"] = json!(".."),
            "schema" => v["schema"] = json!(2),
            "version" => v["sceneVersion"] = json!("latest"),
            "theme" => v["theme"]["paper"] = json!("url(https://example.org)"),
            "credit" => v["credit"] = json!(""),
            "anchor" => v["anchor"] = json!([0, 2]),
            "safe" => v["safe"] = json!([0, -1, 0, 0]),
            "scale" => v["scale"] = json!([1, 1.5]),
            "digest" => v["sha256"] = json!("0".repeat(64)),
            "dimensions" => v["height"] = json!(8192),
            "preview" => v["preview"] = json!("../forest.png"),
            "frames" => {
                v["animation"]["frames"] = json!(81);
                v["animation"]["durationMs"] = json!(10125);
            }
            "duration" => v["animation"]["durationMs"] = json!(7777),
            "fps" => v["animation"]["fps"] = json!(100),
            "animationFile" => v["animation"]["file"] = json!("https://host/file.webp"),
            "animationHash" => v["animation"]["sha256"] = json!("0".repeat(64)),
            _ => v["script"] = json!("alert(1)"),
        }
        reject(case, pack(&v, PNG, WEBP, "")?)?;
    }
    let v = fixture();
    for case in [
        "../bad",
        "dir/../x",
        "C:drive",
        "foo\\path",
        "a/NUL.txt",
        "FOREST.PNG",
        "no-license",
    ] {
        reject(case, pack(&v, PNG, WEBP, case)?)?;
    }
    reject("missing PNG", pack(&v, &[], WEBP, "")?)?;
    reject("missing animation", pack(&v, PNG, &[], "")?)?;
    for offset in [24, 32, 44, 58, 64, 77] {
        let mut w = WEBP.to_vec();
        w[offset] ^= 0xff;
        let mut v = fixture();
        v["animation"]["sha256"] = json!(crate::native::hash(&w));
        reject(&format!("RIFF-{offset}"), pack(&v, PNG, &w, "")?)?;
    }
    let mut bad = fixture();
    bad["sha256"] = json!(crate::native::hash(&PNG[..75]));
    reject("truncated PNG", pack(&bad, &PNG[..75], WEBP, "")?)?;
    reject("ZIP truncated", vec![0; 55])?;
    let mut zip = pack(&v, PNG, WEBP, "")?;
    zip[30] = b'X';
    reject("local header mismatch", zip)?;
    fs::File::create(&input)?.set_len(33 << 20)?;
    assert!(catalog.install(&input).is_err());
    fs::remove_dir_all(dir)?;
    Ok(())
}
#[test]
#[ignore = "optional local PixMint originals"]
fn provided_scene_archives() -> Result<()> {
    let root = root("local")?;
    let mut catalog = SceneCatalog::open(&root);
    for file in [
        "海崖灯塔-PixMint动态模型.zip",
        "雪夜书车-PixMint动态模型.zip",
        "春町驿-原创樱花车站-PixMint4.0.zip",
    ] {
        let path = Path::new("..").join(file);
        if !path.exists() {
            println!("skipped {file}");
            continue;
        }
        let scene = catalog.install(&path)?;
        let bytes = catalog.asset(&scene.scene_id, true)?;
        println!(
            "scene archive {file} {} bytes {}",
            bytes.len(),
            serde_json::to_string(&scene)?
        );
    }
    let loaded = SceneCatalog::open(&root);
    assert_eq!(loaded.list().len(), catalog.list().len());
    fs::remove_dir_all(root)?;
    Ok(())
}

#[test]
fn imported_static_still_supported_and_retired_id_reserved() -> Result<()> {
    let dir = root("static")?;
    let input = dir.join("static.zip");
    let mut v = fixture();
    v.as_object_mut().unwrap().remove("animation");
    v["sceneId"] = json!("quiet");
    fs::write(&input, pack(&v, PNG, &[], "")?)?;
    let mut catalog = SceneCatalog::open(&dir);
    assert!(catalog.install(&input).is_err());
    v["sceneId"] = json!("static-fixture");
    fs::write(&input, pack(&v, PNG, &[], "")?)?;
    let scene = catalog.install(&input)?;
    assert_eq!(scene.scene_id, "static-fixture");
    let catalog = SceneCatalog::open(&dir);
    assert_eq!(catalog.list().len(), 1);
    assert_eq!(catalog.asset("static-fixture", false)?, PNG);
    assert!(catalog.asset("static-fixture", true).is_err());
    fs::remove_dir_all(dir)?;
    Ok(())
}
