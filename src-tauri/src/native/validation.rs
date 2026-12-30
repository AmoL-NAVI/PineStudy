use super::*;
use crate::{
    catalog::{self, Action},
    focus::Clock,
    memory, persistence,
};
use base64::prelude::*;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};
pub(super) fn dir(label: &str) -> Result<PathBuf> {
    let out = Path::new("../.measure").join(format!(
        "m2-{label}-{}-{}",
        Clock::now().utc,
        std::process::id()
    ));
    fs::create_dir_all(&out)?;
    Ok(out)
}
#[test]
fn grouped_options_and_ambiguous_answers() {
    let m = model(
        &["Options", "Answer", "Question"],
        "{{Question}}<br>{{Options}}",
        "{{Answer}}",
        0,
    );
    let p = Provenance {
        source: "anki".into(),
        guid: "reordered".into(),
        model: None,
        fingerprint: None,
        package: None,
    };
    let parse = |options: &str, answer: &str| {
        crate::anki::normalize(
            &p,
            &m,
            &[options.into(), answer.into(), "7. 选词".into()],
            0,
            &MediaIndex::new(),
        )
    };
    let ok = parse("A. rain\nB. snow", "B");
    assert_eq!(ok.draft.key, "B");
    assert!(ok.issue.is_empty(), "{}", ok.issue);
    assert_eq!(
        ok.front
            .iter()
            .filter(|b| matches!(b, ContentBlock::Option { .. }))
            .count(),
        2
    );
    for broken in [
        parse("A. rain\nB. snow", "7. A/B"),
        parse("A. rain\nA. snow", "A"),
        parse("A. rain\nB. snow", "C"),
        parse("A. rain\nB. snow", "A or B"),
    ] {
        assert!(!broken.issue.is_empty() && broken.front.is_empty())
    }
    let mut draft = ok.draft;
    draft.key = "A".into();
    assert!(
        !NativeCard::build(&p, 0, draft, String::new(), true, &MediaIndex::new())
            .issue
            .is_empty()
    );
}
#[test]
fn migration_preserves_edited_import_and_shared_tags() -> Result<()> {
    let root = dir("edited")?;
    let file = root.join("study.db");
    let mut db = Connection::open(&file)?;
    let tx = db.transaction()?;
    tx.execute_batch(include_str!("../001.sql"))?;
    persistence::save(&tx, &crate::focus::Desk::default(), 0)?;
    tx.execute_batch(include_str!("../002.sql"))?;
    let config = model(&["Front", "Back"], "{{Front}}", "{{Back}}", 0).to_string();
    let md = hash(config.as_bytes());
    tx.execute("INSERT INTO models VALUES(?,?)", params![md, config])?;
    tx.execute(
        "INSERT INTO packages VALUES(?,'pre.apkg','collection.anki2',1,'{}')",
        [hash(b"pre")],
    )?;
    tx.execute("INSERT INTO notes(source,guid,markdown,fields,tags,package,model,fingerprint) VALUES('anki','shared','','[\"原题\",\"原解\"]','[\"用户标签\"]',?,?,?)",params![hash(b"pre"),md,hash(b"previous")])?;
    tx.execute_batch("INSERT INTO cards(id,deck_id,note_id,template_ordinal,edited,face,suspended,marked) VALUES(2,1,2,0,1,'{\"front\":\"已改题\",\"back\":\"已改解\"}',1,1);
        INSERT INTO scheduling_state VALUES(2,12,98765,NULL,0.85,'ts-fsrs@5.4.2 / FSRS-6.0')")?;
    tx.commit()?;
    drop(db);
    let db = persistence::open(&file)?;
    let old = catalog::detail(&db, 2)?;
    assert_eq!(old["original"], json!(["原题", "原解"]));
    assert_eq!(old["tags"], json!(["用户标签"]));
    assert_eq!(old["native"]["draft"]["front"], "已改题");
    assert_eq!(old["native"]["draft"]["back"], "已改解");
    assert_eq!(old["native"]["edited"], true);
    assert_eq!(old["revision"], 12);
    assert_eq!(old["due"], 98765);
    let exported = exchange::write(&db, 1, &root, 1)?;
    let plan = exchange::inspect(Path::new(exported["file"].as_str().unwrap()))?;
    let imported = plan.cards.iter().find(|e| e.card.edited).unwrap();
    assert!(imported.marked && imported.suspended);
    assert_eq!(imported.card.draft.back, "已改解");
    Ok(())
}
fn image() -> Vec<u8> {
    let mut b = vec![];
    {
        let mut enc = png::Encoder::new(&mut b, 1, 1);
        enc.set_color(png::ColorType::Rgb);
        let mut w = enc.write_header().unwrap();
        w.write_image_data(&[17, 99, 22]).unwrap();
    }
    b
}
fn upload() -> (String, Uploads) {
    let data = image();
    let name = format!("pine-{}.png", hash(&data));
    (
        name.clone(),
        Uploads::from([(name, BASE64_STANDARD.encode(data))]),
    )
}
fn save(id: i64, revision: i64, draft: Draft, uploads: Uploads, prior: &[&str]) -> Action {
    Action::Save {
        id,
        revision,
        deck: 1,
        draft,
        uploads,
        prior_tags: Some(prior.iter().map(|x| x.to_string()).collect()),
        tags: "独立 编辑".into(),
    }
}
fn model(fields: &[&str], question: &str, answer: &str, kind: u8) -> Value {
    json!({"type":kind,"flds":fields.iter().enumerate().map(|(i,f)|json!({"ord":i,"name":f})).collect::<Vec<_>>(),"tmpls":[{"ord":0,"qfmt":question,"afmt":answer}]})
}
pub(super) fn mixed(path: &Path) -> Result<Batch> {
    let db = Connection::open_in_memory()?;
    db.execute_batch("CREATE TABLE col(ver INTEGER,decks TEXT,models TEXT);CREATE TABLE notes(id INTEGER,guid TEXT,mid INTEGER,tags TEXT,flds TEXT);
        CREATE TABLE cards(id INTEGER,nid INTEGER,did INTEGER,ord INTEGER,type INTEGER,queue INTEGER,reps INTEGER);")?;
    let models = json!({
        "1":model(&["释义","单词"],"{{单词}}","{{FrontSide}}<hr>{{释义}}",0),
        "2":model(&["Text","Extra"],"{{cloze:Text}}","{{cloze:Text}}{{Extra}}",1),
        "3":model(&["答案","选项A","题干","解析","选项B"],"{{题干}}{{选项A}}{{选项B}}","{{答案}}<br>{{解析}}",0),
        "4":model(&["Answer","Question","Unused"],"<b>{{Question}}</b><script>throw 1</script>","{{Answer}}",0),
        "5":model(&["U","V"],"{{U}}","{{V}}",0),
        "6":model(&["Front","Back"],"{{Front}}","{{Back}}",0)
    });
    db.execute(
        "INSERT INTO col VALUES(11,?,?)",
        params![
            json!({"1":{"name":"杂项::自测"}}).to_string(),
            models.to_string()
        ],
    )?;
    let rows = [
        (1, vec!["常量", "constant"]),
        (2, vec!["{{c1::春}}夏{{c2::秋::季节}}冬", "四季"]),
        (3, vec!["B", "1", "1 + 1 = ?", "加法", "2"]),
        (
            4,
            vec![
                "安全答案",
                "<img src='pixel.png' onload='bad()'><pre><code>x &lt; y</code></pre>\\(a^2\\)",
                "<script>unsafe()</script>",
            ],
        ),
        (3, vec!["A 或 B", "1", "不确定", "说明", "2"]),
        (5, vec!["未知含义", "保留我"]),
        (6, vec!["<span hidden>泄露</span>", "回答"]),
        (2, vec!["{{c1::外{{c2::内}}}}", "嵌套"]),
        (6, vec!["<img src='missing.png'>", "回答"]),
        (6, vec!["没有答案", "<script>bad()</script>"]),
        (6, vec!["<img src='https://example.invalid/a.png'>", "外链"]),
        (
            6,
            vec![
                "<p>12. 选择</p><div class='choice'>A. 甲</div><div class='choice'>B. 乙</div>",
                "<p>12. A 12. B</p>",
            ],
        ),
    ];
    for (i, (mid, fields)) in rows.iter().enumerate() {
        let id = i + 1;
        db.execute(
            "INSERT INTO notes VALUES(?,?,?,' pack ',?)",
            params![id, format!("mixed-{id}"), mid, fields.join("\x1f")],
        )?;
        db.execute("INSERT INTO cards VALUES(?,?,1,0,0,0,0)", params![id, id])?;
    }
    db.execute("INSERT INTO cards VALUES(13,2,1,1,0,0,0)", [])?;
    let mut z = zip::ZipWriter::new(fs::File::create_new(path)?);
    let opt =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    z.start_file("collection.anki2", opt)?;
    z.write_all(&db.serialize(rusqlite::MAIN_DB)?)?;
    z.start_file("media", opt)?;
    z.write_all(br#"{"0":"pixel.png"}"#)?;
    z.start_file("0", opt)?;
    z.write_all(&image())?;
    z.finish()?;
    crate::anki::inspect(path)
}
#[test]
fn heterogeneous_adapter_and_conflicts() -> Result<()> {
    let dir = dir("synthetic")?;
    let p = mixed(&dir.join("mixed.apkg"))?;
    let mut db = persistence::open(Path::new(":memory:"))?;
    let r = p.preview(&db)?;
    println!(
        "synthetic {dir:?} types={} held={} reasons={}",
        r["types"], r["repair"], r["reasons"]
    );
    assert_eq!(r["repair"], 8);
    assert_eq!(r["added"], 13);
    assert_eq!(r["scripted"], 1);
    assert_eq!(p.cards[0].card.draft.front, "constant");
    assert_eq!(p.cards[1].card.draft.face()?["front"], "[…]夏秋冬");
    assert_eq!(p.cards[12].card.draft.face()?["front"], "春夏[…]冬");
    assert_eq!(p.cards[2].card.draft.key, "B");
    let q = serde_json::to_string(&p.cards[3].card.front)?;
    for wanted in ["formula", "image", "code"] {
        assert!(q.contains(wanted))
    }
    for bad in ["script", "onload", "bad()", "安全答案"] {
        assert!(!q.contains(bad))
    }
    for i in 4..12 {
        assert!(!p.cards[i].card.issue.is_empty() && p.cards[i].card.front.is_empty())
    }
    assert!(p.commit_checked(&mut db, 1, "wrong").is_err());
    assert_eq!(
        db.query_row("SELECT count(*) FROM cards", [], |r| r.get::<_, i64>(0))?,
        1
    );
    p.commit_checked(&mut db, 1, r["plan"].as_str().unwrap())?;
    assert!(p
        .commit_checked(&mut db, 2, r["plan"].as_str().unwrap())
        .is_err());
    assert_eq!(p.commit(&mut db, 3)?["existing"], 13);
    let now = Clock::now();
    assert_eq!(crate::queue::build(&db, now, 2, &[])?.ids.len(), 4);
    let raw = catalog::detail(&db, 7)?["original"].clone();
    assert_eq!(raw[1], "保留我");
    assert!(catalog::change(
        &mut db,
        now,
        save(
            7,
            0,
            Draft::qa("".into(), "".into()),
            Uploads::new(),
            &["pack"]
        )
    )
    .is_err());
    assert!(!memory::read(&db, 7, false)?.issue.is_empty());
    catalog::change(
        &mut db,
        now,
        save(
            7,
            0,
            Draft::qa("核对".into(), "手工答案".into()),
            Uploads::new(),
            &["pack"],
        ),
    )?;
    assert_eq!(catalog::detail(&db, 7)?["original"], raw);
    assert!(memory::read(&db, 7, false)?.issue.is_empty());
    assert_eq!(p.commit(&mut db, 4)?["conflicts"], 1);
    let saved = exchange::write(&db, 0, &dir, 1)?;
    let plan = exchange::inspect(Path::new(saved["file"].as_str().unwrap()))?;
    assert_eq!(plan.preview(&db)?["existing"], 14);
    assert_eq!(plan.report["repair"], 7);
    let mut fresh = persistence::open(Path::new(":memory:"))?;
    fresh.execute_batch("CREATE TRIGGER fail_native BEFORE INSERT ON native_cards WHEN NEW.card_id>3 BEGIN SELECT RAISE(ABORT,'failure');END;")?;
    assert!(plan.commit(&mut fresh, 5).is_err());
    assert_eq!(fresh.query_row("SELECT (SELECT count(*) FROM native_cards)+(SELECT count(*) FROM assets)+(SELECT count(*) FROM scheduling_state)+(SELECT count(*) FROM packages)",[],|r|r.get::<_,i64>(0))?,2);
    fresh.execute_batch("DROP TRIGGER fail_native")?;
    assert_eq!(plan.commit(&mut fresh, 6)?["added"], 13);
    assert_eq!(plan.commit(&mut fresh, 7)?["existing"], 14);
    Ok(())
}
#[test]
fn local_image_edit_and_failure() -> Result<()> {
    let mut db = persistence::open(Path::new(":memory:"))?;
    let dir = dir("images")?;
    let (name, uploads) = upload();
    let d = Draft::qa(format!("图像<img src='{name}'>"), "绿色".into());
    let preview = render_edit(&db, 1, d.clone(), uploads.clone())?;
    assert!(preview["images"][&name]
        .as_str()
        .unwrap()
        .starts_with("data:image/png;"));
    let before = catalog::detail(&db, 1)?;
    let now = Clock::now();
    assert!(catalog::change(&mut db, now, save(1, 0, d.clone(), Uploads::new(), &[])).is_err());
    db.execute_batch("CREATE TRIGGER broken BEFORE UPDATE ON native_cards BEGIN SELECT RAISE(ABORT,'cannot persist');END;")?;
    assert!(catalog::change(&mut db, now, save(1, 0, d.clone(), uploads.clone(), &[])).is_err());
    assert_eq!(
        db.query_row("SELECT count(*) FROM assets", [], |r| r.get::<_, i64>(0))?,
        0
    );
    assert_eq!(catalog::detail(&db, 1)?, before);
    db.execute_batch("DROP TRIGGER broken")?;
    catalog::change(&mut db, now, save(0, 0, d.clone(), uploads, &[]))?;
    let stored = catalog::detail(&db, 2)?;
    assert_eq!(stored["images"], preview["images"]);
    assert!(catalog::change(
        &mut db,
        now,
        save(2, 0, d.clone(), Uploads::new(), &["stale"])
    )
    .is_err());
    catalog::change(
        &mut db,
        now,
        save(2, 0, d, Uploads::new(), &["独立", "编辑"]),
    )?;
    let report = exchange::write(&db, 0, &dir, 1)?;
    assert_eq!(report["media"], 1);
    let batch = exchange::inspect(Path::new(report["file"].as_str().unwrap()))?;
    let mut fresh = persistence::open(Path::new(":memory:"))?;
    batch.commit(&mut fresh, 2)?;
    assert_eq!(catalog::detail(&fresh, 2)?["images"], preview["images"]);
    assert_eq!(crate::anki::export::write(&fresh, 0, &dir, 2)?["media"], 1);
    Ok(())
}
