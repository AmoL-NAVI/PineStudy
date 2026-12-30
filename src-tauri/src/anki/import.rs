use super::*;
pub fn normalize(
    p: &Provenance,
    model: &Value,
    fields: &[String],
    ord: i64,
    index: &MediaIndex,
) -> NativeCard {
    match template::convert(model, fields, ord) {
        Ok((d, trace)) => NativeCard::build(p, ord, d, trace, false, index),
        Err(e) => {
            let mut c = NativeCard::build(
                p,
                ord,
                Draft::qa(String::new(), String::new()),
                "原始字段已保留 · 未采用模板".into(),
                false,
                index,
            );
            c.hold(e.to_string());
            c
        }
    }
}
