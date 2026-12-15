use wavedude_core::pcg32::{stable_hash, Pcg32};

#[test]
fn matches_the_reference_implementation() {
    // pcg32_srandom(42, 54) from the PCG reference demo.
    let mut r = Pcg32::new(42, 54);
    let expect = [0xa15c02b7u32, 0x7b47f409, 0xba1d3330, 0x83d2f293, 0xbfa4784b, 0xcbed606e];
    for e in expect {
        assert_eq!(r.next_u32(), e);
    }
}

#[test]
fn same_seed_same_stream_is_deterministic_and_streams_differ() {
    let mut a = Pcg32::new(7, 1);
    let mut b = Pcg32::new(7, 1);
    let mut c = Pcg32::new(7, 2);
    let va: Vec<u32> = (0..16).map(|_| a.next_u32()).collect();
    let vb: Vec<u32> = (0..16).map(|_| b.next_u32()).collect();
    let vc: Vec<u32> = (0..16).map(|_| c.next_u32()).collect();
    assert_eq!(va, vb);
    assert_ne!(va, vc);
}

#[test]
fn range_is_inclusive_and_covers_both_ends() {
    let mut r = Pcg32::new(1, 1);
    let mut seen = [false; 5];
    for _ in 0..500 {
        let v = r.next_range(-2, 2);
        assert!((-2..=2).contains(&v));
        seen[(v + 2) as usize] = true;
    }
    assert!(seen.iter().all(|&s| s));
    assert_eq!(r.next_range(3, 3), 3);
}

#[test]
fn next_double_is_in_unit_interval_with_24_bit_resolution() {
    let mut r = Pcg32::new(99, 3);
    for _ in 0..1000 {
        let d = r.next_f64();
        assert!((0.0..1.0).contains(&d));
        assert_eq!(d * 16_777_216.0, (d * 16_777_216.0).trunc());
    }
}

#[test]
fn stable_hash_is_fnv1a_over_utf16() {
    assert_eq!(stable_hash(""), 2166136261);
    assert_eq!(stable_hash("a"), 0xE40C292C);
    assert_eq!(stable_hash("foobar"), 0xBF9CF968);
    assert_ne!(stable_hash("Source 1"), stable_hash("Source 2"));
}
