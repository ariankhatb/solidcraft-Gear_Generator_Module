//! The values a gear set publishes for the rest of a design (a casing's bore spacing, a
//! clearance round the tips): a fixed list of keys per type, so the names exist before the set is
//! worked out, each read from the plan's facts or its preview. A value a type also takes as an input
//! where 0 means "work it out" (ring teeth, a hypoid's offset, a worm's length) is published as
//! `actual_<key>`, the value used.

use crate::geom::{Region, V2};
use crate::plan::{Kind, Plan, Unit};

/// One published value: its key (`center_distance`, `tip_diameter1`…) and unit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Output {
    pub key: &'static str,
    pub unit: Unit,
    /// Where the value comes from.
    from: From,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum From {
    /// The plan's fact with this label.
    Fact(&'static str),
    /// The largest radius × 2 of the named preview gear's outline.
    Outside(&'static str),
}

const fn fact(key: &'static str, label: &'static str, unit: Unit) -> Output {
    Output { key, unit, from: From::Fact(label) }
}

const fn outside(key: &'static str, preview: &'static str) -> Output {
    Output { key, unit: Unit::Mm, from: From::Outside(preview) }
}

const SINGLE: &[Output] = &[
    fact("pitch_diameter", "pitch diameter", Unit::Mm),
    fact("tip_diameter", "tip diameter", Unit::Mm),
    fact("root_diameter", "root diameter", Unit::Mm),
    fact("base_diameter", "base diameter", Unit::Mm),
];

const INTERNAL: &[Output] = &[
    fact("pitch_diameter", "pitch diameter", Unit::Mm),
    fact("tip_diameter", "tip diameter (inner)", Unit::Mm),
    fact("root_diameter", "root diameter", Unit::Mm),
    fact("outside_diameter", "outside diameter", Unit::Mm),
    fact("base_diameter", "base diameter", Unit::Mm),
];

const RACK: &[Output] = &[
    fact("length", "length", Unit::Mm),
    fact("pitch", "pitch", Unit::Mm),
    fact("height", "height (tips to back)", Unit::Mm),
    fact("pitch_line_to_back", "pitch line to back", Unit::Mm),
];

const PAIR: &[Output] = &[
    fact("center_distance", "centre distance", Unit::Mm),
    fact("ratio", "ratio", Unit::None),
    fact("contact_ratio", "contact ratio", Unit::None),
    fact("profile_shift2", "gear 2 profile shift", Unit::None),
    fact("pitch_diameter1", "gear 1 pitch diameter", Unit::Mm),
    fact("tip_diameter1", "gear 1 tip diameter", Unit::Mm),
    fact("root_diameter1", "gear 1 root diameter", Unit::Mm),
    fact("pitch_diameter2", "gear 2 pitch diameter", Unit::Mm),
    fact("tip_diameter2", "gear 2 tip diameter", Unit::Mm),
    fact("root_diameter2", "gear 2 root diameter", Unit::Mm),
];

const PLANETARY: &[Output] = &[
    fact("center_distance", "planet centre radius", Unit::Mm),
    fact("ratio", "ratio (ring fixed, sun in, carrier out)", Unit::None),
    fact("actual_ring_teeth", "ring teeth", Unit::None),
    outside("sun_tip_diameter", "sun"),
    outside("planet_tip_diameter", "planet 1"),
    outside("ring_outside_diameter", "ring"),
];

const BEVEL: &[Output] = &[
    fact("ratio", "ratio", Unit::None),
    fact("pitch_diameter1", "gear 1 outer pitch diameter", Unit::Mm),
    fact("tip_diameter1", "gear 1 outer tip diameter", Unit::Mm),
    fact("cone_angle1", "gear 1 pitch cone angle", Unit::Deg),
    fact("pitch_diameter2", "gear 2 outer pitch diameter", Unit::Mm),
    fact("tip_diameter2", "gear 2 outer tip diameter", Unit::Mm),
    fact("cone_angle2", "gear 2 pitch cone angle", Unit::Deg),
    fact("cone_distance", "gear 1 cone distance", Unit::Mm),
];

const HYPOID: &[Output] = &[
    fact("ratio", "ratio", Unit::None),
    fact("actual_offset", "offset", Unit::Mm),
    fact("pinion_throat_diameter", "pinion throat diameter", Unit::Mm),
    fact("gear_throat_diameter", "gear throat diameter", Unit::Mm),
];

const CROSSED: &[Output] = &[
    fact("center_distance", "centre distance", Unit::Mm),
    fact("ratio", "ratio", Unit::None),
    fact("pitch_diameter1", "gear 1 pitch diameter", Unit::Mm),
    fact("tip_diameter1", "gear 1 tip diameter", Unit::Mm),
    fact("root_diameter1", "gear 1 root diameter", Unit::Mm),
    fact("pitch_diameter2", "gear 2 pitch diameter", Unit::Mm),
    fact("tip_diameter2", "gear 2 tip diameter", Unit::Mm),
    fact("root_diameter2", "gear 2 root diameter", Unit::Mm),
];

const WORM: &[Output] = &[
    fact("center_distance", "centre distance", Unit::Mm),
    fact("ratio", "ratio", Unit::None),
    fact("lead", "lead", Unit::Mm),
    fact("worm_pitch_diameter", "worm pitch diameter", Unit::Mm),
    fact("worm_tip_diameter", "worm tip diameter", Unit::Mm),
    fact("worm_root_diameter", "worm root diameter", Unit::Mm),
    fact("actual_worm_length", "worm length", Unit::Mm),
    fact("wheel_pitch_diameter", "wheel pitch diameter", Unit::Mm),
    fact("wheel_tip_diameter", "wheel tip diameter", Unit::Mm),
];

const CYCLOIDAL: &[Output] = &[
    fact("center_distance", "centre distance", Unit::Mm),
    fact("ratio", "ratio", Unit::None),
    fact("pitch_diameter1", "gear 1 pitch diameter", Unit::Mm),
    fact("tip_diameter1", "gear 1 tip diameter", Unit::Mm),
    fact("pitch_diameter2", "gear 2 pitch diameter", Unit::Mm),
    fact("tip_diameter2", "gear 2 tip diameter", Unit::Mm),
];

const DRIVE: &[Output] = &[
    fact("reduction", "reduction", Unit::None),
    fact("output_hole_diameter", "output hole diameter", Unit::Mm),
    fact("output_pin_circle", "output pin circle", Unit::Mm),
    fact("max_eccentricity", "largest eccentricity without cusps", Unit::Mm),
];

/// The values a set of this type publishes, in a fixed order.
pub fn outputs(kind: Kind) -> &'static [Output] {
    match kind {
        Kind::Spur | Kind::Helical | Kind::Herringbone => SINGLE,
        Kind::Internal => INTERNAL,
        Kind::Rack => RACK,
        Kind::Pair => PAIR,
        Kind::Planetary => PLANETARY,
        Kind::Bevel | Kind::SpiralBevel => BEVEL,
        Kind::Hypoid => HYPOID,
        Kind::CrossedHelical => CROSSED,
        Kind::Worm => WORM,
        Kind::Cycloidal => CYCLOIDAL,
        Kind::CycloidalDrive => DRIVE,
    }
}

/// Each output's value for a plan of a set of `kind` (`None`: this set has no such value, as a
/// single cycloidal gear has no centre distance).
pub fn values(kind: Kind, plan: &Plan) -> Vec<(Output, Option<f64>)> {
    outputs(kind)
        .iter()
        .map(|o| {
            let v = match o.from {
                From::Fact(label) => plan.facts.iter().find(|f| f.label == label).map(|f| f.value),
                From::Outside(name) => plan.preview.iter().find(|g| g.name == name).and_then(|g| outside_diameter(&g.region)),
            };
            (*o, v.filter(|v| v.is_finite()))
        })
        .collect()
}

/// Twice the largest distance of a region's outer outlines from its own centre (a preview gear's
/// outline is drawn about the origin and placed at its `center`).
fn outside_diameter(r: &Region) -> Option<f64> {
    r.outer.iter().flat_map(|o| o.polyline(1e-4)).map(|q| q.dist(V2::ZERO)).fold(None, |m: Option<f64>, d| Some(m.map_or(d, |m| m.max(d)))).map(|r| 2.0 * r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::{Spec, plan};

    #[test]
    fn every_type_publishes_its_values() {
        for kind in Kind::ALL {
            let s = Spec::defaults_for(kind);
            let p = plan(&s).unwrap_or_else(|e| panic!("{kind:?}: {e}"));
            let v = values(kind, &p);
            assert!(!v.is_empty());
            // Some values belong to options left out by default (a cycloidal drive's output
            // holes); the first is always there.
            assert!(v[0].1.is_some(), "{kind:?} {}", v[0].0.key);
            let mut keys: Vec<_> = v.iter().map(|(o, _)| o.key).collect();
            keys.sort_unstable();
            keys.dedup();
            assert_eq!(keys.len(), v.len(), "{kind:?}: keys repeat");
        }
    }

    #[test]
    fn a_pair_publishes_its_centre_distance() {
        let s = Spec { module: 2.0, teeth: 20, teeth2: 30, ..Spec::defaults_for(Kind::Pair) };
        let p = plan(&s).unwrap();
        let cd = values(Kind::Pair, &p).into_iter().find(|(o, _)| o.key == "center_distance").and_then(|(_, v)| v);
        assert!((cd.unwrap() - 50.0).abs() < 1e-9);
    }

    #[test]
    fn a_planetary_ring_is_wider_than_its_planets_reach() {
        let s = Spec::defaults_for(Kind::Planetary);
        let p = plan(&s).unwrap();
        let get = |k: &str| values(Kind::Planetary, &p).into_iter().find(|(o, _)| o.key == k).and_then(|(_, v)| v).unwrap();
        assert!(get("ring_outside_diameter") > 2.0 * get("center_distance") + get("planet_tip_diameter"));
        // A sun of 18 teeth, module 2: tip diameter 40 (no shift).
        assert!((get("sun_tip_diameter") - 40.0).abs() < 0.05, "{}", get("sun_tip_diameter"));
    }
}
