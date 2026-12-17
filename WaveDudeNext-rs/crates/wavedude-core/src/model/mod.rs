//! The project model: scene, simulation, display, sources, optical parts, probes.

pub mod group;
pub mod part;
pub mod probe;
pub mod project;
pub mod settings;
pub mod source;

pub use group::*;
pub use part::*;
pub use probe::*;
pub use project::*;
pub use settings::*;
pub use source::*;

use crate::xml::Node;

/// Declares an enum with XML names.
#[macro_export]
macro_rules! named_enum {
    ($(#[$m:meta])* $name:ident { $($var:ident),+ $(,)? }) => {
        $(#[$m])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $name { $($var),+ }
        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$var),+];
            pub fn name(self) -> &'static str { match self { $($name::$var => stringify!($var)),+ } }
            pub fn parse(s: &str) -> Option<$name> {
                $( if s.eq_ignore_ascii_case(stringify!($var)) { return Some($name::$var); } )+
                None
            }
        }
    };
}

pub(crate) fn get_f(n: &Node, key: &str, def: f64) -> f64 {
    n.attr(key).and_then(|s| s.trim().parse::<f64>().ok()).filter(|v| v.is_finite()).unwrap_or(def)
}
pub(crate) fn get_i(n: &Node, key: &str, def: i32) -> i32 {
    n.attr(key)
        .and_then(|s| s.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite())
        .map(|v| v.round() as i32)
        .unwrap_or(def)
}
pub(crate) fn get_b(n: &Node, key: &str, def: bool) -> bool {
    n.attr(key).map(part::parse_bool).unwrap_or(def)
}
pub(crate) fn get_s(n: &Node, key: &str, def: &str) -> String {
    n.attr(key).unwrap_or(def).to_string()
}
pub(crate) fn put_f(n: &mut Node, key: &str, v: f64, def: f64) {
    if (v - def).abs() > 1e-12 {
        n.set(key, part::fmt_num(v));
    }
}
pub(crate) fn put_i(n: &mut Node, key: &str, v: i32, def: i32) {
    if v != def {
        n.set(key, v.to_string());
    }
}
pub(crate) fn put_b(n: &mut Node, key: &str, v: bool, def: bool) {
    if v != def {
        n.set(key, v.to_string());
    }
}
pub mod attach;
pub use attach::*;
