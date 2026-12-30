use crate::{
    focus::{Action, Clock, Desk, Mode},
    memory, persistence as store, statistics,
};
use anyhow::{ensure, Result};
use rusqlite::Connection;
use serde::Serialize;

pub struct Service {
    pub db: Connection,
    pub desk: Desk,
    last_save: i64,
    last_day: String,
}
#[derive(Serialize)]
pub struct View<'a> {
    pub desk: &'a Desk,
    pub summary: statistics::Summary,
    pub card: memory::Stamp,
    pub pending: i64,
    pub now: i64,
}
impl Service {
    pub fn boot(mut db: Connection, now: Clock) -> Result<Self> {
        let mut desk = store::load(&db)?;
        if let Some(s) = desk.current.as_mut().filter(|s| s.running) {
            s.running = false;
            desk.recovered = true;
            desk.revision += 1;
            let tx = db.transaction()?;
            store::save(&tx, &desk, now.utc)?;
            tx.commit()?;
        }
        Ok(Self {
            db,
            desk,
            last_save: now.ticks,
            last_day: now.day(),
        })
    }
    pub fn view(&self, now: Clock) -> Result<View<'_>> {
        Ok(View {
            desk: &self.desk,
            summary: statistics::summary(&self.db, now.day())?,
            card: memory::stamp(&self.db)?,
            pending: self.db.query_row("WITH RECURSIVE visible(id) AS (SELECT id FROM decks WHERE parent_id IS NULL AND archived=0 UNION ALL SELECT d.id FROM decks d JOIN visible v ON d.parent_id=v.id WHERE d.archived=0) SELECT count(*) FROM scheduling_state s JOIN cards c ON s.card_id=c.id WHERE c.deck_id IN visible AND s.due_ms<=? AND c.deleted=0 AND c.suspended=0 AND c.issue='' AND s.memory IS NOT NULL",[now.utc],|r|r.get(0))?,
            now: now.utc,
        })
    }
    // A failed transaction leaves the original monotonic anchor untouched.
    pub fn tick(&mut self, now: Clock, force: bool) -> Result<bool> {
        let day = now.day();
        let changed = day != self.last_day;
        let mut next = self.desk.clone();
        if let Some(s) = next.current.as_mut().filter(|s| s.running) {
            let finished = s.advance(now);
            if force || finished || now.ticks - self.last_save >= 5000 {
                let tx = self.db.transaction()?;
                store::write_session(&tx, s, finished.then_some(now.utc))?;
                if finished {
                    next.settings.mode = if s.mode == Mode::Break {
                        Mode::Pomodoro
                    } else {
                        Mode::Break
                    };
                    next.apply(Action::Finish, now)?;
                }
                store::save(&tx, &next, now.utc)?;
                tx.commit()?;
                self.last_save = now.ticks;
            }
            self.desk = next;
            self.last_day = day;
            return Ok(changed || finished);
        }
        self.last_day = day;
        Ok(changed)
    }
    pub fn act(&mut self, revision: i64, action: Action, now: Clock) -> Result<()> {
        self.tick(now, false)?;
        ensure!(
            revision == self.desk.revision,
            "会话已更新，请按当前状态操作"
        );
        let mut next = self.desk.clone();
        let rename = if let Action::RenameSubject { from, name } = &action {
            Some((from.clone(), name.trim().to_owned()))
        } else {
            None
        };
        next.apply(action, now)?;
        let tx = self.db.transaction()?;
        if let Some((old, new)) = rename {
            // Session subjects are labels in schema 5. Relabel those sessions
            // atomically with the catalogue, without changing IDs or duration.
            tx.execute(
                "UPDATE sessions SET subject=?1 WHERE subject=?2 AND mode!='break'",
                [&new, &old],
            )?;
        }
        if let Some(s) = &next.current {
            store::write_session(&tx, s, None)?
        } else if let Some(s) = &self.desk.current {
            store::write_session(&tx, s, Some(now.utc))?
        }
        store::save(&tx, &next, now.utc)?;
        tx.commit()?;
        self.last_save = now.ticks;
        self.desk = next;
        Ok(())
    }
    pub fn grade(&mut self, g: memory::Grade, now: Clock) -> Result<()> {
        memory::commit(&mut self.db, g, now, self.desk.settings.retention)
    }
    pub fn pause_on_exit(&mut self) -> Result<()> {
        let now = Clock::now();
        self.tick(now, true)?;
        if self.desk.current.as_ref().is_some_and(|s| s.running) {
            self.act(self.desk.revision, Action::Pause, now)?;
        }
        Ok(())
    }
}
