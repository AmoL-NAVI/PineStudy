use anyhow::{bail, ensure, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Default)]
pub struct Clock {
    pub utc: i64,
    pub awake: i64,
    pub ticks: i64,
    pub offset: i32,
}

impl Clock {
    pub fn now() -> Self {
        use windows_sys::Win32::System::{
            SystemInformation::GetTickCount64, WindowsProgramming::QueryUnbiasedInterruptTime,
        };
        let wall = chrono::Local::now();
        let mut awake = 0;
        // Both counters are boot-relative. Never subtract values from two processes.
        let ticks = unsafe { GetTickCount64() } as i64;
        let ok = unsafe { QueryUnbiasedInterruptTime(&mut awake) };
        Self {
            utc: wall.timestamp_millis(),
            offset: wall.offset().local_minus_utc(),
            awake: if ok != 0 {
                (awake / 10000) as i64
            } else {
                ticks
            },
            ticks,
        }
    }
    pub fn day(self) -> String {
        date(self.utc + self.offset as i64 * 1000)
    }
}

fn date(local: i64) -> String {
    chrono::DateTime::from_timestamp_millis(local)
        .unwrap()
        .date_naive()
        .to_string()
}

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Free,
    #[default]
    Pomodoro,
    Break,
}
impl Mode {
    pub fn limit(self) -> Option<i64> {
        match self {
            Self::Free => None,
            Self::Pomodoro => Some(1500000),
            Self::Break => Some(300000),
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Self::Free => "free",
            Self::Pomodoro => "pomodoro",
            Self::Break => "break",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Session {
    pub id: i64,
    pub subject: String,
    pub mode: Mode,
    pub started: i64,
    pub offset: i32,
    pub sleep: bool,
    pub running: bool,
    pub elapsed: i64,
    pub days: BTreeMap<String, i64>,
    #[serde(skip)]
    pub anchor: Clock,
}
impl Session {
    pub fn advance(&mut self, now: Clock) -> bool {
        if !self.running {
            return false;
        }
        let prev = self.anchor;
        let ticks = (now.ticks - prev.ticks).max(0);
        let awake = (now.awake - prev.awake).max(0);
        let delta = if self.sleep { ticks } else { awake };
        let mut left = delta.min(self.mode.limit().map(|n| n - self.elapsed).unwrap_or(delta));
        // Re-anchor after a wall-clock jump. If asleep, exclude the gap before wake-up.
        let gap =
            if !self.sleep && ticks - awake > 2000 && (now.utc - prev.utc - ticks).abs() < 2000 {
                ticks - awake
            } else {
                0
            };
        let mut pos = prev.utc + gap + self.offset as i64 * 1000;
        const DAY: i64 = 86_400_000;
        while left > 0 {
            let part = left.min(DAY - pos.rem_euclid(DAY));
            *self.days.entry(date(pos)).or_default() += part;
            pos += part;
            self.elapsed += part;
            left -= part;
        }
        self.anchor = now;
        self.mode.limit() == Some(self.elapsed)
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Settings {
    pub subject: String,
    pub mode: Mode,
    pub sleep: bool,
    pub scene: String,
    pub animate: bool,
    pub show: bool,
    pub summary: bool,
    pub pinned: bool,
    pub locked: bool,
    pub zoom: u16,
    pub retention: f64,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            subject: "英语".into(),
            mode: Mode::Pomodoro,
            sleep: false,
            scene: "lamplight".into(),
            animate: true,
            show: true,
            summary: true,
            pinned: true,
            locked: false,
            zoom: 100,
            retention: 0.9,
        }
    }
}
impl Settings {
    fn validate(&self) -> Result<()> {
        ensure!(
            !self.subject.trim().is_empty()
                && self.subject.chars().count() <= 24
                && !self.subject.contains(char::is_control),
            "学科名称无效"
        );
        ensure!(
            (80..=150).contains(&self.zoom) && (0.75..=0.97).contains(&self.retention),
            "设置超出范围"
        );
        ensure!(
            !self.scene.is_empty()
                && self.scene != "quiet"
                && self.scene.len() <= 48
                && self
                    .scene
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-'),
            "场景编号无效"
        );
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Action {
    AddSubject { name: String },
    RenameSubject { from: String, name: String },
    ArchiveSubject { name: String },
    RestoreSubject { name: String },
    Start,
    Pause,
    Resume,
    Finish,
    Set { settings: Settings },
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Subjects(pub Vec<String>);
impl Default for Subjects {
    fn default() -> Self {
        Self(
            ["英语", "数学", "政治", "专业课", "阅读"]
                .map(str::to_string)
                .into(),
        )
    }
}

#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Desk {
    pub revision: i64,
    pub current: Option<Session>,
    pub settings: Settings,
    #[serde(default)]
    pub subjects: Subjects,
    // The catalogue retains archived labels, so their names remain reserved
    // and their existing sessions still identify the same subject.
    #[serde(default)]
    pub archived_subjects: Vec<String>,
    pub recovered: bool,
}
impl Desk {
    fn is_active_subject(&self, name: &str) -> bool {
        self.subjects.0.iter().any(|s| s == name)
            && !self.archived_subjects.iter().any(|s| s == name)
    }
    fn subject_name(&self, input: &str, except: Option<&str>) -> Result<String> {
        let name = input.trim();
        ensure!(!name.is_empty(), "请输入科目名称");
        ensure!(
            name.chars().count() <= 24 && !input.contains(char::is_control),
            "科目名称限 1 至 24 个字符，不可换行"
        );
        let key = name.to_lowercase();
        ensure!(
            !self
                .archived_subjects
                .iter()
                .any(|s| s.to_lowercase() == key),
            "该科目已归档，请到科目回收站恢复"
        );
        ensure!(
            !self
                .subjects
                .0
                .iter()
                .any(|s| Some(s.as_str()) != except && s.to_lowercase() == key),
            "该科目已存在"
        );
        Ok(name.to_owned())
    }
    pub fn apply(&mut self, action: Action, now: Clock) -> Result<()> {
        match (action, &mut self.current) {
            (
                Action::AddSubject { .. }
                | Action::RenameSubject { .. }
                | Action::ArchiveSubject { .. }
                | Action::RestoreSubject { .. },
                Some(_),
            ) => {
                bail!("请先结束当前专注，再编辑科目");
            }
            (Action::AddSubject { name }, None) => {
                let name = self.subject_name(&name, None)?;
                ensure!(self.subjects.0.len() < 256, "最多可保存 256 个科目");
                self.subjects.0.push(name.clone());
                self.settings.subject = name;
            }
            (Action::RenameSubject { from, name }, None) => {
                ensure!(
                    self.is_active_subject(&from),
                    "科目已归档或变更，请重新选择"
                );
                let name = self.subject_name(&name, Some(&from))?;
                let old = self
                    .subjects
                    .0
                    .iter_mut()
                    .find(|s| **s == from)
                    .ok_or_else(|| anyhow::anyhow!("科目已变更，请重新选择"))?;
                *old = name.clone();
                if self.settings.subject == from {
                    self.settings.subject = name;
                }
            }
            (Action::ArchiveSubject { name }, None) => {
                ensure!(
                    self.is_active_subject(&name),
                    "科目已归档或变更，请重新选择"
                );
                let fallback = self
                    .subjects
                    .0
                    .iter()
                    .find(|s| **s != name && self.is_active_subject(s))
                    .cloned()
                    .ok_or_else(|| {
                        anyhow::anyhow!("至少保留一个可用科目，请先添加或恢复其他科目")
                    })?;
                if self.settings.subject == name {
                    self.settings.subject = fallback;
                }
                self.archived_subjects.push(name);
            }
            (Action::RestoreSubject { name }, None) => {
                let index = self
                    .archived_subjects
                    .iter()
                    .position(|s| s == &name)
                    .ok_or_else(|| anyhow::anyhow!("已归档科目发生变化，请重新打开回收站"))?;
                ensure!(self.subjects.0.contains(&name), "科目清单不一致");
                self.archived_subjects.remove(index);
            }
            (Action::Set { settings }, s) => {
                ensure!(
                    self.subjects.0.contains(&settings.subject)
                        && !self.archived_subjects.contains(&settings.subject),
                    "请选择已有科目"
                );
                settings.validate()?;
                if s.is_some() {
                    ensure!(
                        settings.subject == self.settings.subject
                            && settings.mode == self.settings.mode
                            && settings.sleep == self.settings.sleep,
                        "请先结束当前会话"
                    )
                }
                self.settings = settings;
            }
            (Action::Start, None) => {
                ensure!(
                    self.is_active_subject(&self.settings.subject),
                    "请选择可用科目"
                );
                let p = &self.settings;
                self.current = Some(Session {
                    id: self.revision + 1,
                    subject: p.subject.clone(),
                    mode: p.mode,
                    started: now.utc,
                    offset: now.offset,
                    elapsed: 0,
                    sleep: p.sleep,
                    running: true,
                    days: BTreeMap::new(),
                    anchor: now,
                });
                self.recovered = false;
            }
            (Action::Pause, Some(s)) if s.running => s.running = false,
            (Action::Resume, Some(s)) if !s.running => {
                s.running = true;
                s.anchor = now;
                self.recovered = false
            }
            (Action::Finish, Some(_)) => {
                self.current = None;
                self.recovered = false
            }
            _ => bail!("该操作与当前计时状态不符"),
        }
        self.revision += 1;
        Ok(())
    }
}
