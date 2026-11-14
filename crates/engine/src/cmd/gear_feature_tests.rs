use serde_json::{Value, json};

use crate::Session;

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id} {p}: {e}"))
}

fn volume_of(s: &Session, body: &str) -> f64 {
    let st = s.model.state();
    let b = st.body(body).unwrap_or_else(|| panic!("no body {body}: {:?}", st.bodies.iter().map(|b| &b.name).collect::<Vec<_>>()));
    solidcraft_kernel::measure(&b.body).unwrap().volume
}

fn param(s: &Session, name: &str) -> f64 {
    let (vals, errs) = s.doc.param_values();
    vals.get(name).map(|v| v.v).unwrap_or_else(|| panic!("{name}: {:?}", errs.get(name)))
}

/// The volume of the same gear written out once as sketches and features.
fn baked_volume(p: Value) -> f64 {
    let mut s = Session::default();
    let mut p = p;
    p["parametric"] = json!(false);
    let r = run(&mut s, "gear.create", p);
    volume_of(&s, r["bodies"][0].as_str().unwrap())
}

fn close(a: f64, b: f64, rel: f64) -> bool {
    (a - b).abs() <= rel * a.abs().max(b.abs())
}

#[test]
fn a_gear_whose_teeth_come_from_a_parameter_follows_it() {
    let mut s = Session::default();
    run(&mut s, "parameters.add", json!({"name": "z", "expression": "20", "unit": ""}));
    let r = run(&mut s, "gear.create", json!({"type": "spur", "module": 2, "teeth": 20, "face_width": 10, "expressions": {"teeth": "z"}}));
    let body = r["bodies"][0].as_str().unwrap().to_string();
    assert_eq!(r["bodies"].as_array().unwrap().len(), 1, "{r}");
    let feature = r["feature"].as_u64().unwrap();
    assert!(r.get("group").is_none(), "one feature, no group: {r}");
    // The same solid as the gear written out once.
    let v20 = volume_of(&s, &body);
    let want20 = baked_volume(json!({"type": "spur", "module": 2, "teeth": 20, "face_width": 10}));
    assert!(close(v20, want20, 1e-6), "{v20} vs {want20}");
    // The parameter changes: the gear is made again with 30 teeth, under the same name.
    run(&mut s, "parameters.change", json!({"name": "z", "expression": "30", "unit": ""}));
    let v30 = volume_of(&s, &body);
    let want30 = baked_volume(json!({"type": "spur", "module": 2, "teeth": 30, "face_width": 10}));
    assert!(close(v30, want30, 1e-6), "{v30} vs {want30}");
    // About the pitch circle's area times the face width.
    assert!(close(v30, std::f64::consts::PI * 30.0 * 30.0 * 10.0, 0.06), "{v30}");
    assert!(s.model.result(feature).is_some_and(|r| r.error.is_none()));
    // Its own inputs are named parameters too: the module, from Change Parameters.
    run(&mut s, "parameters.change", json!({"name": "gear1_module", "expression": "1.5 mm"}));
    let want = baked_volume(json!({"type": "spur", "module": 1.5, "teeth": 30, "face_width": 10}));
    assert!(close(volume_of(&s, &body), want, 1e-6));
    assert!(close(param(&s, "gear1_pitch_diameter"), 45.0, 1e-12));
}

#[test]
fn a_casing_follows_the_published_centre_distance() {
    let mut s = Session::default();
    let r = run(&mut s, "gear.create", json!({"type": "pair", "module": 2, "teeth": 20, "teeth2": 30, "face_width": 10}));
    assert_eq!(r["bodies"].as_array().unwrap().len(), 2, "{r}");
    let published: Vec<&str> = r["published"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
    assert!(published.contains(&"gear1_center_distance") && published.contains(&"gear1_tip_diameter2"), "{r}");
    assert!(close(param(&s, "gear1_center_distance"), 50.0, 1e-12));
    // A casing: as long as the centre distance plus both tips and a 5 mm wall each end, as wide
    // as the larger gear plus walls, as deep as the face plus 2 mm.
    run(
        &mut s,
        "solid.box",
        json!({"corner": [-30, -30, -1], "length": "gear1_center_distance + gear1_tip_diameter1 / 2 + gear1_tip_diameter2 / 2 + 10 mm",
            "width": "gear1_tip_diameter2 + 10 mm", "height": "gear1_face_width + 2 mm", "body_name": "Casing", "operation": "new"}),
    );
    // And a boss extruded as far as the centre distance.
    run(&mut s, "sketch.create", json!({"plane": "YZ", "name": "Boss"}));
    run(&mut s, "sketch.rectangle.two_point", json!({"p0": [-40, 20], "p1": [-30, 30]}));
    run(&mut s, "sketch.finish", json!({}));
    run(&mut s, "solid.extrude", json!({"sketch": "Boss", "distance": "gear1_center_distance", "operation": "new", "body_name": "Boss"}));
    let casing = |m: f64| {
        let (a, ta1, ta2) = (m * 25.0, m * 22.0, m * 32.0);
        (a + ta1 / 2.0 + ta2 / 2.0 + 10.0) * (ta2 + 10.0) * 12.0
    };
    assert!(close(volume_of(&s, "Casing"), casing(2.0), 1e-9), "{}", volume_of(&s, "Casing"));
    assert!(close(volume_of(&s, "Boss"), 100.0 * 50.0, 1e-9));
    run(&mut s, "parameters.change", json!({"name": "gear1_module", "expression": "3 mm"}));
    assert!(close(param(&s, "gear1_center_distance"), 75.0, 1e-12));
    assert!(close(volume_of(&s, "Casing"), casing(3.0), 1e-9), "{}", volume_of(&s, "Casing"));
    assert!(close(volume_of(&s, "Boss"), 100.0 * 75.0, 1e-9));
    // A target centre distance shifts gear 2 to reach it: the casing follows that too.
    run(&mut s, "timeline.edit", json!({"feature": r["feature"], "set": {"center_distance": "77 mm"}}));
    assert!(close(param(&s, "gear1_center_distance"), 77.0, 1e-9), "{}", param(&s, "gear1_center_distance"));
    assert!(close(volume_of(&s, "Boss"), 100.0 * 77.0, 1e-9));
    // Its published values are not parameters to set or rename.
    assert!(s.execute("parameters.change", &json!({"name": "gear1_center_distance", "expression": "60 mm"})).is_err());
    assert!(s.execute("parameters.add", &json!({"name": "gear1_ratio", "expression": "2"})).is_err());
}

#[test]
fn a_gear_survives_save_and_reopen_and_still_follows_its_parameters() {
    let dir = std::env::temp_dir().join(format!("solidcraft-gear-feature-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("gears.solidcraft").to_string_lossy().to_string();
    let mut s = Session::default();
    run(&mut s, "parameters.add", json!({"name": "gm", "expression": "1.5 mm"}));
    let r = run(&mut s, "gear.create", json!({"type": "helical", "module": 1.5, "teeth": 24, "helix_angle": 15, "face_width": 8, "bore": {"diameter": 6}, "expressions": {"module": "gm"}}));
    let body = r["bodies"][0].as_str().unwrap().to_string();
    run(&mut s, "solid.box", json!({"corner": [0, 0, 20], "length": "gear1_tip_diameter", "width": 5, "height": 5, "body_name": "Bar", "operation": "new"}));
    let (v, bar) = (volume_of(&s, &body), volume_of(&s, "Bar"));
    run(&mut s, "file.save", json!({"path": path}));
    run(&mut s, "file.new", json!({}));
    run(&mut s, "doc.open", json!({"path": path}));
    assert!(close(volume_of(&s, &body), v, 1e-9));
    assert!(close(volume_of(&s, "Bar"), bar, 1e-9));
    run(&mut s, "parameters.change", json!({"name": "gm", "expression": "2 mm"}));
    let want = baked_volume(json!({"type": "helical", "module": 2, "teeth": 24, "helix_angle": 15, "face_width": 8, "bore": {"diameter": 6}}));
    assert!(close(volume_of(&s, &body), want, 1e-6), "{} vs {want}", volume_of(&s, &body));
    // Tip diameter of a 24-tooth helical gear: m (24 / cos 15° + 2).
    let tip = 2.0 * (24.0 / 15f64.to_radians().cos() + 2.0);
    assert!(close(volume_of(&s, "Bar"), tip * 25.0, 1e-6), "{}", volume_of(&s, "Bar"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn creating_and_changing_a_gear_undo_in_one_step() {
    let mut s = Session::default();
    run(&mut s, "parameters.add", json!({"name": "z", "expression": "18", "unit": ""}));
    let r = run(&mut s, "gear.create", json!({"type": "spur", "teeth": 18, "expressions": {"teeth": "z"}}));
    let body = r["bodies"][0].as_str().unwrap().to_string();
    let v18 = volume_of(&s, &body);
    run(&mut s, "parameters.change", json!({"name": "z", "expression": "25", "unit": ""}));
    assert!(volume_of(&s, &body) > v18 * 1.5);
    run(&mut s, "edit.undo", json!({}));
    assert!(close(volume_of(&s, &body), v18, 1e-12));
    run(&mut s, "edit.undo", json!({}));
    assert!(s.model.state().body(&body).is_none());
    assert!(s.doc.param_values().0.get("gear1_tip_diameter").is_none());
    run(&mut s, "edit.redo", json!({}));
    assert!(close(volume_of(&s, &body), v18, 1e-12));
}

#[test]
fn editing_a_gear_keeps_its_expressions_names_and_bodies() {
    let mut s = Session::default();
    run(&mut s, "parameters.add", json!({"name": "z", "expression": "20", "unit": ""}));
    let r = run(&mut s, "gear.create", json!({"type": "pair", "teeth": 20, "teeth2": 30, "expressions": {"teeth": "z"}, "name": "Drive"}));
    let id = r["feature"].as_u64().unwrap();
    let bodies = r["bodies"].clone();
    // The window sends numbers: the teeth's number is unchanged, so `z` stays; the face width is new.
    let mut p = crate::gear_params_of(&crate::gear_spec_of_feature(&s.doc, id).unwrap());
    p["face_width"] = json!(14);
    p["edit"] = json!(id);
    let e = run(&mut s, "gear.create", p);
    assert_eq!(e["feature"].as_u64(), Some(id));
    assert_eq!(e["bodies"], bodies);
    let def = run(&mut s, "timeline.inspect", json!({"feature": id}));
    assert_eq!(def["definition"]["teeth"], "z", "{def}");
    assert_eq!(def["definition"]["face_width"], "14 mm", "{def}");
    assert!(close(param(&s, "gear1_face_width"), 14.0, 1e-12));
    run(&mut s, "parameters.change", json!({"name": "z", "expression": "22", "unit": ""}));
    assert!(close(param(&s, "gear1_center_distance"), 52.0, 1e-12));
    assert_eq!(s.doc.features.iter().filter(|f| matches!(f.kind, solidcraft_doc::FeatureKind::Gear { .. })).count(), 1);
}

#[test]
fn bad_gear_values_are_refused_before_anything_changes() {
    let mut s = Session::default();
    for p in [
        json!({"expressions": {"teeth": "nope"}}),
        json!({"expressions": {"teeth": "2.5"}}),
        json!({"expressions": {"wings": "3"}}),
        json!({"publish": "1bad"}),
        json!({"edit": 99}),
    ] {
        assert!(s.execute("gear.create", &p).is_err(), "{p}");
    }
    assert!(s.doc.features.is_empty());
    run(&mut s, "gear.create", json!({"publish": "g"}));
    assert!(s.execute("gear.create", &json!({"publish": "g"})).is_err(), "two gears can't publish under one name");
}

/// The types `gear::tests::every_type_builds` reaches last, as Gear features (slow: run with
/// --ignored).
#[test]
#[ignore]
fn the_skew_axis_and_cycloidal_types_build() {
    use solidcraft_gear::Kind::*;
    for k in [SpiralBevel, Hypoid, CrossedHelical, Worm, Cycloidal, CycloidalDrive] {
        let mut s = Session::default();
        let p = crate::gear_params_of(&solidcraft_gear::Spec::defaults_for(k));
        let r = s.execute("gear.create", &p).unwrap_or_else(|e| panic!("{k:?}: {e}"));
        for b in r["bodies"].as_array().unwrap() {
            let v = volume_of(&s, b.as_str().unwrap());
            assert!(v > 0.0, "{k:?} {b}");
            eprintln!("{k:?} {b}: {v:.1} mm³ {}", r["warnings"]);
        }
    }
}
