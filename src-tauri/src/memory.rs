use anyhow::{ensure, Result};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::Value;

pub const ALGO: &str = "ts-fsrs@5.4.2 / FSRS-6.0";
#[derive(Debug, Serialize)]
pub struct Card {
    pub id: i64,
    pub native: crate::native::NativeCard,
    pub revision: i64,
    pub due: i64,
    pub memory: Option<Value>,
    pub deck: String,
    pub images: std::collections::BTreeMap<String, String>,
    pub issue: String,
}
#[derive(Debug, Serialize)]
pub struct Stamp {
    pub revision: i64,
    pub due: i64,
}
pub fn stamp(db: &Connection) -> Result<Stamp> {
    Ok(db.query_row(
        "SELECT revision,due_ms FROM scheduling_state WHERE card_id=1",
        [],
        |r| {
            Ok(Stamp {
                revision: r.get(0)?,
                due: r.get(1)?,
            })
        },
    )?)
}
pub fn read(db: &Connection, id: i64, display: bool) -> Result<Card> {
    let (json,revision,due,memory,deck,issue):(String,i64,i64,Option<String>,String,String)=db.query_row(
 "SELECT b.body,s.revision,s.due_ms,s.memory,d.name,c.issue FROM cards c JOIN native_cards b ON b.card_id=c.id JOIN scheduling_state s ON c.id=s.card_id JOIN decks d ON d.id=c.deck_id WHERE c.id=?", [id],
 |r|Ok((r.get(0)?,r.get(1)?,r.get(2)?,r.get(3)?,r.get(4)?,r.get(5)?)))?;
    let native: crate::native::NativeCard = serde_json::from_str(&json)?;
    ensure!(
        native.version == crate::native::VERSION && native.issue == issue,
        "卡片版本或修复标志不符"
    );
    let images = if display {
        crate::native::images(db, &native, &Default::default())?
    } else {
        Default::default()
    };
    Ok(Card {
        id,
        native,
        revision,
        due,
        memory: memory.map(|s| serde_json::from_str(&s)).transpose()?,
        deck,
        images,
        issue,
    })
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Grade<T = i64> {
    pub card_id: T,
    pub revision: i64,
    pub retention: f64,
    pub algorithm: String,
    pub card: Value,
    pub log: Value,
}
fn millis(v: &Value) -> Result<i64> {
    Ok(chrono::DateTime::parse_from_rfc3339(v.as_str().unwrap_or(""))?.timestamp_millis())
}
pub fn validate<T>(g: &Grade<T>, now: i64, retention: f64) -> Result<(i64, i64, i64)> {
    ensure!(
        g.algorithm == ALGO && g.retention == retention,
        "算法或记忆率已变化，请刷新"
    );
    let (next, raw) = (g.card.to_string(), g.log.to_string());
    ensure!(next.len() + raw.len() < 8192, "调度数据过大");
    let reviewed = millis(&g.log["review"])?;
    let due = millis(&g.card["due"])?;
    let rating = g.log["rating"].as_i64().unwrap_or(0);
    ensure!(
        (1..=4).contains(&rating)
            && (now - reviewed).abs() < 60000
            && due > reviewed
            && due - reviewed <= 36501 * 86400000i64
            && millis(&g.card["last_review"])? == reviewed,
        "评分或时间戳无效"
    );
    ensure!(
        (1..=3).contains(&g.card["state"].as_i64().unwrap_or(0))
            && (1.0..=10.0).contains(&g.card["difficulty"].as_f64().unwrap_or(0.0))
            && g.card["stability"].as_f64().unwrap_or(0.0) > 0.0
            && ["learning_steps", "scheduled_days", "lapses", "elapsed_days"]
                .iter()
                .all(|k| g.card[k].as_u64().is_some()),
        "记忆状态无效"
    );
    Ok((reviewed, due, rating))
}
pub fn validate_prior<T>(g: &Grade<T>, memory: Option<&Value>) -> Result<()> {
    ensure!(
        g.card["reps"] == memory.and_then(|m| m["reps"].as_i64()).unwrap_or(0) + 1
            && g.log["state"] == memory.map_or(0, |m| m["state"].as_i64().unwrap_or(-1)),
        "复习序号不符"
    );
    if let Some(prev) = memory {
        ensure!(
            millis(&prev["last_review"])? == millis(&g.log["due"])?,
            "旧状态已变化"
        )
    }
    Ok(())
}
pub fn commit(
    db: &mut Connection,
    g: Grade,
    clock: crate::focus::Clock,
    retention: f64,
) -> Result<()> {
    let now = clock.utc;
    let (reviewed, due, rating) = validate(&g, now, retention)?;
    let (next, raw) = (g.card.to_string(), g.log.to_string());
    let tx = db.transaction()?;
    let prior = read(&tx, g.card_id, false)?;
    let deck = tx.query_row(
        "SELECT deck_id FROM cards WHERE id=? AND suspended=0 AND deleted=0 AND issue=''",
        [g.card_id],
        |r| r.get::<_, i64>(0),
    )?;
    let old_retention = tx.query_row(
        "SELECT retention FROM scheduling_state WHERE card_id=? AND algorithm=?",
        params![g.card_id, ALGO],
        |r| r.get::<_, f64>(0),
    )?;
    let mut at = clock;
    at.utc = reviewed;
    ensure!(
        at.day() == clock.day() && crate::queue::eligible(&tx, clock, deck, g.card_id)?,
        "今日队列已变化，请刷新"
    );
    ensure!(
        g.card_id == prior.id && prior.revision == g.revision && prior.due <= reviewed,
        "该卡已评分或尚未到期"
    );
    validate_prior(&g, prior.memory.as_ref())?;
    ensure!(tx.execute("UPDATE scheduling_state SET revision=revision+1,due_ms=?1,memory=?2,retention=?3,algorithm=?4 WHERE card_id=?5 AND revision=?6",
        params![due,next,retention,ALGO,g.card_id,g.revision])?==1,"复习版本冲突");
    tx.execute("INSERT INTO review_log(card_id,prior_revision,rating,reviewed_ms,next_due_ms,raw,before_state,after_state,retention,algorithm,day,prior_due,prior_retention,deck)
        VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14)",params![g.card_id,g.revision,rating,reviewed,due,raw,prior.memory.map(|v|v.to_string()),next,retention,ALGO,clock.day(),prior.due,old_retention,deck])?;
    tx.commit()?;
    Ok(())
}
