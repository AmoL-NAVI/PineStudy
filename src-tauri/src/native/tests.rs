use super::*;
#[test]
fn ids_do_not_depend_on_package() {
    let mut p = Provenance {
        source: "anki".into(),
        guid: "a".into(),
        package: None,
        model: None,
        fingerprint: None,
    };
    let id = p.card_id(0);
    p.package = Some("another".into());
    assert_eq!(p.card_id(0), id);
    assert_ne!(p.card_id(1), id);
    p.source = "local".into();
    assert_ne!(p.card_id(0), id);
}
