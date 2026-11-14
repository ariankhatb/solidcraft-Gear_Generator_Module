//! The Gear feature's values: its expressions read into a [`solidcraft_gear::Spec`], and the
//! derived values it publishes as parameters (`<publish>_center_distance`…), which any
//! expression can use and which follow the gear's own values on every evaluation.
//!
//! A published value is a parameter whose definition the feature supplies:
//! [`Document::param_values`] works the gear set out from its inputs' values, writes each
//! published value in as a number, and evaluates again until nothing changes (a gear's values may
//! come from an earlier gear's published ones). A gear whose values depend on its own published
//! ones is a circular reference.

use std::collections::{BTreeMap, BTreeSet};

use solidcraft_gear::Kind as GearKind;
use solidcraft_gear::hub::{Bore, BoreKind};
use solidcraft_gear::involute::BasicRack;
use solidcraft_gear::outputs::{self, Output};
use solidcraft_gear::{Spec, Unit};

use crate::expr::{self, Kind, ParamDef, Value};
use crate::{DocError, Document, Feature, FeatureKind, Result};

/// The most teeth, planets, holes… a count may be.
const MAX_COUNT: f64 = 100_000.0;

/// A published value of a Gear feature: its parameter name, the key it comes from and its kind.
#[derive(Clone, Debug, PartialEq)]
pub struct Published {
    pub name: String,
    pub key: &'static str,
    pub kind: Kind,
    output: Output,
}

fn kind_of(u: Unit) -> Kind {
    match u {
        Unit::Mm => Kind::Length,
        Unit::Deg => Kind::Angle,
        Unit::None => Kind::Unitless,
    }
}

fn unit_text(k: Kind) -> &'static str {
    match k {
        Kind::Length => "mm",
        Kind::Angle => "deg",
        Kind::Unitless => "",
    }
}

/// The set type a Gear feature names.
pub fn set_kind(set: &str) -> Result<GearKind> {
    GearKind::parse(set.trim()).ok_or_else(|| DocError::Invalid(format!("unknown gear set type `{set}`")))
}

/// What a Gear feature publishes (nothing for another kind of feature or without a `publish`
/// name), in a fixed order.
pub fn published(kind: &FeatureKind) -> Vec<Published> {
    let FeatureKind::Gear { set, publish, .. } = kind else { return Vec::new() };
    let publish = publish.trim();
    let Ok(k) = set_kind(set) else { return Vec::new() };
    if publish.is_empty() {
        return Vec::new();
    }
    outputs::outputs(k).iter().map(|o| Published { name: format!("{publish}_{}", o.key), key: o.key, kind: kind_of(o.unit), output: *o }).collect()
}

/// A count read from an expression: a whole number in range.
fn count(v: f64, what: &str) -> Result<u32> {
    let r = v.round();
    if !v.is_finite() || (v - r).abs() > 1e-6 || r < 0.0 || r > MAX_COUNT {
        return Err(DocError::Invalid(format!("{what} must be a whole number from 0 to {MAX_COUNT}, not {v}")));
    }
    Ok(r as u32)
}

/// The gear set a Gear feature describes, its expressions read with `eval` (lengths in mm, angles
/// in radians).
pub fn spec(kind: &FeatureKind, eval: &dyn Fn(&str, Kind) -> Result<f64>) -> Result<Spec> {
    let FeatureKind::Gear {
        set,
        module,
        teeth,
        face_width,
        pressure_angle,
        profile_shift,
        backlash,
        teeth2,
        ring_teeth,
        planets,
        helix_angle,
        profile_shift2,
        center_distance,
        shaft_angle,
        spiral_angle,
        offset,
        face_start,
        starts,
        worm_diameter,
        worm_length,
        rim,
        rack_teeth,
        rack_height,
        pins,
        pin_circle,
        pin_diameter,
        eccentricity,
        addendum,
        dedendum,
        root_radius,
        hub_diameter,
        hub_length,
        holes,
        hole_diameter,
        bore,
        bore_key_width,
        bore_key_depth,
        bore_flat,
        bore2,
        bore2_key_width,
        bore2_key_depth,
        bore2_flat,
        rack,
        bore_type,
        bore2_type,
        only,
        origin,
        prefix,
        ..
    } = kind
    else {
        return Err(DocError::Invalid("not a gear".into()));
    };
    let mut s = Spec::defaults_for(set_kind(set)?);
    let len = |e: &crate::Expr| eval(e, Kind::Length);
    let deg = |e: &crate::Expr| eval(e, Kind::Angle).map(f64::to_degrees);
    let num = |e: &crate::Expr| eval(e, Kind::Unitless);
    let whole = |e: &crate::Expr, what: &str| num(e).and_then(|v| count(v, what));
    s.module = len(module)?;
    s.teeth = whole(teeth, "teeth")?;
    s.face_width = len(face_width)?;
    s.pressure_angle = deg(pressure_angle)?;
    s.shift = num(profile_shift)?;
    s.backlash = len(backlash)?;
    if let Some(r) = rack {
        s.rack = BasicRack::standard(r.trim()).ok_or_else(|| DocError::Invalid(format!("unknown basic rack `{r}`")))?;
    }
    macro_rules! opt {
        ($e:expr, $field:expr, $read:expr) => {
            if let Some(e) = $e {
                $field = $read(e)?;
            }
        };
    }
    opt!(teeth2, s.teeth2, |e| whole(e, "mating teeth"));
    opt!(ring_teeth, s.teeth3, |e| whole(e, "ring teeth"));
    opt!(planets, s.planets, |e| whole(e, "planets"));
    opt!(helix_angle, s.helix, deg);
    opt!(profile_shift2, s.shift2, num);
    opt!(center_distance, s.center_distance, len);
    opt!(shaft_angle, s.shaft_angle, deg);
    opt!(spiral_angle, s.spiral_angle, deg);
    opt!(offset, s.offset, len);
    opt!(face_start, s.face_start, len);
    opt!(starts, s.starts, |e| whole(e, "worm starts"));
    opt!(worm_diameter, s.worm_diameter, len);
    opt!(worm_length, s.worm_length, len);
    opt!(rim, s.rim, len);
    opt!(rack_teeth, s.rack_teeth, |e| whole(e, "rack teeth"));
    opt!(rack_height, s.rack_height, len);
    opt!(pins, s.pins, |e| whole(e, "pins"));
    opt!(pin_circle, s.pin_circle, len);
    opt!(pin_diameter, s.pin_diameter, len);
    opt!(eccentricity, s.eccentricity, len);
    opt!(addendum, s.rack.addendum, num);
    opt!(dedendum, s.rack.dedendum, num);
    opt!(root_radius, s.rack.root_radius, num);
    opt!(hub_diameter, s.hub_diameter, len);
    opt!(hub_length, s.hub_length, len);
    opt!(holes, s.holes, |e| whole(e, "holes"));
    opt!(hole_diameter, s.hole_diameter, len);
    let bore_of = |t: &Option<String>, d: &Option<crate::Expr>, w: &Option<crate::Expr>, k: &Option<crate::Expr>, f: &Option<crate::Expr>| -> Result<Bore> {
        let Some(d) = d else { return Ok(Bore::default()) };
        let kind = match t {
            Some(t) => BoreKind::parse(t.trim()).ok_or_else(|| DocError::Invalid(format!("unknown bore type `{t}`")))?,
            None => BoreKind::Round,
        };
        let or0 = |e: &Option<crate::Expr>| e.as_ref().map(len).transpose().map(|v| v.unwrap_or(0.0));
        Ok(Bore { kind, diameter: len(d)?, key_width: or0(w)?, key_depth: or0(k)?, flat: or0(f)? })
    };
    s.bore = bore_of(bore_type, bore, bore_key_width, bore_key_depth, bore_flat)?;
    s.bore2 = bore_of(bore2_type, bore2, bore2_key_width, bore2_key_depth, bore2_flat)?;
    if *only > 3 {
        return Err(DocError::Invalid("`only` must be 0, 1, 2 or 3".into()));
    }
    s.only = *only;
    let [x, y, z] = origin;
    s.origin = [len(x)?, len(y)?, len(z)?];
    s.name = prefix.trim().to_string();
    check(&s)?;
    Ok(s)
}

/// The limits `gear.create` applies, so a value a parameter change brings in is refused with a
/// reason rather than building something huge.
fn check(s: &Spec) -> Result<()> {
    let lengths = [
        s.module,
        s.face_width,
        s.backlash,
        s.center_distance,
        s.offset,
        s.face_start,
        s.worm_diameter,
        s.worm_length,
        s.rim,
        s.rack_height,
        s.pin_circle,
        s.pin_diameter,
        s.eccentricity,
        s.hub_diameter,
        s.hub_length,
        s.hole_diameter,
        s.bore.diameter,
        s.bore2.diameter,
    ];
    let others = [s.pressure_angle, s.helix, s.shift, s.shift2, s.shaft_angle, s.spiral_angle, s.rack.addendum, s.rack.dedendum, s.rack.root_radius];
    if lengths.iter().chain(&others).chain(&s.origin).any(|v| !v.is_finite()) {
        return Err(DocError::Invalid("every gear value must be finite".into()));
    }
    if [s.backlash, s.center_distance, s.offset, s.worm_diameter, s.worm_length, s.rim, s.rack_height, s.hub_diameter, s.hub_length, s.hole_diameter, s.bore.diameter, s.bore2.diameter]
        .iter()
        .any(|v| *v < 0.0)
    {
        return Err(DocError::Invalid("gear lengths must not be negative".into()));
    }
    if s.module < 0.01 {
        return Err(DocError::Invalid("the module must be at least 0.01 mm".into()));
    }
    let size = s.module * f64::from(s.teeth.max(s.teeth2).max(s.teeth3).max(1));
    if size > 1e5 || s.face_width > 1e5 || s.module > 1e4 || s.origin.iter().any(|c| c.abs() > 1e9) {
        return Err(DocError::Invalid("the gear would be too large".into()));
    }
    if s.name.len() > 120 {
        return Err(DocError::Invalid("the body name prefix is too long".into()));
    }
    Ok(())
}

/// The plan of a spec, remembered for the last few specs on this thread: the parameters are
/// evaluated many times per command, and each evaluation works out every gear's published values.
pub fn plan(s: &Spec) -> Result<solidcraft_gear::Plan> {
    type Planned = (Spec, std::result::Result<solidcraft_gear::Plan, String>);
    thread_local! {
        static LAST: std::cell::RefCell<Vec<Planned>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    let hit = LAST.with(|last| last.borrow().iter().find(|(k, _)| k == s).map(|(_, p)| p.clone()));
    let planned = match hit {
        Some(p) => p,
        None => {
            let p = solidcraft_gear::plan(s);
            LAST.with(|last| {
                let mut last = last.borrow_mut();
                if last.len() >= 8 {
                    let _ = last.remove(0);
                }
                last.push((s.clone(), p.clone()));
            });
            p
        }
    };
    planned.map_err(DocError::Invalid)
}

/// Each published value of a gear (by name), or why there is none.
fn published_values(kind: &FeatureKind, eval: &dyn Fn(&str, Kind) -> Result<f64>) -> Vec<(Published, std::result::Result<f64, String>)> {
    let names = published(kind);
    if names.is_empty() {
        return Vec::new();
    }
    let planned = spec(kind, eval).and_then(|s| plan(&s).map(|p| (s, p)));
    match planned {
        Err(e) => names.into_iter().map(|p| (p, Err(format!("the gear can't be worked out: {e}")))).collect(),
        Ok((s, p)) => {
            let values = outputs::values(s.kind, &p);
            names
                .into_iter()
                .map(|n| {
                    let v = values.iter().find(|(o, _)| *o == n.output).and_then(|(_, v)| *v);
                    let v = v.ok_or_else(|| format!("this {} has no {}", s.kind.label().to_lowercase(), n.key.replace('_', " ")));
                    (n, v)
                })
                .collect()
        }
    }
}

/// A number written as an expression of its kind, exactly.
fn literal(v: f64, k: Kind) -> String {
    let u = unit_text(k);
    if u.is_empty() { format!("{v}") } else { format!("{v} {u}") }
}

impl Document {
    /// Every value the design's Gear features publish: (feature, published value).
    pub fn gear_published(&self) -> Vec<(&Feature, Published)> {
        self.features.iter().filter(|f| !f.suppressed).flat_map(|f| published(&f.kind).into_iter().map(move |p| (f, p))).collect()
    }

    /// The published values as parameter definitions, each `0` of its kind until
    /// [`Document::param_values`] works it out.
    pub(crate) fn gear_published_defs(&self) -> Vec<ParamDef> {
        self.gear_published().into_iter().map(|(_, p)| ParamDef { unit: unit_text(p.kind).into(), expr: literal(0.0, p.kind), name: p.name }).collect()
    }
}

/// The names each name's definition uses, over `defs` and the gear features' own unnamed inputs.
fn depends_on_own_outputs(doc: &Document, defs: &[ParamDef], f: &Feature) -> bool {
    let own: BTreeSet<String> = published(&f.kind).into_iter().map(|p| p.name).collect();
    let by_name: BTreeMap<&str, &ParamDef> = defs.iter().map(|d| (d.name.as_str(), d)).collect();
    let mut todo: Vec<String> = f.kind.expressions().into_iter().flat_map(expr::references).collect();
    let mut seen = BTreeSet::new();
    while let Some(n) = todo.pop() {
        if own.contains(&n) {
            return true;
        }
        if !seen.insert(n.clone()) {
            continue;
        }
        // Another gear's published value depends on that gear's inputs.
        if let Some((g, _)) = doc.gear_published().into_iter().find(|(_, p)| p.name == n) {
            todo.extend(g.kind.expressions().into_iter().flat_map(expr::references));
        } else if let Some(d) = by_name.get(n.as_str()) {
            todo.extend(expr::references(&d.expr));
        }
    }
    false
}

/// [`Document::param_values`] with the gear features' published values worked out: the
/// parameters are evaluated, each gear works out its values from them, and the evaluation runs
/// again with those values until none changes.
pub(crate) fn eval_with_published(doc: &Document, mut defs: Vec<ParamDef>, doc_len: f64) -> (BTreeMap<String, Value>, BTreeMap<String, String>) {
    let gears: Vec<&Feature> = doc.features.iter().filter(|f| !f.suppressed && !published(&f.kind).is_empty()).collect();
    let (mut vals, mut errs) = expr::eval_params(&defs, doc_len);
    if gears.is_empty() {
        return (vals, errs);
    }
    let circular: BTreeSet<u64> = gears.iter().filter(|f| depends_on_own_outputs(doc, &defs, f)).map(|f| f.id).collect();
    let mut failed: BTreeMap<String, String> = BTreeMap::new();
    // Each pass settles at least one more gear of a chain; one more pass sees nothing change.
    for _ in 0..=gears.len() {
        let mut changed = false;
        failed.clear();
        let mut len_vals = vals.clone();
        if doc_len != 1.0 {
            len_vals.insert(crate::eval::DESIGN_LEN.into(), Value { v: doc_len, len: 0, ang: 0 });
        }
        let read = |e: &str, k: Kind| crate::eval::val(&len_vals, e, k);
        for f in &gears {
            let values = if circular.contains(&f.id) {
                published(&f.kind).into_iter().map(|p| (p, Err("circular reference: the gear's values use what it publishes".to_string()))).collect()
            } else {
                published_values(&f.kind, &read)
            };
            for (p, v) in values {
                let text = match v {
                    Ok(v) => literal(v, p.kind),
                    Err(e) => {
                        failed.insert(p.name.clone(), e);
                        literal(0.0, p.kind)
                    }
                };
                if let Some(d) = defs.iter_mut().find(|d| d.name == p.name)
                    && d.expr != text
                {
                    d.expr = text;
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
        (vals, errs) = expr::eval_params(&defs, doc_len);
    }
    // A value the gear can't give is an error, as is everything that uses it.
    if !failed.is_empty() {
        let users = expr::param_edges(&defs);
        let mut bad: Vec<String> = failed.keys().cloned().collect();
        while let Some(n) = bad.pop() {
            vals.remove(&n);
            if !errs.contains_key(&n) {
                let why = failed.get(&n).cloned().unwrap_or_else(|| "it uses a gear value that can't be worked out".into());
                errs.insert(n.clone(), why);
            }
            bad.extend(users.iter().filter(|(_, to)| *to == n).map(|(from, _)| from.clone()).filter(|from| !errs.contains_key(from)));
        }
    }
    (vals, errs)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gear(set: &str, module: &str, teeth: &str, teeth2: Option<&str>, publish: &str) -> FeatureKind {
        let mut v = serde_json::json!({"type": "gear", "set": set, "module": module, "teeth": teeth, "face_width": "10", "pressure_angle": "20 deg",
            "profile_shift": "0", "backlash": "0", "origin": [0, 0, 0], "publish": publish});
        if let Some(t) = teeth2 {
            v["teeth2"] = t.into();
        }
        serde_json::from_value(v).unwrap()
    }

    #[test]
    fn a_pair_publishes_its_centre_distance_from_a_parameter() {
        let mut doc = Document::new("Gears");
        doc.add_user_param("gm", "2 mm", None, None).unwrap();
        doc.add_feature(gear("pair", "gm", "20", Some("30"), "g1"), Some("Gears")).unwrap();
        doc.add_user_param("box", "g1_center_distance + g1_tip_diameter1 / 2 + 5 mm", None, None).unwrap();
        let (vals, errs) = doc.param_values();
        assert!(errs.is_empty(), "{errs:?}");
        assert!((vals["g1_center_distance"].v - 50.0).abs() < 1e-9);
        let tip1 = vals["g1_tip_diameter1"].v;
        assert!((tip1 - 44.0).abs() < 1e-6, "{tip1}");
        assert!((vals["box"].v - 77.0).abs() < 1e-6);
        doc.change_param("gm", "3 mm", None, None).unwrap();
        let (vals, _) = doc.param_values();
        assert!((vals["g1_center_distance"].v - 75.0).abs() < 1e-9);
        assert!((vals["box"].v - (75.0 + 33.0 + 5.0)).abs() < 1e-6);
    }

    #[test]
    fn a_gear_can_follow_another_gears_value_but_not_its_own() {
        let mut doc = Document::new("Gears");
        doc.add_feature(gear("pair", "2", "20", Some("30"), "a"), Some("A")).unwrap();
        // The second set's module from the first's centre distance: 50 / 25 = 2.
        doc.add_feature(gear("spur", "a_center_distance / 25", "30", None, "b"), Some("B")).unwrap();
        let (vals, errs) = doc.param_values();
        assert!(errs.is_empty(), "{errs:?}");
        assert!((vals["b_pitch_diameter"].v - 60.0).abs() < 1e-9);
        // Its own value: refused as circular.
        doc.add_feature(gear("spur", "c_pitch_diameter / 30", "30", None, "c"), Some("C")).unwrap();
        let (vals, errs) = doc.param_values();
        assert!(errs.get("c_pitch_diameter").is_some_and(|e| e.contains("circular")), "{errs:?}");
        assert!(!vals.contains_key("c_pitch_diameter"));
    }

    #[test]
    fn values_a_set_lacks_are_errors() {
        let mut doc = Document::new("Gears");
        doc.add_feature(gear("spur", "0", "20", None, "z"), Some("Z")).unwrap();
        let (_, errs) = doc.param_values();
        assert!(errs.get("z_tip_diameter").is_some_and(|e| e.contains("module")), "{errs:?}");
    }
}
