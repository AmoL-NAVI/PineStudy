use crate::{focus::Clock, memory, queue};
use anyhow::{ensure, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Deserialize;
use serde_json::{json, Value};

// All library views select the same active subtree. Archived branches keep their history.
pub const TREE:&str="WITH RECURSIVE tree(id,path) AS (
 SELECT id,name FROM decks WHERE parent_id IS NULL AND archived=0
 UNION ALL SELECT d.id,t.path||'::'||d.name FROM decks d JOIN tree t ON d.parent_id=t.id WHERE d.archived=0
), scope(id) AS (
 SELECT id FROM tree WHERE ?1=0 OR id=?1
 UNION SELECT d.id FROM decks d JOIN scope s ON d.parent_id=s.id WHERE d.archived=0
) ";
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", deny_unknown_fields)]
pub enum Action {
    Deck {
        id: i64,
        parent: Option<i64>,
        name: String,
        limit: Option<i64>,
    },
    Archive {
        id: i64,
        value: bool,
    },
    Daily {
        limit: i64,
    },
    Save {
        id: i64,
        revision: i64,
        deck: i64,
        draft: crate::native::Draft,
        prior_tags: Option<Vec<String>>,
        #[serde(default)]
        uploads: crate::native::Uploads,
        tags: String,
    },
    Flag {
        id: i64,
        revision: i64,
        flag: Flag,
        value: bool,
    },
    Undo {
        log: i64,
    },
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Flag {
    Suspended,
    Deleted,
    Marked,
}

fn active(db: &Connection, deck: i64) -> Result<()> {
    ensure!(
        db.prepare(&format!("{TREE} SELECT 1 FROM tree WHERE id=?1"))?
            .exists([deck])?,
        "请先选择可用牌组"
    );
    Ok(())
}
pub fn last(db: &Connection) -> Result<Option<i64>> {
    Ok(db.query_row("SELECT l.id FROM review_log l JOIN scheduling_state s ON s.card_id=l.card_id
 WHERE l.id=(SELECT max(id) FROM review_log) AND l.prior_due IS NOT NULL AND l.prior_retention IS NOT NULL
 AND s.revision=l.prior_revision+1 AND s.memory=l.after_state AND s.due_ms=l.next_due_ms
 AND NOT EXISTS(SELECT 1 FROM review_undo WHERE log_id=l.id)",[],|r|r.get(0)).optional()?)
}
pub fn change(db: &mut Connection, now: Clock, action: Action) -> Result<Value> {
    let tx = db.transaction()?;
    let id = match action {
        Action::Daily { limit } => {
            ensure!((0..=9999).contains(&limit), "每日上限为 0–9999");
            tx.execute("UPDATE daily SET new_limit=? WHERE id=1", [limit])?;
            0
        }
        Action::Deck {
            id,
            name,
            parent,
            limit,
        } => {
            let name = name.trim();
            ensure!(
                !name.is_empty()
                    && name.len() <= 256
                    && !name.contains("::")
                    && !name.chars().any(char::is_control),
                "请输入有效的单级牌组名"
            );
            ensure!(
                limit.is_none_or(|v| (0..=9999).contains(&v)),
                "新卡上限为 0–9999"
            );
            if let Some(p) = parent {
                active(&tx, p)?
            }
            ensure!(
                !tx.prepare(
                    "SELECT 1 FROM decks WHERE parent_id IS ? AND name=? COLLATE NOCASE AND id<>?"
                )?
                .exists(params![parent, name, id])?,
                "同级已有此名称，请检查回收站"
            );
            let did = if id == 0 {
                tx.execute(
                    "INSERT INTO decks(parent_id,name,new_limit) VALUES(?,?,?)",
                    params![parent, name, limit],
                )?;
                tx.last_insert_rowid()
            } else {
                active(&tx, id)?;
                tx.execute(
                    "UPDATE decks SET parent_id=?,name=?,new_limit=? WHERE id=?",
                    params![parent, name, limit, id],
                )?;
                id
            };
            // Validate every descendant before commit, including cycles introduced by reparenting.
            let tree = queue::build(&tx, now, did, &[])?;
            ensure!(
                tree.decks.values().all(|d| d.path.len() <= 1024),
                "牌组路径过长"
            );
            did
        }
        Action::Archive { id, value } => {
            ensure!(
                tx.execute(
                    "UPDATE decks SET archived=?1 WHERE id=?2 AND archived<>?1",
                    params![value, id]
                )? == 1,
                "牌组状态已变化"
            );
            id
        }
        Action::Save {
            id,
            revision,
            deck,
            draft,
            prior_tags,
            uploads,
            tags,
        } => {
            active(&tx, deck)?;
            ensure!(
                tags.len() <= 16384 && !tags.contains(['\0', '\x1f']),
                "标签格式或长度无效"
            );
            let tags = json!(tags.split_whitespace().collect::<Vec<_>>()).to_string();
            let cid = if id == 0 {
                let original = serde_json::to_string(&draft)?;
                tx.execute("INSERT INTO notes(source,guid,markdown,fields,tags) VALUES('local',lower(hex(randomblob(16))),'',?,?)",params![original,tags])?;
                tx.execute(
                    "INSERT INTO cards(deck_id,note_id,template_ordinal) VALUES(?,?,0)",
                    params![deck, tx.last_insert_rowid()],
                )?;
                let cid = tx.last_insert_rowid();
                tx.execute("INSERT INTO scheduling_state(card_id,due_ms,retention,algorithm) VALUES(?,0,0.9,?)",params![cid,memory::ALGO])?;
                cid
            } else {
                let old = memory::read(&tx, id, false)?;
                ensure!(old.revision == revision, "卡片已更新，请重新打开");
                let (nid,t):(i64,String)=tx.query_row("SELECT n.id,n.tags FROM cards c JOIN notes n ON n.id=c.note_id WHERE c.id=? AND c.deleted=0",[id],|r|Ok((r.get(0)?,r.get(1)?)))?;
                ensure!(
                    Some(serde_json::from_str::<Vec<String>>(&t)?) == prior_tags,
                    "笔记标签已变化，请重新打开"
                );
                tx.execute("UPDATE notes SET tags=? WHERE id=?", params![tags, nid])?;
                bump(&tx, id, revision)?;
                id
            };
            let (mut c, media) = crate::native::edit(&tx, cid, draft, uploads)?;
            for a in media.values() {
                tx.execute(
                    "INSERT OR IGNORE INTO assets VALUES(?,?,?,?)",
                    params![a.digest, a.mime, a.data, a.preview],
                )?;
            }
            if id == 0 {
                c.edited = false;
                c.trace = "本地创建".into()
            }
            tx.execute(
                "UPDATE cards SET face=?,deck_id=?,edited=?,issue='' WHERE id=?",
                params![c.draft.face()?.to_string(), deck, c.edited, cid],
            )?;
            crate::native::store(&tx, cid, &c)?;
            cid
        }
        Action::Flag {
            id,
            revision,
            flag,
            value,
        } => {
            let col = match flag {
                Flag::Suspended => "suspended",
                Flag::Deleted => "deleted",
                Flag::Marked => "marked",
            };
            ensure!(tx.execute(&format!("UPDATE cards SET {col}=? WHERE id=? AND {col}<>? AND (deleted=0 OR ?='deleted')"),params![value,id,value,col])?==1,"卡片状态已变化");
            bump(&tx, id, revision)?;
            id
        }
        Action::Undo { log } => {
            ensure!(last(&tx)? == Some(log), "上次评分已撤销或卡片已变化");
            let cid = tx.query_row("SELECT card_id FROM review_log WHERE id=?", [log], |r| {
                r.get::<_, i64>(0)
            })?;
            tx.execute("UPDATE scheduling_state SET revision=revision+1,(memory,due_ms,retention,algorithm)=(SELECT before_state,prior_due,prior_retention,algorithm FROM review_log WHERE id=?) WHERE card_id=?",params![log,cid])?;
            tx.execute("INSERT INTO review_undo VALUES(?,?)", params![log, now.utc])?;
            cid
        }
    };
    tx.commit()?;
    Ok(json!(id))
}
fn bump(db: &Connection, id: i64, revision: i64) -> Result<()> {
    ensure!(
        db.execute(
            "UPDATE scheduling_state SET revision=revision+1 WHERE card_id=? AND revision=?",
            [id, revision]
        )? == 1,
        "版本已过期，请刷新"
    );
    Ok(())
}
pub fn detail(db: &Connection, id: i64) -> Result<Value> {
    let mut data = serde_json::to_value(memory::read(db, id, true)?)?;
    let (deck,tags,raw,guid,ord):(i64,String,String,String,i64)=db.query_row("SELECT c.deck_id,n.tags,n.fields,n.guid,c.template_ordinal FROM cards c JOIN notes n ON n.id=c.note_id WHERE c.id=?",[id],|r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?)))?;
    data["provenance"]=db.query_row("SELECT n.source,n.package,n.model,n.fingerprint,p.filename,m.config FROM cards c JOIN notes n ON n.id=c.note_id LEFT JOIN packages p ON p.digest=n.package LEFT JOIN models m ON m.digest=n.model WHERE c.id=?",[id],|r|{
        let raw=r.get::<_,Option<String>>(5)?;
        let model:Value=raw.and_then(|s|serde_json::from_str(&s).ok()).unwrap_or_default();
        let names=model["flds"].as_array().into_iter().flatten().map(|f|&f["name"]).collect::<Vec<_>>();
        Ok(json!({"source":r.get::<_,String>(0)?,"package":r.get::<_,Option<String>>(1)?,"model":r.get::<_,Option<String>>(2)?,"fingerprint":r.get::<_,Option<String>>(3)?,"file":r.get::<_,Option<String>>(4)?,"names":names}))
    })?;
    data["deckId"] = json!(deck);
    data["tags"] = serde_json::from_str(&tags)?;
    data["original"] = serde_json::from_str(&raw)?;
    data["guid"] = json!(guid);
    data["ordinal"] = json!(ord);
    let mut history=db.prepare("SELECT reviewed_ms,rating,next_due_ms,u.log_id IS NOT NULL FROM review_log l LEFT JOIN review_undo u ON u.log_id=l.id WHERE card_id=? ORDER BY l.id DESC LIMIT 20")?;
    data["history"]=json!(history.query_map([id],|r|Ok(json!({"at":r.get::<_,i64>(0)?,"rating":r.get::<_,i64>(1)?,"due":r.get::<_,i64>(2)?,"undone":r.get::<_,bool>(3)?})))?.collect::<rusqlite::Result<Vec<_>>>()?);
    Ok(data)
}
pub fn browse(
    db: &Connection,
    now: Clock,
    deck: i64,
    query: &str,
    filter: &str,
    page: i64,
) -> Result<Value> {
    ensure!(
        query.len() <= 512 && (0..=100000).contains(&page),
        "搜索范围无效"
    );
    let condition = match filter {
        "all" => "1",
        "fresh" => "s.memory IS NULL",
        "due" => "s.memory IS NOT NULL AND s.due_ms<=?3 AND suspended=0 AND issue=''",
        "learning" => "json_extract(s.memory,'$.state') IN (1,3)",
        "suspended" => "suspended=1",
        "marked" => "marked=1",
        "repair" => "issue<>''",
        "deleted" => "1",
        _ => anyhow::bail!("未知筛选"),
    };
    let sql=format!("{TREE} SELECT c.id,t.path,s.revision,s.due_ms,s.memory IS NULL,c.suspended,c.marked,c.issue,
 substr(json_extract(b.body,'$.draft.front'),1,320),substr((SELECT group_concat(value,' · ') FROM json_each(n.tags)),1,120),count(*) OVER()
 FROM cards c JOIN tree t ON t.id=c.deck_id JOIN notes n ON n.id=c.note_id JOIN scheduling_state s ON s.card_id=c.id
 JOIN native_cards b ON b.card_id=c.id WHERE c.deck_id IN scope AND c.deleted=?4 AND ({condition}) AND (?2='' OR instr(lower(json_extract(b.body,'$.draft.front')),lower(?2)) OR instr(lower(json_extract(b.body,'$.draft.back')),lower(?2)) OR (c.issue<>'' AND instr(lower(n.fields),lower(?2))) OR instr(lower(n.tags),lower(?2)) OR b.uid=?2 OR n.guid=?2 OR CAST(c.id AS TEXT)=?2)
 ORDER BY c.id DESC LIMIT 40 OFFSET ?5");
    let mut st = db.prepare(&sql)?;
    let mut rows = st.query(params![
        deck,
        query.trim(),
        now.utc,
        filter == "deleted",
        page * 40
    ])?;
    let mut items = vec![];
    let mut count = 0i64;
    while let Some(r) = rows.next()? {
        count = r.get(10)?;
        items.push(json!({"id":r.get::<_,i64>(0)?,"path":r.get::<_,String>(1)?,"revision":r.get::<_,i64>(2)?,"due":r.get::<_,i64>(3)?,"fresh":r.get::<_,bool>(4)?,"suspended":r.get::<_,bool>(5)?,"marked":r.get::<_,bool>(6)?,"issue":r.get::<_,String>(7)?,"front":r.get::<_,String>(8)?,"tags":r.get::<_,Option<String>>(9)?.unwrap_or_default()}));
    }
    Ok(json!({"items":items,"count":count}))
}
pub fn stats(db: &Connection, deck: i64, now: Clock) -> Result<Value> {
    let sql=format!("WITH RECURSIVE branch(id) AS (SELECT id FROM decks WHERE ?1=0 OR id=?1 UNION SELECT d.id FROM decks d JOIN branch b ON d.parent_id=b.id)
 SELECT day,count(*),count(DISTINCT card_id),sum(before_state IS NULL),sum(rating=1),sum(rating=2),sum(rating=3),sum(rating=4)
 FROM effective_reviews WHERE deck IN branch AND day BETWEEN date(?2,'-29 days') AND ?2 GROUP BY day ORDER BY day DESC");
    let mut st = db.prepare(&sql)?;
    let rows=st.query_map(params![deck,now.day()],|r|Ok(json!({"day":r.get::<_,String>(0)?,"total":r.get::<_,i64>(1)?,"cards":r.get::<_,i64>(2)?,"fresh":r.get::<_,i64>(3)?,"ratings":[r.get::<_,i64>(4)?,r.get::<_,i64>(5)?,r.get::<_,i64>(6)?,r.get::<_,i64>(7)?]})))?.collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(json!(rows))
}
