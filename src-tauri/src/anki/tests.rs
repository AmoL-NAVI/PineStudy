use super::*;
fn open(name: &str) -> Result<Batch> {
    inspect(&Path::new("../test-assets/fixtures").join(format!("{name}.apkg")))
}
#[test]
#[ignore = "python scripts/fixtures.py"]
fn fixtures() -> Result<()> {
    for name in [
        "path",
        "case",
        "link",
        "dup-key",
        "zip-dup",
        "zip-slip",
        "bomb",
        "zstd-bomb",
        "duplicate",
        "bad-sha",
    ] {
        let failure = open(name)
            .err()
            .with_context(|| format!("{name} 应当拒绝"))?;
        println!("{name} refused {failure}");
    }
    for name in [
        "basic",
        "reverse",
        "cloze",
        "modern",
        "hidden",
        "ambiguous",
        "missing",
    ] {
        let p = open(name)?;
        let mut db = crate::persistence::open(Path::new(":memory:"))?;
        let r = p.commit(&mut db, 1)?;
        let count = if matches!(name, "reverse" | "cloze") {
            2
        } else {
            1
        };
        assert_eq!(r["added"], count);
        let problem = matches!(name, "hidden" | "ambiguous" | "missing");
        assert_eq!(r["repair"], problem as usize, "{name}");
        let q = crate::queue::build(&db, crate::focus::Clock::now(), 2, &[])?;
        assert_eq!(q.ids.len(), (!problem) as usize);
        if name == "modern" {
            assert_eq!(r["history"], 1);
            assert_eq!(r["format"], "collection.anki21b");
            assert!(crate::memory::read(&db, 2, true)?.memory.is_none())
        }
        if name == "reverse" {
            assert_eq!(p.cards[1].card.draft.face()?["front"], "Answer 0")
        }
        if name == "cloze" {
            assert_eq!(p.cards[0].card.draft.face()?["front"], "The […] and Moon");
            assert_eq!(p.cards[1].card.draft.face()?["front"], "The Sun and […]");
        }
        if name == "basic" {
            assert_eq!(open("changed")?.preview(&db)?["conflicts"], 1)
        }
        assert_eq!(p.commit(&mut db, 2)?["added"], 0);
    }
    Ok(())
}
#[test]
fn unsafe_svg() {
    for x in [
        r#"<script>alert(1)</script>"#,
        r#"<image href="https://example.invalid"/>"#,
        r#"<rect style="background:url(//x)"/>"#,
        r#"<g onload="x()"/>"#,
        r##"<g id="r"><use href="#r"/></g>"##,
    ] {
        assert_eq!(
            media::mime(format!(r#"<svg xmlns="http://www.w3.org/2000/svg">{x}</svg>"#).as_bytes())
                .0,
            ""
        )
    }
}
#[test]
#[ignore = "python scripts/fixtures.py"]
fn large() -> Result<()> {
    let file = std::env::temp_dir().join(format!(
        "pine-bench-{}-{}.db",
        std::process::id(),
        chrono::Utc::now().timestamp_millis()
    ));
    let mut db = crate::persistence::open(&file)?;
    let a = Instant::now();
    let p = open("large")?;
    let b = Instant::now();
    let preview = p.preview(&db)?;
    let c = Instant::now();
    let report = p.commit(&mut db, 1)?;
    let d = Instant::now();
    let data = crate::queue::dashboard(&db, crate::focus::Clock::now(), 2, &[], true)?;
    let e = Instant::now();
    assert_eq!(report["added"], 10000);
    assert_eq!(preview["added"], 10000);
    assert_eq!(data["remaining"], 20);
    println!(
        "10k parse={:?} preview={:?} commit={:?} first queue+face={:?} db bytes={}",
        b - a,
        c - b,
        d - c,
        e - d,
        file.metadata()?.len()
    );
    let search = crate::catalog::browse(
        &db,
        crate::focus::Clock::now(),
        2,
        "Answer 9999",
        "fresh",
        0,
    )?;
    assert_eq!(search["count"], 1);
    assert_eq!(search["items"][0]["id"], 10001);
    let last = crate::catalog::browse(&db, crate::focus::Clock::now(), 2, "", "all", 249)?;
    assert_eq!(last["items"].as_array().unwrap().len(), 40);
    let f = Instant::now();
    assert_eq!(p.commit(&mut db, 2)?["existing"], 10000);
    println!(
        "10k literal search + last page {:?}, reimport {:?}, db {:?}",
        f - e,
        f.elapsed(),
        file
    );
    drop(db);
    std::fs::remove_file(file)?;
    Ok(())
}

#[test]
#[ignore = "requires local test-assets"]
fn basic_export() -> Result<()> {
    use crate::catalog::{change, Action::*};
    let now = crate::focus::Clock::now();
    let mut db = crate::persistence::open(Path::new(":memory:"))?;
    let dir = std::env::temp_dir().join(format!("pine-export-{}-{}", std::process::id(), now.utc));
    std::fs::create_dir(&dir)?;
    let p = open("basic")?;
    p.commit(&mut db, 1)?;
    let old = crate::memory::read(&db, 2, false)?;
    let front = old.native.draft.front;
    change(
        &mut db,
        now,
        Save {
            id: 2,
            revision: 0,
            deck: 3,
            draft: Draft::qa(front.clone(), "更新<script>unsafe()</script>".into()),
            uploads: Default::default(),
            prior_tags: Some(vec!["chapter::1".into(), "exam".into()]),
            tags: "测试".into(),
        },
    )?;
    assert_eq!(p.commit(&mut db, 2)?["conflicts"], 1);
    let r = export::write(&db, 2, &dir, now.utc)?;
    assert_eq!(r["media"], 1);
    let path = Path::new(r["file"].as_str().unwrap());
    let pkg = inspect(path)?;
    assert_eq!(pkg.cards[0].card.draft.face()?["back"], "更新");
    assert_eq!(pkg.cards[0].deck, "Study::Year");
    assert_eq!(pkg.notes.values().next().unwrap().tags, ["测试"]);
    assert_eq!(pkg.report["missing"], 0);
    assert_eq!(pkg.commit(&mut db, 3)?["added"], 0);
    assert!(export::write(&db, 2, &dir, now.utc).is_err());
    assert_eq!(inspect(path)?.digest, pkg.digest);
    assert!(!path.with_extension("partial").exists());
    assert_eq!(
        crate::memory::read(&db, 2, false)?.native.draft.front,
        front
    );
    std::fs::remove_file(path)?;
    std::fs::remove_dir(dir)?;
    Ok(())
}

#[test]
fn unrecognized_template_has_no_question() {
    let fields = ["公开".to_string(), "不应出现在正面".to_string()];
    let mut model = json!({"type":0,"flds":[{"name":"Foo"},{"name":"Bar"}],"tmpls":[{"ord":0,"qfmt":"{{Foo}}","afmt":"{{Bar}}"}]});
    assert!(template::convert(&model, &fields, 0).is_err());
    model["flds"] = json!([{"name":"Front"},{"name":"Back"}]);
    model["tmpls"][0] =
        json!({"ord":0,"qfmt":"{{Front}}<script>anything()</script>","afmt":"{{Back}}"});
    assert!(template::convert(&model, &fields, 0).is_err());
}
