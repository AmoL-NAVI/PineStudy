use super::{
    desktop::clamp, focus::*, persistence as store, service::Service, statistics::summary,
};
use serde_json::json;
use std::path::Path;
fn now(ms: i64) -> Clock {
    Clock {
        utc: 1767225600000 + ms,
        awake: ms,
        ticks: ms,
        offset: 0,
    }
}
fn service() -> Service {
    Service::boot(store::open(Path::new(":memory:")).unwrap(), now(0)).unwrap()
}
fn act(s: &mut Service, a: Action, t: i64) {
    s.act(s.desk.revision, a, now(t)).unwrap()
}
fn elapsed(s: &Service) -> i64 {
    s.desk.current.as_ref().unwrap().elapsed
}

#[test]
fn snapshots_and_failed_settlement_during_switches() {
    let mut s = service();
    act(&mut s, Action::Start, 0);
    for i in 1..=100 {
        let t = now(i * 12_000);
        for _ in 0..3 {
            s.tick(t, false).unwrap();
            let v = s.view(t).unwrap();
            assert_eq!(v.desk.current.as_ref().unwrap().elapsed, i * 12_000);
            assert_eq!(v.summary.sessions, 0);
        }
    }
    s.db.execute_batch("CREATE TRIGGER fail_close BEFORE UPDATE ON sessions WHEN new.ended_ms IS NOT NULL BEGIN SELECT RAISE(ABORT,'disk'); END;").unwrap();
    assert!(s.tick(now(1_510_000), false).is_err());
    assert_eq!(elapsed(&s), 1_200_000);
    assert_eq!(s.view(now(1_510_000)).unwrap().summary.sessions, 0);
    s.db.execute_batch("DROP TRIGGER fail_close").unwrap();
    s.tick(now(1_520_000), false).unwrap();
    assert!(s.act(1, Action::Finish, now(1_530_000)).is_err());
    let summary = s.view(now(1_540_000)).unwrap().summary;
    assert_eq!((summary.today, summary.sessions), (1_500_000, 1));
}

#[test]
fn crash_process_mid_transaction() {
    // The child deliberately never unwinds or closes the live SQLite connection.
    if let Some(path) = std::env::var_os("PINE_TEST_CHILD_DB") {
        let mut s = Service::boot(store::open(Path::new(&path)).unwrap(), now(0)).unwrap();
        act(&mut s, Action::Start, 0);
        s.tick(now(5500), false).unwrap();
        s.db.execute_batch("BEGIN IMMEDIATE; UPDATE sessions SET elapsed_ms=999999;")
            .unwrap();
        std::process::exit(71);
    }
    let dir = std::env::temp_dir().join(format!(
        "pine-fault-{}-{}",
        std::process::id(),
        Clock::now().utc
    ));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("study.db");
    let code = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "tests::crash_process_mid_transaction"])
        .env("PINE_TEST_CHILD_DB", &path)
        .status()
        .unwrap()
        .code();
    assert_eq!(code, Some(71));
    let s = Service::boot(store::open(&path).unwrap(), now(50000)).unwrap();
    assert!(s.desk.recovered && !s.desk.current.as_ref().unwrap().running);
    assert_eq!(elapsed(&s), 5500);
    assert_eq!(
        s.db.query_row("SELECT elapsed_ms FROM sessions", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        5500
    );
    drop(s);
    std::fs::remove_dir_all(dir).unwrap();
}
#[test]
fn free_focus_and_settings_reopen() {
    let mut s = service();
    let mut pref = s.desk.settings.clone();
    pref.mode = Mode::Free;
    pref.scene = "independent-fixture".into();
    pref.subject = "阅读".into();
    act(&mut s, Action::Set { settings: pref }, 0);
    act(&mut s, Action::Start, 0);
    s.tick(now(3000000), false).unwrap();
    assert_eq!(s.view(now(3000000)).unwrap().summary.today, 0);
    act(&mut s, Action::Finish, 3600000);
    let s = Service::boot(s.db, now(3700000)).unwrap();
    assert_eq!(s.desk.settings.scene, "independent-fixture");
    assert_eq!(
        s.view(now(3700000)).unwrap().summary.subjects["阅读"],
        3600000
    );
}
#[test]
fn both_windows_one_session() {
    let mut s = service();
    act(&mut s, Action::Start, 0);
    assert!(s.act(0, Action::Start, now(100)).is_err());
    act(&mut s, Action::Pause, 4000);
    assert!(s.act(2, Action::Pause, now(5000)).is_err());
    act(&mut s, Action::Resume, 8000);
    act(&mut s, Action::Finish, 10000);
    assert!(s.act(3, Action::Finish, now(10001)).is_err());
    let stats = s.view(now(10001)).unwrap().summary;
    assert_eq!(
        (
            stats.sessions,
            stats.today,
            stats.week,
            stats.month,
            stats.subjects["英语"]
        ),
        (1, 6000, 6000, 6000, 6000)
    );
}
#[test]
fn midnight_and_zone() {
    let mut s = service();
    let mut start = now(57_598_000);
    start.offset = 28800;
    s.act(0, Action::Start, start).unwrap();
    s.act(1, Action::Finish, now(57_603_000)).unwrap();
    let stats = summary(&s.db, "2026-01-02".into()).unwrap();
    assert_eq!(
        (stats.today, stats.week, stats.days["2026-01-01"]),
        (3000, 5000, 2000)
    );
}
#[test]
fn sleep_and_time_change() {
    for sleep in [true, false] {
        let mut s = service();
        s.desk.settings.sleep = sleep;
        act(&mut s, Action::Start, 0);
        let mut after = now(61000);
        after.awake = 1000;
        s.tick(after, false).unwrap();
        let mut jump = now(63000);
        jump.utc -= 86400000;
        jump.awake = 3000;
        s.act(1, Action::Pause, jump).unwrap();
        assert_eq!(elapsed(&s), if sleep { 63000 } else { 3000 });
    }
}
#[test]
fn auto_finish_never_credits_break() {
    let mut s = service();
    act(&mut s, Action::Start, 0);
    s.tick(now(1550000), false).unwrap();
    assert_eq!(s.desk.settings.mode, Mode::Break);
    act(&mut s, Action::Start, 1600000);
    s.tick(now(2100000), false).unwrap();
    assert_eq!(s.desk.settings.mode, Mode::Pomodoro);
    assert_eq!(s.view(now(2200000)).unwrap().summary.today, 1500000);
}
#[test]
fn file_reopen_pauses_at_last_commit() {
    let dir = std::env::temp_dir().join(format!(
        "pine-test-{}-{}",
        std::process::id(),
        Clock::now().utc
    ));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("study.db");
    let mut s = Service::boot(store::open(&path).unwrap(), now(0)).unwrap();
    act(&mut s, Action::Start, 0);
    s.tick(now(6100), false).unwrap();
    s.tick(now(9000), false).unwrap();
    drop(s);
    let mut s = Service::boot(store::open(&path).unwrap(), now(20000)).unwrap();
    assert!(s.desk.recovered && !s.desk.current.as_ref().unwrap().running);
    act(&mut s, Action::Resume, 21000);
    act(&mut s, Action::Finish, 22000);
    assert_eq!(s.view(now(22000)).unwrap().summary.today, 7100);
    let b = dir.join("good.db");
    store::backup(&s.db, &b).unwrap();
    act(&mut s, Action::Start, 24000);
    store::restore(&mut s.db, &b, &dir.join("pre.db")).unwrap();
    assert!(store::load(&s.db).unwrap().current.is_none());
    assert!(store::load(&store::open(&dir.join("pre.db")).unwrap())
        .unwrap()
        .current
        .is_some());
    drop(s);
    std::fs::remove_dir_all(dir).unwrap();
}
#[test]
fn fail_closed_on_newer_db() {
    let path = std::env::temp_dir().join(format!("pine-migrate-{}.db", std::process::id()));
    let db = store::open(&path).unwrap();
    db.execute_batch("PRAGMA user_version=99").unwrap();
    drop(db);
    assert!(store::open(&path).is_err());
    std::fs::remove_file(path).unwrap();
}
#[test]
fn transaction_rollback() {
    let mut s = service();
    act(&mut s, Action::Start, 0);
    s.db.execute_batch("CREATE TRIGGER abort_write BEFORE UPDATE ON workspace BEGIN SELECT RAISE(ABORT,'injected');END;").unwrap();
    assert!(s.act(1, Action::Finish, now(3000)).is_err());
    assert!(store::load(&s.db).unwrap().current.is_some());
    assert_eq!(s.desk.revision, 1);
    s.db.execute_batch("DROP TRIGGER abort_write").unwrap();
    act(&mut s, Action::Finish, 5000);
    assert_eq!(s.view(now(5000)).unwrap().summary.today, 5000);
}
#[test]
fn review_once_or_rollback() {
    let mut s = service();
    let grade = || {
        serde_json::from_value(json!({"card_id":1,"revision":0,"retention":0.9,"algorithm":"ts-fsrs@5.4.2 / FSRS-6.0",
        "card":{"reps":1,"due":"2026-01-01T00:10:00Z","last_review":"2026-01-01T00:00:00Z","state":1,"difficulty":2.11810397,"stability":2.3065,"learning_steps":1,"scheduled_days":0,"lapses":0,"elapsed_days":0},
        "log":{"rating":3,"state":0,"review":"2026-01-01T00:00:00Z"}})).unwrap()
    };
    s.db.execute_batch("CREATE TRIGGER fail_log BEFORE INSERT ON review_log BEGIN SELECT RAISE(ABORT,'injected');END;").unwrap();
    assert!(s.grade(grade(), now(0)).is_err());
    assert_eq!(s.view(now(0)).unwrap().card.revision, 0);
    s.db.execute_batch("DROP TRIGGER fail_log").unwrap();
    s.grade(grade(), now(0)).unwrap();
    assert!(s.grade(grade(), now(0)).is_err());
    assert_eq!(s.view(now(0)).unwrap().card.due, now(600000).utc);
    assert_eq!(
        s.db.query_row("SELECT COUNT(*) FROM review_log", [], |r| r
            .get::<_, i64>(0))
            .unwrap(),
        1
    );
    let next=serde_json::from_value(json!({"card_id":1,"revision":1,"retention":0.9,"algorithm":"ts-fsrs@5.4.2 / FSRS-6.0",
        "card":{"due":"2026-01-03T00:10:00.000Z","stability":2.3065,"difficulty":2.11121424,"elapsed_days":0,"scheduled_days":2,"reps":2,"lapses":0,"learning_steps":0,"state":2,"last_review":"2026-01-01T00:10:00.000Z"},
        "log":{"rating":3,"state":1,"due":"2026-01-01T00:00:00.000Z","stability":2.3065,"difficulty":2.11810397,"elapsed_days":0,"last_elapsed_days":0,"scheduled_days":0,"learning_steps":1,"review":"2026-01-01T00:10:00.000Z"}})).unwrap();
    s.grade(next, now(600000)).unwrap();
    assert_eq!(s.view(now(600000)).unwrap().card.revision, 2);
    use crate::catalog::{change, last, stats, Action::Undo};
    let undo = |s: &mut Service, log| change(&mut s.db, now(600010), Undo { log });
    assert!(undo(&mut s, 1).is_err());
    assert_eq!(last(&s.db).unwrap(), Some(2));
    s.db.execute_batch("CREATE TRIGGER fail_undo BEFORE INSERT ON review_undo BEGIN SELECT RAISE(ABORT,'fail');END;").unwrap();
    assert!(undo(&mut s, 2).is_err());
    assert_eq!(last(&s.db).unwrap(), Some(2));
    s.db.execute_batch("DROP TRIGGER fail_undo").unwrap();
    undo(&mut s, 2).unwrap();
    assert!(undo(&mut s, 2).is_err());
    assert_eq!(last(&s.db).unwrap(), None);
    let c = crate::memory::read(&s.db, 1, false).unwrap();
    assert_eq!(
        (c.revision, c.due, c.memory.unwrap()["reps"].clone()),
        (3, now(600000).utc, json!(1))
    );
    assert_eq!(
        stats(&s.db, 0, now(600000)).unwrap()[0]["ratings"],
        json!([0, 0, 1, 0])
    );
}
#[test]
fn negative_monitors_at_150_percent() {
    assert_eq!(
        clamp(Some((-100, 900)), (-1920, 0, 1920, 1080), (360, 300)),
        (-360, 780)
    );
    assert_eq!(
        clamp(Some((-4000, -200)), (0, 0, 1200, 720), (240, 200)),
        (0, 0)
    );
}
#[test]
fn m0_migration_preserves_and_rolls_back() {
    for fail in [false, true] {
        let dir = std::env::temp_dir().join(format!(
            "pine-v1-{}-{}-{fail}",
            std::process::id(),
            Clock::now().utc
        ));
        std::fs::create_dir(&dir).unwrap();
        let file = dir.join("study.db");
        let mut db = rusqlite::Connection::open(&file).unwrap();
        let tx = db.transaction().unwrap();
        tx.execute_batch(include_str!("001.sql")).unwrap();
        store::save(&tx, &Desk::default(), 0).unwrap();
        tx.execute_batch(
            "INSERT INTO sessions VALUES(77,'原学科','free',1,201,0,200,0);
 INSERT INTO session_days VALUES(77,'2026-01-01',200);
 INSERT INTO review_log VALUES(1,1,0,3,100,600100,'{}',NULL,'{}',0.9,'ts-fsrs@5.4.2 / FSRS-6.0');
 UPDATE scheduling_state SET revision=1,due_ms=600100;",
        )
        .unwrap();
        if fail {
            tx.execute_batch("CREATE TABLE assets(id INTEGER)").unwrap()
        }
        tx.commit().unwrap();
        drop(db);
        let res = store::open(&file);
        assert_eq!(res.is_err(), fail);
        drop(res);
        let backup = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .find(|e| e.file_name().to_string_lossy().starts_with("before-m1-"))
            .unwrap()
            .path();
        for (file, v) in [(file, if fail { 1 } else { 5 }), (backup, 1)] {
            let db = rusqlite::Connection::open(&file).unwrap();
            assert_eq!(
                db.query_row("PRAGMA user_version", [], |r| r.get::<_, i32>(0))
                    .unwrap(),
                v
            );
            assert_eq!(
                db.query_row(
                    "SELECT count(*) FROM pragma_table_info('decks') WHERE name='archived'",
                    [],
                    |r| r.get::<_, i32>(0)
                )
                .unwrap(),
                i32::from(v >= 2)
            );
            assert_eq!(db.query_row("SELECT s.due_ms+r.rating+d.elapsed_ms FROM scheduling_state s,review_log r,session_days d",[],|r|r.get::<_,i64>(0)).unwrap(),600303);
            assert_eq!(store::load(&db).unwrap().revision, Desk::default().revision);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn catalog_transactions() -> anyhow::Result<()> {
    use crate::catalog::{browse, change, detail, Action::*, Flag as Kind};
    let db = &mut service().db;
    let op = |db: &mut rusqlite::Connection, a| change(db, now(0), a);
    let deck = |id, parent| Deck {
        id,
        parent,
        name: "例题".into(),
        limit: Some(1),
    };
    assert_eq!(op(db, deck(0, None))?, 2);
    assert!(op(db, deck(0, None)).is_err());
    op(db, deck(0, Some(2)))?;
    assert!(op(db, deck(2, Some(3))).is_err());
    let save = |id, revision| Save {
        id,
        revision,
        deck: 3,
        draft: crate::native::Draft::qa("Question".into(), "答案".into()),
        uploads: Default::default(),
        prior_tags: Some(vec!["chapter::2".into()]),
        tags: "chapter::2".into(),
    };
    db.execute_batch("CREATE TRIGGER fail_save BEFORE INSERT ON scheduling_state BEGIN SELECT RAISE(ABORT,'fail');END;")?;
    assert!(op(db, save(0, 0)).is_err());
    assert_eq!(
        db.query_row("SELECT count(*) FROM notes", [], |r| r.get::<_, i64>(0))?,
        1
    );
    db.execute_batch("DROP TRIGGER fail_save")?;
    op(db, save(0, 0))?;
    op(db, save(0, 0))?;
    let ids = |db: &rusqlite::Connection| crate::queue::build(db, now(0), 2, &[]).unwrap().ids;
    assert_eq!(ids(db), vec![2]);
    let guid = detail(db, 2)?["guid"].clone();
    op(db, save(2, 0))?;
    assert_eq!(detail(db, 2)?["guid"], guid);
    assert!(op(db, save(2, 0)).is_err());
    let flag = |revision, flag, value| Flag {
        id: 2,
        revision,
        flag,
        value,
    };
    assert!(op(db, flag(0, Kind::Suspended, true)).is_err());
    assert_eq!(ids(db), vec![2]);
    op(db, flag(1, Kind::Suspended, true))?;
    assert_eq!(ids(db), vec![3]);
    assert_eq!(
        browse(db, now(0), 2, "chapter", "suspended", 0)?["count"],
        1
    );
    op(db, flag(2, Kind::Suspended, false))?;
    op(db, flag(3, Kind::Deleted, true))?;
    assert_eq!(browse(db, now(0), 2, "question", "deleted", 0)?["count"], 1);
    op(db, flag(4, Kind::Deleted, false))?;
    op(db, flag(5, Kind::Marked, true))?;
    assert_eq!(browse(db, now(0), 2, "答案", "marked", 0)?["count"], 1);
    op(db, Archive { id: 2, value: true })?;
    assert!(ids(db).is_empty());
    assert_eq!(browse(db, now(0), 0, "答案", "all", 0)?["count"], 0);
    op(
        db,
        Archive {
            id: 2,
            value: false,
        },
    )?;
    assert_eq!(ids(db), vec![2]);
    assert!(op(db, Daily { limit: -1 }).is_err());
    op(db, Daily { limit: 0 })?;
    assert!(ids(db).is_empty());
    Ok(())
}

#[test]
#[ignore = "only if the isolated M1A 20-grade evidence is available"]
fn m1a_snapshot_continuity() -> anyhow::Result<()> {
    let source = Path::new("../.measure/fixtures/m1a/study.db");
    if !source.exists() {
        println!("M1A fixture unavailable, skipped");
        return Ok(());
    }
    let wal = source.with_file_name("study.db-wal");
    assert!(!wal.exists() || wal.metadata()?.len() == 0);
    let dir = Path::new("../.measure").join(format!("continuity-{}", Clock::now().utc));
    std::fs::create_dir(&dir)?;
    let copy = dir.join("copy.db");
    std::fs::copy(source, &copy)?;
    let mut db = store::open(&copy)?;
    let summary = |db: &rusqlite::Connection| {
        db.query_row("SELECT (SELECT count(*) FROM cards),(SELECT count(*) FROM assets),(SELECT count(*) FROM review_log),(SELECT count(*) FROM effective_reviews),(SELECT count(*) FROM scheduling_state WHERE memory IS NOT NULL)",[],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?,r.get::<_,i64>(2)?,r.get::<_,i64>(3)?,r.get::<_,i64>(4)?)))
    };
    let before = summary(&db)?;
    assert_eq!(before, (848, 194, 20, 20, 20));
    let batch = crate::anki::inspect(Path::new(
        "../test-assets/CS408-Past-Exams-Full-Guide-20261109.apkg",
    ))?;
    let report = batch.commit(&mut db, Clock::now().utc)?;
    assert_eq!(report["existing"], 847);
    assert_eq!(report["added"], 0);
    drop(batch);
    assert_eq!(summary(&db)?, before);
    let backup = dir.join("before.db");
    store::backup(&db, &backup)?;
    let log = crate::catalog::last(&db)?.unwrap();
    crate::catalog::change(&mut db, Clock::now(), crate::catalog::Action::Undo { log })?;
    assert_eq!(summary(&db)?, (848, 194, 20, 19, 19));
    let safety = dir.join("before-restore.db");
    store::restore(&mut db, &backup, &safety)?;
    assert_eq!(summary(&db)?, before);
    let pre = store::open(&safety)?;
    assert_eq!(summary(&pre)?.3, 19);
    assert_eq!(crate::catalog::last(&db)?, Some(log));
    println!("M1A copied schema2 {dir:?} cards/assets/raw/effective/scheduled {before:?}; undo 19; backup restore 20; safety copy 19");
    Ok(())
}

#[test]
#[ignore = "requires the closed M2 probe database, never a production profile"]
fn closed_m2_schema3_compatibility() -> anyhow::Result<()> {
    let source = Path::new("../.measure/fixtures/m2/study.db");
    if !source.is_file() {
        println!("skipped, M2 evidence missing");
        return Ok(());
    }
    let wal = source.with_file_name("study.db-wal");
    anyhow::ensure!(!wal.exists() || wal.metadata()?.len() == 0);
    let root = Path::new("../.measure").join(format!(
        "m4a-continuity-{}-{}",
        Clock::now().utc,
        std::process::id()
    ));
    std::fs::create_dir(&root)?;
    let target = root.join("study.db");
    std::fs::copy(source, &target)?;
    let mut s = Service::boot(store::open(&target)?, Clock::now())?;
    let mut pref = s.desk.settings.clone();
    pref.zoom = 150;
    pref.scene = "independent-fixture".into();
    s.act(
        s.desk.revision,
        Action::Set { settings: pref },
        Clock::now(),
    )?;
    drop(s);
    let reopened = Service::boot(store::open(&target)?, Clock::now())?;
    assert_eq!(reopened.desk.settings.zoom, 150);
    assert_eq!(reopened.desk.settings.scene, "independent-fixture");
    assert_eq!(
        reopened
            .db
            .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))?,
        5
    );
    let counts=reopened.db.query_row("SELECT (SELECT count(*) FROM cards),(SELECT count(*) FROM assets),(SELECT count(*) FROM review_log),(SELECT count(*) FROM review_undo)",[],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,i64>(1)?,r.get::<_,i64>(2)?,r.get::<_,i64>(3)?)))?;
    assert_eq!(counts, (851, 195, 6, 1));
    println!("M2 -> M4A isolated copy {root:?} inventory {counts:?}");
    Ok(())
}

#[test]
fn subject_edit_legacy_history_and_reopen() {
    let s = service();
    s.db.execute(
        "UPDATE workspace SET state=json_remove(state,'$.subjects')",
        [],
    )
    .unwrap();
    let mut s = Service::boot(s.db, now(0)).unwrap();
    assert_eq!(s.desk.subjects.0.len(), 5);
    let add = |n: &str| Action::AddSubject { name: n.to_owned() };
    let rename = |a: &str, b: &str| Action::RenameSubject {
        from: a.to_owned(),
        name: b.to_owned(),
    };
    for invalid in [" ", "英语", "A\nB", "abcdefghijklmnopqrstuvwxyz"] {
        assert!(s.act(0, add(invalid), now(0)).is_err());
    }
    act(&mut s, add("  OS  "), 0);
    assert_eq!(s.desk.settings.subject, "OS");
    assert!(s.act(1, add("os"), now(0)).is_err());
    assert!(s.act(0, rename("OS", "系统"), now(0)).is_err());
    act(&mut s, Action::Start, 0);
    assert!(s.act(2, rename("OS", "系统"), now(100)).is_err());
    act(&mut s, Action::Pause, 2000);
    assert!(s.act(3, add("网络"), now(2000)).is_err());
    act(&mut s, Action::Finish, 2000);
    s.db.execute_batch("CREATE TRIGGER fail_subject BEFORE UPDATE OF state ON workspace BEGIN SELECT RAISE(ABORT,'disk'); END;").unwrap();
    assert!(s.act(4, rename("OS", "系统"), now(2000)).is_err());
    assert_eq!(s.view(now(2000)).unwrap().summary.subjects["OS"], 2000);
    assert_eq!(s.desk.settings.subject, "OS");
    s.db.execute_batch("DROP TRIGGER fail_subject").unwrap();
    act(&mut s, rename("OS", "操作系统"), 2000);
    act(&mut s, rename("英语", "考研英语"), 2000);
    let s = Service::boot(s.db, now(3000)).unwrap();
    assert_eq!(s.desk.settings.subject, "操作系统");
    assert!(s.desk.subjects.0.contains(&"考研英语".into()));
    assert!(!s.desk.subjects.0.contains(&"英语".into()));
    let t = s.view(now(3000)).unwrap().summary;
    assert_eq!(
        (
            t.subjects.len(),
            t.subjects["操作系统"],
            t.today,
            t.sessions
        ),
        (1, 2000, 2000, 1)
    );
}

#[test]
fn subject_archive_preserves_history_across_reopen() {
    let dir = std::env::temp_dir().join(format!(
        "pine-subject-archive-{}-{}",
        std::process::id(),
        Clock::now().utc
    ));
    std::fs::create_dir(&dir).unwrap();
    let path = dir.join("study.db");
    let mut s = Service::boot(store::open(&path).unwrap(), now(0)).unwrap();
    let add = |n: &str| Action::AddSubject { name: n.into() };
    let archive = |n: &str| Action::ArchiveSubject { name: n.into() };
    let restore = |n: &str| Action::RestoreSubject { name: n.into() };
    act(&mut s, add("OS"), 0);
    // A v0.4.2 checkpoint contains custom names but no archive data.
    s.db.execute(
        "UPDATE workspace SET state=json_remove(state,'$.archived_subjects')",
        [],
    )
    .unwrap();
    drop(s);
    let mut s = Service::boot(store::open(&path).unwrap(), now(0)).unwrap();
    assert!(s.desk.archived_subjects.is_empty());
    assert_eq!(s.desk.subjects.0.len(), 6);
    act(&mut s, Action::Start, 0);
    assert!(s.act(s.desk.revision, archive("OS"), now(100)).is_err());
    act(&mut s, Action::Pause, 2000);
    assert!(s.act(s.desk.revision, archive("OS"), now(2000)).is_err());
    act(&mut s, Action::Finish, 2000);
    let rows = |s: &Service| {
        let snapshot: String = s.db.query_row(
            "SELECT json_group_array(json_array(id,subject,mode,started_ms,ended_ms,utc_offset,elapsed_ms,count_sleep)) FROM sessions", [], |r| r.get(0)
        ).unwrap();
        let days: String =
            s.db.query_row(
                "SELECT json_group_array(json_array(session_id,day,elapsed_ms)) FROM session_days",
                [],
                |r| r.get(0),
            )
            .unwrap();
        (snapshot, days)
    };
    let history = rows(&s);
    s.db.execute_batch("CREATE TRIGGER fail_archive BEFORE UPDATE OF state ON workspace BEGIN SELECT RAISE(ABORT,'disk'); END;").unwrap();
    assert!(s.act(s.desk.revision, archive("OS"), now(2100)).is_err());
    assert!(s.desk.archived_subjects.is_empty());
    assert_eq!(s.desk.settings.subject, "OS");
    assert_eq!(rows(&s), history);
    s.db.execute_batch("DROP TRIGGER fail_archive").unwrap();
    act(&mut s, archive("OS"), 2200);
    assert_eq!(s.desk.settings.subject, "英语");
    assert_eq!(s.desk.archived_subjects, vec!["OS"]);
    assert_eq!(rows(&s), history);
    let mut settings = s.desk.settings.clone();
    settings.subject = "OS".into();
    assert!(s
        .act(s.desk.revision, Action::Set { settings }, now(2200))
        .is_err());
    assert!(s.act(s.desk.revision, add("os"), now(2200)).is_err());
    assert!(s
        .act(
            s.desk.revision,
            Action::RenameSubject {
                from: "英语".into(),
                name: " OS ".into()
            },
            now(2200)
        )
        .is_err());
    assert!(s
        .act(
            s.desk.revision,
            Action::RenameSubject {
                from: "OS".into(),
                name: "System".into()
            },
            now(2200)
        )
        .is_err());
    for n in ["英语", "数学", "政治", "专业课"] {
        act(&mut s, archive(n), 2300);
    }
    assert_eq!(s.desk.settings.subject, "阅读");
    assert!(s.act(s.desk.revision, archive("阅读"), now(2300)).is_err());
    assert!(s
        .act(s.desk.revision, restore("不存在"), now(2300))
        .is_err());
    drop(s);
    let mut s = Service::boot(store::open(&path).unwrap(), now(3000)).unwrap();
    assert_eq!(s.desk.archived_subjects.len(), 5);
    assert_eq!(s.desk.settings.subject, "阅读");
    assert_eq!(rows(&s), history);
    let view = s.view(now(3000)).unwrap();
    assert_eq!(
        (
            view.summary.today,
            view.summary.sessions,
            view.summary.subjects["OS"]
        ),
        (2000, 1, 2000)
    );
    act(&mut s, Action::Start, 3000);
    assert!(s.act(s.desk.revision, restore("OS"), now(3100)).is_err());
    act(&mut s, Action::Finish, 3000);
    // This second zero-length session is unrelated; retain it across restore.
    let history = rows(&s);
    act(&mut s, restore("OS"), 3200);
    assert!(s.act(s.desk.revision, restore("OS"), now(3200)).is_err());
    let mut settings = s.desk.settings.clone();
    settings.subject = "OS".into();
    act(&mut s, Action::Set { settings }, 3200);
    assert_eq!(rows(&s), history);
    drop(s);
    let s = Service::boot(store::open(&path).unwrap(), now(3500)).unwrap();
    assert_eq!(rows(&s), history);
    assert_eq!(s.desk.settings.subject, "OS");
    assert!(!s.desk.archived_subjects.contains(&"OS".into()));
    assert_eq!(s.view(now(3500)).unwrap().summary.subjects["OS"], 2000);
    drop(s);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn retired_builtin_load_fallback_is_non_destructive() {
    let mut s = service();
    act(&mut s, Action::Start, 0);
    act(&mut s, Action::Finish, 5000);
    // Simulate a v0.4.3 checkpoint that selected the retired rear view.
    s.db.execute(
        "UPDATE workspace SET state=json_set(state,'$.settings.scene','quiet')",
        [],
    )
    .unwrap();
    let raw = |s: &Service| {
        s.db.query_row("SELECT state FROM workspace WHERE id=1", [], |r| {
            r.get::<_, String>(0)
        })
        .unwrap()
    };
    let saved = raw(&s);
    let mut s = Service::boot(s.db, now(6000)).unwrap();
    assert_eq!(s.desk.settings.scene, "lamplight");
    assert_eq!(raw(&s), saved);
    let before = s.view(now(6000)).unwrap().summary;
    let mut settings = s.desk.settings.clone();
    settings.scene = "quiet".into();
    assert!(s
        .act(s.desk.revision, Action::Set { settings }, now(6000))
        .is_err());
    assert_eq!(raw(&s), saved);
    let mut settings = s.desk.settings.clone();
    settings.scene = "imported-synthetic".into();
    act(&mut s, Action::Set { settings }, 6000);
    let s = Service::boot(s.db, now(7000)).unwrap();
    assert_eq!(s.desk.settings.scene, "imported-synthetic");
    let after = s.view(now(7000)).unwrap().summary;
    assert_eq!(
        (before.today, before.sessions, before.days, before.subjects),
        (after.today, after.sessions, after.days, after.subjects)
    );
}
