use super::*;
use base64::prelude::*;
use regex::Regex;
use std::sync::LazyLock;
static LINKS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)<img\b[^>]*?\bsrc\s*=\s*(?:"([^"]+)"|'([^']+)'|([^\s>]+))|\[sound:([^\]]+)\]"#,
    )
    .unwrap()
});
pub fn links(text: &str) -> HashSet<String> {
    LINKS
        .captures_iter(text)
        .filter_map(|c| {
            c.iter()
                .skip(1)
                .flatten()
                .next()
                .map(|x| x.as_str().replace("&amp;", "&"))
        })
        .collect()
}
fn pixels(b: &[u8]) -> Option<(&'static str, u64)> {
    let word = |i: usize| Some(u16::from_be_bytes(b.get(i..i + 2)?.try_into().ok()?) as u64);
    if b.starts_with(b"\x89PNG\r\n\x1a\n") && b.get(12..16)? == b"IHDR" {
        let w = u32::from_be_bytes(b.get(16..20)?.try_into().ok()?) as u64;
        let h = u32::from_be_bytes(b.get(20..24)?.try_into().ok()?) as u64;
        if w.max(h) > 16384 {
            return None;
        }
        return Some(("image/png", w * h));
    }
    if b.starts_with(b"\xff\xd8") {
        let mut i = 2;
        while *b.get(i)? == 255 {
            let flag = *b.get(i + 1)?;
            if flag == 255 {
                i += 1;
                continue;
            }
            let len = word(i + 2)? as usize;
            if len < 2 {
                return None;
            }
            if matches!(flag,192..=195|197..=199|201..=203|205..=207) {
                return Some(("image/jpeg", word(i + 5)? * word(i + 7)?));
            }
            i += 2 + len;
        }
    }
    None
}
// Stream large non-interlaced monochrome scans, averaging 4x4 blocks.
fn reduced(raw: &[u8]) -> Result<String> {
    let mut r = png::Decoder::new(std::io::Cursor::new(raw)).read_info()?;
    let info = r.info();
    let (w, h) = (info.width as usize, info.height as usize);
    ensure!(
        info.color_type == png::ColorType::Grayscale
            && info.bit_depth == png::BitDepth::Eight
            && !info.interlaced
            && info.animation_control.is_none()
            && w * h <= 110_000_000,
        "不支持的大图"
    );
    let nw = w.div_ceil(4);
    let nh = h.div_ceil(4);
    let mut buf = Vec::with_capacity(nw * nh);
    let mut sum = vec![0u16; nw];
    for y in 0..h {
        let row = r.next_row()?.context("PNG 数据不完整")?;
        for (i, p) in row.data().chunks(4).enumerate() {
            sum[i] += p.iter().map(|&v| v as u16).sum::<u16>()
        }
        if y % 4 == 3 || y + 1 == h {
            for (x, n) in sum.iter_mut().enumerate() {
                buf.push((*n as usize / ((y % 4 + 1) * 4.min(w - x * 4))) as u8);
                *n = 0;
            }
        }
    }
    let mut out = vec![];
    {
        let mut enc = png::Encoder::new(&mut out, nw as u32, nh as u32);
        enc.set_color(png::ColorType::Grayscale);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()?.write_image_data(&buf)?;
    }
    Ok(format!(
        "data:image/png;base64,{}",
        BASE64_STANDARD.encode(out)
    ))
}
fn svg(b: &[u8]) -> Result<Option<Vec<u8>>> {
    let mut preview = None;
    let text = std::str::from_utf8(b)?;
    let text = text
        .strip_prefix("<?xml version=\"1.0\" encoding=\"UTF-8\"?>")
        .unwrap_or(text);
    ensure!(
        !text.contains("<!DOCTYPE") && !text.contains("<?") && !text.contains('\\'),
        "SVG 声明或转义"
    );
    let tree = roxmltree::Document::parse_with_options(
        text,
        roxmltree::ParsingOptions {
            nodes_limit: 80000,
            ..Default::default()
        },
    )?;
    let root = tree.root_element();
    ensure!(root.tag_name().name() == "svg", "SVG 根无效");
    let mut decoded = 0;
    let mut ids = HashMap::new();
    let mut uses = vec![];
    for e in tree.descendants().filter(|n| n.is_element()) {
        let tag = e.tag_name().name();
        ensure!(
            e.tag_name().namespace() == Some("http://www.w3.org/2000/svg")
                && e.ancestors().take(41).count() <= 40
                && matches!(
                    tag,
                    "svg"
                        | "defs"
                        | "use"
                        | "path"
                        | "g"
                        | "clipPath"
                        | "image"
                        | "text"
                        | "circle"
                        | "line"
                        | "rect"
                        | "polygon"
                        | "polyline"
                        | "pattern"
                        | "tspan"
                        | "mask"
                        | "ellipse"
                        | "stop"
                        | "marker"
                        | "linearGradient"
                        | "title"
                        | "desc"
                ),
            "不支持的 SVG 节点"
        );
        if let Some(id) = e.attribute("id") {
            ensure!(ids.insert(id, e).is_none(), "重复 SVG id");
        }
        for a in e.attributes() {
            let k = a.name();
            let s = a.value();
            ensure!(
                a.namespace().is_none() || a.namespace() == Some("http://www.w3.org/1999/xlink"),
                "SVG 命名空间"
            );
            if k == "href" {
                if tag == "image" {
                    ensure!(
                        s.starts_with("data:image/png;base64,")
                            || s.starts_with("data:image/jpeg;base64,"),
                        "外部图像"
                    );
                    let raw = BASE64_STANDARD.decode(
                        s.split_once(',')
                            .unwrap()
                            .1
                            .split_whitespace()
                            .collect::<String>(),
                    )?;
                    let (kind, count) = pixels(&raw).context("嵌入图片无效")?;
                    if count > 32_000_000 {
                        ensure!(
                            kind == "image/png" && preview.is_none() && decoded == 0,
                            "超大图片数量"
                        );
                        let tmp = reduced(&raw)?;
                        let mut copy = text.to_string();
                        copy.replace_range(a.range_value(), &tmp);
                        preview = Some(copy.into_bytes());
                        decoded += count.div_ceil(16)
                    } else {
                        decoded += count
                    }
                    ensure!(decoded <= 32_000_000, "内嵌图片过大");
                } else {
                    ensure!(tag == "use" && s.starts_with('#'), "外链");
                    uses.push((&s[1..], 0));
                }
                continue;
            }
            ensure!(
                matches!(
                    k,
                    "transform"
                        | "data-text"
                        | "d"
                        | "id"
                        | "clip-path"
                        | "clip-rule"
                        | "fill-rule"
                        | "fill"
                        | "stroke"
                        | "stroke-width"
                        | "stroke-linejoin"
                        | "stroke-linecap"
                        | "width"
                        | "height"
                        | "stroke-miterlimit"
                        | "x"
                        | "y"
                        | "cx"
                        | "cy"
                        | "font-size"
                        | "r"
                        | "x1"
                        | "y1"
                        | "x2"
                        | "y2"
                        | "text-anchor"
                        | "viewBox"
                        | "version"
                        | "font-family"
                        | "points"
                        | "dominant-baseline"
                        | "marker-end"
                        | "stroke-dasharray"
                        | "patternUnits"
                        | "patternContentUnits"
                        | "fill-opacity"
                        | "mask"
                        | "rx"
                        | "ry"
                        | "offset"
                        | "stop-color"
                        | "font-weight"
                        | "role"
                        | "aria-label"
                        | "font-style"
                        | "dy"
                        | "refX"
                        | "refY"
                        | "markerWidth"
                        | "markerHeight"
                        | "orient"
                        | "markerUnits"
                        | "dx"
                        | "aria-labelledby"
                        | "marker-start"
                        | "opacity"
                ),
                "SVG 属性不支持"
            );
            ensure!(
                !s.contains('\\')
                    && !s.contains("/*")
                    && (!s.to_ascii_lowercase().contains("url")
                        || (s.starts_with("url(#")
                            && s.ends_with(')')
                            && s[5..s.len() - 1]
                                .chars()
                                .all(|c| c.is_alphanumeric() || "_-.".contains(c)))),
                "SVG 外部引用"
            );
        }
    }
    let mut nodes = 0;
    while let Some((id, depth)) = uses.pop() {
        let target = ids.get(id).context("SVG 引用缺失")?;
        ensure!(depth < 5, "引用嵌套过深");
        for n in target.descendants() {
            nodes += 1;
            ensure!(nodes < 150000, "引用超限");
            if n.has_tag_name("use") {
                uses.push((
                    n.attributes()
                        .find(|a| a.name() == "href")
                        .context("缺失引用")?
                        .value()
                        .strip_prefix('#')
                        .context("引用无效")?,
                    depth + 1,
                ));
            }
        }
    }
    Ok(preview)
}
pub fn mime(b: &[u8]) -> (&'static str, Option<Vec<u8>>) {
    if let Some((kind, 1..=32_000_000)) = pixels(b) {
        (kind, None)
    } else {
        match svg(b) {
            Ok(p) => ("image/svg+xml", p),
            Err(_e) => {
                #[cfg(test)]
                eprintln!("{} {_e}", hash(b));
                ("", None)
            }
        }
    }
}

pub(crate) fn safe_name(s: &str) -> bool {
    let base = s
        .split('.')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_uppercase();
    !base.is_empty()
        && s.len() <= 255
        && !s.ends_with([' ', '.'])
        && !s.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
        && !s.chars().any(char::is_control)
        && !matches!(base.as_str(), "CON" | "AUX" | "NUL" | "PRN")
        && !(base.len() == 4
            && (base.starts_with("COM") || base.starts_with("LPT"))
            && base.ends_with(|c: char| c.is_ascii_digit()))
}
