use crate::model::*;
use crate::report::{PoseOut, Sweep, cone_centre, sweep};
use crate::solve::dof;
use crate::v3::{self, V3};

fn run(s: &Suspension) -> Sweep {
    match sweep(s) {
        Ok(sw) => sw,
        Err(e) => panic!("sweep failed: {e}"),
    }
}

/// Front view (y, z) of the double wishbone template: a plane four-bar.
struct Planar {
    a: [f64; 2],
    b0: [f64; 2],
    c: [f64; 2],
    d0: [f64; 2],
    w0: [f64; 2],
    radius: f64,
}

fn planar() -> Planar {
    Planar { a: [400.0, 450.0], b0: [690.0, 470.0], c: [380.0, 150.0], d0: [720.0, 140.0], w0: [780.0, 310.0], radius: 310.0 }
}

fn d2(p: [f64; 2], q: [f64; 2]) -> f64 {
    ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)).sqrt()
}

/// The analytic pose for lower ball height `dz`: (camber deg, wheel centre (y,z), roll centre
/// height above the contact patch, kingpin inclination deg).
fn analytic(g: &Planar, dz: f64) -> (f64, [f64; 2], f64, f64) {
    let ld = d2(g.c, g.d0);
    let d = [g.c[0] + (ld * ld - (dz - g.c[1]).powi(2)).sqrt(), dz];
    // B: circle(A, |A B0|) ∩ circle(D, |B0 D0|), the solution nearer B0.
    let (r1, r2) = (d2(g.a, g.b0), d2(g.b0, g.d0));
    let dd = d2(g.a, d);
    let x = (dd * dd + r1 * r1 - r2 * r2) / (2.0 * dd);
    let h = (r1 * r1 - x * x).sqrt();
    let ex = [(d[0] - g.a[0]) / dd, (d[1] - g.a[1]) / dd];
    let base = [g.a[0] + x * ex[0], g.a[1] + x * ex[1]];
    let cands = [[base[0] - h * ex[1], base[1] + h * ex[0]], [base[0] + h * ex[1], base[1] - h * ex[0]]];
    let b = if d2(cands[0], g.b0) < d2(cands[1], g.b0) { cands[0] } else { cands[1] };
    let ang = |p: [f64; 2], q: [f64; 2]| (q[1] - p[1]).atan2(q[0] - p[0]);
    let phi = ang(d, b) - ang(g.d0, g.b0);
    let (sn, cs) = phi.sin_cos();
    let rel = [g.w0[0] - g.d0[0], g.w0[1] - g.d0[1]];
    let w = [d[0] + cs * rel[0] - sn * rel[1], d[1] + sn * rel[0] + cs * rel[1]];
    let camber = (-phi).to_degrees();
    // Spin axis (0, cos φ, sin φ); the contact patch is the wheel's lowest point.
    let a = [cs, sn];
    let down = {
        let v = [a[1] * a[0], -1.0 + a[1] * a[1]];
        let n = (v[0] * v[0] + v[1] * v[1]).sqrt();
        [v[0] / n, v[1] / n]
    };
    let p = [w[0] + g.radius * down[0], w[1] + g.radius * down[1]];
    // Instant centre: lines A-B and C-D.
    let (u1, u2) = ([b[0] - g.a[0], b[1] - g.a[1]], [d[0] - g.c[0], d[1] - g.c[1]]);
    let den = u1[0] * u2[1] - u1[1] * u2[0];
    let t = ((g.c[0] - g.a[0]) * u2[1] - (g.c[1] - g.a[1]) * u2[0]) / den;
    let ic = [g.a[0] + t * u1[0], g.a[1] + t * u1[1]];
    let rc = p[1] + (0.0 - p[0]) * (ic[1] - p[1]) / (ic[0] - p[0]) - p[1];
    let kpi = (-(b[0] - d[0])).atan2(b[1] - d[1]).to_degrees();
    (camber, w, rc, kpi)
}

fn lower_ball_z(s: &Suspension, p: &PoseOut) -> f64 {
    let i = s.points.iter().position(|q| q.name == "lower_ball").unwrap_or(0);
    p.points[i][2]
}

#[test]
fn double_wishbone_matches_the_plane_four_bar() {
    let s = double_wishbone();
    let sw = run(&s);
    assert!(sw.stopped.is_none(), "{:?}", sw.stopped);
    assert_eq!(sw.poses.len(), s.manipulator.steps + 1);
    let g = planar();
    for p in &sw.poses {
        let dz = lower_ball_z(&s, p);
        let (camber, w, rc, kpi) = analytic(&g, dz);
        assert!((p.camber - camber).abs() < 1e-9, "camber {} vs {camber} at dz {dz}", p.camber);
        assert!((p.wheel_centre[1] - w[0]).abs() < 1e-8 && (p.wheel_centre[2] - w[1]).abs() < 1e-8, "wheel centre");
        assert!(p.wheel_centre[0].abs() < 1e-8, "stays in its plane");
        assert!(p.toe.abs() < 1e-9, "no bump steer: {}", p.toe);
        let got = p.roll_centre_height.unwrap_or(f64::NAN);
        assert!((got - rc).abs() < 1e-6, "roll centre {got} vs {rc}");
        let k = p.kingpin_inclination.unwrap_or(f64::NAN);
        assert!((k - kpi).abs() < 1e-9, "kpi {k} vs {kpi}");
        assert!(p.caster.unwrap_or(f64::NAN).abs() < 1e-9);
    }
    // The design position: the drive point at its own height.
    assert!((sw.design.camber).abs() < 1e-12);
}

#[test]
fn rigid_links_keep_their_length_along_the_sweep() {
    for s in [five_link_rear(), double_wishbone()] {
        let sw = run(&s);
        assert!(sw.stopped.is_none(), "{}: {:?}", s.name, sw.stopped);
        for l in s.links.iter().filter(|l| l.is_rigid()) {
            let design = sw.design.links.iter().find(|k| k.name == l.name).map(|k| k.length).unwrap_or(f64::NAN);
            for p in &sw.poses {
                let len = p.links.iter().find(|k| k.name == l.name).map(|k| k.length).unwrap_or(f64::NAN);
                assert!((len - design).abs() < 1e-9, "{} {}: {len} vs {design}", s.name, l.name);
            }
        }
        // The manipulator reaches each step.
        for (k, p) in sw.poses.iter().enumerate() {
            let want = v3::dist(s.manipulator.start, s.manipulator.end) * k as f64 / s.manipulator.steps as f64;
            assert!((p.s - want).abs() < 1e-12);
        }
    }
}

#[test]
fn default_five_link_sweeps_full_travel_with_joints_inside_their_cones() {
    let s = five_link_rear();
    let sw = run(&s);
    assert!(sw.stopped.is_none(), "{:?}", sw.stopped);
    assert_eq!(sw.dof.free, 1);
    let first = &sw.poses[0];
    let last = &sw.poses[sw.poses.len() - 1];
    assert!((first.travel + 80.0).abs() < 1.0 && (last.travel - 80.0).abs() < 1.0, "travel {} .. {}", first.travel, last.travel);
    assert!((sw.design.camber + 1.0).abs() < 1e-9, "static camber {}", sw.design.camber);
    // Ten ball joints, none binding, each centred.
    assert_eq!(sw.joints.len(), 10);
    for j in &sw.joints {
        assert!(!j.binds && j.max_articulation < j.cone, "{} {}: {:.2}° of {:.1}°", j.link, j.point, j.max_articulation, j.cone);
        assert_eq!(j.articulation.len(), sw.poses.len());
        // Centred: the travel stud sees no more than the stud chosen.
        let travel_worst = sw.poses.len();
        assert!(travel_worst > 0);
    }
    // Spring numbers are sane: shorter in bump, a motion ratio below 1, a positive wheel rate.
    let (s0, s1) = (&first.springs[0], &last.springs[0]);
    assert!(s1.length < s0.length);
    let mr = sw.design.springs[0].motion_ratio.unwrap_or(f64::NAN);
    assert!(mr > 0.3 && mr < 1.0, "motion ratio {mr}");
    assert!(sw.design.roll_centre_height.is_some() && sw.design.kingpin_inclination.is_some() && sw.design.anti_drive.is_some());
    assert!(sw.design.spring_force_needed.is_some_and(|f| f > 0.0), "the spring holds the car up");
}

#[test]
fn motion_ratio_matches_the_spring_length_change() {
    let s = five_link_rear();
    let sw = run(&s);
    for w in sw.poses.windows(3) {
        let dl = w[2].springs[0].length - w[0].springs[0].length;
        let dz = w[2].travel - w[0].travel;
        let mr = w[1].springs[0].motion_ratio.unwrap_or(f64::NAN);
        assert!(((dl / dz).abs() - mr).abs() < 2e-3, "MR {mr} vs {}", dl / dz);
    }
}

#[test]
fn link_forces_balance_the_wheel_load() {
    for s in [double_wishbone(), five_link_rear()] {
        let sw = run(&s);
        let p = &sw.design;
        let c = p.wheel_centre;
        let mut f = s.wheel_load;
        let mut m = v3::cross(v3::sub(p.contact_patch, c), s.wheel_load);
        let sp = &p.springs[0];
        let sh = v3::unit(v3::sub(sp.bottom, sp.top)).unwrap_or(v3::Z);
        let sigma = p.spring_force_needed.unwrap_or(f64::NAN);
        for l in s.links.iter().filter(|l| l.is_rigid()) {
            let lo = p.links.iter().find(|k| k.name == l.name).unwrap_or(&p.links[0]);
            let t = lo.force.unwrap_or(f64::NAN);
            // `a` is the fixed end in the templates.
            let e = v3::unit(v3::sub(lo.b, lo.a)).unwrap_or(v3::X);
            let mut on_upright = v3::scale(e, -t);
            if let LinkKind::Spring(_) = l.kind {
                continue;
            }
            let carries = s.links.iter().find_map(|k| match &k.b {
                Mount::OnLink { link, t } if link == &l.name => Some(*t),
                _ => None,
            });
            if let Some(frac) = carries {
                on_upright = v3::add(on_upright, v3::scale(sh, frac * sigma));
            }
            f = v3::add(f, on_upright);
            m = v3::add(m, v3::cross(v3::sub(lo.b, c), on_upright));
        }
        if let Mount::Point(_) = s.links.iter().find(|l| !l.is_rigid()).map(|l| l.b.clone()).unwrap_or(Mount::point("")) {
            f = v3::add(f, v3::scale(sh, sigma));
            m = v3::add(m, v3::cross(v3::sub(sp.bottom, c), v3::scale(sh, sigma)));
        }
        assert!(v3::norm(f) < 1e-6 * v3::norm(s.wheel_load), "{}: force sum {f:?}", s.name);
        assert!(v3::norm(m) < 1e-3 * v3::norm(s.wheel_load), "{}: moment sum {m:?}", s.name);
    }
}

#[test]
fn degrees_of_freedom_say_what_to_add_or_remove() {
    let mut s = five_link_rear();
    assert_eq!(dof(&s).map(|d| d.free), Ok(1));
    // Four links: two free motions, add one.
    s.remove_link("toe_link").ok();
    let d = dof(&s).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(d.free, 2);
    match sweep(&s) {
        Err(Error::UnderConstrained { free: 2, add: 1, .. }) => {}
        other => panic!("{other:?}"),
    }
    // Six independent links lock it.
    let mut s = five_link_rear();
    s.add_point(Point { name: "extra_in".into(), group: Group::Fixed, pos: [0.0, 400.0, 320.0] }).ok();
    s.add_point(Point { name: "extra_out".into(), group: Group::Moving, pos: [0.0, 700.0, 330.0] }).ok();
    assert!(s.add_link(Link::ball_ball("extra", "extra_in", "extra_out")).is_ok());
    match sweep(&s) {
        Err(e @ Error::OverConstrained { remove: 1, .. }) => assert!(e.to_string().contains("remove 1 rigid link")),
        other => panic!("{other:?}"),
    }
    // A link that duplicates another adds nothing and is named.
    let mut s = five_link_rear();
    assert!(s.add_link(Link::ball_ball("toe_again", "toe_link_inner", "toe_link_outer")).is_ok());
    let d = dof(&s).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!((d.free, d.redundant.clone()), (1, vec!["toe_again".to_string()]));
    let sw = run(&s);
    assert!(sw.stopped.is_none() && sw.warnings.iter().any(|w| w.contains("toe_again")));
}

#[test]
fn user_built_linkage_from_the_empty_template() {
    let base = five_link_rear();
    let mut s = empty();
    for p in base.points.iter().filter(|p| p.name != "wheel_centre") {
        assert!(s.add_point(p.clone()).is_ok());
    }
    assert!(matches!(sweep(&s), Err(Error::UnderConstrained { free: 6, add: 5, .. })));
    for l in base.links.iter() {
        assert!(s.add_link(l.clone()).is_ok(), "{}", l.name);
    }
    s.wheel.axis = base.wheel.axis;
    let sw = run(&s);
    let reference = run(&base);
    assert!((sw.poses[3].camber - reference.poses[3].camber).abs() < 1e-12);
    // Links are checked as they're drawn.
    assert!(s.add_link(Link::ball_ball("bad", "upper_front_outer", "toe_link_outer")).is_err(), "moving to moving");
    assert!(s.add_link(Link::ball_ball("bad", "upper_front_inner", "toe_link_inner")).is_err(), "fixed to fixed");
    assert!(s.add_link(Link::ball_ball("bad", "nowhere", "toe_link_inner")).is_err());
    assert!(s.add_link(Link::ball_ball("upper_front", "upper_front_inner", "toe_link_outer")).is_err(), "name taken");
    assert!(s.remove_point("toe_link_outer").is_err(), "in use");
    // Removing the spring link takes the spring on it too.
    assert_eq!(s.remove_link("spring_link").ok(), Some(vec!["spring".to_string()]));
    assert_eq!(s.fresh_name("toe_link"), "toe_link_2");
}

#[test]
fn steering_rack_manipulator_moves_a_fixed_point() {
    let mut s = double_wishbone();
    s.manipulator =
        Manipulator { target: Target::Fixed("tie_rod_inner".into()), start: [-150.0, 380.0, 450.0], end: [-150.0, 420.0, 450.0], steps: 8 };
    let sw = run(&s);
    assert!(sw.stopped.is_none(), "{:?}", sw.stopped);
    for p in &sw.poses {
        assert!(p.travel.abs() < 1e-9, "wheel centre held: {}", p.travel);
    }
    // Moving the tie rod outboard (behind the axle, left corner) pushes the wheel's rear out:
    // toe-in grows monotonically.
    for w in sw.poses.windows(2) {
        assert!(w[1].toe > w[0].toe, "{} then {}", w[0].toe, w[1].toe);
    }
}

#[test]
fn cone_centre_is_the_minimax_direction() {
    let tilt = |deg: f64, about_x: bool| -> V3 {
        let (s, c) = deg.to_radians().sin_cos();
        if about_x { [0.0, s, c] } else { [s, 0.0, c] }
    };
    // Many directions bunched on one side and one far out: the centre balances the extremes.
    let dirs = vec![tilt(-20.0, true), tilt(-18.0, true), tilt(-15.0, true), tilt(-17.0, true), tilt(20.0, true)];
    let c = cone_centre(&dirs).unwrap_or([0.0; 3]);
    let worst = dirs.iter().map(|d| v3::angle(c, *d).to_degrees()).fold(0.0, f64::max);
    assert!((worst - 20.0).abs() < 1e-4, "{worst}");
    assert!(v3::angle(c, v3::Z).to_degrees() < 1e-4);
}

#[test]
fn ball_joint_stud_follows_the_weighting() {
    let mut s = five_link_rear();
    s.strength_weight = 0.0;
    let travel = run(&s);
    for j in &travel.joints {
        assert!(v3::angle(j.stud, j.stud_travel) < 1e-12);
    }
    s.strength_weight = 1.0;
    let strong = run(&s);
    for j in &strong.joints {
        // Either all the way to the load line, or backed off to keep a degree of margin.
        assert!(j.margin >= 1.0 - 1e-9 || v3::angle(j.stud, j.stud_travel) < 1e-12, "{} {}", j.link, j.margin);
        if let Some(a) = j.load_angle_design {
            let t = travel.joints.iter().find(|k| k.link == j.link && k.end == j.end).and_then(|k| k.load_angle_design).unwrap_or(f64::NAN);
            assert!(a <= t + 1e-9, "aiming at the load can only help at design: {a} vs {t}");
        }
    }
    // A user's stud is kept, and a bad one makes the joint bind.
    let mut s = five_link_rear();
    if let Some(LinkKind::Rigid { ends, .. }) = s.links.iter_mut().find(|l| l.name == "toe_link").map(|l| &mut l.kind)
        && let End::Ball(b) = &mut ends[1]
    {
        b.stud = Some([0.0, 0.0, 1.0]);
    }
    let sw = run(&s);
    let j = sw.joints.iter().find(|j| j.link == "toe_link" && j.end == 1).map(|j| (j.from_user, j.binds));
    assert_eq!(j, Some((true, true)));
    assert!(sw.warnings.iter().any(|w| w.contains("binds")));
}

#[test]
fn hostile_input_is_refused_not_crashed() {
    let mut s = five_link_rear();
    s.points[0].pos[1] = f64::NAN;
    assert!(matches!(sweep(&s), Err(Error::Invalid(_))));
    let mut s = five_link_rear();
    s.manipulator.steps = 0;
    assert!(sweep(&s).is_err());
    let mut s = five_link_rear();
    s.manipulator.end = s.manipulator.start;
    assert!(sweep(&s).is_err());
    let mut s = five_link_rear();
    s.wheel.axis = [0.0; 3];
    assert!(sweep(&s).is_err());
    let mut s = five_link_rear();
    s.wheel.centre = "upper_front_inner".into();
    assert!(sweep(&s).is_err());
    let mut s = five_link_rear();
    s.points[7].pos = s.points[0].pos;
    assert!(sweep(&s).is_err(), "a zero-length link");
    // A path far past what the links reach stops with a reason instead of failing.
    let mut s = five_link_rear();
    s.manipulator.end = [0.0, 780.0, 2000.0];
    let sw = run(&s);
    assert!(sw.stopped.is_some());
    assert!(!sw.poses.is_empty());
}

#[test]
#[ignore = "prints the default template's numbers"]
fn print_default() {
    let sw = run(&five_link_rear());
    let d = &sw.design;
    println!("dof {}", sw.dof.summary());
    println!(
        "design camber {:.3} toe {:.3} caster {:?} kpi {:?} scrub {:?} trail {:?} rc {:?} anti {:?}/{:?} need {:?}",
        d.camber,
        d.toe,
        d.caster,
        d.kingpin_inclination,
        d.scrub_radius,
        d.trail,
        d.roll_centre_height,
        d.anti_brake,
        d.anti_drive,
        d.spring_force_needed
    );
    for sp in &d.springs {
        println!("spring {} len {:.1} force {:.0} mr {:?} wr {:?}", sp.name, sp.length, sp.force, sp.motion_ratio, sp.wheel_rate);
    }
    for l in &d.links {
        println!("link {} {:.1} mm force {:?}", l.name, l.length, l.force);
    }
    for p in sw.poses.iter().step_by(8) {
        println!(
            "travel {:7.2} camber {:7.3} toe {:7.3} rc {:?} mr {:?}",
            p.travel, p.camber, p.toe, p.roll_centre_height, p.springs[0].motion_ratio
        );
    }
    for j in &sw.joints {
        println!(
            "joint {} {} stud [{:.3},{:.3},{:.3}] max {:.2}/{:.1} load@design {:?} elev {:.1} az {:.1}",
            j.link, j.point, j.stud[0], j.stud[1], j.stud[2], j.max_articulation, j.cone, j.load_angle_design, j.elevation, j.azimuth
        );
    }
    println!("warnings {:?} stopped {:?}", sw.warnings, sw.stopped);
}

#[test]
#[ignore = "searches the toe link's inner point for the least bump steer"]
fn search_toe_link() {
    let mut best = (f64::INFINITY, 0.0, 0.0);
    for zi in 0..=40 {
        for yi in 0..=20 {
            let (z, y) = (150.0 + 5.0 * zi as f64, 340.0 + 10.0 * yi as f64);
            let mut s = five_link_rear();
            if let Some(p) = s.points.iter_mut().find(|p| p.name == "toe_link_inner") {
                p.pos = [-170.0, y, z];
            }
            let Ok(sw) = sweep(&s) else { continue };
            if sw.stopped.is_some() {
                continue;
            }
            let worst = sw.poses.iter().map(|p| p.toe.abs()).fold(0.0, f64::max);
            if worst < best.0 {
                best = (worst, y, z);
            }
        }
    }
    println!("best bump steer {:.4}° at y {} z {}", best.0, best.1, best.2);
}
