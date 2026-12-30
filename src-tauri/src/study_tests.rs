use super::*;
use crate::persistence;
use std::{fs, path::PathBuf};

fn file(label: &str) -> Result<PathBuf> {
    let root = std::env::temp_dir().join(format!(
        "pine-m4a-{label}-{}-{}",
        std::process::id(),
        Utc::now().timestamp_micros()
    ));
    fs::create_dir(&root)?;
    Ok(root.join("study.db"))
}
fn update(db: &mut Connection, day: &str, c: Value) -> Result<Value> {
    run(
        db,
        serde_json::from_value(json!({"kind":"month","day":day,"change":c}))?,
    )
}
#[test]
fn plans_roundtrip_order_limits_and_rollback() -> Result<()> {
    let path = file("plans")?;
    let mut db = persistence::open(&path)?;
    let day = "2024-02-29";
    let mut plan = json!({"kind":"plan","name":"精读","subject":"语文","target":0,"progress":0,"unit":"篇","finish":day});
    update(&mut db, day, plan.clone())?;
    plan["name"] = json!("阅读");
    plan["target"] = json!(2);
    plan["progress"] = json!(2.75);
    update(&mut db, day, plan.clone())?;
    let summary = run(&mut db, Request::Summary { day: day.into() })?;
    assert_eq!(summary, json!({"today":0,"plans":2,"done":1}));
    let mv = json!({"kind":"move","id":2,"up":true});
    let moved = update(&mut db, day, mv.clone())?;
    assert_eq!(moved["plans"][0]["name"], "阅读");
    assert!(update(&mut db, day, mv).is_err());
    plan["id"] = json!(1);
    plan["progress"] = json!(0.25);
    let edited = update(&mut db, day, plan.clone())?;
    assert_eq!(edited["plans"][1]["progress"], 0.25);
    for n in [-1., 0.001, 1e10] {
        plan["progress"] = json!(n);
        assert!(update(&mut db, day, plan.clone()).is_err())
    }
    db.execute_batch("CREATE TEMP TRIGGER failed AFTER DELETE ON study_plans BEGIN SELECT RAISE(FAIL,'write failed'); END;")?;
    let remove = json!({"kind":"removePlan","id":2});
    assert!(update(&mut db, day, remove.clone()).is_err());
    drop(db);
    let mut db = persistence::open(&path)?;
    assert_eq!(update(&mut db, day, Value::Null)?, edited);
    assert_eq!(
        update(&mut db, day, remove.clone())?["plans"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(update(&mut db, day, remove).is_err());
    Ok(())
}

#[test]
fn stable_entry_move_backup_delete_and_reopen() -> Result<()> {
    let path = file("entry")?;
    let mut db = persistence::open(&path)?;
    let day = "2024-02-29";
    let mut e = json!({"kind":"entry","day":day,"subject":"数学","topic":"极限","note":""});
    let before = update(&mut db, day, e.clone())?["entries"][0].clone();
    let id = &before["id"];
    assert_eq!(id.as_str().unwrap().len(), 32);
    let both = update(&mut db, day, e.clone())?;
    assert_eq!(both["entries"].as_array().unwrap().len(), 2);
    assert_ne!(both["entries"][0]["id"], both["entries"][1]["id"]);
    e["id"] = id.clone();
    for invalid in ["2023-02-29", "2024-04-31", "2024-2-1", "0000-01-01"] {
        e["day"] = json!(invalid);
        assert!(update(&mut db, day, e.clone()).is_err());
    }
    assert_eq!(update(&mut db, day, Value::Null)?, both);
    e["day"] = json!("2024-03-01");
    e["note"] = json!("新备注");
    let result = update(&mut db, "2024-03-01", e)?;
    let after = &result["entries"][0];
    assert_eq!(after["id"], *id);
    assert_eq!(after["createdMs"], before["createdMs"]);
    assert!(after["updatedMs"].as_i64().unwrap() > before["updatedMs"].as_i64().unwrap());
    assert_eq!(after["note"], "新备注");
    drop(db);
    let mut db = persistence::open(&path)?;
    assert_eq!(update(&mut db, "2024-03-01", Value::Null)?, result);
    let backup = path.with_file_name("backup.db");
    persistence::backup(&db, &backup)?;
    let remove = json!({"kind":"removeEntry","id":id});
    assert_eq!(
        update(&mut db, "2024-03-01", remove.clone())?["entries"],
        json!([])
    );
    assert!(update(&mut db, day, remove).is_err());
    persistence::restore(&mut db, &backup, &path.with_file_name("safety.db"))?;
    assert_eq!(update(&mut db, "2024-03-01", Value::Null)?, result);
    Ok(())
}

#[test]
fn schema3_preflight_backup_and_ddl_failure() -> Result<()> {
    for fail in [true, false] {
        let path = file("upgrade")?;
        let db = persistence::open(&path)?;
        db.execute_batch(
            "DROP TABLE study_entries; DROP TABLE study_plans; PRAGMA user_version=3;
 INSERT INTO sessions VALUES(77,'数学','free',1,201,0,200,0);
 INSERT INTO session_days VALUES(77,'2026-01-01',200);",
        )?;
        if fail {
            db.execute_batch("CREATE TABLE study_entries(conflict TEXT)")?
        }
        drop(db);
        let res = persistence::open(&path);
        assert_eq!(res.is_err(), fail);
        drop(res);
        let backup = fs::read_dir(path.parent().unwrap())?
            .flatten()
            .find(|e| e.file_name().to_string_lossy().starts_with("before-m4a-"))
            .unwrap()
            .path();
        for (p, migrated) in [(backup, false), (path, !fail)] {
            let db = Connection::open(p)?;
            assert_eq!(
                db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))?,
                if migrated { 5 } else { 3 }
            );
            assert_eq!(db.prepare("SELECT * FROM study_plans").is_ok(), migrated);
            assert_eq!(
                db.query_row(
                    "SELECT elapsed_ms FROM session_days WHERE session_id=77",
                    [],
                    |r| r.get::<_, i64>(0)
                )?,
                200
            );
        }
    }
    Ok(())
}

#[test]
fn schema4_history_and_failed_upgrade() -> Result<()> {
    for fail in [true, false] {
        let path = file("v4")?;
        let db = persistence::open(&path)?;
        db.execute_batch("DROP TABLE study_entries; DROP TABLE study_plans;")?;
        db.execute_batch(include_str!("004.sql"))?;
        db.execute_batch("INSERT INTO study_entries(day,subject,topic,note,created_ms,updated_ms) VALUES('2024-02-28','数学','极限','旧备注',1,1)")?;
        if fail {
            db.execute_batch("CREATE INDEX study_due ON study_entries(topic)")?;
        }
        drop(db);
        let res = persistence::open(&path);
        assert_eq!(res.is_err(), fail);
        drop(res);
        let backup = fs::read_dir(path.parent().unwrap())?
            .flatten()
            .find(|e| e.file_name().to_string_lossy().starts_with("before-m4b-"))
            .unwrap()
            .path();
        for (p, migrated) in [(backup, false), (path, !fail)] {
            let db = Connection::open(p)?;
            assert_eq!(
                db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))?,
                if migrated { 5 } else { 4 }
            );
            assert_eq!(
                db.prepare("SELECT review_due FROM study_entries").is_ok(),
                migrated
            );
            if migrated {
                assert_eq!(due_entries(&db, 0, "2024-02-28")?["items"], json!([]));
                let due = due_entries(&db, 0, "2024-02-29")?;
                let item = &due["items"][0];
                assert_eq!(item["day"], "2024-02-28");
                assert_eq!(item["dueDay"], "2024-02-29");
                assert_eq!(item["note"], "旧备注");
                assert_eq!(item["revision"], 0);
                assert!(item["memory"].is_null());
                assert_eq!(due_entries(&db, 0, "2024-03-01")?, due);
            }
        }
    }
    Ok(())
}

#[test]
fn entry_grade_atomic_duplicate_reopen_and_isolation() -> Result<()> {
    let path = file("review")?;
    let mut db = persistence::open(&path)?;
    let day = "2024-02-29";
    let mut entry = json!({"kind":"entry","day":day,"subject":"数学","topic":"极限","note":"原文"});
    let id = update(&mut db, day, entry.clone())?["entries"][0]["id"].clone();
    let at = 1767225600000i64;
    let grade = |rating: i64| {
        serde_json::from_value(json!({"card_id":id,"revision":0,"retention":0.9,"algorithm":memory::ALGO,
 "card":{"reps":1,"due":"2026-01-01T00:10:00Z","last_review":"2026-01-01T00:00:00Z","state":1,"difficulty":2.11810397,"stability":2.3065,"learning_steps":1,"scheduled_days":0,"lapses":0,"elapsed_days":0},
 "log":{"rating":rating,"state":0,"review":"2026-01-01T00:00:00Z"}})).unwrap()
    };
    assert!(review(&mut db, grade(5), at).is_err());
    db.execute_batch("CREATE TEMP TRIGGER fail_grade AFTER UPDATE ON study_entries BEGIN SELECT RAISE(FAIL,'write'); END;")?;
    assert!(review(&mut db, grade(3), at).is_err());
    db.execute_batch("DROP TRIGGER fail_grade")?;
    assert_eq!(review(&mut db, grade(3), at)?, at + 600000);
    assert!(review(&mut db, grade(3), at).is_err());
    entry["id"] = id.clone();
    entry["note"] = json!("改后");
    update(&mut db, day, entry)?;
    drop(db);
    let mut db = persistence::open(&path)?;
    assert_eq!(
        due_entries(&db, at + 599999, "2026-01-01")?["items"],
        json!([])
    );
    let due = due_entries(&db, at + 600000, "2026-01-01")?;
    let item = &due["items"][0];
    assert_eq!(item["revision"], 1);
    assert_eq!(item["memory"]["reps"], 1);
    assert_eq!(item["note"], "改后");
    assert_eq!(
        db.query_row(
            "SELECT (SELECT count(*) FROM review_log)+(SELECT sum(revision) FROM scheduling_state)",
            [],
            |r| r.get::<_, i64>(0)
        )?,
        0
    );
    let del = json!({"kind":"removeEntry","id":id});
    db.execute_batch("CREATE TEMP TRIGGER fail_del AFTER DELETE ON study_entries BEGIN SELECT RAISE(FAIL,'write'); END;")?;
    assert!(update(&mut db, day, del.clone()).is_err());
    assert_eq!(due_entries(&db, at + 600000, "2026-01-01")?, due);
    db.execute_batch("DROP TRIGGER fail_del")?;
    update(&mut db, day, del)?;
    assert_eq!(
        due_entries(&db, at + 600000, "2026-01-01")?["items"],
        json!([])
    );
    Ok(())
}
