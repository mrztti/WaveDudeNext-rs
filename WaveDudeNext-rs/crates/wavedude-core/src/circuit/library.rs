//! The blocks that come with the program. All use the single-mode guide of [`Component::guide`] in a background of
//! index 1.45, and the frequency levels below belong to the default source frequency scale.

use super::Component;
use super::Placement;
use crate::model::{FiberNode, PartKind};

/// The block turned over left to right about the vertical line x = `width / 2`, so that what faced left faces right. Blocks are
/// drawn with their inputs on the left and their outputs on the right.
fn mirrored(mut c: Component, width: f64) -> Component {
    let at = Placement { pos: (width, 0.0), angle: 180.0, flip: true };
    c.parts = c.parts.iter().map(|p| at.part(p)).collect();
    c.sources = c.sources.iter().map(|s| at.source(s)).collect();
    c.probes = c.probes.iter().map(|p| at.probe(p)).collect();
    c.anchor = ((width - c.anchor.0 as f64).round() as i32, c.anchor.1);
    c
}

/// A laser feeding a guide; the backward wave ends in an absorber.
fn laser_input() -> Component {
    let mut c = Component::named("Laser input", "A laser in a single-mode guide. Port: out.");
    c.guide("Feed", &[(0.0, 17.0, 0.0), (170.0, 17.0, 0.0)]);
    c.part(PartKind::Absorber, "Back", 42, 17).set_num("Width", 34.0);
    c.parts.last_mut().unwrap().angle = 180.0;
    c.laser("Laser", 145, 17, 0.0, 104.65);
    c.anchor = (170, 17);
    c.expose("out", "Feed.b", false);
    c
}

/// A guide ending in an absorber.
fn output() -> Component {
    let mut c = Component::named("Output", "A guide end that swallows the light. Port: in.");
    c.guide("End", &[(0.0, 17.0, 0.0), (60.0, 17.0, 0.0)]);
    c.anchor = (0, 17);
    c.expose("in", "End.a", false);
    c.expose("end", "End.b", true);
    c
}

/// One arm of a directional coupler as the examples draw it: a straight lead of `lead` cells, an S-bend of 100 to the
/// coupling height `mid`, 25 cells of coupling, an S-bend back and a straight tail of `tail` cells.
fn coupler_arm(x0: f64, y: f64, mid: f64, lead: f64, tail: f64) -> Vec<FiberNode> {
    let node = |x: f64, y: f64, i: f64, o: f64| FiberNode { x, y, in_x: -i, in_y: 0.0, out_x: o, out_y: 0.0 };
    let x1 = x0 + lead;
    vec![
        node(x0, y, 0.0, 0.0),
        node(x1, y, 0.0, 50.0),
        node(x1 + 100.0, mid, 50.0, 25.0 / 3.0),
        node(x1 + 125.0, mid, 25.0 / 3.0, 50.0),
        node(x1 + 225.0, y, 50.0, 0.0),
        node(x1 + 225.0 + tail, y, 0.0, 0.0),
    ]
}

/// Two coupled guides that hand the light of either input to the lower output (example 34).
fn or_coupler() -> Component {
    let mut c = Component::named("OR coupler", "Coupled guides: q is lit when a or b is. Feed b a quarter wave late (phase -90°), at level 104.65. Ports: a, b, q, spare.");
    c.guide("Arm A", &[(0.0, 0.0, 0.0), (1.0, 0.0, 0.0)]).nodes = coupler_arm(0.0, 0.0, 46.0, 150.0, 100.0);
    c.guide("Arm B", &[(0.0, 100.0, 0.0), (1.0, 100.0, 0.0)]).nodes = coupler_arm(0.0, 100.0, 54.0, 150.0, 100.0);
    c.anchor = (237, 50);
    c.expose("a", "Arm A.a", false);
    c.expose("b", "Arm B.a", false);
    c.expose("q", "Arm B.b", false);
    c.expose("spare", "Arm A.b", true);
    c
}

/// A Kerr ring gate laid out as example 35, turned over so that the inputs are on the left: the clock passes the ring
/// on the lower bus against the inputs and the light that is not shifted off resonance leaves on the upper bus, on the
/// right. The clock comes in from the left too, round under the inputs.
fn kerr_gate(name: &str, description: &str) -> Component {
    let mut c = Component::named(name, description);
    let ring = c.part(PartKind::KerrRing, "Ring", 400, 180);
    ring.set_num("CoreWidth", 5.0);
    ring.set_num("CladdingThickness", 0.0);
    ring.set_num("Gap", 2.0);
    ring.set_num("BusLength", 400.0);
    ring.set_num("Nonlinearity", 0.06);
    ring.set_num("ResponseTime", 100.0);
    c.guide("Output guide", &[(80.0, 113.0, 0.0), (201.0, 113.0, 0.0)]);
    c.part(PartKind::Absorber, "Ring end", 558, 113).set_num("Width", 34.0);
    c.guide("Combiner B", &[(0.0, 0.0, 0.0), (1.0, 0.0, 0.0)]).nodes = coupler_arm(599.0, 247.0, 293.0, 101.0, 150.0);
    c.guide("Combiner A", &[(0.0, 0.0, 0.0), (1.0, 0.0, 0.0)]).nodes = coupler_arm(599.0, 347.0, 301.0, 101.0, 150.0);
    c.part(PartKind::Absorber, "Stub", 641, 347).set_num("Width", 34.0);
    c.parts.last_mut().unwrap().angle = 180.0;
    c.anchor = (400, 180);
    let mut c = mirrored(c, 1155.0);
    // the clock enters at the left, passes under everything and turns up and back into the lower bus from the right
    let feed = c.guide("Clock feed", &[(0.0, 430.0, 0.0), (1100.0, 430.0, 100.0)]);
    let node = |x: f64, y: f64, i: (f64, f64), o: (f64, f64)| FiberNode { x, y, in_x: i.0, in_y: i.1, out_x: o.0, out_y: o.1 };
    feed.nodes.push(node(1220.0, 338.0, (0.0, 55.0), (0.0, -55.0)));
    feed.nodes.push(node(1075.0, 247.0, (55.0, 0.0), (-55.0, 0.0)));
    feed.nodes.push(node(954.0, 247.0, (0.0, 0.0), (0.0, 0.0)));
    c.ports.clear();
    c.expose("clk", "Clock feed.a", false);
    c.expose("q", "Output guide.a", false);
    c.expose("a", "Combiner A.b", false);
    c.expose("b", "Combiner B.b", false);
    c
}

/// The NAND gate of example 35.
fn nand() -> Component {
    kerr_gate(
        "Kerr NAND",
        "A Kerr ring passes the clock light to q unless both inputs shift it off resonance. clk at level 106, laser power 1; a and b at 105.85 with b at phase -90°, laser power 3. Inputs a, b and clk on the left, q on the right. Read q after the light has had 10000 steps to arrive.",
    )
}

/// Levels of the latch. Its bistable window is narrow (pump power 0.5 to 0.53), so they are not free choices.
pub const LATCH_FREQUENCY: f64 = 105.51;
const LATCH_PUMP_POWER: f64 = 0.52;

/// An optical memory bit: a strongly nonlinear Kerr ring held just below resonance by its own pump.
fn ring_latch() -> Component {
    let mut c = Component::named(
        "Ring latch",
        "A bistable Kerr ring: light on set switches q on, and it stays on until the pump pauses (reset: give Pump a \
         schedule with a gap of 4000 steps). Feed set at level 105.51, laser power 3 to 6, for 3000 steps. \
         Ports: q, thru (the other bus, state not measured there), set.",
    );
    let ring = c.part(PartKind::KerrRing, "Ring", 320, 80);
    ring.set_num("CoreWidth", 5.0);
    ring.set_num("CladdingThickness", 0.0);
    ring.set_num("Gap", 2.0);
    ring.set_num("BusLength", 400.0);
    ring.set_num("Nonlinearity", 6.0);
    ring.set_num("ResponseTime", 0.0);
    c.guide("Feed", &[(0.0, 147.0, 0.0), (121.0, 147.0, 0.0)]);
    c.guide("Out", &[(0.0, 13.0, 0.0), (121.0, 13.0, 0.0)]);
    c.guide("Set in", &[(519.0, 13.0, 0.0), (640.0, 13.0, 0.0)]);
    c.guide("Thru", &[(519.0, 147.0, 0.0), (640.0, 147.0, 0.0)]);
    c.part(PartKind::Absorber, "Back", 42, 147).set_num("Width", 34.0);
    c.parts.last_mut().unwrap().angle = 180.0;
    c.laser("Pump", 145, 147, 0.0, LATCH_FREQUENCY).laser.as_mut().expect("a laser").power = LATCH_PUMP_POWER;
    c.anchor = (320, 80);
    c.expose("q", "Out.a", true);
    c.expose("thru", "Thru.b", true);
    c.expose("set", "Set in.b", true);
    mirrored(c, 640.0)
}

/// One bit plus one bit: sum by interference (XOR), carry by a Kerr ring threshold (AND).
///
/// The geometry is calibrated at [`ADDER_FREQUENCY`]: the two sum arms arrive half a wave apart, the two carry arms in
/// step. Moving a node or changing an arm's index by a cell's worth undoes that.
fn half_adder() -> Component {
    let mut c = Component::named(
        "Half adder",
        "Adds two bits of light: sum = a XOR b, carry = a AND b. Feed a and b at level 105.51 with laser power 4, b at \
         phase 12.6°, through wires of equal length. Ports: a and b come in at the left, sum and carry leave at the right.",
    );
    let h = 90.0;
    c.guide("Feed A", &[(180.0, 120.0, 0.0), (260.0, 120.0, 0.0)]);
    c.guide("Feed B", &[(180.0, 280.0, 0.0), (260.0, 280.0, 0.0)]);
    // each input splits in two; the middle two arms cross
    c.guide("A sum", &[(260.0, 120.0, h), (480.0, 40.0, h), (700.0, 90.0, h)]);
    c.guide("B sum", &[(260.0, 280.0, h), (700.0, 90.0, 190.0)]);
    c.guide("A carry", &[(260.0, 120.0, h), (700.0, 310.0, 190.0)]);
    c.guide("B carry", &[(260.0, 280.0, h), (480.0, 355.5, h), (700.0, 310.0, h)]);
    c.guide("Sum out", &[(700.0, 90.0, 0.0), (1700.0, 90.0, 0.0)]);
    // the carry goes under the ring and in at its right end, so that the ring hands it on to the right as well
    let carry_in = c.guide("Carry in", &[(700.0, 310.0, 0.0), (900.0, 310.0, 100.0), (1100.0, 420.0, 150.0)]);
    carry_in.nodes.push(crate::model::FiberNode { x: 1600.0, y: 365.0, in_x: 0.0, in_y: 55.0, out_x: 0.0, out_y: -55.0 });
    carry_in.nodes.push(crate::model::FiberNode { x: 1500.0, y: 310.0, in_x: 55.0, in_y: 0.0, out_x: -55.0, out_y: 0.0 });
    c.guide("Carry out", &[(1500.0, 176.0, 0.0), (1700.0, 176.0, 0.0)]);
    c.guide("Spare end", &[(1040.0, 310.0, 0.0), (1101.0, 310.0, 0.0)]);
    let back = c.part(PartKind::Absorber, "Spare back", 1082, 310);
    back.set_num("Width", 34.0);
    back.angle = 180.0;
    let ring = c.part(PartKind::KerrRing, "Ring", 1300, 243);
    ring.set_num("CoreWidth", 5.0);
    ring.set_num("CladdingThickness", 0.0);
    ring.set_num("Gap", 2.0);
    ring.set_num("BusLength", 400.0);
    ring.set_num("Nonlinearity", 0.5);
    ring.set_num("ResponseTime", 0.0);
    // the light the XOR rejects radiates from where the sum arms join; this keeps it from the carry side
    let wall = c.part(PartKind::Absorber, "Wall", 1220, 133);
    wall.set_num("Length", 1000.0);
    wall.set_num("Width", 56.0);
    c.anchor = (700, 200);
    c.expose("a", "Feed A.a", true);
    c.expose("b", "Feed B.a", true);
    c.expose("sum", "Sum out.b", true);
    c.expose("carry", "Carry out.b", true);
    c
}

/// Every built-in block.
pub fn builtin_blocks() -> Vec<Component> {
    vec![laser_input(), output(), or_coupler(), nand(), nor(), ring_latch(), half_adder(), full_adder()]
}

pub fn builtin_names() -> Vec<String> {
    builtin_blocks().into_iter().map(|c| c.name).collect()
}

/// A NOR gate: the NAND ring driven so hard that one input alone shifts it off resonance.
fn nor() -> Component {
    kerr_gate(
        "Kerr NOR",
        "A Kerr ring passes the clock light to q unless an input shifts it off resonance: q is lit only while a and b are both off. \
         clk at level 106, laser power 1; a and b at 105.85 with b at phase -90°, laser power 6 (one input alone must be enough; a \
         NAND needs 3). Inputs a, b and clk on the left, q on the right.",
    )
}

/// Gains of the amplifiers of the full adder, in dB: on the first stage's sum, on the carry out and on the sum out. They
/// bring the light back to the level the half adders take in (each loses about half of its amplitude).
pub const FULL_ADDER_GAINS: (f64, f64, f64) = (7.0, 5.2, 5.2);

/// One bit plus one bit plus a carry: two half adders, an OR of their carries and an amplifier after every stage that
/// lost light. Inputs a, b and cin come in at the left, sum and cout leave at the right.
///
/// Both half adders are turned upside down so that the lines run without crossings: the first stage's carry goes over
/// the second stage, its sum drops into the second stage's upper input, the carry-in comes in under everything, and
/// the two carries end up next to each other for the OR coupler. The amplifiers are long (a section gives about 0.5 dB
/// per 100 cells, see [`crate::parts`]'s `Amplifier`), so the block is wide.
fn full_adder() -> Component {
    let (g_s1, g_cout, g_sum) = FULL_ADDER_GAINS;
    let mut c = Component::named(
        "Full adder",
        "Adds three bits of light: sum = a XOR b XOR cin, cout = majority(a, b, cin). All three inputs at level 105.51 \
         with laser power 4; b and cin at phase 12.6°, a at 0 (cin meets the first stage's sum in the second half adder, \
         and the 12.6° puts the two in step there). An amplifier after each stage restores the level the next stage \
         takes in; no pump is needed, but the amplifiers ring up in runs much longer than 25000 steps. Limit: the row a = 0, b = 1, cin = 1 gives a lit sum (the first stage's sum has the sign of the input that lit it); the other seven rows are right. Inputs a, b, cin \
         on the left, sum and cout on the right.",
    );
    // a guide from x0 to x1 with an amplifier of `len` cells whose centre is at `mid`
    let amp = |c: &mut Component, name: &str, x0: f64, x1: f64, y: f64, mid: f64, len: f64, db: f64| {
        c.guide(name, &[(x0, y, 0.0), (x1, y, 0.0)]);
        let part = c.part(PartKind::Amplifier, &format!("{name} gain"), mid as i32, y as i32);
        part.set_num("Length", len);
        part.set_num("Gain", db);
    };
    let x2 = 3950.0; // the second half adder's anchor; its inputs are 520 to the left of it, its outputs 1000 to the right
    let ha2_in = x2 - 520.0;
    let ha2_out = x2 + 1000.0;
    let or_a = ha2_out + 630.0;
    c.instance("HA1", "Half adder", 700, 300).flip = true;
    c.instance("HA2", "Half adder", x2 as i32, 600).flip = true;
    c.instance("OR", "OR coupler", (or_a + 237.0) as i32, 300);
    // first stage: sum through its amplifier into the second stage's upper input
    amp(&mut c, "S1 amp", 1740.0, ha2_in - 210.0, 410.0, (1740.0 + ha2_in - 210.0) / 2.0, 1400.0, g_s1);
    c.wire("HA1.sum", "S1 amp.a");
    c.wire("S1 amp.b", "HA2.b");
    // the carry-in runs under the first stage and straight into the second stage's lower input
    c.guide("Cin feed", &[(180.0, 680.0, 0.0), (ha2_in - 60.0, 680.0, 0.0)]);
    c.wire("Cin feed.b", "HA2.a");
    // the first carry climbs over the second stage; the second carry climbs to meet it at the OR coupler
    c.guide("C1 route", &[(1760.0, 324.0, 80.0), (1960.0, 250.0, 80.0), (or_a - 10.0, 250.0, 0.0)]);
    c.wire("HA1.carry", "C1 route.a");
    c.wire("C1 route.b", "OR.a");
    c.guide("C2 route", &[(ha2_out + 20.0, 624.0, 200.0), (or_a - 50.0, 350.0, 200.0)]);
    c.wire("HA2.carry", "C2 route.a");
    c.wire("C2 route.b", "OR.b");
    // outputs, both ending at the same x
    let end = or_a + 475.0 + 70.0 + 1100.0;
    amp(&mut c, "Cout amp", or_a + 475.0 + 70.0, end, 350.0, end - 40.0 - 525.0, 1050.0, g_cout);
    c.wire("OR.q", "Cout amp.a");
    amp(&mut c, "Sum amp", ha2_out + 70.0, end, 710.0, end - 40.0 - 525.0, 1050.0, g_sum);
    c.wire("HA2.sum", "Sum amp.a");
    c.anchor = (180, 300);
    c.expose("a", "HA1.a", false);
    c.expose("b", "HA1.b", false);
    c.expose("cin", "Cin feed.a", false);
    c.expose("sum", "Sum amp.b", false);
    c.expose("cout", "Cout amp.b", false);
    c
}
