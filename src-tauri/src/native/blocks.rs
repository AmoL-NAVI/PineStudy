use super::*;
use dom_query::{Document, NodeRef};
use regex::Regex;
use std::sync::LazyLock;

static CLOZE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)\{\{c([1-9][0-9]*)::([^{}]+)\}\}").unwrap());
static FORMULA: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)\\\(.*?\\\)|\\\[.*?\\\]|\$\$.*?\$\$|\$[^$\n]+\$").unwrap());
static LABEL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*([A-H])[.．、:：)）]\s*").unwrap());

// A simple, editable option per line. Rich input can instead carry explicit option groups.
pub fn choice_lines(s: &str) -> String {
    if s.contains('<') {
        return s.to_owned();
    }
    let mut next = 0usize;
    let mut lines = vec![];
    for line in s.lines() {
        if let Some(m) = LABEL.captures(line) {
            if next >= 8 || m[1].as_bytes()[0] != b'A' + next as u8 {
                return s.to_owned();
            }
            lines.push(format!("<div class=\"choice\">{line}</div>"));
            next += 1;
        } else {
            if next > 0 && !line.trim().is_empty() {
                return s.to_owned();
            }
            lines.push(line.to_owned())
        }
    }
    if next >= 2 {
        lines.join("\n")
    } else {
        s.to_owned()
    }
}
pub fn cloze(text: &str, gap: u32, extra: &str) -> Result<(String, String)> {
    ensure!((1..=65535).contains(&gap), "请指定挖空编号");
    let (mut f, mut b, mut end, mut hits) = (String::new(), String::new(), 0, 0);
    for m in CLOZE.captures_iter(text) {
        let r = m.get(0).unwrap().range();
        let before = &text[end..r.start];
        let val = m[2].split("::").next().unwrap().trim();
        ensure!(
            !before.contains("{{")
                && !before.contains("}}")
                && before.rfind('<') <= before.rfind('>')
                && !val.is_empty()
                && !val.contains(['<', '>'])
                && m[2].matches("::").count() <= 1,
            "复杂或空白挖空，请核对原文"
        );
        f.push_str(before);
        b.push_str(before);
        if m[1].parse::<u32>()? == gap {
            f.push_str("[…]");
            b.push_str(&format!("<mark>{val}</mark>"));
            hits += 1;
        } else {
            f.push_str(val);
            b.push_str(val)
        }
        end = r.end;
    }
    let tail = &text[end..];
    ensure!(
        hits > 0 && !tail.contains("{{") && !tail.contains("}}"),
        "找不到目标挖空或标记不完整"
    );
    f.push_str(tail);
    b.push_str(tail);
    if !extra.is_empty() {
        b.push_str("<br>");
        b.push_str(extra)
    }
    Ok((f, b))
}
struct Parser<'a> {
    index: &'a MediaIndex,
    seen: HashSet<String>,
    bytes: usize,
    nodes: usize,
    formulas: usize,
    labels: Vec<String>,
    visible: usize,
}
impl Parser<'_> {
    fn side(&mut self, source: &str, front: bool) -> Result<Vec<ContentBlock>> {
        ensure!(
            !source.to_ascii_lowercase().contains("[sound:"),
            "暂不支持音频，原字段已保留"
        );
        let mut result = vec![];
        self.visible = 0;
        self.walk(Document::fragment(source).root(), 0, front, &mut result)?;
        ensure!(self.visible > 0, "题面或答案没有可显示内容");
        Ok(result)
    }
    fn walk(
        &mut self,
        node: NodeRef<'_>,
        depth: usize,
        front: bool,
        out: &mut Vec<ContentBlock>,
    ) -> Result<()> {
        use ContentBlock::*;
        self.nodes += 1;
        ensure!(depth <= 40 && self.nodes <= 30000, "卡面层级或内容超限");
        if node.is_text() {
            let t = node.text();
            self.visible += t.trim().len();
            let mut end = 0;
            for m in FORMULA.find_iter(&t) {
                self.formulas += 1;
                ensure!(self.formulas <= 512 && m.len() <= 4096, "公式过长或过多");
                if m.start() > end {
                    out.push(Text {
                        text: t[end..m.start()].into(),
                    })
                }
                let s = m.as_str();
                let n = if s.starts_with('$') && !s.starts_with("$$") {
                    1
                } else {
                    2
                };
                out.push(Formula {
                    text: s[n..s.len() - n].into(),
                    display: s.starts_with("$$") || s.starts_with("\\["),
                });
                end = m.end();
            }
            if end < t.len() {
                out.push(Text {
                    text: t[end..].into(),
                })
            }
            return Ok(());
        }
        let name = node.node_name().unwrap_or_default();
        let tag = name.as_ref();
        let cls = node.attr("class").unwrap_or_default();
        let choice = front
            && cls
                .split_whitespace()
                .any(|x| matches!(x, "choice" | "option"));
        let hidden = node.attr("hidden").is_some()
            || node.attr("aria-hidden").as_deref() == Some("true")
            || node.attr("style").is_some()
            || cls
                .split_whitespace()
                .any(|c| matches!(c, "hidden" | "spoiler"));
        if hidden
            || matches!(
                tag,
                "script"
                    | "style"
                    | "iframe"
                    | "template"
                    | "svg"
                    | "object"
                    | "embed"
                    | "form"
                    | "button"
                    | "input"
                    | "textarea"
                    | "select"
                    | "link"
                    | "meta"
                    | "noscript"
                    | "details"
            )
        {
            ensure!(!front, "正面含隐藏区域、脚本或样式，需核对");
            return Ok(());
        }
        ensure!(
            !matches!(tag, "video" | "audio" | "canvas" | "math"),
            "含无法转换的媒体或公式"
        );
        if tag == "img" {
            let src = node.attr("src").context("缺少图片名")?.to_string();
            let (digest, len) = self
                .index
                .get(&src)
                .context("图片缺失、外链或不支持的格式")?;
            if self.seen.insert(src.clone()) {
                self.bytes += len
            }
            ensure!(
                self.seen.len() <= 32 && self.bytes <= 24 << 20,
                "单卡媒体超限"
            );
            out.push(Image {
                media: MediaRef {
                    name: src,
                    digest: digest.clone(),
                },
            });
            self.visible += 1;
            return Ok(());
        }
        if matches!(tag, "pre" | "code") {
            let text = node.text().to_string();
            self.visible += text.trim().len();
            out.push(Code {
                text,
                display: tag == "pre",
            });
            return Ok(());
        }
        let mut children = vec![];
        let before = self.visible;
        for c in node.children() {
            self.walk(c, depth + 1, front, &mut children)?
        }
        if choice {
            let text = node.text();
            let m = LABEL.captures(&text).context("选项缺少字母编号")?;
            let label = m[1].to_string();
            ensure!(
                self.labels.len() < 8
                    && label.as_bytes()[0] == b'A' + self.labels.len() as u8
                    && self.visible > before + 2,
                "选项为空、缺失或顺序不明"
            );
            self.labels.push(label.clone());
            out.push(Option { label, children });
        } else if matches!(
            tag,
            "p" | "br"
                | "hr"
                | "div"
                | "small"
                | "strong"
                | "em"
                | "b"
                | "i"
                | "u"
                | "s"
                | "sub"
                | "sup"
                | "section"
                | "article"
                | "blockquote"
                | "mark"
                | "h1"
                | "h2"
                | "h3"
                | "h4"
                | "ul"
                | "ol"
                | "li"
                | "dl"
                | "dt"
                | "dd"
                | "table"
                | "thead"
                | "tbody"
                | "tfoot"
                | "th"
                | "tr"
                | "td"
                | "figure"
                | "figcaption"
                | "ruby"
                | "rt"
                | "rp"
        ) {
            let span = |a: &str| {
                node.attr(a)
                    .and_then(|v| v.parse::<u8>().ok())
                    .unwrap_or(1)
                    .clamp(1, 64)
            };
            out.push(Group {
                tag: tag.into(),
                rows: span("rowspan"),
                cols: span("colspan"),
                children,
            })
        } else {
            out.extend(children)
        }
        Ok(())
    }
}
pub fn compile(d: &Draft, index: &MediaIndex) -> Result<(Vec<ContentBlock>, Vec<ContentBlock>)> {
    ensure!(
        d.front.len() + d.back.len() + d.example.as_ref().map_or(0, String::len) <= 1 << 20
            && ![&d.front, &d.back]
                .iter()
                .any(|v| v.contains(['\0', '\x1f'])),
        "卡面超过 1 MiB 或含控制字符"
    );
    let f = d.face()?;
    let front = f["front"].as_str().unwrap();
    let back = f["back"].as_str().unwrap();
    ensure!(
        front.trim() != back.trim() && !front.contains("{{c"),
        "正反面相同或挖空未处理"
    );
    let mut parser = Parser {
        index,
        seen: HashSet::new(),
        bytes: 0,
        nodes: 0,
        formulas: 0,
        labels: vec![],
        visible: 0,
    };
    let mut q = parser.side(front, true)?;
    let mut a = parser.side(back, false)?;
    if let Some(ex) = &d.example {
        a.push(ContentBlock::Group {
            tag: "p".into(),
            rows: 1,
            cols: 1,
            children: vec![ContentBlock::Text { text: ex.clone() }],
        })
    }
    if d.kind == Kind::Choice {
        // Scattered options can span several paragraphs, one line, or a labelled figure.
        // Leave the question intact and add only the missing, verifiable controls.
        ensure!(
            d.key.len() == 1 && d.key.as_bytes()[0].is_ascii_uppercase(),
            "缺少唯一正确选项"
        );
        let direct = d
            .back
            .trim()
            .strip_prefix("【答案】")
            .unwrap_or(d.back.trim())
            .trim();
        if direct.len() == 1 && direct.as_bytes()[0].is_ascii_alphabetic() {
            ensure!(
                direct.eq_ignore_ascii_case(&d.key),
                "选定答案与背面字母不一致"
            );
        }
        if parser.labels.len() < 4 {
            static LETTER: LazyLock<Regex> =
                LazyLock::new(|| Regex::new(r"([A-H])\s*[.．)）]").unwrap());
            static RANGE: LazyLock<Regex> =
                LazyLock::new(|| Regex::new(r"A\s*[-~—–至]\s*([B-H])").unwrap());
            let doc = Document::fragment(front);
            doc.select("pre,code,small").remove();
            let text = doc.text();
            let mut labels = LETTER
                .captures_iter(&text)
                .map(|m| m[1].to_string())
                .collect::<Vec<_>>();
            if labels.len() < 2 && !doc.select("img").is_empty() {
                let cap = doc.select("figcaption").text();
                if let Some(m) = RANGE.captures(&cap) {
                    labels = ('A'..=m[1].chars().next().unwrap())
                        .map(|c| c.to_string())
                        .collect()
                } else {
                    static LIST: LazyLock<Regex> =
                        LazyLock::new(|| Regex::new(r"A(?:\s*[、,，]\s*[B-H]){1,7}").unwrap());
                    if let Some(m) = LIST.find(&cap) {
                        labels = m
                            .as_str()
                            .chars()
                            .filter(char::is_ascii_uppercase)
                            .map(|c| c.to_string())
                            .collect();
                    }
                }
            }
            if labels.len() > parser.labels.len() {
                ensure!(
                    labels.len() <= 8
                        && labels.starts_with(&parser.labels)
                        && labels
                            .iter()
                            .enumerate()
                            .all(|(i, k)| k.as_bytes()[0] == b'A' + i as u8),
                    "选项缺失、重复或顺序不明"
                );
                for k in labels.iter().skip(parser.labels.len()) {
                    q.push(ContentBlock::Option {
                        label: k.clone(),
                        children: vec![ContentBlock::Text { text: k.clone() }],
                    })
                }
                parser.labels = labels;
            }
        }
        ensure!(
            parser.labels.len() >= 2 && parser.labels.contains(&d.key),
            "选项或唯一正确答案不明确"
        );
    } else {
        ensure!(
            parser.labels.is_empty() && d.key.is_empty(),
            "请核对选择题型和答案"
        )
    }
    Ok((q, a))
}
