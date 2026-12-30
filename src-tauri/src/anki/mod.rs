mod archive;
pub mod export;
use crate::native::{hash, media};
use crate::native::{
    Asset, Batch, Draft, Entry, MediaIndex, MediaRef, NativeCard, NativeNote, Origin, Provenance,
    VERSION,
};
mod template;
#[cfg(test)]
mod tests;
use anyhow::{ensure, Context, Result};
use prost::Message;
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use sha2::Digest;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    io::Read,
    path::Path,
    time::Instant,
};
mod import;
pub use import::normalize;
#[derive(Message)]
struct TemplateConfig {
    #[prost(string, tag = "1")]
    question: String,
    #[prost(string, tag = "2")]
    answer: String,
}
#[derive(Message)]
struct NoteConfig {
    #[prost(uint32, tag = "1")]
    kind: u32,
}
fn schema(
    db: &Connection,
    modern: bool,
) -> Result<(BTreeMap<String, Value>, BTreeMap<String, Value>)> {
    if !modern {
        let (decks, models): (String, String) =
            db.query_row("SELECT decks,models FROM col LIMIT 1", [], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })?;
        return Ok((
            serde_json::from_str(&decks)?,
            serde_json::from_str(&models)?,
        ));
    }
    let mut decks = BTreeMap::new();
    let mut models = BTreeMap::new();
    let mut st = db.prepare("SELECT id,name FROM decks NOT INDEXED LIMIT 4097")?;
    let mut rows = st.query([])?;
    while let Some(r) = rows.next()? {
        let name = r.get::<_, String>(1)?.replace('\x1f', "::");
        decks.insert(r.get::<_, i64>(0)?.to_string(), json!({"name":name}));
    }
    let mut st = db.prepare("SELECT id,name,config FROM notetypes NOT INDEXED LIMIT 257")?;
    let mut rows = st.query([])?;
    let mut size = 0;
    while let Some(r) = rows.next()? {
        let mid = r.get::<_, i64>(0)?;
        let raw = r.get::<_, Vec<u8>>(2)?;
        let kind = NoteConfig::decode(&raw[..])?.kind;
        let mut fields = vec![];
        let mut templates = vec![];
        let mut fs = db.prepare_cached(
            "SELECT ord,name,config FROM fields NOT INDEXED WHERE ntid=? ORDER BY ord LIMIT 129",
        )?;
        let mut fr = fs.query([mid])?;
        while let Some(f) = fr.next()? {
            let config = f.get::<_, Vec<u8>>(2)?;
            let name = f.get::<_, String>(1)?;
            size += name.len() + config.len();
            ensure!(size < 16 << 20, "模型过大");
            fields.push(json!({"ord":f.get::<_,i64>(0)?,"name":name,"config":base64::Engine::encode(&base64::prelude::BASE64_STANDARD,config)}));
        }
        let mut ts = db.prepare_cached(
            "SELECT ord,name,config FROM templates NOT INDEXED WHERE ntid=? ORDER BY ord LIMIT 129",
        )?;
        let mut tr = ts.query([mid])?;
        while let Some(t) = tr.next()? {
            let config = t.get::<_, Vec<u8>>(2)?;
            let name = t.get::<_, String>(1)?;
            size += config.len() + name.len();
            ensure!(size < 16 << 20, "模板过大");
            let fmt = TemplateConfig::decode(&config[..])?;
            templates.push(json!({"ord":t.get::<_,i64>(0)?,"name":name,"qfmt":fmt.question,"afmt":fmt.answer,"config":base64::Engine::encode(&base64::prelude::BASE64_STANDARD,config)}))
        }
        size += raw.len();
        ensure!(size < 16 << 20, "模型过大");
        models.insert(mid.to_string(),json!({"type":kind,"name":r.get::<_,String>(1)?,"config":base64::Engine::encode(&base64::prelude::BASE64_STANDARD,raw),"flds":fields,"tmpls":templates}));
    }
    Ok((decks, models))
}
pub fn inspect(path: &Path) -> Result<Batch> {
    let start = Instant::now();
    let mut bytes = Vec::new();
    ensure!(
        path.is_file()
            && path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("apkg")),
        "请选择 .apkg 文件"
    );
    std::fs::File::open(path)?
        .take(archive::MAX as u64 + 1)
        .read_to_end(&mut bytes)?;
    let digest = hash(&bytes);
    let file = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let (format, mut sql, media) = archive::unpack(&bytes, start)?;
    drop(bytes);
    ensure!(
        sql.len() >= 100 && sql.starts_with(b"SQLite format 3\0"),
        "无效的 SQLite 包"
    );
    // A serialized WAL database has no sidecars in an APKG. Change only the in-memory copy.
    if sql[18..20] == [2, 2] {
        sql[18] = 1;
        sql[19] = 1;
    }
    let mut db = Connection::open_in_memory()?;
    db.deserialize_read_exact(rusqlite::MAIN_DB, &sql[..], sql.len(), true)?;
    drop(sql);
    use rusqlite::{config::DbConfig::*, limits::Limit::*};
    db.set_db_config(SQLITE_DBCONFIG_DEFENSIVE, true)?;
    db.set_db_config(SQLITE_DBCONFIG_ENABLE_VIEW, false)?;
    db.set_db_config(SQLITE_DBCONFIG_ENABLE_TRIGGER, false)?;
    db.set_limit(SQLITE_LIMIT_LENGTH, 8 << 20)?;
    db.set_limit(SQLITE_LIMIT_SQL_LENGTH, 1 << 16)?;
    db.set_limit(SQLITE_LIMIT_COLUMN, 128)?;
    db.set_limit(SQLITE_LIMIT_ATTACHED, 0)?;
    db.progress_handler(2000, Some(move || archive::budget(start).is_err()));
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA temp_store=MEMORY; PRAGMA query_only=ON;")?;
    ensure!(!db.prepare("SELECT 1 FROM sqlite_schema WHERE type IN ('view','trigger') OR lower(sql) LIKE '%virtual table%' OR lower(sql) LIKE '%generated always%'")?.exists([])?,"拒绝活动数据库对象");
    let ver = db.query_row("SELECT ver FROM col LIMIT 1", [], |r| r.get::<_, i64>(0))?;
    let modern = format.ends_with("21b");
    ensure!(
        if modern { ver == 18 } else { ver == 11 },
        "暂不支持的集合 schema {ver}"
    );
    let (decks, raw_models) = schema(&db, modern)?;
    ensure!(
        decks.len() <= 4096 && raw_models.len() <= 256,
        "牌组或模型过多"
    );
    let mut models = HashMap::new();
    let mut model_ids = HashMap::new();
    let mut scripted = 0;
    for (id, mut m) in raw_models {
        let fields = m["flds"].as_array_mut().context("缺少笔记字段")?;
        fields.sort_by_key(|x| x["ord"].as_u64());
        ensure!(
            fields.len() <= 128 && m["tmpls"].as_array().is_some_and(|t| t.len() <= 128),
            "字段或模板过多"
        );
        let blob = m.to_string();
        let key = hash(blob.as_bytes());
        if blob.to_lowercase().contains("<script") {
            scripted += 1
        }
        model_ids.insert(id, key.clone());
        models.insert(key, m);
    }
    let mut notes = BTreeMap::new();
    let mut guids = HashSet::new();
    let mut size = 0;
    let mut st = db.prepare("SELECT id,guid,mid,tags,flds FROM notes NOT INDEXED")?;
    let mut rows = st.query([])?;
    while let Some(r) = rows.next()? {
        archive::budget(start)?;
        let guid = r.get::<_, String>(1)?;
        ensure!(
            !guid.trim().is_empty()
                && !guid.chars().any(char::is_control)
                && guid.len() <= 256
                && guids.insert(guid.clone()),
            "包中含空或重复 GUID，已停止"
        );
        let model = model_ids
            .get(&r.get::<_, i64>(2)?.to_string())
            .context("缺少笔记模型")?
            .clone();
        let f = r.get::<_, String>(4)?;
        let t = r.get::<_, String>(3)?;
        size += f.len() + t.len();
        ensure!(
            notes.len() < 100000
                && size <= 100 << 20
                && f.len() <= 1 << 20
                && t.len() <= 16384
                && f.matches('\x1f').count() < 128,
            "笔记或字段超限"
        );
        let fields = f.split('\x1f').map(String::from).collect::<Vec<_>>();
        let tags = t.split_whitespace().map(String::from).collect::<Vec<_>>();
        let fp = hash(&serde_json::to_vec(&(&fields, &tags, &model))?);
        let provenance = Provenance {
            source: "anki".into(),
            guid,
            package: Some(digest.clone()),
            model: Some(model),
            fingerprint: Some(fp),
        };
        let n = NativeNote {
            version: VERSION,
            id: provenance.note_id(),
            provenance,
            fields: json!(fields),
            tags,
            markdown: String::new(),
        };
        ensure!(
            notes.insert(r.get::<_, i64>(0)?, (n, fields)).is_none(),
            "笔记 ID 重复"
        );
    }
    let index: MediaIndex = media
        .iter()
        .filter(|(_, m)| !m.mime.is_empty())
        .map(|(name, m)| (name.clone(), (m.digest.clone(), m.data.len())))
        .collect();
    let mut cards = vec![];
    let mut keys = HashSet::new();
    let mut history = 0;

    let mut missing = HashSet::new();

    let mut st =
        db.prepare("SELECT nid,did,ord,type,queue,reps FROM cards NOT INDEXED ORDER BY id")?;
    let mut rows = st.query([])?;
    let mut work = 0usize;
    while let Some(r) = rows.next()? {
        archive::budget(start)?;
        let nid = r.get::<_, i64>(0)?;
        let ord = r.get::<_, i64>(2)?;
        let (n, fields) = notes.get(&nid).context("卡片没有对应笔记")?;
        let deck = decks
            .get(&r.get::<_, i64>(1)?.to_string())
            .and_then(|v| v["name"].as_str())
            .context("卡片没有对应牌组")?;
        ensure!(
            deck.len() <= 1024
                && deck.split("::").count() <= 16
                && deck.split("::").all(|s| !s.trim().is_empty()
                    && s.len() <= 256
                    && !s.chars().any(char::is_control)),
            "不支持的牌组路径"
        );

        ensure!(
            cards.len() < 100000 && (0..=65534).contains(&ord) && keys.insert((nid, ord)),
            "卡片过多或模板序号无效/重复"
        );
        if r.get::<_, i64>(3)? != 0 || r.get::<_, i64>(4)? != 0 || r.get::<_, i64>(5)? > 0 {
            history += 1
        }
        let model = &models[n.provenance.model.as_ref().unwrap()];
        work += fields.iter().map(String::len).sum::<usize>();
        ensure!(work < 256 << 20, "卡面展开超限");
        let card = normalize(&n.provenance, model, fields, ord, &index);
        size += serde_json::to_vec(&card)?.len();
        ensure!(size <= 256 << 20, "原生卡面过大");
        if !card.issue.is_empty() {
            for name in media::links(&card.draft.front).union(&media::links(&card.draft.back)) {
                if !media.contains_key(name) {
                    missing.insert(name.clone());
                }
            }
        }
        cards.push(Entry {
            card,
            deck: deck.into(),
            marked: false,
            suspended: false,
        });
    }
    ensure!(!cards.is_empty(), "包中没有卡片");
    let report = json!({"file":file,"format":format,"decks":decks.len(),"scripted":scripted,"history":history,"missing":missing.len()});
    let links = media
        .iter()
        .map(|(name, m)| MediaRef {
            name: name.clone(),
            digest: m.digest.clone(),
        })
        .collect();
    let origins = vec![Origin {
        digest: digest.clone(),
        file,
        format,
        links,
    }];
    let assets = media.into_values().map(|a| (a.digest.clone(), a)).collect();
    let notes = notes
        .into_values()
        .map(|(n, _)| (n.id.clone(), n))
        .collect();
    let mut batch = Batch {
        digest,
        origins,
        assets,
        models,
        notes,
        cards,
        report,
    };
    batch.summarize();
    archive::budget(start)?;
    Ok(batch)
}
#[cfg(test)]
mod checks {
    use super::*;
    #[test]
    #[ignore = "requires local test-assets"]
    fn real() -> Result<()> {
        let p = inspect(Path::new(
            "../test-assets/CS408-Past-Exams-Full-Guide-20261109.apkg",
        ))?;
        let mut db = crate::persistence::open(Path::new(":memory:"))?;
        db.execute_batch("CREATE TRIGGER inject BEFORE INSERT ON cards WHEN NEW.note_id>10 BEGIN SELECT RAISE(ABORT,'fail'); END;")?;
        assert!(p.commit(&mut db, 1).is_err());
        assert_eq!(db.query_row("SELECT (SELECT count(*) FROM notes)+(SELECT count(*) FROM assets)+(SELECT count(*) FROM packages)+(SELECT count(*) FROM decks)",[],|r|r.get::<_,i64>(0))?,2);
        db.execute_batch("DROP TRIGGER inject")?;
        let report = p.commit(&mut db, 1)?;
        println!(
            "408 types={} repair={} reasons={} media={} used={}",
            report["types"],
            report["repair"],
            report["reasons"],
            report["media"],
            report["references"]
        );
        assert_eq!(report["added"], 847);
        assert_eq!(report["media"], 194);
        assert_eq!(report["references"], 162);
        assert_eq!(report["repair"], 1);
        assert_eq!(report["types"], json!({"选择":720,"问答":127}));
        assert_eq!(p.commit(&mut db, 2)?["added"], 0);
        let mut kinds = [0; 2];
        for e in &p.cards {
            let c = &e.card;
            let f = p.notes[&c.note].fields.as_array().unwrap();
            if f.len() != 6 {
                continue;
            }
            let idx = if f[0].as_str().unwrap().contains("单选题") {
                0
            } else {
                1
            };
            kinds[idx] += 1;
            if !c.issue.is_empty() {
                println!("held {} {} {}", f[0], c.issue, c.draft.key);
            }
            assert_eq!(
                c.draft.front,
                format!(
                    "<small>{}</small>{}",
                    f[0].as_str().unwrap(),
                    f[1].as_str().unwrap()
                )
            );
            assert_eq!(c.draft.back, f[2]);
            if idx == 0 {
                assert_eq!(c.draft.kind, crate::native::Kind::Choice);
            }
        }
        assert_eq!(kinds, [720, 126]);
        println!(
            "408 exact field mapping: choice {} long {}",
            kinds[0], kinds[1]
        );
        let dir = std::env::temp_dir().join(format!(
            "pine-real-{}-{}",
            std::process::id(),
            crate::focus::Clock::now().utc
        ));
        std::fs::create_dir(&dir)?;
        let r = export::write(&db, 2, &dir, crate::focus::Clock::now().utc)?;
        println!("408 Basic export {r}");
        let file = Path::new(r["file"].as_str().unwrap());
        let out = inspect(file)?;
        println!(
            "408 Basic re-read media={} repair={} missing={} scripts={}",
            out.report["media"],
            out.report["repair"],
            out.report["missing"],
            out.report["scripted"]
        );
        assert_eq!(
            out.report["cards"].as_u64().unwrap() + report["repair"].as_u64().unwrap(),
            847
        );
        assert_eq!(out.report["media"], report["references"]);
        assert_eq!(out.report["missing"], 0);
        assert_eq!(out.report["repair"], 0);
        assert_eq!(out.report["scripted"], 0);
        assert_eq!(out.commit(&mut db, 3)?["added"], 0);
        std::fs::remove_file(file)?;
        std::fs::remove_dir(dir)?;
        Ok(())
    }
}
