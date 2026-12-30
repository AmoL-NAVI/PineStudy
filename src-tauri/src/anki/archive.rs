use super::*;
use prost::Message;
use serde::de::{MapAccess, Visitor};
use std::{
    io::{Cursor, Read},
    time::Instant,
};
use zip::ZipArchive;
const MB: usize = 1 << 20;
pub const MAX: usize = 256 * MB;
pub fn budget(start: Instant) -> Result<()> {
    ensure!(start.elapsed().as_secs() < 45, "卡包解析超过 45 秒");
    Ok(())
}
#[derive(Message)]
struct Metadata {
    #[prost(uint32, tag = "1")]
    version: u32,
}
#[derive(Message)]
struct MediaMap {
    #[prost(message, repeated, tag = "1")]
    entries: Vec<Entry>,
}
#[derive(Message)]
struct Entry {
    #[prost(string, tag = "1")]
    name: String,
    #[prost(uint32, tag = "2")]
    size: u32,
    #[prost(bytes, tag = "3")]
    sha1: Vec<u8>,
}
struct Legacy;
impl<'de> Visitor<'de> for Legacy {
    type Value = Vec<(String, Entry)>;
    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("媒体索引")
    }
    fn visit_map<M: MapAccess<'de>>(
        self,
        mut map: M,
    ) -> std::result::Result<Self::Value, M::Error> {
        let mut out = vec![];
        while let Some((key, name)) = map.next_entry::<String, String>()? {
            if out.len() >= 10000 {
                return Err(serde::de::Error::custom("媒体过多"));
            }
            out.push((
                key,
                Entry {
                    name,
                    ..Default::default()
                },
            ));
        }
        Ok(out)
    }
}
use crate::native::media::safe_name;
fn numeric(s: &str) -> bool {
    s.parse::<u32>().is_ok_and(|n| n.to_string() == s)
}
fn inflate(mut reader: impl Read, cap: usize, start: Instant) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    let mut chunk = [0; 32768];
    loop {
        budget(start)?;
        let n = reader.read(&mut chunk)?;
        if n == 0 {
            return Ok(data);
        }
        ensure!(data.len() + n <= cap, "解压超过大小或压缩比限制");
        data.extend_from_slice(&chunk[..n]);
    }
}
pub fn unpack(bytes: &[u8], start: Instant) -> Result<(String, Vec<u8>, BTreeMap<String, Asset>)> {
    // Restrict the directory before allocating entries. No multi-disk or ZIP64.
    ensure!(bytes.len() >= 22 && bytes.len() <= MAX, "ZIP 大小无效");
    let end = bytes[bytes.len().saturating_sub(65557)..]
        .windows(4)
        .rposition(|x| x == b"PK\x05\x06")
        .context("缺少 ZIP 目录")?
        + bytes.len().saturating_sub(65557);
    let tail = &bytes[end..];
    ensure!(
        tail.len() >= 22
            && tail[4..8] == [0; 4]
            && tail[8..10] == tail[10..12]
            && tail.len() == 22 + u16::from_le_bytes([tail[20], tail[21]]) as usize,
        "不支持分卷或异常 ZIP"
    );
    let count = u16::from_le_bytes([tail[10], tail[11]]) as usize;
    ensure!(
        (1..=10000).contains(&count)
            && u32::from_le_bytes(tail[12..16].try_into()?) <= 4 * MB as u32,
        "ZIP 条目或目录过大"
    );
    let mut z = ZipArchive::new(Cursor::new(bytes))?;
    ensure!(
        z.len() == count && !z.has_overlapping_files()?,
        "ZIP 重名或数据重叠"
    );
    let mut names = HashSet::new();
    let mut total = 0;
    for i in 0..count {
        let f = z.by_index(i)?;
        let name = f.name();
        ensure!(
            safe_name(name)
                && names.insert(name.to_lowercase())
                && (matches!(
                    name,
                    "meta"
                        | "media"
                        | "collection.anki2"
                        | "collection.anki21"
                        | "collection.anki21b"
                ) || numeric(name))
                && f.name_raw() == name.as_bytes()
                && !f.encrypted()
                && matches!(f.unix_mode().unwrap_or(0) & 0o170000, 0 | 0o100000),
            "危险、重复或非标准 ZIP 条目"
        );
        let offset = f.header_start() as usize;
        ensure!(
            offset < end
                && offset + 30 + name.len() <= end
                && bytes[offset..offset + 4] == *b"PK\x03\x04"
                && u16::from_le_bytes([bytes[offset + 26], bytes[offset + 27]]) as usize
                    == name.len()
                && &bytes[offset + 30..offset + 30 + name.len()] == name.as_bytes(),
            "ZIP 文件头不一致"
        );
        let limit = match name {
            "meta" => 4096,
            "media" => 4 * MB,
            n if n.starts_with("collection.") => 96 * MB,
            _ => 16 * MB,
        };
        ensure!(
            f.size() <= limit as u64 && f.size() <= f.compressed_size().saturating_mul(200),
            "ZIP 单项过大或压缩比超过 200"
        );
        total += f.size() as usize;
        ensure!(total <= MAX, "ZIP 展开总量过大");
    }
    let mut expanded = 0;
    let mut get = |name: &str, modern: bool, limit: usize| -> Result<Vec<u8>> {
        let mut f = z
            .by_name(name)
            .with_context(|| format!("包内缺少 {name}"))?;
        let size = f.size() as usize;
        let cap = limit
            .min((f.compressed_size() as usize).saturating_mul(200))
            .min(MAX - expanded);
        let raw = inflate(&mut f, size, start)?;
        ensure!(raw.len() == size, "ZIP 长度不符");
        let data = if modern {
            let mut d = zstd::Decoder::new(&raw[..])?;
            d.window_log_max(26)?;
            inflate(d, cap, start)?
        } else {
            ensure!(size <= cap, "展开总量超限");
            raw
        };
        expanded += data.len();
        Ok(data)
    };
    let ver = if names.contains("meta") {
        Metadata::decode(&get("meta", false, 4096)?[..])?.version
    } else if names.contains("collection.anki21") {
        2
    } else {
        1
    };
    let file = match ver {
        1 => "collection.anki2",
        2 => "collection.anki21",
        3 => "collection.anki21b",
        _ => anyhow::bail!("不支持的包版本 {ver}"),
    };
    ensure!(
        ver == 3 || !names.contains("collection.anki21b"),
        "新版包缺少正确 meta，拒绝读占位库"
    );
    let sql = get(file, ver == 3, 96 * MB)?;
    let map = if names.contains("media") {
        get("media", ver == 3, 4 * MB)?
    } else {
        ensure!(ver != 3, "新版包缺少媒体表");
        b"{}".to_vec()
    };
    let entries = if ver == 3 {
        MediaMap::decode(&map[..])?
            .entries
            .into_iter()
            .enumerate()
            .map(|(i, e)| (i.to_string(), e))
            .collect::<Vec<_>>()
    } else {
        let mut de = serde_json::Deserializer::from_slice(&map);
        let v = serde::Deserializer::deserialize_map(&mut de, Legacy)?;
        de.end()?;
        v
    };
    let mut media = BTreeMap::new();
    let mut seen = HashSet::new();
    for (k, e) in entries {
        ensure!(
            numeric(&k)
                && names.remove(&k)
                && safe_name(&e.name)
                && seen.insert(e.name.to_lowercase()),
            "媒体文件缺少、重名或路径无效"
        );
        let data = get(&k, ver == 3, 16 * MB)?;
        if ver == 3 {
            ensure!(
                data.len() == e.size as usize && sha1::Sha1::digest(&data)[..] == e.sha1,
                "媒体长度或 SHA-1 不符"
            );
        }
        let (mime, preview) = super::media::mime(&data);
        media.insert(
            e.name,
            Asset {
                digest: hash(&data),
                mime,
                data,
                preview,
            },
        );
    }
    ensure!(!names.iter().any(|x| numeric(x)), "存在未登记的媒体");
    budget(start)?;
    Ok((file.into(), sql, media))
}
