//! Extract field roles without evaluating a template. Never interpolate its HTML.
use super::*;
use crate::native::{Draft, Kind};
use dom_query::Document;
use regex::Regex;
use std::sync::LazyLock;
static FIELD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{\{([^{}]+)\}\}").unwrap());
static RISK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)<(?:script|style|iframe|object|svg|template|details)\b|<[^>]*\b(?:hidden|aria-hidden|style\s*=|class\s*=\s*['"][^'"]*(?:answer|solution|explanation|hidden|spoiler|correct))|(?:参考答案|正确答案|答案|解析|answer)\s*[:：]|【答案】"#).unwrap()
});
static QUESTION: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*([0-9]{1,5})\s*[.．、)）]").unwrap());
static PAIR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:^|\s)([0-9]{1,5})(?:[.．、:：]\s*|\s+)([A-H])(?:\b|解析)").unwrap()
});
static KEY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\s*(?:【答案】|(?:正确答案|答案|解答|answer|key)\s*[:：])?\s*([A-H])(?:\s*$|[。；;])").unwrap()
});
static CHOICE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)class\s*=\s*['"][^'"]*\b(?:choice|option)\b|单选题|多选题|multiple choice|(?:^|[\n>])\s*A[.．、)）][\s\S]*?B[.．、)）]"#).unwrap()
});

fn answer(question: &str, back: &str) -> Option<String> {
    let doc = Document::fragment(back);
    let first = doc.select("table,p,div,br").first();
    let part = if let Some(n) = first.nodes().first() {
        if n.node_name().as_deref() == Some("div") && !first.select("table").is_empty() {
            first.select("table").first().html().to_string()
        } else if n.node_name().as_deref() == Some("br") {
            back.split("<br").next()?.into()
        } else {
            n.html().to_string()
        }
    } else {
        back.into()
    };
    let text = Document::fragment(
        part.replace("</th>", " </th>")
            .replace("</td>", " </td>")
            .as_str(),
    )
    .text()
    .to_string();
    if let Some(m) = KEY.captures(&text) {
        return Some(m[1].to_ascii_uppercase());
    }
    let q = Document::fragment(question);
    q.select("small").remove();
    let n = QUESTION.captures(&q.text())?[1].parse::<u32>().ok()?;
    let mut matches = PAIR
        .captures_iter(&text)
        .filter(|m| m[1].parse::<u32>().ok() == Some(n));
    let hit = matches.next()?;
    let tail = text[hit.get(2)?.end()..].trim_start();
    if !tail.is_empty() && !tail.starts_with("解析") && !tail.as_bytes()[0].is_ascii_digit() {
        return None;
    }
    let key = hit[2].to_string();
    matches.next().is_none().then_some(key)
}
fn roles(s: &str) -> Vec<String> {
    let doc = Document::fragment(s);
    doc.select("script,style,template,button,details,[hidden],[aria-hidden=true],footer")
        .remove();
    FIELD
        .captures_iter(&doc.text())
        .map(|m| {
            let name = m[1].trim();
            name.strip_prefix("text:").unwrap_or(name).to_lowercase()
        })
        .collect()
}
fn prompt(s: &str) -> bool {
    matches!(s, "question" | "问题" | "题目" | "题干" | "问" | "q")
}
fn solution(s: &str) -> bool {
    matches!(s, "answer" | "答案" | "正确答案" | "答" | "a" | "key")
}
fn title(s: &str) -> bool {
    matches!(s, "title" | "标题")
}
fn extra(s: &str) -> bool {
    matches!(
        s,
        "example" | "extra" | "back extra" | "例句" | "解析" | "explanation" | "备注"
    )
}
fn option(s: &str) -> Option<char> {
    let short = s
        .strip_prefix("option")
        .or_else(|| s.strip_prefix("选项"))
        .or_else(|| s.strip_prefix("choice"))
        .unwrap_or(s)
        .trim();
    (short.len() == 1 && matches!(short.as_bytes()[0], b'a'..=b'h'))
        .then(|| short.to_ascii_uppercase().chars().next().unwrap())
}
pub(super) fn convert(model: &Value, values: &[String], ord: i64) -> Result<(Draft, String)> {
    ensure!(
        model["flds"].as_array().is_some_and(|fields| fields
            .iter()
            .enumerate()
            .all(|(i, f)| f.get("ord").is_none_or(|v| v.as_u64() == Some(i as u64)))),
        "原字段顺序不明确"
    );
    let names = model["flds"]
        .as_array()
        .context("缺少字段名")?
        .iter()
        .map(|f| f["name"].as_str().map(|s| s.trim().to_lowercase()))
        .collect::<Option<Vec<_>>>()
        .context("字段名无效")?;
    ensure!(
        names.len() == values.len()
            && names.iter().collect::<HashSet<_>>().len() == names.len()
            && names.iter().all(|s| !s.is_empty()),
        "字段数量或名称不明确"
    );
    let get = |name: &str| {
        names
            .iter()
            .position(|n| n == name)
            .map(|i| values[i].as_str())
    };
    let t = model["tmpls"].as_array().context("缺少模板")?;
    let cl = model["type"] == 1;
    ensure!(cl || model["type"] == 0, "未知笔记类型");
    let mut templates = t.iter().filter(|x| x["ord"] == if cl { 0 } else { ord });
    let tpl = templates.next().context("没有对应模板")?;
    ensure!(templates.next().is_none(), "模板序号重复");
    let q = tpl["qfmt"].as_str().context("缺少题面模板")?;
    let a = tpl["afmt"].as_str().context("缺少答案模板")?;
    ensure!(q.len() + a.len() <= 256 << 10, "模板超限");
    let script =
        q.to_ascii_lowercase().contains("<script") || a.to_ascii_lowercase().contains("<script");
    let mut qs = roles(q);
    let mut ans = roles(a);
    ensure!(qs.len() <= 128 && ans.len() <= 128, "模板引用字段过多");
    if cl {
        ensure!(
            !script
                && qs.len() == 1
                && ans.first() == qs.first()
                && ans.iter().collect::<HashSet<_>>().len() == ans.len()
                && ans.iter().skip(1).all(|k| extra(k)),
            "挖空模板含无法解释的部分"
        );
        let field = qs[0].strip_prefix("cloze:").context("挖空字段无效")?;
        let text = get(field).context("找不到挖空原文")?;
        ensure!(!RISK.is_match(text), "挖空原文包含隐藏区域");
        let extra = ans
            .iter()
            .skip(1)
            .map(|k| get(k).context("挖空补充字段缺失"))
            .collect::<Result<Vec<_>>>()?
            .join("<br>");
        let mut d = Draft::qa(text.into(), extra);
        d.kind = Kind::Cloze;
        d.gap = (ord + 1) as u32;
        return Ok((d, format!("挖空 · {field} / c{}", ord + 1)));
    }
    qs.dedup();
    ensure!(
        !qs.is_empty() && qs.iter().all(|k| get(k).is_some()),
        "题面使用未知字段或过滤器"
    );
    let heading = if qs.len() > 1 && title(&qs[0]) {
        Some(qs.remove(0))
    } else {
        None
    };
    let main = qs.remove(0);
    let question = get(&main).unwrap();
    ans.retain(|k| k != "frontside" && *k != main && heading.as_ref() != Some(k));
    ans.dedup();
    ensure!(
        !ans.is_empty()
            && ans.iter().collect::<HashSet<_>>().len() == ans.len()
            && ans.iter().all(|k| get(k).is_some())
            && ans.iter().skip(1).all(|k| extra(k)),
        "答案字段缺失或存在多种解释"
    );
    let target = &ans[0];
    let explicit = prompt(&main) && solution(target);
    let basic = matches!(
        (main.as_str(), target.as_str()),
        ("front", "back")
            | ("back", "front")
            | ("正面", "背面")
            | ("背面", "正面")
            | (
                "word" | "term",
                "definition" | "meaning" | "translation" | "back"
            )
            | ("单词" | "词语", "释义" | "中文" | "解释")
            | ("title", "instructions")
            | ("标题", "说明")
    );
    ensure!(
        (explicit || basic) && (!script || explicit),
        "无法可靠识别问答或依赖模板脚本"
    );
    ensure!(
        !FIELD
            .captures_iter(q)
            .any(|m| m[1].trim().to_lowercase().split(':').next_back() == Some(target.as_str())),
        "答案也出现在正面模板"
    );
    let primary = get(target).unwrap();
    for raw in [question, primary] {
        let doc = Document::fragment(raw);
        doc.select("script,style,template,button,details,[hidden],[aria-hidden=true],[style],object,iframe,audio,video,svg,form,select,noscript").remove();
        ensure!(
            !doc.text().trim().is_empty() || !doc.select("img").is_empty(),
            "问题或主答案缺少可显示内容"
        );
    }
    ensure!(
        !question.trim().is_empty()
            && !primary.trim().is_empty()
            && question.trim() != primary.trim(),
        "题面或答案为空、重复"
    );
    let mut front = heading
        .as_ref()
        .map(|h| format!("<small>{}</small>", get(h).unwrap()))
        .unwrap_or_default();
    front.push_str(question);
    let separated = !qs.is_empty();
    if qs.len() == 1 && matches!(qs[0].as_str(), "options" | "choices" | "选项") {
        front.push('\n');
        front.push_str(get(&qs[0]).unwrap());
    } else if separated {
        ensure!((2..=8).contains(&qs.len()), "无法识别正面附加字段");
        for (i, k) in qs.iter().enumerate() {
            let label = (b'A' + i as u8) as char;
            ensure!(
                option(k) == Some(label) && !get(k).unwrap().trim().is_empty(),
                "选项缺失或字段含义不确定"
            );
            front.push_str(&format!(
                "<div class=\"choice\"><b>{label}.</b> {}</div>",
                get(k).unwrap()
            ));
        }
    }
    ensure!(
        !RISK.is_match(&front) && !front.contains("{{c"),
        "题面含隐藏内容、答案提示或未处理的挖空"
    );
    let choice = separated || CHOICE.is_match(&front);
    ensure!(
        !front.contains("多选题") && !front.to_ascii_lowercase().contains("select all that apply"),
        "多选规则不明确，请核对原文"
    );
    let back = ans
        .iter()
        .map(|k| get(k).unwrap())
        .collect::<Vec<_>>()
        .join("<br>");
    let mut draft = Draft::qa(front, back);
    let mut trace = format!("字段 · {main} → {}", ans.join(" + "));
    if script {
        trace.push_str(" · 仅取明确问答字段，模板脚本已忽略")
    }
    if choice {
        draft.kind = Kind::Choice;
        draft.key = answer(question, primary).unwrap_or_default();
        trace.push_str(if draft.key.is_empty() {
            " · 无法提取唯一答案"
        } else {
            " · 首段答案或题号唯一匹配"
        })
    }
    Ok((draft, trace))
}
