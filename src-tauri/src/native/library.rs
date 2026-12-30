use super::*;
use base64::prelude::*;

pub fn store(db: &Connection, id: i64, c: &NativeCard) -> Result<()> {
    let body = serde_json::to_string(c)?;
    ensure!(body.len() <= 8 << 20, "转换后的单卡超限");
    ensure!(db.prepare_cached("INSERT INTO native_cards(card_id,uid,body) VALUES(?,?,?) ON CONFLICT(card_id) DO UPDATE SET body=excluded.body WHERE uid=excluded.uid")?
        .execute(params![id,c.id,body])?==1,"原生卡片身份不符");
    Ok(())
}
fn index(db: &Connection, package: Option<&str>) -> Result<MediaIndex> {
    let mut st=db.prepare_cached("SELECT m.name,m.digest,length(a.data) FROM package_media m JOIN assets a USING(digest) WHERE m.package=? AND a.mime<>''")?;
    let mut map = BTreeMap::new();
    let mut rows = st.query([package])?;
    while let Some(r) = rows.next()? {
        map.insert(r.get(0)?, (r.get(1)?, r.get(2)?));
    }
    Ok(map)
}
pub fn provenance(row: &rusqlite::Row<'_>) -> rusqlite::Result<Provenance> {
    Ok(Provenance {
        source: row.get("source")?,
        guid: row.get("guid")?,
        model: row.get("model")?,
        package: row.get("package")?,
        fingerprint: row.get("fingerprint")?,
    })
}
pub fn migrate(db: &Connection) -> Result<()> {
    let mut st=db.prepare("SELECT c.id,c.template_ordinal,c.face,c.edited,c.issue,n.source,n.guid,n.model,n.package,n.fingerprint,n.fields
        FROM cards c JOIN notes n ON n.id=c.note_id ORDER BY c.id")?;
    let mut rows = st.query([])?;
    let mut models = HashMap::new();
    let mut media = HashMap::new();
    while let Some(r) = rows.next()? {
        let p = provenance(r)?;
        let id: i64 = r.get(0)?;
        let ord: i64 = r.get(1)?;
        let edited: bool = r.get(3)?;
        let old_issue: String = r.get(4)?;
        let raw: String = r.get(10)?;
        let idx = match media.entry(p.package.clone()) {
            std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::hash_map::Entry::Vacant(e) => {
                e.insert(index(db, p.package.as_deref())?)
            }
        };
        let mut c = if let Some(key) = p.model.as_ref().filter(|_| !edited && p.source == "anki") {
            if !models.contains_key(key) {
                let config: String =
                    db.query_row("SELECT config FROM models WHERE digest=?", [key], |r| {
                        r.get(0)
                    })?;
                models.insert(key.clone(), serde_json::from_str::<Value>(&config)?);
            }
            let fields: Vec<String> = serde_json::from_str(&raw)?;
            crate::anki::normalize(&p, &models[key], &fields, ord, idx)
        } else {
            let face = r.get::<_, Option<String>>(2)?.unwrap_or(raw);
            let draft = Draft::from_face(&serde_json::from_str(&face)?);
            NativeCard::build(
                &p,
                ord,
                draft,
                if edited {
                    "已保留本地编辑"
                } else {
                    "本地问答"
                }
                .into(),
                edited,
                idx,
            )
        };
        if !old_issue.is_empty() {
            c.hold(old_issue.clone())
        }
        if c.issue != old_issue {
            db.prepare_cached("UPDATE cards SET issue=? WHERE id=?")?
                .execute(params![c.issue, id])?;
        }
        store(db, id, &c)?;
    }
    Ok(())
}
pub type Uploads = BTreeMap<String, String>;
pub fn local_name(name: &str, digest: &str, mime: &str) -> bool {
    let ext = match mime {
        "image/png" => "png",
        "image/jpeg" => "jpg",
        _ => return false,
    };
    name == format!("pine-{digest}.{ext}")
}
pub fn edit(
    db: &Connection,
    id: i64,
    draft: Draft,
    uploads: Uploads,
) -> Result<(NativeCard, BTreeMap<String, Asset>)> {
    let (p, ord): (Provenance, i64) = if id == 0 {
        (
            Provenance {
                source: "local".into(),
                guid: "preview".into(),
                model: None,
                package: None,
                fingerprint: None,
            },
            0,
        )
    } else {
        db.query_row("SELECT n.source,n.guid,n.model,n.package,n.fingerprint,c.template_ordinal FROM notes n JOIN cards c ON n.id=c.note_id WHERE c.id=? AND c.deleted=0",[id],|r|Ok((provenance(r)?,r.get(5)?)))?
    };
    let mut idx = index(db, p.package.as_deref())?;
    let mut trace = String::from("用户确认 · 本地编辑");
    if id != 0 {
        use rusqlite::OptionalExtension;
        if let Some(body) = db
            .query_row("SELECT body FROM native_cards WHERE card_id=?", [id], |r| {
                r.get::<_, String>(0)
            })
            .optional()?
        {
            // Local attachments must already belong to this card or be explicitly supplied.
            let old: NativeCard = serde_json::from_str(&body)?;
            if old.edited && !old.trace.is_empty() {
                trace = old.trace.clone()
            } else if p.source == "anki" {
                trace = format!("用户确认 · 本地编辑 · 转换时 {}", old.trace);
                if !old.issue.is_empty() {
                    trace.push_str(&format!(" · 已修复 {}", old.issue));
                }
            }
            for m in old.refs() {
                if !idx.contains_key(&m.name) {
                    let size = db.query_row(
                        "SELECT length(data) FROM assets WHERE digest=?",
                        [&m.digest],
                        |r| r.get(0),
                    )?;
                    idx.insert(m.name.clone(), (m.digest.clone(), size));
                }
            }
        }
    }
    ensure!(
        uploads.len() <= 32 && uploads.values().map(String::len).sum::<usize>() <= 12 << 20,
        "本次新增图片过多"
    );
    let mut pending = BTreeMap::new();
    for (name, encoded) in uploads {
        let data = BASE64_STANDARD.decode(encoded)?;
        ensure!(data.len() <= 4 << 20, "新增图片请小于 4 MiB");
        let digest = hash(&data);
        let (mime, preview) = media::mime(&data);
        ensure!(local_name(&name, &digest, mime), "图片格式或摘要无效");
        ensure!(idx.get(&name).is_none_or(|m| m.0 == digest), "图片名称冲突");
        idx.insert(name, (digest.clone(), data.len()));
        pending.insert(
            digest.clone(),
            Asset {
                digest,
                mime,
                data,
                preview,
            },
        );
    }
    let card = NativeCard::build(&p, ord, draft, trace, true, &idx);
    ensure!(card.issue.is_empty(), "{}", card.issue);
    let refs = card.refs();
    pending.retain(|k, _| refs.iter().any(|m| &m.digest == k));
    Ok((card, pending))
}
pub fn images(
    db: &Connection,
    card: &NativeCard,
    pending: &BTreeMap<String, Asset>,
) -> Result<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    let mut st = db.prepare_cached(
        "SELECT mime,coalesce(preview,data) FROM assets WHERE digest=? AND mime<>''",
    )?;
    let mut total = 0;
    for m in card.refs() {
        if out.contains_key(&m.name) {
            continue;
        }
        let (mime, bytes): (String, Vec<u8>) = if let Some(a) = pending.get(&m.digest) {
            (a.mime.into(), a.data.clone())
        } else {
            st.query_row([&m.digest], |r| Ok((r.get(0)?, r.get(1)?)))?
        };
        total += bytes.len();
        ensure!(total <= 24 << 20 && out.len() < 32, "单卡图片超出显示限制");
        out.insert(
            m.name.clone(),
            format!("data:{mime};base64,{}", BASE64_STANDARD.encode(bytes)),
        );
    }
    Ok(out)
}
pub fn render_edit(db: &Connection, id: i64, draft: Draft, uploads: Uploads) -> Result<Value> {
    let (c, pending) = edit(db, id, draft, uploads)?;
    Ok(json!({"native":c,"images":images(db,&c,&pending)?}))
}
