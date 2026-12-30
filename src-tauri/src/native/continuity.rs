use super::validation::{dir, mixed};
use super::*;
use crate::{catalog, focus::Clock, persistence};
use std::{fs, path::Path};

#[test]
fn malformed_native_rejected() -> Result<()> {
    let root = dir("malformed")?;
    let mut db = persistence::open(Path::new(":memory:"))?;
    let plan = mixed(&root.join("mixed.apkg"))?;
    plan.commit(&mut db, 1)?;
    let r = exchange::write(&db, 0, &root, 1)?;
    assert!(exchange::write(&db, 0, &root, 1).is_err());
    assert!(!root.join("PineStudy-1.partial.pinecards").exists());
    let original = fs::read(r["file"].as_str().unwrap())?;
    let path = root.join("tamper.pinecards");
    let len = u32::from_le_bytes(original[8..12].try_into()?) as usize;
    let obj: Value = serde_json::from_slice(&original[76..76 + len])?;
    let ci = obj["cards"]
        .as_array()
        .unwrap()
        .iter()
        .position(|v| v["card"]["issue"] == "")
        .unwrap();
    for case in [
        "version",
        "trailing",
        "duplicate",
        "invalidBlock",
        "wrongKey",
        "path",
        "wrongDigest",
        "raw",
        "length",
        "script",
        "schedule",
        "mediaPath",
        "blob",
        "orphan",
        "unknownSource",
    ] {
        let mut m = obj.clone();
        let card = &mut m["cards"][ci]["card"];
        match case {
            "version" => m["version"] = json!(99),
            "duplicate" => {
                let x = m["cards"][0].clone();
                m["cards"].as_array_mut().unwrap().push(x)
            }
            "invalidBlock" => card["front"] = json!([{"type":"text","text":"改写"}]),
            "wrongKey" => card["id"] = json!("other"),
            "path" => m["cards"][0]["deck"] = json!("a::::b"),
            "wrongDigest" => m["blobs"][0]["digest"] = json!("0".repeat(64)),
            "length" => m["blobs"][0]["size"] = json!(u64::MAX),
            "script" => {
                card["back"] =
                    json!([{"type":"group","tag":"script","rows":1,"cols":1,"children":[]}])
            }
            "schedule" => m["scheduling_state"] = json!([{"due_ms":123}]),
            "mediaPath" => m["origins"][0]["links"][0]["name"] = json!("../x"),
            "orphan" => card["note"] = json!("missing"),
            "unknownSource" => m["notes"][0]["provenance"]["source"] = json!("unrecognized"),
            _ => (),
        }
        let raw = serde_json::to_vec(&m)?;
        let mut data = b"PINECARD".to_vec();
        data.extend((raw.len() as u32).to_le_bytes());
        data.extend(hash(&raw).as_bytes());
        data.extend(raw);
        data.extend(&original[76 + len..]);
        match case {
            "trailing" => data.push(0),
            "raw" => data[90] ^= 1,
            "blob" => *data.last_mut().unwrap() ^= 1,
            _ => (),
        }
        fs::write(&path, data)?;
        let err = exchange::inspect(&path)
            .err()
            .with_context(|| format!("未拒绝 {case}"))?;
        println!("native reject {case} {err}");
    }
    Ok(())
}

#[test]
fn failed_migration_restores_v2_transaction() -> Result<()> {
    let root = dir("rollback")?;
    let path = root.join("study.db");
    let mut db = Connection::open(&path)?;
    let tx = db.transaction()?;
    tx.execute_batch(include_str!("../001.sql"))?;
    persistence::save(&tx, &crate::focus::Desk::default(), 0)?;
    tx.execute_batch(include_str!("../002.sql"))?;
    tx.execute_batch("INSERT INTO cards(id,deck_id,note_id,template_ordinal,edited,face) VALUES(2,1,1,1,1,'{\"front\":\"问题\",\"back\":\"\"}');
        INSERT INTO scheduling_state VALUES(2,7,123,NULL,0.9,'ts-fsrs@5.4.2 / FSRS-6.0');
        CREATE TRIGGER fail BEFORE UPDATE OF issue ON cards WHEN NEW.id=2 BEGIN SELECT RAISE(ABORT,'simulated failure after first card');END;")?;
    tx.commit()?;
    drop(db);
    let error = persistence::open(&path).err().context("升级应失败")?;
    println!("M2 migration fault {root:?} {error}");
    assert!(error.to_string().contains("simulated failure"));
    let backup = fs::read_dir(&root)?
        .flatten()
        .find(|x| x.file_name().to_string_lossy().starts_with("before-m2-"))
        .unwrap()
        .path();
    for f in [&path, &backup] {
        let old = Connection::open(f)?;
        assert_eq!(
            old.query_row("PRAGMA user_version", [], |r| r.get::<_, u32>(0))?,
            2
        );
        assert!(!old
            .prepare("SELECT 1 FROM sqlite_schema WHERE name IN ('note_guid','native_cards')")?
            .exists([])?);
        assert_eq!(
            old.query_row(
                "SELECT revision+due_ms FROM scheduling_state WHERE card_id=2",
                [],
                |r| r.get::<_, i64>(0)
            )?,
            130
        );
        assert_eq!(
            old.query_row("SELECT count(*) FROM cards WHERE issue=''", [], |r| r
                .get::<_, i64>(0))?,
            2
        );
    }
    let old = Connection::open(&path)?;
    old.execute_batch("DROP TRIGGER fail")?;
    drop(old);
    let mut db = persistence::open(&path)?;
    assert_eq!(catalog::detail(&db, 2)?["revision"], 7);
    assert!(!catalog::detail(&db, 2)?["issue"]
        .as_str()
        .unwrap()
        .is_empty());
    assert!(persistence::restore(&mut db, &backup, &root.join("safety.db")).is_err());
    assert_eq!(
        db.query_row("PRAGMA user_version", [], |r| r.get::<_, u32>(0))?,
        5
    );
    Ok(())
}

#[test]
#[ignore = "requires isolated M1B fixture"]
fn m1b_migration_roundtrip() -> Result<()> {
    let root = dir("continuity")?;
    let old = Path::new("../.measure/fixtures/m1b/study.db");
    let wal = old.with_file_name("study.db-wal");
    ensure!(!wal.exists() || wal.metadata()?.len() == 0, "夹具仍有 WAL");
    let file = root.join("study.db");
    fs::copy(old, &file)?;
    let mut db = persistence::open(&file)?;
    let total = |db: &Connection| -> Result<(i64, i64, i64, i64, i64, i64)> {
        Ok(db.query_row("SELECT (SELECT count(*) FROM native_cards),(SELECT count(*) FROM assets),(SELECT count(*) FROM review_log),(SELECT count(*) FROM effective_reviews),(SELECT count(*) FROM review_undo),(SELECT count(*) FROM cards WHERE issue<>'')",[],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?)))?)
    };
    assert_eq!(total(&db)?, (849, 194, 4, 3, 1, 1));
    let edited = catalog::detail(&db, 2)?;
    assert_eq!(edited["native"]["edited"], true);
    assert!(edited["native"]["draft"]["front"]
        .as_str()
        .unwrap()
        .contains("时间复杂度"));
    let now = Clock::now();
    let apkg = crate::anki::inspect(Path::new(
        "../test-assets/CS408-Past-Exams-Full-Guide-20261109.apkg",
    ))?;
    assert_eq!(apkg.commit(&mut db, now.utc)?["existing"], 847);
    drop(apkg);
    let out = exchange::write(&db, 0, &root, 1)?;
    assert_eq!(out["cards"], 849);
    assert_eq!(out["media"], 194);
    let batch = exchange::inspect(Path::new(out["file"].as_str().unwrap()))?;
    assert_eq!(batch.commit(&mut db, now.utc)?["existing"], 849);
    assert_eq!(total(&db)?, (849, 194, 4, 3, 1, 1));
    let mut target = persistence::open(&root.join("roundtrip.db"))?;
    let result = batch.commit(&mut target, now.utc)?;
    assert_eq!(result["added"], 848);
    assert_eq!(batch.commit(&mut target, now.utc)?["added"], 0);
    assert_eq!(total(&target)?, (849, 194, 0, 0, 0, 1));
    let again = exchange::write(&target, 0, &root, 2)?;
    let read = |r: &Value| -> Result<String> { Ok(hash(&fs::read(r["file"].as_str().unwrap())?)) };
    assert_eq!(read(&out)?, read(&again)?);
    println!("M1B schema2->4 {root:?} native cards/media/raw/effective/undo/repair {:?}, APKG existing=847; .pinecards existing=849, new db added=848, repeat=0, SHA256={}",total(&db)?,read(&out)?);
    Ok(())
}
