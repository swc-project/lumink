/// Documentation with `code` and [a link].
//! Inner line documentation follows the ordinary comment rule.
// Plain comment.
/** Documentation /* nested */ and /** nested documentation */ end */
/* Outer /* nested /** deeper */ end */ end */
/**/
fn literals() {
    let text = "café 🦀\n\t\x41\u{1f980} {value:02} {{literal}}";
    let invalid = "\q\xFF\u{1}";
    let bytes = b"bytes\x20 {value}";
    let raw = r##"raw \n {value} " text"##;
    let raw_bytes = br#"bytes \x20"#;
    let c_string = c"text\n{value}";
    let raw_c_string = cr#"text\n{value}"#;
    let character = '\n';
    let byte = b'\x41';
    let unicode = '🦀';
    let numbers = (12_345u32, 1.25e-3f64, 2E+4, 0xffu8, 0o755, 0b10_01usize);
    let truth = true;
    let conversion = 0.into();
    let trailing = 2.;
    let multiline = "{
        value
    }";
}
