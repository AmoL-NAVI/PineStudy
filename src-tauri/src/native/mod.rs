//! PineStudy v1. Content identity is independent of a machine's SQLite rowids.
//! Only this module builds study faces. An adapter supplies data, never executable markup.
mod blocks;
#[cfg(test)]
mod continuity;
pub mod exchange;
mod library;
pub mod media;
mod plan;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod validation;
use sha2::{Digest, Sha256};
pub fn hash(b: &[u8]) -> String {
    Sha256::digest(b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

use anyhow::{ensure, Context, Result};
pub use library::{edit, images, migrate, render_edit, store, Uploads};
pub use plan::{Asset, Batch, Entry, Origin};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

pub const VERSION: u8 = 1;
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Provenance {
    pub source: String,
    pub guid: String,
    pub package: Option<String>,
    pub model: Option<String>,
    pub fingerprint: Option<String>,
}
impl Provenance {
    pub fn note_id(&self) -> String {
        hash(format!("pine/note/v1/{}/{}", self.source, self.guid).as_bytes())
    }
    pub fn card_id(&self, ordinal: i64) -> String {
        hash(format!("pine/card/v1/{}/{ordinal}", self.note_id()).as_bytes())
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NativeNote {
    pub version: u8,
    pub id: String,
    pub provenance: Provenance,
    pub fields: Value,
    pub markdown: String,
    pub tags: Vec<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct MediaRef {
    pub name: String,
    pub digest: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum ContentBlock {
    Text {
        text: String,
    },
    Formula {
        text: String,
        display: bool,
    },
    Code {
        text: String,
        display: bool,
    },
    Image {
        media: MediaRef,
    },
    Group {
        tag: String,
        rows: u8,
        cols: u8,
        children: Vec<ContentBlock>,
    },
    Option {
        label: String,
        children: Vec<ContentBlock>,
    },
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Qa,
    Cloze,
    Choice,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Draft {
    pub kind: Kind,
    pub front: String,
    pub back: String,
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub gap: u32,
    #[serde(default)]
    pub example: Option<String>,
}
impl Draft {
    pub fn qa(front: String, back: String) -> Self {
        Self {
            kind: Kind::Qa,
            front,
            back,
            key: String::new(),
            gap: 0,
            example: None,
        }
    }
    pub fn from_face(face: &Value) -> Self {
        let mut d = Self::qa(
            face["front"].as_str().unwrap_or("").into(),
            face["back"].as_str().unwrap_or("").into(),
        );
        d.example = face["example"].as_str().map(String::from);
        d
    }
    pub fn face(&self) -> Result<Value> {
        let (front, back) = match self.kind {
            Kind::Cloze => blocks::cloze(&self.front, self.gap, &self.back)?,
            Kind::Choice => (
                blocks::choice_lines(&self.front),
                if self.back.trim().is_empty() {
                    self.key.clone()
                } else {
                    self.back.clone()
                },
            ),
            Kind::Qa => (self.front.clone(), self.back.clone()),
        };
        let mut f = json!({"front":front,"back":back});
        if let Some(v) = &self.example {
            f["example"] = json!(v)
        }
        Ok(f)
    }
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NativeCard {
    pub version: u8,
    pub id: String,
    pub note: String,
    pub ordinal: i64,
    pub draft: Draft,
    pub front: Vec<ContentBlock>,
    pub back: Vec<ContentBlock>,
    pub issue: String,
    pub trace: String,
    pub edited: bool,
}
pub type MediaIndex = BTreeMap<String, (String, usize)>;

impl NativeCard {
    pub fn build(
        p: &Provenance,
        ordinal: i64,
        draft: Draft,
        trace: String,
        edited: bool,
        media: &MediaIndex,
    ) -> Self {
        let compiled = blocks::compile(&draft, media);
        let (front, back, issue) = match compiled {
            Ok((f, b)) => (f, b, String::new()),
            Err(e) => (vec![], vec![], e.to_string()),
        };
        Self {
            version: VERSION,
            id: p.card_id(ordinal),
            note: p.note_id(),
            ordinal,
            draft,
            front,
            back,
            issue,
            trace: trace.chars().take(240).collect(),
            edited,
        }
    }
    pub fn hold(&mut self, reason: impl Into<String>) {
        self.issue = reason.into();
        self.front.clear();
        self.back.clear();
    }
    pub fn refs(&self) -> Vec<&MediaRef> {
        fn walk<'a>(nodes: &'a [ContentBlock], out: &mut Vec<&'a MediaRef>) {
            for b in nodes {
                match b {
                    ContentBlock::Image { media } => out.push(media),
                    ContentBlock::Group { children, .. }
                    | ContentBlock::Option { children, .. } => walk(children, out),
                    _ => (),
                }
            }
        }
        let mut out = vec![];
        walk(&self.front, &mut out);
        walk(&self.back, &mut out);
        out
    }
}
