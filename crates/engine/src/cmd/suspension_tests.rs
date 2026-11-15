use serde_json::{Value, json};

use crate::Session;

fn run(s: &mut Session, id: &str, p: Value) -> Value {
    s.execute(id, &p).unwrap_or_else(|e| panic!("{id} {p}: {e}"))
}

fn volume(s: &mut Session, body: &str) -> f64 {
    run(s, "inspect.center_of_mass", json!({"bodies": [body]}))["volume"].as_f64().unwrap_or(f64::NAN)
}

fn names(v: &Value) -> Vec<String> {
    v.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect()
}

#[test]
fn templates_round_trip_through_the_parameters() {
    for t in solidcraft_suspension::TEMPLATES {
        let Some(sus) = solidcraft_suspension::template(t) else { panic!("{t}") };
        let p = super::params_value(&sus);
        let back = super::suspension_of_value(&p).unwrap_or_else(|e| panic!("{t}: {e}"));
        assert_eq!(back, sus, "{t}");
    }
}

#[test]
fn create_builds_the_default_five_link_as_one_undo_step() {
    let mut s = Session::default();
    let undo_before = s.undo.len();
    let r = run(&mut s, "suspension.create", json!({}));
    let group = r["group"].as_u64().unwrap_or_else(|| panic!("{r}"));
    assert_eq!(r["dof"]["free"], 1, "{r}");
    // 12 construction points, one per point.
    assert_eq!(names(&r["points"]).len(), 12, "{r}");
    let bodies = names(&r["bodies"]);
    // Five links, the spring, the upright, the wheel disc, and ten studs.
    for b in [
        "Five-link rear upper_front",
        "Five-link rear toe_link",
        "Five-link rear spring",
        "Five-link rear upright",
        "Five-link rear wheel",
        "Five-link rear toe_link stud b",
    ] {
        assert!(bodies.iter().any(|x| x == b), "{b} in {bodies:?}");
    }
    assert_eq!(bodies.iter().filter(|b| b.contains(" stud ")).count(), 10, "{bodies:?}");
    // A link tube with its housings holds at least the tube's volume.
    let tube = std::f64::consts::PI * 10.0 * 10.0 * r["design"]["links"][0]["length"].as_f64().unwrap_or(0.0);
    let v = volume(&mut s, "Five-link rear upper_front");
    assert!(v > tube && v < tube * 2.0, "{v} vs tube {tube}");
    // No joint binds in the default; the outputs come back.
    assert!(r["joints"].as_array().is_some_and(|j| j.len() == 10 && j.iter().all(|j| j["binds"] == false)), "{}", r["joints"]);
    assert!((r["design"]["camber"].as_f64().unwrap_or(0.0) + 1.0).abs() < 1e-9);
    // Kept with the design, and one undo step.
    let sets = run(&mut s, "suspension.inspect", json!({}));
    assert_eq!(sets["sets"][0]["group"].as_u64(), Some(group));
    assert_eq!(s.undo.len(), undo_before + 1);
    run(&mut s, "edit.undo", json!({}));
    assert!(s.execute("inspect.center_of_mass", &json!({"bodies": ["Five-link rear upper_front"]})).is_err());
    assert_eq!(run(&mut s, "suspension.inspect", json!({}))["sets"].as_array().map(Vec::len), Some(0));
}

#[test]
fn solve_sweeps_without_building() {
    let mut s = Session::default();
    let r = run(&mut s, "suspension.solve", json!({"template": "double_wishbone", "manipulator": {"steps": 10}}));
    assert_eq!(r["poses"].as_array().map(Vec::len), Some(11), "{r}");
    assert!(r["stopped"].is_null());
    // Rigid links keep their length along the sweep.
    let len = |p: &Value, i: usize| p["links"][i]["length"].as_f64().unwrap_or(f64::NAN);
    let design = &r["design"];
    for p in r["poses"].as_array().into_iter().flatten() {
        for i in 0..5 {
            assert!((len(p, i) - len(design, i)).abs() < 1e-9);
        }
    }
    assert!(s.undo.is_empty());
    assert!(s.doc.plugin_data.is_empty());
}

#[test]
fn the_linkage_is_what_the_user_links() {
    let mut s = Session::default();
    // Construction points only, quick to build.
    let r = run(&mut s, "suspension.create", json!({"template": "double_wishbone", "build": {"solids": false}}));
    let group = r["group"].as_u64().unwrap_or(0);
    assert!(names(&r["bodies"]).is_empty());
    // Unlinking the tie rod leaves two free motions: refused with what to add.
    let err = s.execute("suspension.unlink", &json!({"group": group, "name": "tie_rod"})).err().map(|e| e.to_string()).unwrap_or_default();
    assert!(err.contains("under-constrained") && err.contains("add 1"), "{err}");
    // A link between two moving points is refused.
    let err = s
        .execute("suspension.link", &json!({"group": group, "link": {"name": "x", "a": "upper_ball", "b": "lower_ball"}}))
        .err()
        .map(|e| e.to_string())
        .unwrap_or_default();
    assert!(err.contains("two moving points"), "{err}");
    // A sixth independent link locks it.
    let err = s
        .execute("suspension.link", &json!({"group": group, "link": {"name": "x", "a": "spring_top", "b": "wheel_centre"}}))
        .err()
        .map(|e| e.to_string())
        .unwrap_or_default();
    assert!(err.contains("over-constrained"), "{err}");
    // Swap the tie rod for one elsewhere: update with a new links list.
    let mut links: Vec<Value> = r["params"]["links"].as_array().cloned().unwrap_or_default();
    links.retain(|l| l["name"] != "tie_rod");
    links.push(json!({"name": "steer", "a": "tie_rod_inner", "b": "tie_rod_outer", "type": "bushing_ball"}));
    let u = run(&mut s, "suspension.update", json!({"group": group, "links": links}));
    assert_eq!(u["replaced"].as_u64(), Some(group));
    assert_eq!(u["dof"]["free"], 1);
    let kept = run(&mut s, "suspension.inspect", json!({"group": u["group"]}));
    assert!(kept["sets"][0]["params"]["links"].as_array().is_some_and(|l| l.iter().any(|l| l["name"] == "steer" && l["type"] == "bushing_ball")));
}

#[test]
fn hostile_parameters_are_refused() {
    let mut s = Session::default();
    for p in [
        json!({"template": "nope"}),
        json!({"points": [{"name": "a", "group": "fixed", "at": [0, 0, 1e9]}]}),
        json!({"manipulator": {"steps": 0}}),
        json!({"manipulator": {"point": "ghost"}}),
        json!({"links": [{"name": "l", "a": "upper_front_inner"}]}),
        json!({"wheel": {"axis": [0, 0, 0]}}),
        json!({"strength_weight": 7}),
        json!({"group": 5}),
        json!({"build": {"step": 99999}}),
    ] {
        assert!(s.execute("suspension.create", &p).is_err(), "{p}");
    }
    assert!(s.doc.plugin_data.is_empty());
    assert!(s.execute("suspension.update", &json!({"group": 12345})).is_err());
}
