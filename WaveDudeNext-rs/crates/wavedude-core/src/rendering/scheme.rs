//! Colour schemes: gradients of colour stops, as in `.wdscheme` files.

use crate::model::{get_f, get_s};
use crate::xml::{self, Node};

#[derive(Clone, Debug, PartialEq)]
pub struct Stop {
    pub at: f64,
    pub color: [u8; 3],
}

#[derive(Clone, Debug, PartialEq)]
pub struct ColorScheme {
    pub name: String,
    pub kind: String,
    pub description: String,
    /// Kept sorted by position.
    pub stops: Vec<Stop>,
}

pub fn parse_hex(s: &str) -> Option<[u8; 3]> {
    let h = s.trim().trim_start_matches('#');
    if h.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(h, 16).ok()?;
    Some([(v >> 16) as u8, (v >> 8) as u8, v as u8])
}

pub fn to_hex(c: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

impl ColorScheme {
    pub fn new(name: &str, stops: Vec<Stop>) -> Self {
        let mut s = ColorScheme { name: name.to_string(), kind: String::new(), description: String::new(), stops };
        s.normalize();
        s
    }

    pub fn normalize(&mut self) {
        for s in &mut self.stops {
            s.at = if s.at.is_finite() { s.at.clamp(0.0, 1.0) } else { 0.0 };
        }
        self.stops.sort_by(|a, b| a.at.partial_cmp(&b.at).unwrap());
        if self.stops.is_empty() {
            self.stops = vec![Stop { at: 0.0, color: [0, 0, 0] }, Stop { at: 1.0, color: [255, 255, 255] }];
        }
    }

    /// Colour at `t` in [0,1], linear interpolation between stops (rounded half away from zero).
    pub fn evaluate(&self, t: f64) -> [u8; 3] {
        let st = &self.stops;
        let t = if t.is_nan() { 0.0 } else { t.clamp(0.0, 1.0) };
        if t <= st[0].at {
            return st[0].color;
        }
        let last = st.len() - 1;
        if t >= st[last].at {
            return st[last].color;
        }
        for w in st.windows(2) {
            let (a, b) = (&w[0], &w[1]);
            if t <= b.at {
                let span = b.at - a.at;
                let f = if span <= 0.0 { 1.0 } else { (t - a.at) / span };
                let mut o = [0u8; 3];
                for c in 0..3 {
                    let v = a.color[c] as f64 + (b.color[c] as f64 - a.color[c] as f64) * f;
                    o[c] = v.round().clamp(0.0, 255.0) as u8;
                }
                return o;
            }
        }
        st[last].color
    }

    pub fn to_xml(&self) -> Node {
        let mut n = Node::new("ColorScheme");
        n.set("Name", self.name.clone());
        if !self.kind.is_empty() {
            n.set("Kind", self.kind.clone());
        }
        if !self.description.is_empty() {
            n.set("Description", self.description.clone());
        }
        for s in &self.stops {
            let mut c = Node::new("Stop");
            c.set("At", crate::model::part::fmt_num(s.at));
            c.set("Color", to_hex(s.color));
            n.children.push(c);
        }
        n
    }

    pub fn from_xml(n: &Node) -> ColorScheme {
        let stops = n
            .children_named("Stop")
            .map(|c| Stop { at: get_f(c, "At", 0.0), color: c.attr("Color").and_then(parse_hex).unwrap_or([0, 0, 0]) })
            .collect();
        let mut s = ColorScheme::new(&get_s(n, "Name", "Scheme"), stops);
        s.kind = get_s(n, "Kind", "");
        s.description = get_s(n, "Description", "");
        s
    }

    pub fn from_str(text: &str) -> Result<ColorScheme, String> {
        let n = xml::parse(text)?;
        if n.name != "ColorScheme" {
            return Err(format!("expected a ColorScheme document, found <{}>", n.name));
        }
        Ok(ColorScheme::from_xml(&n))
    }
}

macro_rules! shipped {
    ($($file:literal),+ $(,)?) => { &[ $( include_str!(concat!("../../assets/color_schemes/", $file, ".wdscheme")) ),+ ] };
}

const SHIPPED: &[&str] = shipped!(
    "Blue to yellow", "Bright rainbow", "Copper", "Default field", "Default intensity", "Flare inverted",
    "Gray scales inverted", "Gray scales", "Green blue", "Green pink", "Greens", "Hot orange", "Ice and fire",
    "Inferno", "Magma", "Orange hot", "Orange symmetry", "Plasma", "Purple rain", "Rainbow", "Simply red",
    "Turkey brown", "Yellow purple"
);

/// The 23 schemes shipped with the program.
pub fn shipped_schemes() -> Vec<ColorScheme> {
    SHIPPED.iter().filter_map(|t| ColorScheme::from_str(t).ok()).collect()
}

pub fn shipped_by_name(name: &str) -> Option<ColorScheme> {
    shipped_schemes().into_iter().find(|s| s.name.eq_ignore_ascii_case(name))
}
