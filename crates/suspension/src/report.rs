//! What a sweep reports at each pose: alignment (camber, toe, caster, kingpin inclination,
//! scrub radius, mechanical trail), roll centre and instant centres, anti features, springs
//! (length, motion ratio, wheel rate), link forces under the wheel load, and for every ball
//! joint the stud direction that keeps its articulation centred in its cone.
//!
//! Definitions (ISO 8855 axes, X forward, Y left, Z up; `side` = +1 left corner, -1 right):
//! - camber = asin(-a_z), `a` the outboard spin axis: positive with the wheel's top outboard.
//! - toe = -side · atan2(f_y, f_x), `f` = side · (a × Z) the rolling direction: positive toe-in.
//! - the virtual kingpin runs from the lower to the upper virtual ball joint (the closest
//!   points between each link pair's lines); caster = atan2(-k_x, k_z) (top rearward
//!   positive), kingpin inclination = atan2(-side · k_y, k_z) (top inboard positive); scrub
//!   radius = side · (P_y - K_y) and mechanical trail = K_x - P_x, with `K` where the axis
//!   meets the ground plane through the contact patch `P`.
//! - motion: the wheel-travel twist (ω, v) solves the rigid links' velocity equations with the
//!   wheel centre rising at 1 mm per mm. Kinematic roll centre: on the centre plane y = 0, on
//!   the line through the contact patch perpendicular (in the front view) to the contact
//!   patch's velocity, which for a plane linkage is the line through the front-view instant
//!   centre (Reimpell, Stoll & Betzler, The Automotive Chassis, roll centre construction;
//!   Milliken & Milliken, Race Car Vehicle Dynamics, ch. 17): height = P_y · v_y / v_z.
//! - instant centres: where the instantaneous screw axis pierces the transverse (front view)
//!   and longitudinal (side view) planes through the contact patch.
//! - anti features (Milliken ch. 17): with tan θ = v_x / v_z of the contact patch (outboard
//!   brakes) or the wheel centre (drive through inboard final drive), front anti-dive =
//!   tan θ_P · (L / h) · front brake share, front anti-lift (drive) = tan θ_W · L / h; rear
//!   anti-lift (braking) = -tan θ_P · (L / h) · rear share, rear anti-squat = -tan θ_W · L / h.
//! - motion ratio = d(spring length) / d(wheel centre height), wheel rate = k · MR², wheel
//!   damping = c · MR².
//! - link forces: rigid links are two-force members (ball joints both ends) except one that
//!   carries the spring, whose ends then share the spring force; with one spring the upright's
//!   six equilibrium equations give the five link forces and the spring force that hold the
//!   wheel load (tension positive).

use crate::linalg;
use crate::model::{End, Error, Group, LinkKind, Suspension};
use crate::solve::{self, Dof, Pose, Resolved, SMount};
use crate::v3::{self, M3, V3};

/// A spring at one pose.
#[derive(Clone, Debug, PartialEq)]
pub struct SpringOut {
    pub name: String,
    /// The chassis mount and the moving mount.
    pub top: V3,
    pub bottom: V3,
    pub length: f64,
    /// Compression from free length (mm).
    pub compression: f64,
    /// Force from the rate (N, compression positive).
    pub force: f64,
    pub motion_ratio: Option<f64>,
    pub wheel_rate: Option<f64>,
    pub wheel_damping: Option<f64>,
}

/// A link at one pose.
#[derive(Clone, Debug, PartialEq)]
pub struct LinkOut {
    pub name: String,
    /// Its ends, `a` and `b` as the link was drawn.
    pub a: V3,
    pub b: V3,
    pub length: f64,
    /// Axial force under the wheel load (N, tension positive), for rigid links.
    pub force: Option<f64>,
}

/// Everything at one pose.
#[derive(Clone, Debug, PartialEq)]
pub struct PoseOut {
    /// Manipulator position along its path (mm from start).
    pub s: f64,
    /// Wheel centre height change from the design position (mm, bump positive).
    pub travel: f64,
    pub rotation: M3,
    pub translation: V3,
    /// Every point in `Suspension::points` order.
    pub points: Vec<V3>,
    pub wheel_centre: V3,
    pub wheel_axis: V3,
    pub contact_patch: V3,
    pub camber: f64,
    pub toe: f64,
    pub caster: Option<f64>,
    pub kingpin_inclination: Option<f64>,
    pub scrub_radius: Option<f64>,
    pub trail: Option<f64>,
    /// Lower and upper virtual ball joints.
    pub kingpin: Option<(V3, V3)>,
    pub roll_centre_height: Option<f64>,
    pub front_ic: Option<V3>,
    pub side_ic: Option<V3>,
    /// Front: anti-dive; rear: anti-lift (braking), %.
    pub anti_brake: Option<f64>,
    /// Front: anti-lift; rear: anti-squat (drive), %.
    pub anti_drive: Option<f64>,
    pub springs: Vec<SpringOut>,
    pub links: Vec<LinkOut>,
    /// The spring force the wheel load needs for equilibrium (one spring only).
    pub spring_force_needed: Option<f64>,
}

/// A ball joint over the sweep.
#[derive(Clone, Debug, PartialEq)]
pub struct JointOut {
    pub link: String,
    /// 0: the link's `a` end, 1: its `b` end.
    pub end: usize,
    pub point: String,
    /// The body the stud is bolted to.
    pub body: Group,
    /// The stud direction used (from the ball into the body, design position).
    pub stud: V3,
    /// The direction that centres the articulation (most travel).
    pub stud_travel: V3,
    /// The load direction at the design position (strongest), when forces are known.
    pub stud_strength: Option<V3>,
    pub from_user: bool,
    pub cone: f64,
    /// Articulation at each pose (deg).
    pub articulation: Vec<f64>,
    pub max_articulation: f64,
    /// cone - max articulation (negative: it binds).
    pub margin: f64,
    pub binds: bool,
    /// Angle between the joint load and the stud axis at each pose (deg; 0 = all along the
    /// stud, 90 = all across it).
    pub load_angle: Vec<Option<f64>>,
    pub load_angle_design: Option<f64>,
    /// The stud's tilt from the horizontal plane and its plan-view direction from +Y (deg).
    pub elevation: f64,
    pub azimuth: f64,
}

/// A whole sweep.
#[derive(Clone, Debug, PartialEq)]
pub struct Sweep {
    pub dof: Dof,
    pub design: PoseOut,
    pub poses: Vec<PoseOut>,
    pub joints: Vec<JointOut>,
    pub warnings: Vec<String>,
    /// Why the sweep ended before the path's end.
    pub stopped: Option<String>,
}

/// Solves the suspension along its manipulator's path.
pub fn sweep(s: &Suspension) -> Result<Sweep, Error> {
    let r = solve::resolve(s)?;
    let dof = solve::dof(s)?;
    let poses = solve::poses(s, &r)?;
    let mut warnings = Vec::new();
    if !dof.redundant.is_empty() {
        warnings.push(dof.summary());
    }
    if r.springs.len() != 1 {
        warnings.push(format!("link forces need exactly one spring to carry the wheel load ({} given)", r.springs.len()));
    }
    let design = pose_out(s, &r, r.s0, &poses.design);
    let outs: Vec<PoseOut> = poses.at.iter().map(|(sv, p)| pose_out(s, &r, *sv, p)).collect();
    let mut all: Vec<(&Pose, &PoseOut)> = poses.at.iter().map(|(_, p)| p).zip(&outs).collect();
    all.push((&poses.design, &design));
    let joints = joints(s, &r, &all, outs.len());
    for j in &joints {
        if j.binds {
            warnings.push(format!("ball joint {} ({}) binds: {:.1}° needed, {:.1}° available", j.link, j.point, j.max_articulation, j.cone));
        }
    }
    for p in &outs {
        for sp in &p.springs {
            if sp.compression < 0.0 {
                warnings.push(format!("spring {} is longer than its free length at {:.1} mm travel", sp.name, p.travel));
                break;
            }
        }
    }
    warnings.dedup();
    Ok(Sweep { dof, design, poses: outs, joints, warnings, stopped: poses.stopped })
}

/// The instantaneous wheel-travel twist: (ω, velocity of the wheel centre), scaled so the
/// wheel centre rises 1 mm. `None` at a dead point.
fn travel_twist(r: &Resolved, pose: &Pose) -> Option<(V3, V3)> {
    let c = pose.world(r.moving[r.wc]);
    let mut rows: Vec<Vec<f64>> = Vec::new();
    let mut rhs = Vec::new();
    for l in &r.rigid {
        let w = pose.world(r.moving[l.m]);
        let e = v3::unit(v3::sub(w, pose.fixed[l.f]))?;
        let rc = v3::cross(v3::sub(w, c), e);
        rows.push(vec![rc[0], rc[1], rc[2], e[0], e[1], e[2]]);
        rhs.push(0.0);
    }
    rows.push(vec![0.0, 0.0, 0.0, 0.0, 0.0, 1.0]);
    rhs.push(1.0);
    // Least squares (normal equations) so redundant links are fine.
    let a = linalg::normal(&rows, 6);
    let b: Vec<f64> = (0..6).map(|p| rows.iter().zip(&rhs).map(|(row, y)| row[p] * y).sum()).collect();
    let x = linalg::solve(&a, &b)?;
    Some(([x[0], x[1], x[2]], [x[3], x[4], x[5]]))
}

fn velocity(tw: &(V3, V3), c: V3, q: V3) -> V3 {
    v3::add(v3::cross(tw.0, v3::sub(q, c)), tw.1)
}

/// The middle of the closest points between two lines.
fn closest(p1: V3, d1: V3, p2: V3, d2: V3) -> Option<V3> {
    let w = v3::sub(p1, p2);
    let (a, b, c, d, e) = (v3::dot(d1, d1), v3::dot(d1, d2), v3::dot(d2, d2), v3::dot(d1, w), v3::dot(d2, w));
    let den = a * c - b * b;
    if !(den.abs() > 1e-12 * a * c) {
        return None;
    }
    let s = (b * e - c * d) / den;
    let t = (a * e - b * d) / den;
    Some(v3::scale(v3::add(v3::add(p1, v3::scale(d1, s)), v3::add(p2, v3::scale(d2, t))), 0.5))
}

fn deg(x: f64) -> f64 {
    x.to_degrees()
}

fn pose_out(s: &Suspension, r: &Resolved, sv: f64, pose: &Pose) -> PoseOut {
    let wc = pose.world(r.moving[r.wc]);
    let a = v3::mul(&pose.r, r.axis);
    let side = r.side;
    let camber = deg((-a[2]).clamp(-1.0, 1.0).asin());
    let f = v3::scale(v3::cross(a, v3::Z), side);
    let toe = deg(-side * f[1].atan2(f[0]));
    let down = v3::unit(v3::add(v3::scale(v3::Z, -1.0), v3::scale(a, a[2]))).unwrap_or([0.0, 0.0, -1.0]);
    let cp = v3::add(wc, v3::scale(down, r.radius));
    let points: Vec<V3> = r
        .slot
        .iter()
        .map(|(g, i)| match g {
            Group::Fixed => pose.fixed.get(*i).copied().unwrap_or_default(),
            Group::Moving => r.moving.get(*i).map(|m| pose.world(*m)).unwrap_or_default(),
        })
        .collect();
    let line = |k: usize| r.rigid.get(k).map(|l| (pose.fixed[l.f], v3::sub(pose.world(r.moving[l.m]), pose.fixed[l.f])));
    let vbj = |pair: [usize; 2]| match (line(pair[0]), line(pair[1])) {
        (Some((p1, d1)), Some((p2, d2))) => closest(p1, d1, p2, d2),
        _ => None,
    };
    let kp = r.kingpin.and_then(|(up, lo)| Some((vbj(lo)?, vbj(up)?)));
    let (mut caster, mut kpi, mut scrub, mut trail) = (None, None, None, None);
    if let Some((lo, up)) = kp
        && let Some(k) = v3::unit(v3::sub(up, lo))
    {
        let k = if k[2] < 0.0 { v3::scale(k, -1.0) } else { k };
        caster = Some(deg((-k[0]).atan2(k[2])));
        kpi = Some(deg((-side * k[1]).atan2(k[2])));
        if k[2].abs() > 1e-9 {
            let g = v3::add(lo, v3::scale(k, (cp[2] - lo[2]) / k[2]));
            scrub = Some(side * (cp[1] - g[1]));
            trail = Some(g[0] - cp[0]);
        }
    }
    let tw = travel_twist(r, pose);
    let mut out = PoseOut {
        s: sv,
        travel: wc[2] - r.moving[r.wc][2],
        rotation: pose.r,
        translation: pose.t,
        points,
        wheel_centre: wc,
        wheel_axis: a,
        contact_patch: cp,
        camber,
        toe,
        caster,
        kingpin_inclination: kpi,
        scrub_radius: scrub,
        trail,
        kingpin: kp,
        roll_centre_height: None,
        front_ic: None,
        side_ic: None,
        anti_brake: None,
        anti_drive: None,
        springs: Vec::new(),
        links: Vec::new(),
        spring_force_needed: None,
    };
    if let Some(tw) = &tw {
        let vp = velocity(tw, wc, cp);
        if vp[2].abs() > 1e-9 {
            out.roll_centre_height = Some(cp[1] * vp[1] / vp[2]);
        }
        let (w, vc) = *tw;
        let ww = v3::dot(w, w);
        if ww > 1e-18 {
            let axis_pt = v3::add(wc, v3::scale(v3::cross(w, vc), 1.0 / ww));
            if w[0].abs() > 1e-12 {
                out.front_ic = Some(v3::add(axis_pt, v3::scale(w, (cp[0] - axis_pt[0]) / w[0])));
            }
            if w[1].abs() > 1e-12 {
                out.side_ic = Some(v3::add(axis_pt, v3::scale(w, (cp[1] - axis_pt[1]) / w[1])));
            }
        }
        if let Some(v) = &s.vehicle
            && vp[2].abs() > 1e-9
        {
            let lh = v.wheelbase / v.cg_height;
            let tan_p = vp[0] / vp[2];
            let tan_w = vc[0] / vc[2].max(1e-12);
            match v.axle {
                crate::model::Axle::Front => {
                    out.anti_brake = Some(100.0 * tan_p * lh * v.brake_front);
                    out.anti_drive = Some(100.0 * tan_w * lh);
                }
                crate::model::Axle::Rear => {
                    out.anti_brake = Some(-100.0 * tan_p * lh * (1.0 - v.brake_front));
                    out.anti_drive = Some(-100.0 * tan_w * lh);
                }
            }
        }
    }
    for sp in &r.springs {
        let top = pose.fixed[sp.top];
        let bottom = solve::mount_pos(&pose.fixed, &r.moving, &r.rigid, sp.mount, &pose.r, pose.t);
        let length = v3::dist(top, bottom);
        let mr = tw.as_ref().and_then(|tw| {
            let vb = match sp.mount {
                SMount::Moving(i) => velocity(tw, wc, pose.world(r.moving[i])),
                SMount::OnLink(k, t) => {
                    let l = r.rigid.get(k)?;
                    v3::scale(velocity(tw, wc, pose.world(r.moving[l.m])), t)
                }
            };
            Some(v3::dot(v3::unit(v3::sub(bottom, top))?, vb).abs())
        });
        out.springs.push(SpringOut {
            name: s.links.get(sp.link).map(|l| l.name.clone()).unwrap_or_default(),
            top,
            bottom,
            length,
            compression: sp.free_length - length,
            force: sp.rate * (sp.free_length - length),
            motion_ratio: mr,
            wheel_rate: mr.map(|m| sp.rate * m * m),
            wheel_damping: mr.and_then(|m| sp.damping.map(|c| c * m * m)),
        });
    }
    let forces = link_forces(s, r, pose, wc, cp);
    for l in &s.links {
        let end = |m: &crate::model::Mount| match m {
            crate::model::Mount::Point(n) => s.points.iter().position(|p| &p.name == n).and_then(|i| out.points.get(i).copied()).unwrap_or_default(),
            crate::model::Mount::OnLink { .. } => out.springs.iter().find(|sp| sp.name == l.name).map(|sp| sp.bottom).unwrap_or_default(),
        };
        let (pa, pb) = (end(&l.a), end(&l.b));
        let ri = r.rigid.iter().position(|k| s.links.get(k.link).is_some_and(|k| k.name == l.name));
        let force = match (&forces, ri) {
            (Some((t, _)), Some(i)) => t.get(i).copied(),
            _ => None,
        };
        out.links.push(LinkOut { name: l.name.clone(), a: pa, b: pb, length: v3::dist(pa, pb), force });
    }
    out.spring_force_needed = forces.map(|(_, sigma)| sigma);
    out
}

/// Link tensions (rigid order) and the spring force that hold the wheel load at this pose.
fn link_forces(s: &Suspension, r: &Resolved, pose: &Pose, c: V3, cp: V3) -> Option<(Vec<f64>, f64)> {
    let [sp] = r.springs.as_slice() else { return None };
    if r.rigid.len() != 5 {
        return None;
    }
    let top = pose.fixed[sp.top];
    let bottom = solve::mount_pos(&pose.fixed, &r.moving, &r.rigid, sp.mount, &pose.r, pose.t);
    let sh = v3::unit(v3::sub(bottom, top))?;
    // Columns: unit loads on the upright, [force; moment about c].
    let col = |f: V3, at: V3| {
        let m = v3::cross(v3::sub(at, c), f);
        [f[0], f[1], f[2], m[0], m[1], m[2]]
    };
    let mut cols: Vec<[f64; 6]> = Vec::new();
    for l in &r.rigid {
        let w = pose.world(r.moving[l.m]);
        let e = v3::unit(v3::sub(w, pose.fixed[l.f]))?;
        cols.push(col(v3::scale(e, -1.0), w));
    }
    cols.push(match sp.mount {
        SMount::Moving(i) => col(sh, pose.world(r.moving[i])),
        SMount::OnLink(k, t) => col(v3::scale(sh, t), pose.world(r.moving[r.rigid.get(k)?.m])),
    });
    let a: Vec<Vec<f64>> = (0..6).map(|row| cols.iter().map(|cl| cl[row]).collect()).collect();
    let load = col(s.wheel_load, cp);
    let b: Vec<f64> = load.iter().map(|v| -v).collect();
    let x = linalg::solve(&a, &b)?;
    let sigma = *x.last()?;
    Some((x[..5].to_vec(), sigma))
}

/// The direction minimising the largest angle to `dirs` (the centre of the smallest cone
/// holding them): Bădoiu–Clarkson iteration on the sphere, then a local refinement.
pub fn cone_centre(dirs: &[V3]) -> Option<V3> {
    let mut s = v3::unit(dirs.iter().fold([0.0; 3], |acc, d| v3::add(acc, *d)))?;
    let far = |s: V3| dirs.iter().copied().max_by(|a, b| v3::angle(s, *a).total_cmp(&v3::angle(s, *b)));
    for i in 0..3000 {
        let f = far(s)?;
        s = v3::unit(v3::add(s, v3::scale(v3::sub(f, s), 1.0 / (i as f64 + 2.0))))?;
    }
    // Refine: small moves towards the farthest direction while the worst angle drops.
    let worst = |s: V3| dirs.iter().map(|d| v3::angle(s, *d)).fold(0.0, f64::max);
    let mut step = 1e-3;
    let mut guard = 0;
    while step > 1e-9 && guard < 20_000 {
        guard += 1;
        let f = far(s)?;
        let t = v3::slerp(s, f, step);
        if worst(t) < worst(s) { s = t } else { step *= 0.5 }
    }
    Some(s)
}

fn joints(s: &Suspension, r: &Resolved, all: &[(&Pose, &PoseOut)], n_sweep: usize) -> Vec<JointOut> {
    let mut out = Vec::new();
    let spring_on = |k: usize| {
        r.springs.iter().find_map(|sp| match sp.mount {
            SMount::OnLink(rk, t) if rk == k => Some(t),
            _ => None,
        })
    };
    for (k, l) in r.rigid.iter().enumerate() {
        let Some(link) = s.links.get(l.link) else { continue };
        let LinkKind::Rigid { ends, .. } = &link.kind else { continue };
        for (end_i, end) in ends.iter().enumerate() {
            let End::Ball(bj) = end else { continue };
            let at_fixed = (end_i == 0) == l.a_fixed;
            let point_name = match if end_i == 0 { &link.a } else { &link.b } {
                crate::model::Mount::Point(n) => n.clone(),
                m => m.label(),
            };
            // Per pose: the aligned direction (along the link, away from it) and the load line,
            // both in the stud body's frame.
            let mut dirs = Vec::new();
            let mut loads: Vec<Option<V3>> = Vec::new();
            for (pose, po) in all {
                let w = pose.world(r.moving[l.m]);
                let Some(e) = v3::unit(v3::sub(w, pose.fixed[l.f])) else { continue };
                let tension = po.links.iter().find(|lo| lo.name == link.name).and_then(|lo| lo.force);
                let sigma = po.spring_force_needed;
                let spring_dir = r.springs.first().and_then(|sp| {
                    let top = pose.fixed[sp.top];
                    let bottom = solve::mount_pos(&pose.fixed, &r.moving, &r.rigid, sp.mount, &pose.r, pose.t);
                    v3::unit(v3::sub(bottom, top))
                });
                let load = match (tension, sigma, spring_on(k), spring_dir) {
                    (Some(t), Some(sg), Some(frac), Some(sh)) if at_fixed => Some(v3::add(v3::scale(e, t), v3::scale(sh, (1.0 - frac) * sg))),
                    (Some(t), Some(sg), Some(frac), Some(sh)) => Some(v3::add(v3::scale(e, -t), v3::scale(sh, frac * sg))),
                    (Some(t), _, None, _) => Some(v3::scale(e, t)),
                    _ => None,
                };
                if at_fixed {
                    dirs.push(v3::scale(e, -1.0));
                    loads.push(load);
                } else {
                    dirs.push(v3::mul_t(&pose.r, e));
                    loads.push(load.map(|f| v3::mul_t(&pose.r, f)));
                }
            }
            let Some(travel) = cone_centre(&dirs[..n_sweep.min(dirs.len())]).or_else(|| cone_centre(&dirs)) else { continue };
            let design_load =
                loads.last().copied().flatten().and_then(v3::unit).map(|d| if v3::dot(d, travel) < 0.0 { v3::scale(d, -1.0) } else { d });
            let strength = design_load.or_else(|| dirs.last().copied());
            let worst = |st: V3| dirs[..n_sweep.min(dirs.len())].iter().map(|d| deg(v3::angle(st, *d))).fold(0.0, f64::max);
            let (stud, from_user) = match bj.stud.and_then(v3::unit) {
                Some(u) => (u, true),
                None => {
                    let mut w = s.strength_weight;
                    let mut st = travel;
                    if let Some(target) = strength {
                        loop {
                            let cand = v3::slerp(travel, target, w);
                            if worst(cand) <= bj.cone_deg - 1.0 || w < 1e-3 {
                                st = if worst(cand) <= bj.cone_deg - 1.0 { cand } else { travel };
                                break;
                            }
                            w *= 0.5;
                        }
                    }
                    (st, false)
                }
            };
            let articulation: Vec<f64> = dirs[..n_sweep.min(dirs.len())].iter().map(|d| deg(v3::angle(stud, *d))).collect();
            let max_articulation = articulation.iter().copied().fold(0.0, f64::max);
            let line_angle = |f: V3| {
                let a = deg(v3::angle(stud, f));
                a.min(180.0 - a)
            };
            let load_angle: Vec<Option<f64>> = loads[..n_sweep.min(loads.len())].iter().map(|f| f.and_then(v3::unit).map(line_angle)).collect();
            out.push(JointOut {
                link: link.name.clone(),
                end: end_i,
                point: point_name,
                body: if at_fixed { Group::Fixed } else { Group::Moving },
                stud,
                stud_travel: travel,
                stud_strength: design_load,
                from_user,
                cone: bj.cone_deg,
                margin: bj.cone_deg - max_articulation,
                binds: max_articulation > bj.cone_deg,
                articulation,
                max_articulation,
                load_angle,
                load_angle_design: loads.last().copied().flatten().and_then(v3::unit).map(line_angle),
                elevation: deg(stud[2].clamp(-1.0, 1.0).asin()),
                azimuth: deg(stud[0].atan2(stud[1])),
            });
        }
    }
    out
}

/// The design-position outputs only (no sweep): quick numbers while editing.
pub fn design(s: &Suspension) -> Result<PoseOut, Error> {
    let r = solve::resolve(s)?;
    solve::dof(s)?.check()?;
    Ok(pose_out(s, &r, r.s0, &Pose::design(&r)))
}
