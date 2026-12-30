//! Data-only legacy Basic export. Never copy model markup, CSS, scheduling or revlog.
use super::*;
use dom_query::{Document, NodeRef};
use std::{fs::OpenOptions, io::Write};
use zip::{write::SimpleFileOptions, ZipWriter};

struct Face<'a> {
    db: &'a Connection,
    card: &'a crate::native::NativeCard,
    files: BTreeMap<String, String>,
    nodes: usize,
}
impl Face<'_> {
    fn render(&mut self, s: &str) -> Result<String> {
        let mut result = String::new();
        ensure!(
            s.len() <= 1 << 20 && !s.to_ascii_lowercase().contains("[sound:"),
            "不支持的卡面"
        );
        self.walk(Document::fragment(s).root(), 0, &mut result)?;
        ensure!(!result.trim().is_empty(), "卡面为空");
        Ok(result)
    }
    fn walk(&mut self, node: NodeRef<'_>, depth: usize, out: &mut String) -> Result<()> {
        self.nodes += 1;
        ensure!(depth <= 64 && self.nodes <= 30000, "卡面过于复杂");
        if node.is_text() {
            let text = node.text();
            out.push_str(
                &text
                    .replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;")
                    .replace('\n', "<br>"),
            );
            return Ok(());
        }
        let name = node.node_name().unwrap_or_default();
        let tag = name.as_ref();
        if node.attr("hidden").is_some()
            || node.attr("aria-hidden").as_deref() == Some("true")
            || matches!(
                tag,
                "script"
                    | "style"
                    | "iframe"
                    | "template"
                    | "svg"
                    | "math"
                    | "object"
                    | "embed"
                    | "audio"
                    | "video"
                    | "form"
                    | "details"
                    | "button"
                    | "textarea"
                    | "noscript"
            )
        {
            return Ok(());
        }
        if tag == "img" {
            let src = node.attr("src").context("缺少图片名")?;
            let digest = self
                .card
                .refs()
                .into_iter()
                .find(|m| m.name == src.as_ref())
                .context("图片未登记")?
                .digest
                .clone();
            let mime: String =
                self.db
                    .query_row("SELECT mime FROM assets WHERE digest=?", [&digest], |r| {
                        r.get(0)
                    })?;
            let ext = match mime.as_str() {
                "image/png" => "png",
                "image/jpeg" => "jpg",
                "image/svg+xml" => "svg",
                _ => anyhow::bail!("不支持的图片"),
            };
            ensure!(
                digest.len() == 64 && digest.bytes().all(|x| x.is_ascii_hexdigit()),
                "无效摘要"
            );
            let file = format!("{digest}.{ext}");
            out.push_str(&format!("<img src=\"{file}\">"));
            self.files.insert(file, digest);
            return Ok(());
        }
        let wrap = matches!(
            tag,
            "p" | "div"
                | "b"
                | "i"
                | "u"
                | "strong"
                | "em"
                | "small"
                | "sup"
                | "sub"
                | "pre"
                | "code"
                | "ul"
                | "ol"
                | "li"
                | "table"
                | "tbody"
                | "tr"
                | "td"
                | "th"
                | "mark"
                | "blockquote"
                | "figure"
                | "figcaption"
        );
        if wrap || matches!(tag, "br" | "hr") {
            if tag == "div"
                && node.attr("class").is_some_and(|v| {
                    v.split_whitespace()
                        .any(|s| matches!(s, "choice" | "option"))
                })
            {
                out.push_str("<div class=\"choice\">")
            } else {
                out.push_str(&format!("<{tag}>"))
            }
        }
        for child in node.children() {
            self.walk(child, depth + 1, out)?
        }
        if wrap {
            out.push_str(&format!("</{tag}>"))
        }
        Ok(())
    }
}

fn basic() -> Value {
    let field = |name: &str, ord: i32| json!({"name":name,"ord":ord,"sticky":false,"rtl":false,"font":"Arial","size":20,"media":[]});
    json!({"id":1720000000001i64,"name":"PineStudy Basic","type":0,"mod":1720000000,"usn":-1,"sortf":0,"did":1,
 "tmpls":[{"name":"Basic","ord":0,"qfmt":"{{Front}}","afmt":"{{FrontSide}}<hr id=answer>{{Back}}","bqfmt":"","bafmt":"","did":null}],
 "flds":[field("Front",0),field("Back",1)],"css":".card{font:20px sans-serif;text-align:left} img{max-width:100%}",
 "latexPre":"","latexPost":"","latexsvg":false,"tags":[],"vers":[],"req":[[0,"all",[0]]]})
}
fn deck_info(id: i64, name: &str) -> Value {
    json!({"id":id,"name":name,"mod":0,"usn":-1,"desc":"","dyn":0,"collapsed":false,"browserCollapsed":false,"conf":1,"extendNew":0,"extendRev":0,"newToday":[0,0],"revToday":[0,0],"lrnToday":[0,0],"timeToday":[0,0]})
}
pub fn write(db: &Connection, deck: i64, dir: &Path, now: i64) -> Result<Value> {
    let snap = db.unchecked_transaction()?;
    let mut col = Connection::open_in_memory()?;
    let tx = col.transaction()?;
    tx.execute_batch(include_str!("legacy.sql"))?;
    let mut decks = json!({"1":deck_info(1,"Default")});
    let mut files = BTreeMap::new();
    let (mut added, mut skipped, mut reduced, mut size) = (0i64, 0, 0, 0);
    let mut st=snap.prepare(&format!("{} SELECT c.id,c.deck_id,t.path,n.guid,n.tags,b.body,n.package,c.issue,c.template_ordinal,
 json_array_length(m.config,'$.tmpls'),json_extract(m.config,'$.type'),json_array_length(n.fields)
 FROM cards c JOIN native_cards b ON b.card_id=c.id JOIN notes n ON n.id=c.note_id JOIN tree t ON t.id=c.deck_id LEFT JOIN models m ON m.digest=n.model
 WHERE c.deck_id IN scope AND c.deleted=0 ORDER BY c.id",crate::catalog::TREE))?;
    let mut rows = st.query([deck])?;
    while let Some(r) = rows.next()? {
        let guid: String = r.get(3)?;
        let path: String = r.get(2)?;
        if !r.get::<_, String>(7)?.is_empty()
            || r.get::<_, i64>(8)? != 0
            || r.get::<_, Option<i64>>(9)?.unwrap_or(1) != 1
            || r.get::<_, Option<i64>>(10)?.unwrap_or(0) != 0
            || path.contains(['<', '>'])
            || guid.chars().any(char::is_control)
        {
            skipped += 1;
            continue;
        }
        let native: crate::native::NativeCard = serde_json::from_str(&r.get::<_, String>(5)?)?;
        if native.draft.kind == crate::native::Kind::Cloze {
            skipped += 1;
            continue;
        }
        let raw = native.draft.face()?;
        let mut face = Face {
            db: &snap,
            card: &native,
            files: BTreeMap::new(),
            nodes: 0,
        };
        let (Ok(front), Ok(mut back)) = (
            face.render(raw["front"].as_str().unwrap_or("")),
            face.render(raw["back"].as_str().unwrap_or("")),
        ) else {
            skipped += 1;
            continue;
        };
        if native.draft.kind == crate::native::Kind::Choice {
            ensure!(
                native.draft.key.len() == 1
                    && matches!(native.draft.key.as_bytes()[0], b'A'..=b'H'),
                "答案标记无效"
            );
            back = format!("<p>【答案】{}</p>{back}", native.draft.key);
        }
        if let Some(example) = raw["example"].as_str() {
            back.push_str("<br>");
            back.push_str(&face.render(example)?)
        }
        if front.len() + back.len() >= 1 << 20 || face.files.len() > 32 {
            skipped += 1;
            continue;
        }
        if r.get::<_, i64>(11)? > 2 {
            reduced += 1
        }
        files.extend(face.files);
        let did = 1720000001000 + r.get::<_, i64>(1)?;
        decks[did.to_string()] = deck_info(did, &path);
        let tags: Vec<String> = serde_json::from_str(&r.get::<_, String>(4)?)?;
        let tags = format!(" {} ", tags.join(" "));
        size += front.len() + back.len() + tags.len();
        ensure!(
            added < 100000 && size <= 80 << 20 && files.len() <= 9998,
            "导出过大，请选择子牌组"
        );
        let id = now + added;
        let sfld = Document::fragment(front.as_str()).text().to_string();
        let csum = u32::from_be_bytes(sha1::Sha1::digest(sfld.as_bytes())[..4].try_into()?);
        tx.execute(
            "INSERT INTO notes VALUES(?,?,1720000000001,?,-1,?,?,?,?,0,'')",
            params![
                id,
                guid,
                now / 1000,
                tags,
                format!("{front}\x1f{back}"),
                sfld,
                csum
            ],
        )?;
        added += 1;
        tx.execute(
            "INSERT INTO cards VALUES(?,?,?,0,?,-1,0,0,?,0,0,0,0,0,0,0,0,'')",
            params![id, id, did, now / 1000, added],
        )?;
    }
    ensure!(added > 0, "没有可导出的基础卡片，已跳过 {skipped} 张");
    let config = json!({"1":{"id":1,"name":"Default","mod":0,"usn":0,"maxTaken":60,"autoplay":true,"timer":0,"replayq":true,"dyn":false,
 "new":{"bury":true,"delays":[1,10],"initialFactor":2500,"ints":[1,4,7],"order":1,"perDay":20,"separate":true},
 "rev":{"bury":true,"ease4":1.3,"fuzz":0.05,"ivlFct":1,"maxIvl":36500,"minSpace":1,"perDay":200,"hardFactor":1.2},
 "lapse":{"delays":[10],"leechAction":0,"leechFails":8,"minInt":1,"mult":0}}});
    tx.execute(
        "INSERT INTO col VALUES(1,?,?,?,11,0,0,0,'{}',?,?,?,'{}')",
        params![
            now / 1000,
            now,
            now,
            json!({"1720000000001":basic()}).to_string(),
            decks.to_string(),
            config.to_string()
        ],
    )?;
    tx.commit()?;
    let sql = col.serialize(rusqlite::MAIN_DB)?;
    ensure!(sql.len() <= 96 << 20, "集合过大，请选择子牌组");
    let path = dir.join(format!("PineStudy-{now}.apkg"));
    let tmp = path.with_extension("partial");
    let out = OpenOptions::new().write(true).create_new(true).open(&tmp)?;
    let result = (|| -> Result<()> {
        let mut z = ZipWriter::new(out);
        let opt = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        z.start_file("collection.anki2", opt)?;
        z.write_all(&sql)?;
        let mut map = BTreeMap::new();
        let mut total = sql.len();
        for (i, (name, digest)) in files.iter().enumerate() {
            let bytes =
                snap.query_row("SELECT data FROM assets WHERE digest=?", [digest], |r| {
                    r.get::<_, Vec<u8>>(0)
                })?;
            total += bytes.len();
            ensure!(total <= 250 << 20, "媒体总量超限，请选择子牌组");
            ensure!(
                hash(&bytes) == *digest && !media::mime(&bytes).0.is_empty(),
                "媒体校验失败"
            );
            z.start_file(i.to_string(), opt)?;
            z.write_all(&bytes)?;
            map.insert(i.to_string(), name);
        }
        z.start_file("media", opt)?;
        serde_json::to_writer(&mut z, &map)?;
        z.finish()?.sync_all()?;
        // Publish without replacing any existing file, including on timestamp collisions.
        std::fs::hard_link(&tmp, &path)?;
        Ok(())
    })();
    let _ = std::fs::remove_file(tmp);
    result?;
    Ok(json!({"file":path,"cards":added,"skipped":skipped,"media":files.len(),"reduced":reduced}))
}
