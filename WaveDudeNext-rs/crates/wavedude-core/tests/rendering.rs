use wavedude_core::rendering::scheme::shipped_by_name;
use wavedude_core::rendering::*;

#[test]
fn field_indices_span_the_palette_around_127() {
    assert_eq!(field_index(0.0, 30.0), 127);
    assert_eq!(field_index(1.0, 30.0), 254);
    assert_eq!(field_index(-1.0, 30.0), 0);
    assert_eq!(field_index(100.0, 30.0), 254);
    assert_eq!(field_index(-100.0, 30.0), 0);
    // 0.0166 * 30 = 0.5 -> 0.5*127+127 = 190.5, truncated
    assert_eq!(field_index(0.5 / 30.0, 30.0), 190);
}

#[test]
fn intensity_indices_use_the_square_root() {
    assert_eq!(intensity_index(0.0, 30.0), 0);
    assert_eq!(intensity_index(-1.0, 30.0), 0);
    assert_eq!(intensity_index(1.0, 30.0), 254);
    // sqrt(1e-4) = 0.01; * 30 = 0.3; * 254 = 76.2
    assert_eq!(intensity_index(1e-4, 30.0), 76);
}

#[test]
fn float_positions_match_the_indexed_ones() {
    assert_eq!(field_position(0.0, 30.0), 0.5);
    assert_eq!(field_position(1.0, 30.0), 1.0);
    assert_eq!(field_position(-1.0, 30.0), 0.0);
    assert!((intensity_position(1e-4, 30.0) - 0.3).abs() < 1e-9);
    assert_eq!(intensity_position(0.0, 30.0), 0.0);
}

#[test]
fn black_level_lifts_and_stretches_channels() {
    assert_eq!(with_black_level([0, 0, 0], -0.05), [0, 0, 0]);
    assert_eq!(with_black_level([255, 255, 255], -0.05), [255, 255, 255]);
    assert_eq!(with_black_level([128, 128, 128], -0.05)[0], 122);
    assert_eq!(with_black_level([0, 0, 0], 0.2)[0], 51);
    assert_eq!(with_black_level([200, 100, 0], 0.0), [200, 100, 0]);
}

#[test]
fn the_lut_has_255_entries_sampled_at_i_over_254() {
    let s = shipped_by_name("Default field").unwrap();
    let lut = ColorLut::new(&s, 0.0);
    assert_eq!(lut.colors.len(), 255);
    assert_eq!(lut.colors[0], [0xFD, 0xFD, 0xFD]);
    assert_eq!(lut.colors[127], [0, 0, 0]);
    assert_eq!(lut.colors[254], [255, 255, 255]);
    assert_eq!(lut.bgra(254), [255, 255, 255, 255]);
    let red = ColorLut::new(&scheme::ColorScheme::new("r", vec![scheme::Stop { at: 0.0, color: [10, 20, 30] }]), 0.0);
    assert_eq!(red.bgra(5), [30, 20, 10, 255]);
}

#[test]
fn indexed_planes_become_bgra() {
    let s = shipped_by_name("Gray scales").unwrap();
    let lut = ColorLut::new(&s, 0.0);
    let idx = [0u8, 127, 254];
    let mut out = [0u8; 12];
    lut.render_indexed(&idx, &mut out);
    assert_eq!(&out[0..4], &lut.bgra(0));
    assert_eq!(&out[4..8], &lut.bgra(127));
    assert_eq!(&out[8..12], &lut.bgra(254));
}
