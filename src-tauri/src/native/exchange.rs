//! A length-delimited JSON manifest plus content-addressed original bytes.
//! No extraction, archive paths, embedded SQL, schedules or executable templates.
use super::*;
use std::{
    fs::{File, OpenOptions},
    io::{Read, Write},
    path::Path,
    time::Instant,
};

const MAGIC: &[u8] = b"PINECARD";
const MAX: usize = 256 << 20;
const MANIFEST: usize = 64 << 20;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Blob {
    digest: String,
    size: usize,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: u8,
    origins: Vec<Origin>,
    models: Vec<(String, Value)>,
    notes: Vec<NativeNote>,
    cards: Vec<Entry>,
    blobs: Vec<Blob>,
}
fn digest(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
fn valid_path(s: &str) -> bool {
    s.len() <= 1024
        && s.split("::").count() <= 16
        && s.split("::")
            .all(|p| !p.trim().is_empty() && p.len() <= 256 && !p.chars().any(char::is_control))
}
fn budget(t: Instant) -> Result<()> {
    ensure!(t.elapsed().as_secs() < 45, "解析原生包超时");
    Ok(())
}

pub fn inspect(path: &Path) -> Result<Batch> {
    let t = Instant::now();
    let mut data = Vec::new();
    ensure!(
        path.is_file()
            && path
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("pinecards")),
        "请选择松灯原生卡包"
    );
    File::open(path)?
        .take(MAX as u64 + 1)
        .read_to_end(&mut data)?;
    ensure!(
        (76..=MAX).contains(&data.len()) && data.starts_with(MAGIC),
        "原生包头或大小无效"
    );
    let len = u32::from_le_bytes(data[8..12].try_into()?) as usize;
    ensure!(len <= MANIFEST && 76 + len <= data.len(), "清单长度超限");
    let raw = &data[76..76 + len];
    ensure!(hash(raw).as_bytes() == &data[12..76], "原生清单摘要不符");
    let mut manifest: Manifest = serde_json::from_slice(raw)?;
    ensure!(manifest.version == VERSION, "暂不支持的原生格式版本");
    ensure!(
        (1..=100000).contains(&manifest.cards.len())
            && manifest.notes.len() <= manifest.cards.len()
            && manifest.origins.len() <= 4096
            && manifest.models.len() <= 4096
            && manifest.blobs.len() <= 10000,
        "原生包条目数超限"
    );
    let file = path.file_name().unwrap_or_default().to_string_lossy();
    let mut assets = BTreeMap::new();
    let mut pos = 76 + len;
    for blob in manifest.blobs {
        budget(t)?;
        ensure!(
            blob.size <= 16 << 20 && pos + blob.size <= data.len(),
            "媒体长度不符"
        );
        let bytes = &data[pos..pos + blob.size];
        pos += blob.size;
        ensure!(
            hash(bytes) == blob.digest && !assets.contains_key(&blob.digest),
            "媒体摘要不符或重复"
        );
        let (mime, preview) = media::mime(bytes);
        assets.insert(
            blob.digest.clone(),
            Asset {
                digest: blob.digest,
                mime,
                data: bytes.to_vec(),
                preview,
            },
        );
    }
    ensure!(pos == data.len(), "存在未登记数据");
    let mut indices = HashMap::new();
    let mut seen = HashSet::new();
    let mut total = 0;
    for o in &manifest.origins {
        ensure!(
            digest(&o.digest)
                && !indices.contains_key(&o.digest)
                && o.file.len() <= 1024
                && o.format.len() <= 128
                && !o.file.contains(['\\', '/', '\0']),
            "无效来源"
        );
        let mut index = MediaIndex::new();
        let mut names = HashSet::new();
        for m in &o.links {
            total += 1;
            ensure!(
                total <= 10000 && media::safe_name(&m.name) && names.insert(m.name.to_lowercase()),
                "媒体名冲突、超限或不安全"
            );
            let a = assets.get(&m.digest).context("来源引用了缺失的媒体")?;
            seen.insert(&m.digest);
            if !a.mime.is_empty() {
                index.insert(m.name.clone(), (m.digest.clone(), a.data.len()));
            }
        }
        indices.insert(o.digest.clone(), index);
    }

    let mut models = HashMap::new();
    let mut scripted = 0;
    for (id, model) in manifest.models {
        let raw = model.to_string();
        ensure!(
            hash(raw.as_bytes()) == id && raw.len() <= 16 << 20 && !models.contains_key(&id),
            "原模型摘要不符或重复"
        );
        if raw.to_ascii_lowercase().contains("<script") {
            scripted += 1
        }
        models.insert(id, model);
    }
    let mut notes = BTreeMap::new();
    let mut guids = HashSet::new();
    for n in manifest.notes {
        let p = &n.provenance;
        ensure!(
            n.version == VERSION
                && n.id == p.note_id()
                && !p.guid.trim().is_empty()
                && p.guid.len() <= 256
                && !p.guid.chars().any(char::is_control)
                && guids.insert(p.guid.clone()),
            "原生笔记身份无效或重复"
        );
        ensure!(
            n.markdown.len() <= 1 << 20
                && n.fields.to_string().len() <= 8 << 20
                && n.tags.join(" ").len() <= 16384
                && n.tags
                    .iter()
                    .all(|s| !s.is_empty() && !s.chars().any(char::is_whitespace)),
            "笔记字段超限或标签无效"
        );
        match p.source.as_str() {
            "anki" => ensure!(
                p.model.as_ref().is_some_and(|k| models.contains_key(k))
                    && p.package.as_ref().is_some_and(|k| indices.contains_key(k))
                    && p.fingerprint.as_deref().is_some_and(digest)
                    && n.fields
                        .as_array()
                        .is_some_and(|a| a.len() <= 128 && a.iter().all(Value::is_string)),
                "来源或原始字段不完整"
            ),
            "local" | "sample" => ensure!(
                p.model.is_none()
                    && p.fingerprint.is_none()
                    && p.package.is_none()
                    && n.fields.is_object(),
                "本地来源不匹配"
            ),
            _ => anyhow::bail!("不支持的来源"),
        }
        notes.insert(n.id.clone(), n);
    }
    let empty = MediaIndex::new();
    let mut ids = HashSet::new();
    let mut used = HashSet::new();
    for e in &mut manifest.cards {
        budget(t)?;
        let c = &mut e.card;
        let n = notes.get(&c.note).context("卡片没有对应笔记")?;
        let p = &n.provenance;
        ensure!(
            valid_path(&e.deck)
                && c.version == VERSION
                && (0..=65534).contains(&c.ordinal)
                && c.id == p.card_id(c.ordinal)
                && ids.insert(c.id.clone()),
            "卡片身份、牌组或序号无效"
        );
        ensure!(
            c.issue.len() <= 1024
                && c.trace.len() <= 1024
                && c.draft.key.len() <= 64
                && serde_json::to_vec(&c)?.len() <= 8 << 20,
            "卡片超限"
        );
        used.insert(&c.note);
        let idx = p.package.as_ref().map(|s| &indices[s]).unwrap_or(&empty);
        let mut local = MediaIndex::new();
        for m in c.refs() {
            if !idx.contains_key(&m.name) {
                let a = assets.get(&m.digest).context("缺失本地图片")?;
                ensure!(
                    library::local_name(&m.name, &m.digest, a.mime) && a.data.len() <= 4 << 20,
                    "本地附件名称或格式无效"
                );
                seen.insert(&m.digest);
                local.insert(m.name.clone(), (m.digest.clone(), a.data.len()));
            }
        }
        let idx = if local.is_empty() {
            idx
        } else {
            for m in c.refs() {
                if let Some(data) = idx.get(&m.name) {
                    local.insert(m.name.clone(), data.clone());
                }
            }
            &local
        };
        // Neither a block tag, answer nor an image reference is trusted on input.
        let mut rebuilt = NativeCard::build(
            p,
            c.ordinal,
            c.draft.clone(),
            c.trace.clone(),
            c.edited,
            idx,
        );
        if !c.issue.is_empty() {
            rebuilt.hold(c.issue.clone())
        }
        ensure!(rebuilt == *c, "卡片内容块、修复标志或媒体与原生草稿不一致");
    }
    ensure!(seen.len() == assets.len(), "未登记媒体");
    ensure!(used.len() == notes.len(), "存在未关联笔记");
    let mut batch = Batch {
        digest: hash(&data),
        origins: manifest.origins,
        assets,
        models,
        notes,
        cards: manifest.cards,
        report: json!({"file":file,"format":"PineStudy v1","history":0,"scripted":scripted,"missing":0}),
    };
    batch.summarize();
    budget(t)?;
    Ok(batch)
}

pub fn write(db: &Connection, deck: i64, dir: &Path, now: i64) -> Result<Value> {
    let snap = db.unchecked_transaction()?;
    let mut st=snap.prepare(&format!("{} SELECT b.body,c.marked,c.suspended,t.path,n.source,n.guid,n.model,n.package,n.fingerprint,n.fields,n.markdown,n.tags
        FROM cards c JOIN notes n ON n.id=c.note_id JOIN tree t ON t.id=c.deck_id JOIN native_cards b ON b.card_id=c.id
        WHERE c.deck_id IN scope AND c.deleted=0 ORDER BY b.uid",crate::catalog::TREE))?;
    let mut rows = st.query([deck])?;
    let mut cards = vec![];
    let mut notes = BTreeMap::new();
    let mut models = BTreeMap::new();
    let mut files: BTreeMap<String, HashSet<String>> = BTreeMap::new();
    let mut bytes = 0;
    while let Some(r) = rows.next()? {
        let body: String = r.get(0)?;
        bytes += body.len();
        ensure!(
            bytes <= MANIFEST && cards.len() < 100000,
            "导出过大，请选择子牌组"
        );
        let card: NativeCard = serde_json::from_str(&body)?;
        let p = library::provenance(r)?;
        ensure!(
            card.id == p.card_id(card.ordinal) && card.note == p.note_id(),
            "卡片身份不一致"
        );
        if let Some(pkg) = &p.package {
            let names = files.entry(pkg.clone()).or_default();
            names.extend(card.refs().iter().map(|m| m.name.clone()));
            names.extend(media::links(&card.draft.front));
            names.extend(media::links(&card.draft.back));
        }
        if !notes.contains_key(&card.note) {
            let raw: String = r.get(9)?;
            if let Some(pkg) = &p.package {
                let fields: Vec<String> = serde_json::from_str(&raw)?;
                for f in fields {
                    files.get_mut(pkg).unwrap().extend(media::links(&f));
                }
            }
            if let Some(key) = &p.model {
                if !models.contains_key(key) {
                    let model: String =
                        snap.query_row("SELECT config FROM models WHERE digest=?", [key], |r| {
                            r.get(0)
                        })?;
                    bytes += model.len();
                    models.insert(key.clone(), serde_json::from_str::<Value>(&model)?);
                }
            }
            let markdown: String = r.get(10)?;
            let tags: String = r.get(11)?;
            bytes += raw.len() + tags.len() + markdown.len();
            notes.insert(
                card.note.clone(),
                NativeNote {
                    version: VERSION,
                    id: card.note.clone(),
                    provenance: p,
                    fields: serde_json::from_str(&raw)?,
                    tags: serde_json::from_str(&tags)?,
                    markdown,
                },
            );
        }
        cards.push(Entry {
            card,
            deck: r.get(3)?,
            marked: r.get(1)?,
            suspended: r.get(2)?,
        });
    }
    ensure!(!cards.is_empty(), "所选范围没有可导出的卡片");
    let mut origins = vec![];
    let mut blobs = BTreeMap::new();
    for e in &cards {
        for m in e.card.refs() {
            if !blobs.contains_key(&m.digest) {
                let size = snap.query_row(
                    "SELECT length(data) FROM assets WHERE digest=?",
                    [&m.digest],
                    |r| r.get::<_, usize>(0),
                )?;
                blobs.insert(m.digest.clone(), size);
            }
        }
    }
    let mut count = 0;
    for (pkg, names) in files {
        let (file, format) = snap.query_row(
            "SELECT filename,format FROM packages WHERE digest=?",
            [&pkg],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let whole=!snap.prepare(&format!("{} SELECT 1 FROM cards c JOIN notes n ON n.id=c.note_id WHERE n.package=?2 AND (c.deleted=1 OR c.deck_id NOT IN scope) LIMIT 1",crate::catalog::TREE))?.exists(params![deck,pkg])?;
        let mut media=snap.prepare("SELECT name,digest,length(a.data) FROM package_media m JOIN assets a USING(digest) WHERE package=? ORDER BY name")?;
        let mut rows = media.query([&pkg])?;
        let mut links = vec![];
        while let Some(r) = rows.next()? {
            let name: String = r.get(0)?;
            if !whole && !names.contains(&name) {
                continue;
            }
            let digest: String = r.get(1)?;
            blobs.insert(digest.clone(), r.get::<_, usize>(2)?);
            links.push(MediaRef { name, digest });
            count += 1;
            ensure!(count <= 10000, "媒体过多，请选择子牌组");
        }
        origins.push(Origin {
            digest: pkg,
            file,
            format,
            links,
        });
    }
    let manifest = Manifest {
        version: VERSION,
        origins,
        models: models.into_iter().collect(),
        notes: notes.into_values().collect(),
        cards,
        blobs: blobs
            .into_iter()
            .map(|(digest, size)| Blob { digest, size })
            .collect(),
    };
    let raw = serde_json::to_vec(&manifest)?;
    ensure!(
        raw.len() <= MANIFEST
            && 76 + raw.len() + manifest.blobs.iter().map(|m| m.size).sum::<usize>() <= MAX,
        "原生包过大，请选择子牌组"
    );
    let path = dir.join(format!("PineStudy-{now}.pinecards"));
    let tmp = dir.join(format!("PineStudy-{now}.partial.pinecards"));
    let mut out = OpenOptions::new().create_new(true).write(true).open(&tmp)?;
    let result = (|| -> Result<()> {
        out.write_all(MAGIC)?;
        out.write_all(&(raw.len() as u32).to_le_bytes())?;
        out.write_all(hash(&raw).as_bytes())?;
        out.write_all(&raw)?;
        for b in &manifest.blobs {
            let bytes: Vec<u8> =
                snap.query_row("SELECT data FROM assets WHERE digest=?", [&b.digest], |r| {
                    r.get(0)
                })?;
            ensure!(hash(&bytes) == b.digest, "媒体内容与摘要不符");
            out.write_all(&bytes)?;
        }
        out.sync_all()?;
        drop(out);
        // Do not publish a package the installed version cannot read.
        inspect(&tmp)?;
        std::fs::hard_link(&tmp, &path)?;
        Ok(())
    })();
    let _ = std::fs::remove_file(tmp);
    result?;
    Ok(
        json!({"file":path,"cards":manifest.cards.len(),"media":manifest.blobs.len(),"skipped":0,"reduced":0}),
    )
}
