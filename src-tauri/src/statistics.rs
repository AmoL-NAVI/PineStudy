use anyhow::Result;
use chrono::{Datelike, Days, NaiveDate};
use rusqlite::Connection;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Default, Serialize, Debug)]
pub struct Summary {
    pub today: i64,
    pub week: i64,
    pub month: i64,
    pub date: String,
    pub sessions: i64,
    pub subjects: BTreeMap<String, i64>,
    pub days: BTreeMap<String, i64>,
}
pub fn summary(db: &Connection, date: String) -> Result<Summary> {
    let day = NaiveDate::parse_from_str(&date, "%Y-%m-%d")?;
    let week = (day - Days::new(day.weekday().num_days_from_monday() as u64)).to_string();
    let from = (day - Days::new(364)).to_string();
    let mut out = Summary {
        date: date.clone(),
        ..Default::default()
    };
    let mut q=db.prepare("SELECT d.day,s.subject,SUM(d.elapsed_ms),COUNT(*) FROM session_days d JOIN sessions s ON d.session_id=s.id
        WHERE s.ended_ms IS NOT NULL AND s.mode!='break' AND d.day BETWEEN ?1 AND ?2 GROUP BY d.day,s.subject")?;
    let mut rows = q.query([&from, &date])?;
    while let Some(r) = rows.next()? {
        let (key, subject, ms): (String, String, i64) = (r.get(0)?, r.get(1)?, r.get(2)?);
        *out.days.entry(key.clone()).or_default() += ms;
        if key == date {
            out.today += ms;
            out.sessions += r.get::<_, i64>(3)?;
        }
        if key >= week {
            out.week += ms
        }
        if key[..7] == date[..7] {
            out.month += ms;
            *out.subjects.entry(subject).or_default() += ms;
        }
    }
    Ok(out)
}
