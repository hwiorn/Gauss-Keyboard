use gauss_keyboard::layouts::{Layout, LayoutComposer};
fn typed(id: &str, raw: &str) -> String {
    let mut c = LayoutComposer::new(Layout::parse(id).unwrap());
    raw.chars().for_each(|k| c.push(k));
    c.text()
}
#[test]
fn sun1990_shiftless_numbers_and_codas() {
    let id = "3-sun1990";
    assert_eq!(
        typed(id, "mfskgw 9f k0 kf/ kf- kf= kf\\ kf[ kf]"),
        "한글 카 걔 갇 갖 갗 갘 같 갚"
    );
    assert_eq!(typed(id, "kvf kbt"), "과 궈");
    assert_eq!(Layout::parse(id).unwrap().key_label('9'), Some('ㅋ'));
}
#[test]
fn final_shiftless_compounds() {
    let id = "3-91_noshift";
    assert_eq!(
        typed(id, "mfskgw kjf uif ;lf nmf lkf"),
        "한글 까 따 빠 싸 짜"
    );
    assert_eq!(typed(id, "k/ k9 k/t k9f k/g"), "괴 귀 궈 과 걔");
    assert_eq!(
        typed(id, "kf[1 kf[2 kf[3 kf[a kf[s kf[x"),
        "갂 갉 갖 갇 갆 값"
    );
}
