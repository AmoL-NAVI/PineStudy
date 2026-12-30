use crate::focus::{Desk, Session};
use anyhow::{ensure, Result};
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, Transaction, MAIN_DB};
use std::path::Path;

pub fn open(path: &Path) -> Result<Connection> {
    let mut db = Connection::open(path)?;
    db.execute_batch(
        "PRAGMA foreign_keys=ON; PRAGMA trusted_schema=OFF; PRAGMA busy_timeout=3000;",
    )?;
    let version: i64 = db.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    ensure!(
        (0..=5).contains(&version),
        "数据库版本较新，请升级软件后再打开"
    );
    if version == 0 {
        ensure!(
            db.query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type='table'",
                [],
                |r| r.get::<_, i64>(0)
            )? == 0,
            "未识别的数据库，已停止迁移"
        );
        let tx = db.transaction()?;
        tx.execute_batch(include_str!("001.sql"))?;
        save(&tx, &Desk::default(), 0)?;
        tx.commit()?;
    }
    if matches!(version, 1..=4) {
        verify(&db)?;
        let prefix = if version == 1 {
            "before-m1"
        } else if version == 4 {
            "before-m4b"
        } else if version == 3 {
            "before-m4a"
        } else {
            "before-m2"
        };
        backup(
            &db,
            &path.with_file_name(format!(
                "{prefix}-{}.db",
                chrono::Utc::now().timestamp_millis()
            )),
        )?;
    }
    if version < 5 {
        let tx = db.transaction()?;
        if version <= 1 {
            tx.execute_batch(include_str!("002.sql"))?;
        }
        if version < 3 {
            tx.execute_batch(include_str!("003.sql"))?;
            crate::native::migrate(&tx)?;
        }
        if version < 4 {
            tx.execute_batch(include_str!("004.sql"))?;
        }
        tx.execute_batch(include_str!("005.sql"))?;
        verify(&tx)?;
        tx.commit()?;
    } else {
        verify_native(&db)?;
        verify_study(&db, 5)?;
    }
    db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;")?;
    Ok(db)
}
pub fn load(db: &Connection) -> Result<Desk> {
    let (raw, id): (String, Option<i64>) = db.query_row(
        "SELECT state,active_id FROM workspace WHERE id=1",
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let mut d: Desk = serde_json::from_str(&raw)?;
    // The legacy rear-view built-in was retired in 0.4.4.
    // Resolve it on read; don't initiate a database migration or rewrite history.
    if d.settings.scene == "quiet" {
        d.settings.scene = "lamplight".into();
    }
    // Older workspace JSON had only the selected label. Preserve it, even for
    // an atypical backup with a non-preset subject.
    if !d.subjects.0.contains(&d.settings.subject) {
        d.subjects.0.push(d.settings.subject.clone());
    }
    let open: Option<i64> = db
        .query_row("SELECT id FROM sessions WHERE ended_ms IS NULL", [], |r| {
            r.get(0)
        })
        .optional()?;
    ensure!(
        id == d.current.as_ref().map(|s| s.id) && id == open,
        "会话与检查点不一致，已保留原始数据"
    );
    Ok(d)
}
pub fn save(tx: &Transaction, d: &Desk, now: i64) -> Result<()> {
    tx.execute("INSERT INTO workspace VALUES(1,?1,?2,?3) ON CONFLICT(id) DO UPDATE SET active_id=?1,state=?2,checkpoint_ms=?3",
        params![d.current.as_ref().map(|s|s.id),serde_json::to_string(d)?,now])?;
    Ok(())
}
pub fn write_session(tx: &Transaction, s: &Session, ended: Option<i64>) -> Result<()> {
    ensure!(
        s.elapsed == s.days.values().sum::<i64>(),
        "日分片与会话时长不一致"
    );
    ensure!(
        tx.execute(
            "INSERT INTO sessions VALUES(?1,?2,?3,?4,?5,?6,?7,?8)
        ON CONFLICT(id) DO UPDATE SET ended_ms=?5,elapsed_ms=?7 WHERE sessions.ended_ms IS NULL",
            params![
                s.id,
                s.subject,
                s.mode.key(),
                s.started,
                ended,
                s.offset,
                s.elapsed,
                s.sleep
            ]
        )? == 1,
        "该会话已结束"
    );
    for (day, ms) in &s.days {
        tx.execute("INSERT INTO session_days VALUES(?1,?2,?3) ON CONFLICT(session_id,day) DO UPDATE SET elapsed_ms=?3",params![s.id,day,ms])?;
    }
    Ok(())
}
fn verify_study(db: &Connection, ver: i64) -> Result<()> {
    if ver >= 5 {
        db.prepare(
            "SELECT review_due,review_memory,revision,last_rating FROM study_entries LIMIT 0",
        )?;
    }
    db.prepare(
        "SELECT id,name,subject,target,progress,unit,finish,position FROM study_plans LIMIT 0",
    )?;
    db.prepare(
        "SELECT id,day,subject,topic,note,created_ms,updated_ms FROM study_entries LIMIT 0",
    )?;
    Ok(())
}
fn verify_native(db: &Connection) -> Result<()> {
    ensure!(!db.prepare("SELECT 1 FROM cards c LEFT JOIN native_cards b ON c.id=b.card_id LEFT JOIN scheduling_state s ON c.id=s.card_id
        WHERE b.card_id IS NULL OR s.card_id IS NULL OR json_extract(b.body,'$.version') IS NOT 1 OR json_extract(b.body,'$.issue') IS NOT c.issue OR json_extract(b.body,'$.edited') IS NOT c.edited LIMIT 1")?.exists([])?,"原生卡片版本或索引不一致，已停止打开");
    Ok(())
}
fn verify(db: &Connection) -> Result<()> {
    ensure!(
        matches!(
            db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))?,
            1..=5
        ),
        "备份版本不匹配"
    );
    ensure!(
        db.query_row("PRAGMA integrity_check", [], |r| r.get::<_, String>(0))? == "ok",
        "备份未通过完整性检查"
    );
    ensure!(
        !db.prepare("PRAGMA foreign_key_check")?.exists([])?,
        "备份外键错误"
    );
    let ver = db.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))?;
    if ver >= 4 {
        verify_study(db, ver)?;
    }
    if ver >= 3 {
        verify_native(db)?;
    }
    if ver >= 2 {
        db.prepare("SELECT c.face,n.package,l.day FROM cards c,notes n,effective_reviews l,assets,models,packages,package_media,daily LIMIT 0")?;
    }
    load(db)?;
    db.prepare("SELECT n.fields,s.memory,l.raw,d.day FROM notes n,cards c,scheduling_state s,review_log l,decks,session_days d,layout LIMIT 0")?;
    Ok(())
}
pub fn backup(db: &Connection, path: &Path) -> Result<()> {
    ensure!(!path.exists(), "备份已存在");
    db.backup(MAIN_DB, path, None)?;
    verify(&Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?)
}
pub fn restore(db: &mut Connection, source: &Path, safety: &Path) -> Result<()> {
    let src = Connection::open_with_flags(source, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    src.execute_batch("PRAGMA trusted_schema=OFF;")?;
    verify(&src)?;
    ensure!(
        src.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))? == 5,
        "请使用 M4B 备份。早期版本备份请在独立目录升级"
    );
    backup(db, safety)?;
    let b = rusqlite::backup::Backup::new(&src, db)?;
    b.run_to_completion(64, std::time::Duration::from_millis(15), None)?;
    drop(b);
    verify(db)
}
