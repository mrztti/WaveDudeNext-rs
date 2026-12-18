use super::*;

/// Cells a guided wave covers per step in the standard single-mode guide (core 5, index 2.0 in 1.45), measured with
/// `Amplifier` sections of known gain; it turns the gain in dB into the retention surplus per step.
const GUIDED_SPEED: f64 = 0.524;
/// Share of the length that each end spends fading the gain in and out, so that the section does not reflect.
const RAMP: f64 = 0.2;
/// Largest retention surplus per step and largest gain of one section in dB. The lattice has waves that do not move
/// (the checkerboard at the edge of the band); inside a section they grow by half the surplus a step whatever the guide
/// does, from the faint high-wavenumber noise every source leaves. At 0.00075 a gain of 5 dB over 1000 cells (measured) is
/// clean for 25000 steps and rings up after about 30000; more per cell rings up sooner, so long sections give gain.
const MAX_PEAK: f64 = 0.00075;
const MAX_DB: f64 = 8.0;

/// A gain section: damping with the opposite sign, so a wave inside grows. The gain is the field amplitude gain in dB
/// of a wave passing along the whole length in the standard guide. It needs no pump of its own, and amplifies waves in
/// both directions and whatever else lies inside, so it belongs around a guide and away from absorbers. One section
/// gives at most 8 dB, about 0.5 dB per 100 cells of its length (its peak is limited, see `MAX_PEAK`): 5 dB takes 1000
/// cells. A run much longer than 25000 steps lets such a section ring up.
pub struct Amplifier;

/// The gain profile along the length: 0 at the ends, 1 in the middle, smooth.
fn profile(u: f64, length: f64) -> f64 {
    let ramp = (RAMP * length).max(1.0);
    let t = ((length / 2.0 - u.abs()) / ramp).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl PartDef for Amplifier {
    fn element(&self) -> &'static str {
        "Amplifier"
    }
    fn params(&self) -> Vec<ParamDef> {
        vec![
            f("Length", 1000.0, 10.0, DIM),
            f("Width", 12.0, 1.0, DIM),
            cat(f("Gain", 4.0, 0.0, MAX_DB), "Material"),
        ]
    }
    fn keeps_index(&self) -> bool {
        true
    }
    fn amplifies(&self, _p: &Part) -> bool {
        true
    }
    fn extent(&self, p: &Part, _g: &Geometry) -> f64 {
        p.num("Length").hypot(p.num("Width")) / 2.0 + 1.0
    }
    fn body(&self, s: &Prepared, u: f64, v: f64) -> Option<Body> {
        let p = &s.part;
        let (l, w) = (p.num("Length"), p.num("Width"));
        let (dl, dw) = (l / 2.0 - u.abs(), w / 2.0 - v.abs());
        if dl < 0.0 || dw < 0.0 {
            return None;
        }
        // the retention surplus that gives the wanted field gain: the amplitude grows by half of it a step
        let integral = l * (1.0 - RAMP);
        let peak = (2.0 * GUIDED_SPEED * p.num("Gain") / 8.685889638 / integral).min(MAX_PEAK);
        let side = (dw / 4.0).clamp(0.0, 1.0);
        let mut b = Body::plain(1.0, dl.min(dw), 0.0);
        b.gain = peak * profile(u, l) * side;
        Some(b)
    }
    fn outline(&self, p: &Part, _ctx: &WaveContext) -> Vec<Polyline> {
        let (l, w) = (p.num("Length"), p.num("Width"));
        // a rectangle with an arrow, to tell it from an absorber's diagonals
        vec![centred_rect(l, w), open(vec![(-l / 4.0, 0.0), (l / 4.0, 0.0)]), open(vec![(l / 4.0 - 6.0, -4.0), (l / 4.0, 0.0), (l / 4.0 - 6.0, 4.0)])]
    }
}
