use super::*;
use std::collections::BTreeSet;

pub struct Asset {
    pub digest: String,
    pub mime: &'static str,
    pub data: Vec<u8>,
    pub preview: Option<Vec<u8>>,
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Origin {
    pub digest: String,
    pub file: String,
    pub format: String,
    pub links: Vec<MediaRef>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub card: NativeCard,
    pub deck: String,
    pub suspended: bool,
    pub marked: bool,
}
pub struct Batch {
    pub digest: String,
    pub origins: Vec<Origin>,
    pub assets: BTreeMap<String, Asset>,
    pub models: HashMap<String, Value>,
    pub notes: BTreeMap<String, NativeNote>,
    pub cards: Vec<Entry>,
    pub report: Value,
}

impl Batch {
    pub fn summarize(&mut self) {
        let mut paths = BTreeSet::new();
        let mut types = BTreeMap::new();
        let mut reasons = BTreeMap::new();
        let mut examples = vec![];
        let mut repair = 0;
        let mut unique = BTreeSet::new();
        let mut media = HashSet::new();
        for e in &self.cards {
            let c = &e.card;
            paths.insert(&e.deck);
            let kind = match c.draft.kind {
                Kind::Qa => "问答",
                Kind::Cloze => "填空",
                Kind::Choice => "选择",
            };
            *types.entry(kind).or_insert(0) += 1;
            if !c.issue.is_empty() {
                repair += 1;
                *reasons.entry(&c.issue).or_insert(0) += 1;
            }
            for m in c.refs() {
                media.insert(&m.digest);
            }
            if examples.len() < 8 && unique.insert((kind, &c.issue)) {
                let n = &self.notes[&c.note];
                examples.push(json!({"guid":n.provenance.guid,"ordinal":c.ordinal,"kind":kind,"trace":c.trace,"issue":c.issue,"key":c.draft.key,"question":c.draft.front.chars().take(160).collect::<String>()}))
            }
        }
        let r = &mut self.report;
        r["sha256"] = json!(self.digest);
        r["paths"] = json!(paths);
        r["cards"] = json!(self.cards.len());
        r["notes"] = json!(self.notes.len());
        r["media"] = json!(self.assets.len());
        r["references"] = json!(media.len());
        r["models"] = json!(self.models.len());
        r["unsupported"] = json!(self.assets.values().filter(|a| a.mime.is_empty()).count());
        r["repair"] = json!(repair);
        r["reasons"] = json!(reasons);
        r["types"] = json!(types);
        r["samples"] = json!(examples);
    }
    fn classify(&self, db: &Connection) -> Result<(Value, Vec<usize>)> {
        let mut report = self.report.clone();
        let mut examples = vec![];
        let mut add = vec![];
        let mut conflicts = 0;
        let mut find=db.prepare("SELECT n.source,n.fingerprint,n.package,n.fields,n.tags,n.markdown,c.id,c.edited,b.body,c.marked,c.suspended,c.deleted,n.model,c.deck_id
            FROM notes n LEFT JOIN cards c ON c.note_id=n.id AND c.template_ordinal=?2 LEFT JOIN native_cards b ON b.card_id=c.id WHERE n.guid=?1")?;
        let native = report["format"] == "PineStudy v1";
        let mut archived=db.prepare("WITH RECURSIVE all_paths(id,path,hidden) AS (
            SELECT id,name,archived FROM decks WHERE parent_id IS NULL UNION ALL
            SELECT d.id,t.path||'::'||d.name,t.hidden OR d.archived FROM decks d JOIN all_paths t ON d.parent_id=t.id)
            SELECT path FROM all_paths WHERE hidden")?;
        let hidden = archived
            .query_map([], |r| r.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut path_cache = HashMap::new();
        let deck_paths=db.prepare("WITH RECURSIVE t(id,path) AS (SELECT id,name FROM decks WHERE parent_id IS NULL UNION ALL SELECT d.id,t.path||'::'||d.name FROM decks d JOIN t ON t.id=d.parent_id) SELECT * FROM t")?.query_map([],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?)))?.collect::<rusqlite::Result<HashMap<_,_>>>()?;
        for (i, e) in self.cards.iter().enumerate() {
            let c = &e.card;
            let n = &self.notes[&c.note];
            let p = &n.provenance;
            let mut rows = find.query(params![p.guid, c.ordinal])?;
            let mut new = true;
            let mut reason = "";
            while let Some(r) = rows.next()? {
                if r.get::<_, String>(0)? != p.source {
                    reason = "来源不同";
                    break;
                }
                if r.get::<_, Option<String>>(12)? != p.model
                    || r.get::<_, Option<String>>(1)? != p.fingerprint
                    || serde_json::from_str::<Value>(&r.get::<_, String>(3)?)? != n.fields
                    || serde_json::from_str::<Vec<String>>(&r.get::<_, String>(4)?)? != n.tags
                    || r.get::<_, String>(5)? != n.markdown
                {
                    reason = "原字段、模型或标签不同";
                    break;
                }
                if r.get::<_, Option<i64>>(6)?.is_some() {
                    new = false;
                    let old: NativeCard = serde_json::from_str(&r.get::<_, String>(8)?)?;
                    if !native && r.get::<_, bool>(7)? {
                        reason = "本地已编辑"
                    } else if old != *c {
                        reason = "卡面、媒体或转换结果不同"
                    } else if deck_paths.get(&r.get::<_, i64>(13)?) != Some(&e.deck) {
                        reason = "牌组路径不同"
                    } else if r.get::<_, bool>(11)?
                        || (native
                            && (r.get::<_, bool>(9)? != e.marked
                                || r.get::<_, bool>(10)? != e.suspended))
                    {
                        reason = "本地状态不同"
                    }
                } else if r.get::<_, Option<String>>(2)? != p.package {
                    reason = "同笔记的媒体来源不同"
                }
            }
            if new && reason.is_empty() {
                let blocked = *path_cache.entry(&e.deck).or_insert_with(|| {
                    let path = e.deck.to_ascii_lowercase() + "::";
                    hidden
                        .iter()
                        .any(|h| path.starts_with(&(h.to_ascii_lowercase() + "::")))
                });
                if blocked {
                    reason = "目标牌组已回收"
                }
            }
            if !reason.is_empty() {
                conflicts += 1;
                if examples.len() < 10 {
                    examples.push(format!("{} / {} · {reason}", p.guid, c.ordinal))
                }
            } else if new {
                add.push(i)
            }
        }
        report["existing"] = json!(self.cards.len() - add.len() - conflicts);
        report["conflicts"] = json!(conflicts);
        report["examples"] = json!(examples);
        report["added"] = json!(add.len());
        report["plan"] = json!(hash(&serde_json::to_vec(&(&self.digest, &add, conflicts))?));
        Ok((report, add))
    }
    pub fn preview(&self, db: &Connection) -> Result<Value> {
        Ok(self.classify(db)?.0)
    }
    #[cfg(test)]
    pub fn commit(&self, db: &mut Connection, now: i64) -> Result<Value> {
        let plan = self.preview(db)?;
        self.commit_checked(db, now, plan["plan"].as_str().unwrap())
    }
    pub fn commit_checked(&self, db: &mut Connection, now: i64, plan: &str) -> Result<Value> {
        let tx = db.transaction()?;
        let (mut report, add) = self.classify(&tx)?;
        ensure!(report["plan"] == plan, "预览后牌组或卡片有变化，请重新预览");
        if add.is_empty() {
            return Ok(report);
        }
        let notes = add
            .iter()
            .map(|&i| &self.notes[&self.cards[i].card.note])
            .collect::<Vec<_>>();
        let packages = notes
            .iter()
            .filter_map(|n| n.provenance.package.as_ref())
            .collect::<HashSet<_>>();
        let mut visited = HashSet::new();
        for o in self.origins.iter().filter(|o| packages.contains(&o.digest)) {
            let mut saved = report.clone();
            saved.as_object_mut().unwrap().remove("samples");
            tx.execute(
                "INSERT OR IGNORE INTO packages VALUES(?,?,?,?,?)",
                params![o.digest, o.file, o.format, now, saved.to_string()],
            )?;
            for m in &o.links {
                let asset = &self.assets[&m.digest];
                if visited.insert(&m.digest) {
                    tx.prepare_cached("INSERT OR IGNORE INTO assets VALUES(?,?,?,?)")?
                        .execute(params![asset.digest, asset.mime, asset.data, asset.preview])?;
                }
                tx.prepare_cached("INSERT OR IGNORE INTO package_media VALUES(?,?,?)")?
                    .execute(params![o.digest, m.name, m.digest])?;
                ensure!(
                    tx.prepare_cached(
                        "SELECT 1 FROM package_media WHERE package=? AND name=? AND digest=?"
                    )?
                    .exists(params![o.digest, m.name, m.digest])?,
                    "来源媒体映射冲突，已回滚"
                );
            }
        }
        for key in notes
            .iter()
            .filter_map(|n| n.provenance.model.as_ref())
            .collect::<HashSet<_>>()
        {
            tx.execute(
                "INSERT OR IGNORE INTO models VALUES(?,?)",
                params![key, self.models[key].to_string()],
            )?;
        }
        let mut ids = HashMap::new();
        for n in notes {
            if ids.contains_key(&n.id) {
                continue;
            }
            let p = &n.provenance;
            tx.prepare_cached("INSERT INTO notes(source,guid,markdown,fields,tags,package,model,fingerprint) VALUES(?,?,?,?,?,?,?,?) ON CONFLICT(source,guid) DO NOTHING")?.execute(params![p.source,p.guid,n.markdown,n.fields.to_string(),serde_json::to_string(&n.tags)?,p.package,p.model,p.fingerprint])?;
            let nid = tx
                .prepare_cached("SELECT id FROM notes WHERE source=? AND guid=?")?
                .query_row(params![p.source, p.guid], |r| r.get::<_, i64>(0))?;
            ids.insert(&n.id, nid);
        }
        let mut first = None;
        let mut decks = HashMap::new();
        for i in add {
            let e = &self.cards[i];
            let c = &e.card;
            let mut parent = None;
            for name in e.deck.split("::") {
                let key = (parent, name);
                let did = if let Some(&d) = decks.get(&key) {
                    d
                } else {
                    tx.prepare_cached("INSERT OR IGNORE INTO decks(parent_id,name) VALUES(?,?)")?
                        .execute(params![parent, name])?;
                    let d=tx.prepare_cached("SELECT id FROM decks WHERE parent_id IS ? AND name=? COLLATE NOCASE AND archived=0")?.query_row(params![parent,name],|r|r.get::<_,i64>(0))?;
                    decks.insert(key, d);
                    d
                };
                first.get_or_insert(did);
                parent = Some(did);
            }
            let face = c
                .draft
                .face()
                .unwrap_or_else(|_| json!({"front":"待修复","back":""}));
            tx.prepare_cached("INSERT INTO cards(deck_id,note_id,template_ordinal,face,issue,edited,marked,suspended) VALUES(?,?,?,?,?,?,?,?)")?.execute(params![parent,ids[&c.note],c.ordinal,face.to_string(),c.issue,c.edited,e.marked,e.suspended])?;
            let id = tx.last_insert_rowid();
            for m in c.refs() {
                if visited.insert(&m.digest) {
                    let a = &self.assets[&m.digest];
                    tx.prepare_cached("INSERT OR IGNORE INTO assets VALUES(?,?,?,?)")?
                        .execute(params![a.digest, a.mime, a.data, a.preview])?;
                }
            }
            store(&tx, id, c)?;
            tx.prepare_cached("INSERT INTO scheduling_state(card_id,due_ms,retention,algorithm) VALUES(?,0,0.90,?)")?.execute(params![id,crate::memory::ALGO])?;
        }
        report["first"] = json!(first);
        tx.commit()?;
        Ok(report)
    }
}
