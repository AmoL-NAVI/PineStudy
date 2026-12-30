//! Scene v1 is data only. Never unpack archive paths or pass a path to the webview.
use anyhow::{anyhow, ensure, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    io::{Cursor, Read, Write},
    path::{Path, PathBuf},
};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

const M: usize = 1 << 20;
const MAX: usize = 32 * M;
const LIMIT: usize = 32;
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Scene {
    schema: u8,
    pub scene_id: String,
    scene_version: String,
    name: String,
    preview: String,
    fallback: String,
    credit: String,
    license: String,
    width: u32,
    height: u32,
    anchor: [f64; 2],
    safe: [u16; 4],
    scale: Vec<u8>,
    sha256: String,
    theme: Theme,
    #[serde(skip_serializing_if = "Option::is_none")]
    animation: Option<Animation>,
    #[serde(default, skip_serializing, rename = "authoring")]
    _authoring: Option<serde_json::Value>,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Theme {
    paper: String,
    mist: String,
    ink: String,
    accent: String,
}
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Animation {
    file: String,
    frames: u32,
    fps: u32,
    duration_ms: u32,
    #[serde(rename = "loop")]
    looping: bool,
    sha256: String,
}
fn slug(s: &str) -> bool {
    (1..=48).contains(&s.len())
        && s.starts_with(|c: char| c.is_ascii_lowercase())
        && s.bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}
fn hash(b: &[u8]) -> String {
    Sha256::digest(b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}
fn text(s: &str, max: usize) -> bool {
    !s.trim().is_empty()
        && s.chars().count() <= max
        && !s
            .chars()
            .any(|c| c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
}
fn asset(s: &str, ext: &str) -> bool {
    s.strip_suffix(ext).is_some_and(|n| {
        (1..=64).contains(&n.len())
            && n.bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
    })
}
impl Scene {
    pub fn footprint(&self) -> (i32, i32) {
        let [t, r, b, l] = self.safe;
        (
            self.width as i32 + l as i32 + r as i32,
            self.height as i32 + t as i32 + b as i32,
        )
    }
    pub fn scale(&self, request: i32) -> i32 {
        self.scale
            .iter()
            .map(|&s| s as i32)
            .filter(|&s| s <= request)
            .max()
            .unwrap_or(1)
    }
    fn validate(&self) -> Result<()> {
        let v = &self.scene_version;
        ensure!(
            self.schema == 1
                && slug(&self.scene_id)
                && v.len() <= 32
                && v.split('.').count() == 3
                && v.split('.')
                    .all(|x| x.parse::<u32>().is_ok_and(|n| x == n.to_string())),
            "场景 ID、协议或版本错误"
        );
        ensure!(
            text(&self.name, 48) && text(&self.credit, 256) && text(&self.license, 96),
            "缺少有效名称、作者或许可"
        );
        let t = &self.theme;
        ensure!(
            [&t.paper, &t.mist, &t.ink, &t.accent]
                .iter()
                .all(|s| s.len() == 7
                    && s.starts_with('#')
                    && s.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)),
            "主题色无效"
        );
        ensure!(
            (1..=1024).contains(&self.width)
                && (1..=1024).contains(&self.height)
                && self.anchor.iter().all(|x| (0.0..=1.).contains(x))
                && self.safe.iter().all(|&x| x <= 128)
                && self.scale.first() == Some(&1)
                && self.scale.windows(2).all(|x| x[0] < x[1])
                && self.scale.last() <= Some(&8),
            "场景尺寸、锚点、安全边距或倍率无效"
        );
        ensure!(
            self.preview == self.fallback && asset(&self.preview, ".png"),
            "v1 预览与静图须使用同一根目录 PNG"
        );
        if let Some(a) = &self.animation {
            ensure!(
                asset(&a.file, ".webp")
                    && a.looping
                    && (2..=240).contains(&a.frames)
                    && (1..=24).contains(&a.fps)
                    && a.duration_ms as u64 * a.fps as u64 == a.frames as u64 * 1000
                    && self.width * self.height * a.frames <= 32 * M as u32,
                "动画参数或像素预算无效"
            );
        }
        Ok(())
    }
}
fn png_image(s: &Scene, bytes: &[u8]) -> Result<()> {
    ensure!(hash(bytes) == s.sha256, "预览摘要不符");
    let mut dec = png::Decoder::new(Cursor::new(bytes));
    dec.set_limits(png::Limits { bytes: 8 * M });
    dec.set_ignore_text_chunk(true);
    dec.set_ignore_iccp_chunk(true);
    let mut reader = dec.read_info()?;
    let i = reader.info();
    ensure!(
        i.width == s.width
            && i.height == s.height
            && i.animation_control.is_none()
            && i.bit_depth == png::BitDepth::Eight
            && i.color_type == png::ColorType::Rgba,
        "预览须为同尺寸 RGBA8 静态 PNG"
    );
    reader.next_frame(&mut vec![0; (s.width * s.height * 4) as usize])?;
    reader.finish()?;
    Ok(())
}
fn le3(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], 0])
}
fn le4(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}
fn chunk<'a>(rest: &mut &'a [u8], tag: &[u8]) -> Result<&'a [u8]> {
    ensure!(rest.len() >= 8 && &rest[..4] == tag, "WebP 块错误");
    let n = le4(&rest[4..]) as usize;
    ensure!(n <= 8 * M && rest.len() >= 8 + n + (n % 2), "WebP 块越界");
    let part = &rest[8..8 + n];
    *rest = &rest[8 + n + (n % 2)..];
    Ok(part)
}
// Narrow lossless profile. Bound even the coded dimensions inside each frame.
fn webp(s: &Scene, a: &Animation, b: &[u8]) -> Result<()> {
    ensure!(
        hash(b) == a.sha256
            && b.len() >= 12
            && &b[..4] == b"RIFF"
            && &b[8..12] == b"WEBP"
            && le4(&b[4..]) as usize == b.len() - 8,
        "WebP 摘要或长度不符"
    );
    let mut rest = &b[12..];
    let h = chunk(&mut rest, b"VP8X")?;
    ensure!(
        h.len() == 10
            && h[..4] == [0x12, 0, 0, 0]
            && le3(&h[4..]) + 1 == s.width
            && le3(&h[7..]) + 1 == s.height,
        "透明动画尺寸错误"
    );
    let anim = chunk(&mut rest, b"ANIM")?;
    ensure!(anim.len() == 6 && anim[4..] == [0, 0], "仅接受无限循环动画");
    let mut ms = 0;
    for _ in 0..a.frames {
        let f = chunk(&mut rest, b"ANMF")?;
        ensure!(f.len() >= 16 && f[15] <= 3, "动画帧头错误");
        let w = le3(&f[6..]) + 1;
        let h = le3(&f[9..]) + 1;
        let duration = le3(&f[12..]);
        ensure!(
            le3(f) * 2 + w <= s.width
                && le3(&f[3..]) * 2 + h <= s.height
                && (duration * a.fps).abs_diff(1000) < a.fps,
            "帧越界或帧时长错误"
        );
        ms += duration;
        let mut sub = &f[16..];
        let img = chunk(&mut sub, b"VP8L")?;
        ensure!(
            sub.is_empty() && img.len() > 5 && img[0] == 0x2f,
            "须使用无损 WebP 帧"
        );
        let bits = le4(&img[1..]);
        ensure!(
            bits >> 29 == 0 && (bits & 16383) + 1 == w && ((bits >> 14) & 16383) + 1 == h,
            "帧内部尺寸错误"
        );
    }
    ensure!(rest.is_empty() && ms == a.duration_ms, "帧数或总时长错误");
    Ok(())
}

fn path_ok(path: &str) -> bool {
    path.len() <= 240
        && !path.contains(['\\', ':'])
        && path.split('/').all(|p| {
            let stem = p.split('.').next().unwrap_or("").to_ascii_uppercase();
            text(p, 120)
                && !matches!(p, "." | "..")
                && !p.ends_with([' ', '.'])
                && !matches!(stem.as_str(), "AUX" | "CON" | "PRN" | "NUL")
                && !(stem.len() == 4
                    && (stem.starts_with("COM") || stem.starts_with("LPT"))
                    && stem.as_bytes()[3].is_ascii_digit())
        })
}
fn directory(b: &[u8]) -> Result<ZipArchive<Cursor<&[u8]>>> {
    ensure!((22..=MAX).contains(&b.len()), "压缩包上限 32 MiB");
    let end = b.len() - 22;
    let e = &b[end..];
    let count = u16::from_le_bytes([e[10], e[11]]) as usize;
    let central = le4(&e[16..]) as usize;
    ensure!(
        &e[..4] == b"PK\x05\x06"
            && e[4..8] == [0; 4]
            && e[8..10] == e[10..12]
            && e[20..] == [0; 2]
            && (1..=512).contains(&count)
            && le4(&e[12..]) <= M as u32
            && central + le4(&e[12..]) as usize == end,
        "需要标准单卷 ZIP，最多 512 项，不支持注释或 ZIP64"
    );
    let mut z = ZipArchive::new(Cursor::new(b))?;
    ensure!(
        z.len() == count && !z.has_overlapping_files()?,
        "条目重名或重叠"
    );
    let mut names = HashSet::new();
    let mut total = 0;
    for i in 0..count {
        let f = z.by_index(i)?;
        let name = f.name();
        let start = f.header_start() as usize;
        ensure!(
            path_ok(name)
                && f.name_raw() == name.as_bytes()
                && names.insert(name.to_lowercase())
                && !f.encrypted()
                && matches!(
                    f.compression(),
                    CompressionMethod::Stored | CompressionMethod::Deflated
                )
                && matches!(f.unix_mode().unwrap_or(0) & 0o170000, 0 | 0o100000),
            "不安全的路径、类型或重名条目"
        );
        ensure!(
            start < central
                && start + 30 + name.len() <= central
                && b[start..start + 4] == *b"PK\x03\x04"
                && u16::from_le_bytes(b[start + 26..start + 28].try_into()?) as usize == name.len()
                && &b[start + 30..start + 30 + name.len()] == name.as_bytes()
                && f.data_start() <= central as u64
                && f.compressed_size() <= central as u64 - f.data_start(),
            "ZIP 文件头冲突"
        );
        ensure!(
            f.size() <= 16 * M as u64 && f.size() <= f.compressed_size() * 128 + 4096,
            "单项过大或压缩比异常"
        );
        total += f.size();
        ensure!(total <= 96 * M as u64, "解压预算超限");
    }
    Ok(z)
}
fn read(z: &mut ZipArchive<Cursor<&[u8]>>, name: &str, limit: usize) -> Result<Vec<u8>> {
    let f = z.by_name(name).with_context(|| format!("缺少 {name}"))?;
    let expected = f.size() as usize;
    ensure!(expected > 0 && expected <= limit, "场景资源大小无效");
    let mut data = Vec::new();
    f.take(expected as u64 + 1).read_to_end(&mut data)?;
    ensure!(data.len() == expected, "场景资源截断");
    Ok(data)
}
struct Package {
    scene: Scene,
    preview: Vec<u8>,
    animation: Option<Vec<u8>>,
    notices: Vec<(String, Vec<u8>)>,
}
impl Package {
    fn parse(b: &[u8]) -> Result<Self> {
        let mut z = directory(b)?;
        let scene: Scene = serde_json::from_slice(&read(&mut z, "manifest.json", 16384)?)?;
        scene.validate()?;
        let preview = read(&mut z, &scene.preview, 2 * M)?;
        png_image(&scene, &preview)?;
        let animation = if let Some(a) = &scene.animation {
            let data = read(&mut z, &a.file, 8 * M)?;
            webp(&scene, a, &data)?;
            Some(data)
        } else {
            None
        };
        let mut notices = vec![];
        for name in [
            "LICENSE.txt",
            "LICENSE-PixMint.txt",
            "PIXMINT-LICENSE.txt",
            "NOTICE.txt",
        ] {
            if z.index_for_name(name).is_some() {
                let data = read(&mut z, name, 65536)?;
                ensure!(
                    !std::str::from_utf8(&data)?.trim().is_empty(),
                    "许可文本为空"
                );
                notices.push((name.into(), data));
            }
        }
        ensure!(
            notices.iter().any(|(n, _)| n != "NOTICE.txt"),
            "缺少许可全文 LICENSE.txt"
        );
        if scene.license == "LicenseRef-MITNC-1.0" {
            ensure!(
                notices.iter().any(|(_, b)| b.as_slice()
                    == include_bytes!("../../public/scenes/lamplight/LICENSE-PixMint.txt")),
                "PixMint 许可不完整"
            );
        }
        Ok(Self {
            scene,
            preview,
            animation,
            notices,
        })
    }
    fn compact(&self) -> Result<Vec<u8>> {
        let mut z = ZipWriter::new(Cursor::new(Vec::new()));
        let s = &self.scene;
        let mut add = |name: &str, data: &[u8]| -> Result<()> {
            z.start_file(
                name,
                SimpleFileOptions::default().compression_method(CompressionMethod::Stored),
            )?;
            z.write_all(data)?;
            Ok(())
        };
        add("manifest.json", &serde_json::to_vec(s)?)?;
        add(&s.preview, &self.preview)?;
        if let (Some(a), Some(data)) = (&s.animation, &self.animation) {
            add(&a.file, data)?;
        }
        for (n, data) in &self.notices {
            add(n, data)?;
        }
        Ok(z.finish()?.into_inner())
    }
}
fn file(path: &Path, limit: usize) -> Result<Vec<u8>> {
    use std::os::windows::fs::MetadataExt;
    let meta = fs::symlink_metadata(path)?;
    ensure!(
        meta.is_file() && meta.file_attributes() & 0x400 == 0 && meta.len() <= limit as u64,
        "文件过大或非常规文件"
    );
    let mut b = vec![];
    fs::File::open(path)?
        .take(limit as u64 + 1)
        .read_to_end(&mut b)?;
    ensure!(b.len() <= limit, "文件过大");
    Ok(b)
}
pub struct SceneCatalog {
    dir: PathBuf,
    items: BTreeMap<String, Scene>,
    pub skipped: usize,
}
impl SceneCatalog {
    fn regular_dir(&self) -> Result<()> {
        use std::os::windows::fs::MetadataExt;
        let m = fs::symlink_metadata(&self.dir)?;
        ensure!(
            m.is_dir() && m.file_attributes() & 0x400 == 0,
            "场景目录不是普通目录"
        );
        Ok(())
    }
    pub fn open(root: &Path) -> Self {
        let dir = root.join("scenes-v1");
        let mut catalog = Self {
            dir,
            items: BTreeMap::new(),
            skipped: 0,
        };
        if catalog.regular_dir().is_err() {
            return catalog;
        }
        let Ok(entries) = fs::read_dir(&catalog.dir) else {
            return catalog;
        };
        for entry in entries.flatten().take(128) {
            let path = entry.path();
            if !path.extension().is_some_and(|e| e == "pinescene") {
                continue;
            }
            let load = || -> Result<Scene> {
                let s = Package::parse(&file(&path, 11 * M)?)?.scene;
                catalog.check(&s)?;
                ensure!(catalog.path(&s.scene_id) == path, "场景路径错误");
                Ok(s)
            };
            match load() {
                Ok(s) => {
                    catalog.items.insert(s.scene_id.clone(), s);
                }
                Err(_) => catalog.skipped += 1,
            }
        }
        catalog
    }
    fn path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("scene-{id}.pinescene"))
    }
    fn check(&self, s: &Scene) -> Result<()> {
        ensure!(
            // Reserve the retired ID too, so old settings cannot accidentally
            // resolve to an unrelated imported scene.
            !matches!(s.scene_id.as_str(), "lamplight" | "quiet"),
            "不能覆盖内置或历史保留场景 ID"
        );
        if let Some(old) = self.get(&s.scene_id) {
            ensure!(old.scene_version != s.scene_version, "该场景版本已安装");
            anyhow::bail!("同一 ID 已有其他版本，未替换");
        }
        ensure!(self.items.len() < LIMIT, "已达到 32 个本地场景上限");
        Ok(())
    }
    pub fn get(&self, id: &str) -> Option<&Scene> {
        self.items.get(id)
    }
    pub fn list(&self) -> Vec<Scene> {
        self.items.values().cloned().collect()
    }
    pub fn install(&mut self, source: &Path) -> Result<Scene> {
        let p = Package::parse(&file(source, MAX)?)?;
        self.check(&p.scene)?;
        let data = p.compact()?;
        let dest = self.path(&p.scene.scene_id);
        fs::create_dir_all(&self.dir)?;
        self.regular_dir()?;
        let tmp = dest.with_extension(format!("{}.partial", std::process::id()));
        let mut writer = fs::File::create_new(&tmp)?;
        let save = || -> Result<()> {
            writer.write_all(&data)?;
            writer.sync_all()?;
            drop(writer);
            // Same-volume atomic publish. No MOVEFILE_REPLACE_EXISTING.
            use std::os::windows::ffi::OsStrExt;
            use windows_sys::Win32::Storage::FileSystem::{MoveFileExW, MOVEFILE_WRITE_THROUGH};
            let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<u16>>();
            if unsafe {
                MoveFileExW(
                    wide(&tmp).as_ptr(),
                    wide(&dest).as_ptr(),
                    MOVEFILE_WRITE_THROUGH,
                )
            } == 0
            {
                return Err(std::io::Error::last_os_error())
                    .context("无法保存场景，请检查重名或磁盘权限");
            }
            Ok(())
        };
        let result = save();
        let _ = fs::remove_file(&tmp);
        result?;
        self.items.insert(p.scene.scene_id.clone(), p.scene.clone());
        Ok(p.scene)
    }
    pub fn asset(&self, id: &str, motion: bool) -> Result<Vec<u8>> {
        self.regular_dir()?;
        let s = self.get(id).ok_or_else(|| anyhow!("场景不存在"))?;
        let data = file(&self.path(&s.scene_id), 11 * M)?;
        let mut z = directory(&data)?;
        let (name, digest, limit) = if motion {
            let a = s.animation.as_ref().context("静态场景")?;
            (&a.file, &a.sha256, 8 * M)
        } else {
            (&s.preview, &s.sha256, 2 * M)
        };
        let bytes = read(&mut z, name, limit)?;
        ensure!(&hash(&bytes) == digest, "场景资源已变更");
        Ok(bytes)
    }
}
