//! `gear.create`'s parametric path: one Gear feature (`FeatureKind::Gear`) holding the set's
//! values as expressions. The document builds it again whenever they change, and publishes the
//! set's derived values (`gear1_center_distance`, `gear1_tip_diameter1`…) as parameters any
//! expression can use, so a casing drawn from them follows the gears. Its inputs are named
//! parameters too (`gear1_module`, `gear1_teeth`…), changed in Change Parameters like any other.
//! With `edit`, the same values go to an existing Gear feature: values whose number did not
//! change keep their expressions, inputs keep their names and bodies their names.

use std::collections::BTreeMap;

use serde_json::{Map, Value, json};
use solidcraft_doc::{Document, FeatureKind};
use solidcraft_gear::hub::BoreKind;
use solidcraft_gear::involute::BasicRack;
use solidcraft_gear::{Kind, Spec};

use super::gear::{facts, reply};
use crate::params::bad;
use crate::schema::gear::GearResult;
use crate::{EngineError, Result, Session};

const CMD: &str = "gear.create";

#[derive(Clone, Copy, PartialEq)]
enum Unit {
    Mm,
    Deg,
    Count,
    Coefficient,
}

/// One value a Gear feature takes: its key (the same as `gear.create`'s), unit and value in a spec.
struct Field {
    key: &'static str,
    unit: Unit,
    get: fn(&Spec) -> f64,
}

const fn field(key: &'static str, unit: Unit, get: fn(&Spec) -> f64) -> Field {
    Field { key, unit, get }
}

/// The values every Gear feature has.
const CORE: [&str; 6] = ["module", "teeth", "face_width", "pressure_angle", "profile_shift", "backlash"];

fn fields() -> [Field; 39] {
    use Unit::*;
    [
        field("module", Mm, |s| s.module),
        field("teeth", Count, |s| f64::from(s.teeth)),
        field("face_width", Mm, |s| s.face_width),
        field("pressure_angle", Deg, |s| s.pressure_angle),
        field("profile_shift", Coefficient, |s| s.shift),
        field("backlash", Mm, |s| s.backlash),
        field("teeth2", Count, |s| f64::from(s.teeth2)),
        field("ring_teeth", Count, |s| f64::from(s.teeth3)),
        field("planets", Count, |s| f64::from(s.planets)),
        field("helix_angle", Deg, |s| s.helix),
        field("profile_shift2", Coefficient, |s| s.shift2),
        field("center_distance", Mm, |s| s.center_distance),
        field("shaft_angle", Deg, |s| s.shaft_angle),
        field("spiral_angle", Deg, |s| s.spiral_angle),
        field("offset", Mm, |s| s.offset),
        field("face_start", Mm, |s| s.face_start),
        field("starts", Count, |s| f64::from(s.starts)),
        field("worm_diameter", Mm, |s| s.worm_diameter),
        field("worm_length", Mm, |s| s.worm_length),
        field("rim", Mm, |s| s.rim),
        field("rack_teeth", Count, |s| f64::from(s.rack_teeth)),
        field("rack_height", Mm, |s| s.rack_height),
        field("pins", Count, |s| f64::from(s.pins)),
        field("pin_circle", Mm, |s| s.pin_circle),
        field("pin_diameter", Mm, |s| s.pin_diameter),
        field("eccentricity", Mm, |s| s.eccentricity),
        field("addendum", Coefficient, |s| s.rack.addendum),
        field("dedendum", Coefficient, |s| s.rack.dedendum),
        field("root_radius", Coefficient, |s| s.rack.root_radius),
        field("hub_diameter", Mm, |s| s.hub_diameter),
        field("hub_length", Mm, |s| s.hub_length),
        field("holes", Count, |s| f64::from(s.holes)),
        field("hole_diameter", Mm, |s| s.hole_diameter),
        field("bore", Mm, |s| s.bore.diameter),
        field("bore_key_width", Mm, |s| s.bore.key_width),
        field("bore_key_depth", Mm, |s| s.bore.key_depth),
        field("bore_flat", Mm, |s| s.bore.flat),
        field("bore2", Mm, |s| s.bore2.diameter),
        field("bore2_flat", Mm, |s| s.bore2.flat),
    ]
}

/// The second bore's keyway (kept out of [`fields`] only to keep its array short).
fn bore2_key(s: &Spec) -> [(&'static str, f64); 2] {
    [("bore2_key_width", s.bore2.key_width), ("bore2_key_depth", s.bore2.key_depth)]
}

/// Whether a set of `kind` uses the value at all (a value that differs from the type's default
/// is kept whatever this says).
fn relevant(kind: Kind, key: &str) -> bool {
    use Kind::*;
    match key {
        "teeth2" | "profile_shift2" => matches!(kind, Pair | Planetary | Bevel | SpiralBevel | Hypoid | CrossedHelical | Cycloidal),
        "center_distance" => kind == Pair,
        "helix_angle" => matches!(kind, Helical | Herringbone | Internal | Rack | Pair | Planetary | CrossedHelical | Worm),
        "ring_teeth" | "planets" => kind == Planetary,
        "shaft_angle" => matches!(kind, Bevel | SpiralBevel | Hypoid | CrossedHelical),
        "spiral_angle" => matches!(kind, SpiralBevel | Hypoid),
        "offset" | "face_start" => kind == Hypoid,
        "starts" | "worm_diameter" | "worm_length" => kind == Worm,
        "rim" => matches!(kind, Internal | Planetary),
        "rack_teeth" | "rack_height" => kind == Rack,
        "pins" | "pin_circle" | "pin_diameter" | "eccentricity" => kind == CycloidalDrive,
        _ => false,
    }
}

fn number(v: f64, unit: Unit) -> String {
    match unit {
        Unit::Mm => format!("{v} mm"),
        Unit::Deg => format!("{v} deg"),
        Unit::Count | Unit::Coefficient => format!("{v}"),
    }
}

/// The Gear feature's definition (as JSON) for a spec: the values the type uses or that differ
/// from its defaults, as numbers with their units.
fn definition(spec: &Spec, publish: &str) -> Map<String, Value> {
    let defaults = Spec::defaults_for(spec.kind);
    let mut d = Map::new();
    d.insert("type".into(), json!("gear"));
    d.insert("set".into(), json!(spec.kind.name()));
    let rack = ["iso53_a", "iso53_b", "iso53_c", "iso53_d", "agma_full_depth", "stub"].into_iter().find(|n| BasicRack::standard(n) == Some(spec.rack));
    if let Some(r) = rack.filter(|r| *r != "iso53_a") {
        d.insert("rack".into(), json!(r));
    }
    let bored = |b: &solidcraft_gear::hub::Bore| b.kind != BoreKind::None && b.diameter > 0.0;
    for f in fields() {
        let v = (f.get)(spec);
        let keep = match f.key {
            k if CORE.contains(&k) => true,
            "addendum" | "dedendum" | "root_radius" => rack.is_none(),
            "bore" => bored(&spec.bore),
            "bore2" => bored(&spec.bore2),
            "bore_key_width" | "bore_key_depth" | "bore_flat" => bored(&spec.bore) && v > 0.0,
            "bore2_flat" => bored(&spec.bore2) && v > 0.0,
            k => relevant(spec.kind, k) || v != (f.get)(&defaults),
        };
        if keep {
            d.insert(f.key.into(), json!(number(v, f.unit)));
        }
    }
    for (k, v) in bore2_key(spec) {
        if bored(&spec.bore2) && v > 0.0 {
            d.insert(k.into(), json!(number(v, Unit::Mm)));
        }
    }
    for (key, b) in [("bore_type", &spec.bore), ("bore2_type", &spec.bore2)] {
        if bored(b) && b.kind != BoreKind::Round {
            d.insert(key.into(), json!(b.kind.name()));
        }
    }
    if spec.only > 0 {
        d.insert("only".into(), json!(spec.only));
    }
    d.insert("origin".into(), json!(spec.origin));
    if !spec.name.trim().is_empty() {
        d.insert("prefix".into(), json!(spec.name.trim()));
    }
    d.insert("publish".into(), json!(publish));
    d
}

/// Every key `expressions` may set.
fn expression_keys() -> Vec<&'static str> {
    let mut v: Vec<&'static str> = fields().iter().map(|f| f.key).collect();
    v.extend(["bore2_key_width", "bore2_key_depth", "origin_x", "origin_y", "origin_z"]);
    v
}

/// The `n`th origin coordinate's slot in a definition.
fn origin_slot(d: &mut Map<String, Value>, n: usize) -> Option<&mut Value> {
    d.get_mut("origin").and_then(Value::as_array_mut).and_then(|a| a.get_mut(n))
}

fn feature_kind(d: Map<String, Value>) -> Result<FeatureKind> {
    serde_json::from_value(Value::Object(d)).map_err(|e| bad(CMD, format!("the gear's values: {e}")))
}

/// The set a Gear feature describes, with its values as they are now (for the Gear Generator
/// window to open it with).
pub fn spec_of_feature(doc: &Document, id: u64) -> Option<Spec> {
    let f = doc.feature(id)?;
    solidcraft_doc::gear::spec(&f.kind, &|e, k| doc.eval(e, k)).ok()
}

/// The parameter name an input of label `label` gets: `<publish>_<label in lower case>`.
fn input_name(publish: &str, label: &str) -> String {
    let slug: String = label.chars().map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' }).collect();
    format!("{publish}_{slug}")
}

/// The first `gearN` no Gear feature publishes under and no parameter starts with.
fn free_publish(doc: &Document) -> String {
    let taken = |n: &str| {
        doc.features.iter().any(|f| matches!(&f.kind, FeatureKind::Gear { publish, .. } if publish == n))
            || doc.all_param_exprs().iter().any(|(p, _, _)| p.starts_with(&format!("{n}_")))
    };
    (1..).map(|n| format!("gear{n}")).find(|n| !taken(n)).unwrap_or_else(|| "gear".into())
}

/// Body names for the plan's bodies: without their tooth counts (which a change makes wrong),
/// numbered where that makes two the same, and not the name of a body already there.
fn body_names(s: &Session, plan: &solidcraft_gear::Plan) -> Vec<String> {
    let strip = |n: &str| -> String {
        n.split(' ').filter(|w| !(w.len() > 1 && w.starts_with('z') && w[1..].chars().all(|c| c.is_ascii_digit()))).collect::<Vec<_>>().join(" ")
    };
    let base: Vec<String> = plan.bodies.iter().map(|b| strip(&b.name)).collect();
    let mut names: Vec<String> = base
        .iter()
        .enumerate()
        .map(|(i, n)| {
            let same = base.iter().filter(|m| *m == n).count();
            if same > 1 { format!("{n} {}", base[..=i].iter().filter(|m| *m == n).count()) } else { n.clone() }
        })
        .collect();
    let st = s.model.state();
    for i in 0..names.len() {
        let n = names[i].clone();
        if st.body(&n).is_some() || names[..i].contains(&n) {
            names[i] = (2..).map(|k| format!("{n} ({k})")).find(|m| st.body(m).is_none() && !names.contains(m)).unwrap_or(n);
        }
    }
    names
}

/// Gives the Gear feature `id`'s inputs their names: the name an input with the same label had
/// in `old` (an edited feature), else `<publish>_<label>` when free, else the `dN` it has.
fn name_inputs(s: &mut Session, id: u64, publish: &str, old: &BTreeMap<&'static str, String>) {
    let Some(f) = s.doc.feature(id) else { return };
    let labels: Vec<&'static str> = f.kind.inputs().into_iter().map(|(l, _, _)| l).collect();
    let current = f.param_names.clone();
    let mut names = Vec::new();
    for (k, label) in labels.iter().enumerate() {
        let had = current.get(k).cloned().unwrap_or_default();
        let wanted = old.get(label).cloned().unwrap_or_else(|| input_name(publish, label));
        let free = wanted == had || (!s.doc.name_taken(&wanted) && !names.contains(&wanted));
        names.push(if free && Document::param_name_problem(&wanted).is_none() { wanted } else { had });
    }
    if let Some(f) = s.doc_mut().feature_mut(id) {
        f.param_names = names;
    }
    s.doc_mut().name_feature_inputs(id);
}

pub(super) fn create(s: &mut Session, p: &Value, numbers: &Spec) -> Result<Value> {
    let edit = p.get("edit").and_then(Value::as_u64);
    let old = match edit {
        Some(id) => {
            let f = s.doc.feature(id).cloned().ok_or_else(|| bad(CMD, format!("no feature {id}")))?;
            if !matches!(f.kind, FeatureKind::Gear { .. }) {
                return Err(bad(CMD, format!("{} is not a Gear feature", f.name)));
            }
            Some(f)
        }
        None => None,
    };
    let publish = match (p.get("publish").and_then(Value::as_str), &old) {
        (Some(n), _) => n.trim().to_string(),
        (None, Some(f)) => match &f.kind {
            FeatureKind::Gear { publish, .. } => publish.clone(),
            _ => String::new(),
        },
        (None, None) => free_publish(&s.doc),
    };
    if !publish.is_empty() {
        if let Some(why) = Document::param_name_problem(&format!("{publish}_x")) {
            return Err(bad(CMD, format!("`publish`: {why}")));
        }
        let others = s.doc.features.iter().any(|f| Some(f.id) != edit && matches!(&f.kind, FeatureKind::Gear { publish: q, .. } if *q == publish));
        if others {
            return Err(bad(CMD, format!("another gear already publishes under `{publish}`")));
        }
    }
    let mut d = definition(numbers, &publish);
    // Values the edited feature had as expressions keep them while their number is unchanged.
    if let Some(f) = &old
        && let (Some(was), Ok(Value::Object(old_d))) = (spec_of_feature(&s.doc, f.id), serde_json::to_value(&f.kind))
    {
        let same = |a: f64, b: f64| (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0);
        for fl in fields() {
            if let (Some(e), true) = (old_d.get(fl.key), same((fl.get)(&was), (fl.get)(numbers))) {
                d.insert(fl.key.into(), e.clone());
            }
        }
        for ((key, a), (_, b)) in bore2_key(&was).into_iter().zip(bore2_key(numbers)) {
            if let (Some(e), true) = (old_d.get(key), same(a, b)) {
                d.insert(key.into(), e.clone());
            }
        }
        for n in 0..3 {
            if let (Some(e), true) = (old_d.get("origin").and_then(|o| o.get(n)).cloned(), same(was.origin[n], numbers.origin[n]))
                && let Some(slot) = origin_slot(&mut d, n)
            {
                *slot = e;
            }
        }
    }
    if let Some(exprs) = p.get("expressions").and_then(Value::as_object) {
        let keys = expression_keys();
        for (k, e) in exprs {
            let text = e.as_str().map(str::to_string).or_else(|| e.as_f64().map(|v| v.to_string())).ok_or_else(|| bad(CMD, format!("`expressions.{k}` must be text")))?;
            if text.trim().is_empty() || text.len() > 4096 {
                return Err(bad(CMD, format!("`expressions.{k}` is empty or too long")));
            }
            match k.as_str() {
                "origin_x" | "origin_y" | "origin_z" => {
                    let n = match k.as_str() {
                        "origin_x" => 0,
                        "origin_y" => 1,
                        _ => 2,
                    };
                    if let Some(slot) = origin_slot(&mut d, n) {
                        *slot = json!(text);
                    }
                }
                k if keys.contains(&k) => {
                    d.insert(k.into(), json!(text));
                }
                _ => return Err(bad(CMD, format!("`expressions` has no value `{k}` (one of {})", keys.join(", ")))),
            }
        }
    }
    let kind = feature_kind(d)?;
    // Checked against the design's parameters before anything changes.
    for (label, e, k) in kind.inputs() {
        super::features::check_expr(s, &e, k, CMD, &label.to_lowercase())?;
    }
    let spec = solidcraft_doc::gear::spec(&kind, &|e, k| s.doc.eval(e, k)).map_err(|e| bad(CMD, e.to_string()))?;
    let plan = solidcraft_gear::plan(&spec).map_err(|e| bad(CMD, e))?;
    let id = match &old {
        Some(f) => {
            let names: BTreeMap<&'static str, String> =
                f.kind.inputs().into_iter().zip(&f.param_names).filter(|(_, n)| !n.is_empty()).map(|((l, _, _), n)| (l, n.clone())).collect();
            if let Some(slot) = s.doc_mut().feature_mut(f.id) {
                slot.kind = kind;
                slot.param_names.clear();
            }
            name_inputs(s, f.id, &publish, &names);
            f.id
        }
        None => {
            let mut fp = json!({"body_names": body_names(s, &plan)});
            if let Some(n) = p.get("name").and_then(Value::as_str).filter(|n| !n.trim().is_empty()) {
                fp["name"] = json!(n.trim());
            }
            let r = super::features::add_feature(s, &fp, kind)?;
            let id = r.get("feature").and_then(Value::as_u64).ok_or_else(|| EngineError::Other("no feature".into()))?;
            name_inputs(s, id, &publish, &BTreeMap::new());
            id
        }
    };
    s.refresh();
    if let Some(e) = s.model.result(id).and_then(|r| r.error.clone()) {
        return Err(EngineError::Other(e));
    }
    let st = s.model.state();
    let bodies: Vec<String> = st.bodies.iter().filter(|b| b.feature == id).map(|b| b.name.clone()).collect();
    let mut warnings = plan.warnings.clone();
    if let Some(w) = s.model.result(id).and_then(|r| r.warning.clone()) {
        for piece in w.split("; ") {
            if !warnings.iter().any(|x| x == piece) {
                warnings.push(piece.to_string());
            }
        }
    }
    let published = s.doc.feature(id).map(|f| solidcraft_doc::gear::published(&f.kind).into_iter().map(|p| p.name).collect()).unwrap_or_default();
    reply(CMD, GearResult { bodies, group: None, facts: facts(&plan), warnings, param_warnings: Vec::new(), feature: Some(id), published })
}

#[cfg(test)]
#[path = "gear_feature_tests.rs"]
mod tests;
