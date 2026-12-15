use wavedude_core::rendering::scheme::*;

#[test]
fn the_23_shipped_schemes_load() {
    let s = shipped_schemes();
    assert_eq!(s.len(), 23);
    for c in &s {
        assert!(c.stops.len() >= 2, "{}", c.name);
        assert!(c.stops.windows(2).all(|w| w[0].at <= w[1].at));
    }
}

#[test]
fn default_field_has_its_nine_stops() {
    let s = shipped_by_name("Default field").unwrap();
    assert_eq!(s.stops.len(), 9);
    assert_eq!(s.stops[0].color, [0xFD, 0xFD, 0xFD]);
    assert_eq!(s.stops[4].color, [0, 0, 0]);
    assert_eq!(s.stops[8].color, [255, 255, 255]);
    assert_eq!(s.evaluate(0.5), [0, 0, 0]);
    assert_eq!(s.evaluate(0.125), [0x30, 0x20, 0xF4]);
}

#[test]
fn evaluate_interpolates_linearly_and_rounds_half_away() {
    let s = ColorScheme::new("t", vec![Stop { at: 0.0, color: [0, 0, 0] }, Stop { at: 1.0, color: [255, 101, 1] }]);
    assert_eq!(s.evaluate(0.0), [0, 0, 0]);
    assert_eq!(s.evaluate(1.0), [255, 101, 1]);
    assert_eq!(s.evaluate(0.5), [128, 51, 1]); // 127.5 -> 128, 50.5 -> 51, 0.5 -> 1
    assert_eq!(s.evaluate(-3.0), [0, 0, 0]);
    assert_eq!(s.evaluate(7.0), [255, 101, 1]);
}

#[test]
fn stops_are_kept_sorted() {
    let s = ColorScheme::new("t", vec![Stop { at: 1.0, color: [1, 1, 1] }, Stop { at: 0.0, color: [2, 2, 2] }, Stop { at: 0.5, color: [3, 3, 3] }]);
    let at: Vec<f64> = s.stops.iter().map(|s| s.at).collect();
    assert_eq!(at, vec![0.0, 0.5, 1.0]);
}

#[test]
fn scheme_files_round_trip() {
    let s = shipped_by_name("Magma").unwrap();
    let text = wavedude_core::xml::write(&s.to_xml());
    let t = ColorScheme::from_str(&text).unwrap();
    assert_eq!(s, t);
}

#[test]
fn hex_colours_parse() {
    assert_eq!(parse_hex("#FF8000"), Some([255, 128, 0]));
    assert_eq!(parse_hex("ff8000"), Some([255, 128, 0]));
    assert_eq!(parse_hex("#FFF"), None);
    assert_eq!(to_hex([1, 2, 255]), "#0102FF");
}
