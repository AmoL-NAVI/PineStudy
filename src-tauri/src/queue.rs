use crate::{focus::Clock, memory};
use anyhow::{ensure, Context, Result};
use rusqlite::Connection;
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
#[derive(Default, Serialize)]
pub struct Deck {
    pub id: i64,
    parent: Option<i64>,
    name: String,
    pub path: String,
    depth: usize,
    limit: Option<i64>,
    archived: bool,
    hidden: bool,
    pub total: i64,
    pub fresh: i64,
    pub due: i64,
    learning: i64,
    done: i64,
    started: i64,
    repair: i64,
    suspended: i64,
    pub next: Option<i64>,
    #[serde(skip)]
    chain: Vec<i64>,
}
pub struct Queue {
    pub decks: HashMap<i64, Deck>,
    pub ids: Vec<i64>,
}
pub fn build(db: &Connection, now: Clock, scope: i64, skip: &[i64]) -> Result<Queue> {
    select(db, now, scope, skip, None)
}
pub fn eligible(db: &Connection, now: Clock, deck: i64, id: i64) -> Result<bool> {
    Ok(!select(db, now, deck, &[], Some(id))?.ids.is_empty())
}
fn select(
    db: &Connection,
    now: Clock,
    scope: i64,
    skip: &[i64],
    target: Option<i64>,
) -> Result<Queue> {
    ensure!(skip.len() <= 100000, "跳过记录过多");
    let skipped = skip.iter().copied().collect::<HashSet<_>>();
    let limit = db.query_row("SELECT new_limit FROM daily", [], |r| r.get(0))?;
    let mut decks = HashMap::from([(
        0,
        Deck {
            limit: Some(limit),
            name: "全部牌组".into(),
            ..Deck::default()
        },
    )]);
    let mut stmt = db.prepare("SELECT id,parent_id,name,new_limit,archived FROM decks")?;
    let mut rows = stmt.query([])?;
    while let Some(r) = rows.next()? {
        let id = r.get(0)?;
        decks.insert(
            id,
            Deck {
                id,
                parent: r.get(1)?,
                name: r.get(2)?,
                limit: r.get(3)?,
                archived: r.get(4)?,
                ..Deck::default()
            },
        );
    }
    ensure!(decks.contains_key(&scope), "找不到牌组");
    for id in decks.keys().copied().collect::<Vec<_>>() {
        let mut chain = vec![];
        let mut path = vec![];
        let mut hidden = false;
        let mut i = id;
        while i != 0 {
            let d = decks.get(&i).context("牌组父级缺失")?;
            ensure!(chain.len() < 16, "牌组层级过深或循环");
            chain.push(i);
            path.push(d.name.clone());
            hidden |= d.archived;
            i = d.parent.unwrap_or(0);
        }
        chain.push(0);
        path.reverse();
        let d = decks.get_mut(&id).unwrap();
        d.hidden = hidden;
        d.chain = chain;
        d.path = path.join("::");
        d.depth = path.len().saturating_sub(1);
    }
    let mut siblings = HashSet::new();
    let mut seen = HashSet::new();
    let mut st=db.prepare("SELECT l.deck,c.note_id,l.before_state IS NULL,l.card_id FROM effective_reviews l JOIN cards c ON c.id=l.card_id WHERE day=? ORDER BY l.id")?;
    let mut rows = st.query([now.day()])?;
    while let Some(r) = rows.next()? {
        let deck = r.get::<_, i64>(0)?;
        let first = r.get::<_, bool>(2)?;
        siblings.insert(r.get::<_, i64>(1)?);
        let count = seen.insert(r.get::<_, i64>(3)?);
        for i in decks[&deck].chain.clone() {
            let d = decks.get_mut(&i).unwrap();
            d.done += count as i64;
            d.started += first as i64;
        }
    }
    let mut ids = vec![];
    let mut st=db.prepare("SELECT c.id,c.note_id,c.deck_id,c.suspended,c.issue<>'',s.due_ms,ifnull(json_extract(s.memory,'$.state'),0) FROM cards c JOIN scheduling_state s ON s.card_id=c.id WHERE c.deleted=0 ORDER BY s.memory IS NULL,s.due_ms,c.id")?;
    let mut rows = st.query([])?;
    let mut reserved = HashMap::<i64, i64>::new();
    while let Some(r) = rows.next()? {
        let (id, nid, deck, suspended, issue, due, state): (i64, i64, i64, bool, bool, i64, i64) = (
            r.get(0)?,
            r.get(1)?,
            r.get(2)?,
            r.get(3)?,
            r.get(4)?,
            r.get(5)?,
            r.get(6)?,
        );
        if target.is_some_and(|v| v != id) {
            continue;
        }
        if decks[&deck].hidden {
            continue;
        }
        let chain = decks[&deck].chain.clone();
        for i in &chain {
            let d = decks.get_mut(i).unwrap();
            d.total += 1;
            if issue {
                d.repair += 1;
                continue;
            }
            if suspended {
                d.suspended += 1;
                continue;
            }
            if state == 0 {
                d.fresh += 1;
                continue;
            }
            if state == 1 || state == 3 {
                d.learning += 1
            }
            if due <= now.utc {
                d.due += 1
            } else {
                d.next = Some(d.next.unwrap_or(due).min(due))
            }
        }
        if suspended || issue || due > now.utc || skipped.contains(&id) || !chain.contains(&scope) {
            continue;
        }
        if state == 0 {
            if siblings.contains(&nid)
                || chain.iter().any(|i| {
                    decks[i]
                        .limit
                        .is_some_and(|v| decks[i].started + reserved.get(i).unwrap_or(&0) >= v)
                })
            {
                continue;
            }
            siblings.insert(nid);
            for i in chain {
                *reserved.entry(i).or_default() += 1
            }
        }
        ids.push(id)
    }
    Ok(Queue { decks, ids })
}

pub fn dashboard(
    db: &Connection,
    now: Clock,
    scope: i64,
    skip: &[i64],
    study: bool,
) -> Result<Value> {
    let q = build(db, now, scope, skip)?;
    let mut decks = q.decks.values().collect::<Vec<_>>();
    decks.sort_by_key(|d| &d.path);
    let next = if study {
        q.ids
            .first()
            .map(|&id| memory::read(db, id, true))
            .transpose()?
    } else {
        None
    };
    let undo = if let Some(log) = crate::catalog::last(db)? {
        let did: i64 = db.query_row("SELECT deck FROM review_log WHERE id=?", [log], |r| {
            r.get(0)
        })?;
        (q.decks[&did].chain.contains(&scope) && !q.decks[&did].hidden).then_some(log)
    } else {
        None
    };
    Ok(json!({"undo":undo,"decks":decks,"remaining":q.ids.len(),"card":next,"now":now.utc}))
}
