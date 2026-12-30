use crate::memory;
use anyhow::{ensure, Result};
use chrono::Local;
use chrono::{NaiveDate, Utc};
use rusqlite::{params, Connection};
use serde::Deserialize;
use serde_json::{json, Value};

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Request {
    Due,
    Review { grade: memory::Grade<String> },
    Summary { day: String },
    Month { day: String, change: Option<Change> },
}
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum Change {
    Plan {
        id: Option<i64>,
        name: String,
        subject: String,
        target: f64,
        progress: f64,
        unit: String,
        finish: Option<String>,
    },
    Move {
        id: i64,
        up: bool,
    },
    RemovePlan {
        id: i64,
    },
    Entry {
        id: Option<String>,
        day: String,
        subject: String,
        topic: String,
        note: String,
    },
    RemoveEntry {
        id: String,
    },
}

fn date(day: &str) -> Result<()> {
    ensure!(
        day.len() == 10
            && !day.starts_with("0000")
            && NaiveDate::parse_from_str(day, "%Y-%m-%d").is_ok_and(|d| d.to_string() == day),
        "日期无效"
    );
    Ok(())
}
fn field(text: &str, max: usize) -> Result<&str> {
    let s = text.trim();
    ensure!(
        !s.is_empty() && s.chars().count() <= max && !s.chars().any(char::is_control),
        "请检查名称、学科或单位的内容和长度"
    );
    Ok(s)
}
fn apply(db: &rusqlite::Transaction, change: Change) -> Result<()> {
    let affected = match change {
        Change::Plan {
            id,
            name,
            subject,
            target,
            progress,
            unit,
            finish,
        } => {
            if let Some(d) = &finish {
                date(d)?
            }
            for n in [target, progress] {
                ensure!(
                    (0.0..=1e9).contains(&n) && (n * 100.0).round() / 100.0 == n,
                    "数量应在 0 到 10 亿之间，最多两位小数"
                )
            }
            let name = field(&name, 80)?;
            let subject = field(&subject, 32)?;
            let unit = field(&unit, 12)?;
            if let Some(id) = id {
                db.execute("UPDATE study_plans SET name=?1,subject=?2,target=?3,progress=?4,unit=?5,finish=?6 WHERE id=?7",params![name,subject,target,progress,unit,finish,id])?
            } else {
                db.execute("INSERT INTO study_plans(name,subject,target,progress,unit,finish,position) SELECT ?1,?2,?3,?4,?5,?6,coalesce(max(position),0)+1 FROM study_plans",params![name,subject,target,progress,unit,finish])?
            }
        }
        Change::Move { id, up } => {
            let pos: i64 =
                db.query_row("SELECT position FROM study_plans WHERE id=?", [id], |r| {
                    r.get(0)
                })?;
            let sql = if up {
                "SELECT max(position) FROM study_plans WHERE position<?"
            } else {
                "SELECT min(position) FROM study_plans WHERE position>?"
            };
            let other: Option<i64> = db.query_row(sql, [pos], |r| r.get(0))?;
            ensure!(db.execute("UPDATE study_plans SET position=CASE WHEN position=?1 THEN ?2 ELSE ?1 END WHERE position IN (?1,?2)",params![pos,other.ok_or_else(||anyhow::anyhow!("已到列表边界"))?])?==2,"顺序已变化");
            return Ok(());
        }
        Change::RemovePlan { id } => db.execute("DELETE FROM study_plans WHERE id=?", [id])?,
        Change::Entry {
            id,
            day,
            subject,
            topic,
            note,
        } => {
            date(&day)?;
            let subject = field(&subject, 32)?;
            let topic = field(&topic, 120)?;
            let note = note.trim();
            ensure!(note.chars().count() <= 2000, "备注过长");
            let now = Utc::now().timestamp_millis();
            if let Some(id) = id {
                db.execute("UPDATE study_entries SET day=?,subject=?,topic=?,note=?,updated_ms=max(updated_ms+1,?) WHERE id=?",params![day,subject,topic,note,now,id])?
            } else {
                db.execute("INSERT INTO study_entries(day,subject,topic,note,created_ms,updated_ms) VALUES(?1,?2,?3,?4,?5,?5)",params![day,subject,topic,note,now])?
            }
        }
        Change::RemoveEntry { id } => db.execute("DELETE FROM study_entries WHERE id=?", [id])?,
    };
    ensure!(affected == 1, "条目已不存在");
    Ok(())
}

fn due_entries(db: &Connection, now: i64, today: &str) -> Result<Value> {
    let mut stmt = db.prepare(
        "SELECT id,day,subject,topic,note,revision,review_memory,review_due,date(day,'+1 day')
        FROM study_entries WHERE (review_due IS NULL AND day<?1) OR review_due<=?2
        ORDER BY coalesce(review_due,unixepoch(day,'+1 day')*1000),id",
    )?;
    let mut rows = stmt.query(params![today, now])?;
    let mut items = Vec::new();
    while let Some(r) = rows.next()? {
        let memory = r
            .get::<_, Option<String>>(6)?
            .map(|s| serde_json::from_str::<Value>(&s))
            .transpose()?;
        let due_day = match r.get::<_, Option<i64>>(7)? {
            None => r.get::<_, String>(8)?,
            Some(ms) => local_time(ms)?.date_naive().to_string(),
        };
        items.push(json!({"id":r.get::<_,String>(0)?,"day":r.get::<_,String>(1)?,"subject":r.get::<_,String>(2)?,
            "topic":r.get::<_,String>(3)?,"note":r.get::<_,String>(4)?,"revision":r.get::<_,i64>(5)?,"memory":memory,"dueDay":due_day}));
    }
    let next: Option<i64> = db.query_row(
        "SELECT min(review_due) FROM study_entries WHERE review_due>?",
        [now],
        |r| r.get(0),
    )?;
    Ok(json!({"items":items,"next":next}))
}
fn local_time(ms: i64) -> Result<chrono::DateTime<Local>> {
    Ok(chrono::DateTime::from_timestamp_millis(ms)
        .ok_or_else(|| anyhow::anyhow!("复习时间无效"))?
        .with_timezone(&Local))
}
fn review(db: &mut Connection, g: memory::Grade<String>, now: i64) -> Result<Value> {
    let (at, due, rating) = memory::validate(&g, now, 0.9)?;
    let today = local_time(at)?.date_naive().to_string();
    let tx = db.transaction()?;
    let raw: Option<String> = tx.query_row(
        "SELECT review_memory FROM study_entries WHERE id=? AND revision=?",
        params![g.card_id, g.revision],
        |r| r.get(0),
    )?;
    let prior = raw.map(|s| serde_json::from_str::<Value>(&s)).transpose()?;
    memory::validate_prior(&g, prior.as_ref())?;
    ensure!(tx.execute("UPDATE study_entries SET review_due=?1,review_memory=?2,revision=revision+1,last_rating=?3
        WHERE id=?4 AND revision=?5 AND ((review_due IS NULL AND day<?6) OR review_due<=?7)",
        params![due,g.card.to_string(),rating,g.card_id,g.revision,today,at])?==1,"记录已评分或尚未到期");
    tx.commit()?;
    Ok(json!(due))
}

pub fn run(db: &mut Connection, request: Request) -> Result<Value> {
    let (day, change) = match request {
        Request::Due => {
            let now = Local::now();
            return due_entries(db, now.timestamp_millis(), &now.date_naive().to_string());
        }
        Request::Review { grade } => return review(db, grade, Utc::now().timestamp_millis()),
        Request::Summary { day } => {
            date(&day)?;
            return Ok(db.query_row("SELECT (SELECT count(*) FROM study_entries WHERE day=?),count(*),count(*) FILTER(WHERE target>0 AND progress>=target) FROM study_plans",[day],|r| Ok(json!({"today":r.get::<_,i64>(0)?,"plans":r.get::<_,i64>(1)?,"done":r.get::<_,i64>(2)?})))?);
        }
        Request::Month { day, change } => (day, change),
    };
    date(&day)?;
    let tx = db.transaction()?;
    if let Some(c) = change {
        apply(&tx, c)?
    }
    let month = &day[..7];
    let entries = tx
        .prepare(
            "SELECT id,day,subject,topic,note,created_ms,updated_ms,review_due,date(day,'+1 day') FROM study_entries
         WHERE day BETWEEN ? AND ? ORDER BY day,created_ms,id",
        )?
        .query_map([format!("{month}-01"), format!("{month}-31")], |r| {
            Ok(json!({
                "id":r.get::<_,String>(0)?,
                "day":r.get::<_,String>(1)?,
                "subject":r.get::<_,String>(2)?,
                "topic":r.get::<_,String>(3)?,
                "note":r.get::<_,String>(4)?,
                "createdMs":r.get::<_,i64>(5)?,
                "updatedMs":r.get::<_,i64>(6)?, "dueMs":r.get::<_,Option<i64>>(7)?, "firstDay":r.get::<_,Option<String>>(8)?
            }))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let plans = tx.prepare(
        "SELECT id,name,subject,target,progress,unit,finish FROM study_plans ORDER BY position,id"
    )?.query_map([], |r| {
        Ok(json!({
            "id":r.get::<_,i64>(0)?,
            "name":r.get::<_,String>(1)?,
            "subject":r.get::<_,String>(2)?,
            "target":r.get::<_,f64>(3)?,
            "progress":r.get::<_,f64>(4)?,
            "unit":r.get::<_,String>(5)?,
            "finish":r.get::<_,Option<String>>(6)?
        }))
    })?.collect::<rusqlite::Result<Vec<_>>>()?;
    tx.commit()?;
    Ok(json!({"entries":entries,"plans":plans}))
}

#[cfg(test)]
#[path = "study_tests.rs"]
mod tests;
