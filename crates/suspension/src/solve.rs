//! The kinematic solver.
//!
//! Unknowns: the moving group's pose, a rotation `R` and translation `t` (a moving point at
//! design position `m` is at `R m + t`). Equations: each rigid link keeps its design length
//! (`|R m + t - f| - L = 0`), and the manipulator fixes the one motion the links leave (a
//! moving point's progress along the path, or, when it moves a fixed point, the wheel centre's
//! height). Five independent links plus the manipulator make six equations in six unknowns.
//!
//! Each solve is a Levenberg–Marquardt iteration on the pose increment `(ω, δt)` (a rotation
//! vector about the current wheel centre and a translation): the Jacobian row of a link is
//! `[((w - c) × e)ᵀ, eᵀ]` with `e` the link's unit direction, `w` its moving end, `c` the wheel
//! centre. The sweep is a continuation: from the design pose out to the path's start, then step
//! by step to its end, halving a step that fails to converge or jumps branch.

use crate::linalg;
use crate::model::{Error, Group, LinkKind, Mount, Suspension, Target, invalid};
use crate::model::{MAX_STEPS, check_pos};
use crate::v3::{self, M3, V3};

/// A rigid link resolved to group indices.
#[derive(Clone, Debug)]
pub(crate) struct RLink {
    /// Index into `Suspension::links`.
    pub link: usize,
    /// Fixed and moving point (indices into `Resolved::fixed` / `::moving`).
    pub f: usize,
    pub m: usize,
    /// Whether the link's `a` end is the fixed one.
    pub a_fixed: bool,
    pub len: f64,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum SMount {
    Moving(usize),
    /// On rigid link `r` (index into `Resolved::rigid`) at `t` from its fixed end.
    OnLink(usize, f64),
}

#[derive(Clone, Debug)]
pub(crate) struct RSpring {
    pub link: usize,
    pub top: usize,
    pub mount: SMount,
    pub rate: f64,
    pub free_length: f64,
    pub damping: Option<f64>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum RTarget {
    Moving(usize),
    Fixed(usize),
}

/// The suspension with names resolved and checked.
#[derive(Clone, Debug)]
pub(crate) struct Resolved {
    pub fixed: Vec<V3>,
    pub moving: Vec<V3>,
    /// For each `Suspension::points` entry: its group and index there.
    pub slot: Vec<(Group, usize)>,
    pub rigid: Vec<RLink>,
    pub springs: Vec<RSpring>,
    pub wc: usize,
    pub axis: V3,
    pub radius: f64,
    pub target: RTarget,
    pub start: V3,
    pub u: V3,
    pub path_len: f64,
    pub steps: usize,
    /// The manipulator's value at the design position.
    pub s0: f64,
    pub kingpin: Option<([usize; 2], [usize; 2])>,
    /// Lever length that scales rotations against translations (mm).
    pub lever: f64,
    /// +1 for a left corner (wheel centre at y ≥ 0), -1 for a right one.
    pub side: f64,
}

/// How constrained the moving group is.
#[derive(Clone, Debug, PartialEq)]
pub struct Dof {
    /// Rigid links.
    pub links: usize,
    /// Independent constraints they make (the Jacobian's rank at the design position).
    pub rank: usize,
    /// Free motions left: 6 - rank. A suspension wants exactly 1 (wheel travel).
    pub free: usize,
    /// Links that repeat what earlier links already fix.
    pub redundant: Vec<String>,
}

impl Dof {
    /// `Ok` with one free motion, else the error naming what to add or remove.
    pub fn check(&self) -> Result<(), Error> {
        match self.free {
            1 => Ok(()),
            0 => Err(Error::OverConstrained { remove: self.links.saturating_sub(5).max(1), redundant: self.redundant.clone() }),
            free => Err(Error::UnderConstrained { free, add: free - 1, redundant: self.redundant.clone() }),
        }
    }
    pub fn summary(&self) -> String {
        match self.check() {
            Ok(()) if self.redundant.is_empty() => format!("{} links, 1 free motion: wheel travel", self.links),
            Ok(()) => {
                format!("{} links, 1 free motion; redundant (over-constrained, they bind with any error): {}", self.links, self.redundant.join(", "))
            }
            Err(e) => e.to_string(),
        }
    }
}

pub(crate) fn resolve(s: &Suspension) -> Result<Resolved, Error> {
    let mut fixed = Vec::new();
    let mut moving = Vec::new();
    let mut slot = Vec::new();
    for (i, p) in s.points.iter().enumerate() {
        if p.name.trim().is_empty() {
            return Err(invalid("a point needs a name"));
        }
        if s.points[..i].iter().any(|q| q.name == p.name) {
            return Err(invalid(format!("two points are named `{}`", p.name)));
        }
        check_pos(p)?;
        match p.group {
            Group::Fixed => {
                slot.push((Group::Fixed, fixed.len()));
                fixed.push(p.pos);
            }
            Group::Moving => {
                slot.push((Group::Moving, moving.len()));
                moving.push(p.pos);
            }
        }
    }
    let find = |n: &str| s.points.iter().position(|p| p.name == n).and_then(|i| slot.get(i).copied());
    let mut rigid = Vec::new();
    for (li, l) in s.links.iter().enumerate() {
        if s.links[..li].iter().any(|k| k.name == l.name) {
            return Err(invalid(format!("two links are named `{}`", l.name)));
        }
        s.check_link(l)?;
        if let (LinkKind::Rigid { .. }, Mount::Point(a), Mount::Point(b)) = (&l.kind, &l.a, &l.b) {
            let (Some(ga), Some(gb)) = (find(a), find(b)) else { return Err(invalid(format!("link `{}`: no such point", l.name))) };
            let (f, m, a_fixed) = match (ga, gb) {
                ((Group::Fixed, f), (Group::Moving, m)) => (f, m, true),
                ((Group::Moving, m), (Group::Fixed, f)) => (f, m, false),
                _ => return Err(invalid(format!("link `{}` must join a fixed and a moving point", l.name))),
            };
            let len = v3::dist(fixed[f], moving[m]);
            if !(len > 1e-6) {
                return Err(invalid(format!("link `{}` has no length: its points coincide", l.name)));
            }
            rigid.push(RLink { link: li, f, m, a_fixed, len });
        }
    }
    let wc = match find(&s.wheel.centre) {
        Some((Group::Moving, i)) => i,
        Some(_) => return Err(invalid(format!("the wheel centre `{}` must be a moving point", s.wheel.centre))),
        None => return Err(invalid(format!("no wheel centre point `{}`", s.wheel.centre))),
    };
    let axis = v3::unit(s.wheel.axis).filter(|a| v3::finite(*a)).ok_or_else(|| invalid("the wheel axis must be a non-zero vector"))?;
    if !(s.wheel.radius > 1.0 && s.wheel.radius < 5000.0) {
        return Err(invalid("the tyre radius must be 1..5000 mm"));
    }
    let side = if moving[wc][1] >= 0.0 { 1.0 } else { -1.0 };
    let mut springs = Vec::new();
    for (li, l) in s.links.iter().enumerate() {
        let LinkKind::Spring(sp) = &l.kind else { continue };
        let mount_of = |m: &Mount| -> Result<Option<SMount>, Error> {
            Ok(match m {
                Mount::Point(n) => match find(n) {
                    Some((Group::Moving, i)) => Some(SMount::Moving(i)),
                    Some((Group::Fixed, _)) => None,
                    None => return Err(invalid(format!("spring `{}`: no point `{n}`", l.name))),
                },
                Mount::OnLink { link, t } => {
                    let r = rigid.iter().position(|r| s.links.get(r.link).is_some_and(|k| &k.name == link));
                    let r = r.ok_or_else(|| invalid(format!("spring `{}`: no rigid link `{link}`", l.name)))?;
                    Some(SMount::OnLink(r, *t))
                }
            })
        };
        let top_of = |m: &Mount| match m {
            Mount::Point(n) => match find(n) {
                Some((Group::Fixed, i)) => Some(i),
                _ => None,
            },
            Mount::OnLink { .. } => None,
        };
        let (top, mount) = match (top_of(&l.a), mount_of(&l.b)?, top_of(&l.b), mount_of(&l.a)?) {
            (Some(top), Some(m), _, _) => (top, m),
            (_, _, Some(top), Some(m)) => (top, m),
            _ => return Err(invalid(format!("spring `{}` needs one end on a fixed point and one that moves", l.name))),
        };
        let design_len = v3::dist(fixed[top], mount_pos(&fixed, &moving, &rigid, mount, &v3::IDENTITY, [0.0; 3]));
        let free_length = match (sp.free_length, sp.preload) {
            (Some(f), _) => f,
            (None, Some(p)) => design_len + p / sp.rate,
            (None, None) => design_len,
        };
        if !(free_length > 0.0) {
            return Err(invalid(format!("spring `{}`: the preload makes the free length negative", l.name)));
        }
        springs.push(RSpring { link: li, top, mount, rate: sp.rate, free_length, damping: sp.damping });
    }
    let man = &s.manipulator;
    let target = match (&man.target, find(man.target.point())) {
        (Target::Moving(_), Some((Group::Moving, i))) => RTarget::Moving(i),
        (Target::Fixed(_), Some((Group::Fixed, i))) => RTarget::Fixed(i),
        (Target::Moving(n), Some(_)) => return Err(invalid(format!("the manipulator drives `{n}` as a moving point, but it is fixed"))),
        (Target::Fixed(n), Some(_)) => return Err(invalid(format!("the manipulator moves `{n}` as a fixed point, but it is moving"))),
        (t, None) => return Err(invalid(format!("the manipulator's point `{}` doesn't exist", t.point()))),
    };
    if !(v3::finite(man.start) && v3::finite(man.end)) || man.start.iter().chain(&man.end).any(|c| c.abs() > crate::model::MAX_COORD) {
        return Err(invalid("the manipulator's start and end must be finite points"));
    }
    let path_len = v3::dist(man.start, man.end);
    let u =
        v3::unit(v3::sub(man.end, man.start)).filter(|_| path_len > 1e-6).ok_or_else(|| invalid("the manipulator's start and end must differ"))?;
    if man.steps == 0 || man.steps > MAX_STEPS {
        return Err(invalid(format!("the manipulator's steps must be 1..{MAX_STEPS}")));
    }
    let s0 = match target {
        RTarget::Moving(i) => v3::dot(v3::sub(moving[i], man.start), u),
        RTarget::Fixed(i) => v3::dot(v3::sub(fixed[i], man.start), u),
    };
    let kingpin = match &s.kingpin {
        None => None,
        Some(k) => {
            let idx = |n: &String| {
                rigid
                    .iter()
                    .position(|r| s.links.get(r.link).is_some_and(|l| &l.name == n))
                    .ok_or_else(|| invalid(format!("kingpin: no rigid link `{n}`")))
            };
            Some(([idx(&k.upper[0])?, idx(&k.upper[1])?], [idx(&k.lower[0])?, idx(&k.lower[1])?]))
        }
    };
    if !v3::finite(s.wheel_load) || s.wheel_load.iter().any(|c| c.abs() > 1e8) {
        return Err(invalid("the wheel load must be finite (N)"));
    }
    if !(0.0..=1.0).contains(&s.strength_weight) {
        return Err(invalid("the strength weight must be 0..1"));
    }
    if let Some(v) = &s.vehicle
        && !(v.wheelbase > 0.0 && v.cg_height > 0.0 && (0.0..=1.0).contains(&v.brake_front) && v.wheelbase.is_finite() && v.cg_height.is_finite())
    {
        return Err(invalid("vehicle: wheelbase and CG height must be above 0, the front brake share 0..1"));
    }
    let lever = s.wheel.radius.max(100.0);
    Ok(Resolved {
        fixed,
        moving,
        slot,
        rigid,
        springs,
        wc,
        axis,
        radius: s.wheel.radius,
        target,
        start: man.start,
        u,
        path_len,
        steps: man.steps,
        s0,
        kingpin,
        lever,
        side,
    })
}

pub(crate) fn mount_pos(fixed: &[V3], moving: &[V3], rigid: &[RLink], m: SMount, r: &M3, t: V3) -> V3 {
    let world = |p: V3| v3::add(v3::mul(r, p), t);
    match m {
        SMount::Moving(i) => moving.get(i).map(|p| world(*p)).unwrap_or_default(),
        SMount::OnLink(k, frac) => match rigid.get(k) {
            Some(l) => match (fixed.get(l.f), moving.get(l.m)) {
                (Some(f), Some(mm)) => v3::lerp(*f, world(*mm), frac),
                _ => [0.0; 3],
            },
            None => [0.0; 3],
        },
    }
}

/// The DOF count of a suspension's links at the design position.
pub fn dof(s: &Suspension) -> Result<Dof, Error> {
    let r = resolve(s)?;
    Ok(dof_of(s, &r))
}

fn dof_of(s: &Suspension, r: &Resolved) -> Dof {
    let pose = Pose::design(r);
    let c = pose.world(r.moving[r.wc]);
    let mut basis: Vec<[f64; 6]> = Vec::new();
    let mut redundant = Vec::new();
    for l in &r.rigid {
        let row = link_row(r, &pose, l, c).1;
        let mut v = row;
        for b in &basis {
            let d: f64 = v.iter().zip(b).map(|(x, y)| x * y).sum();
            for (x, y) in v.iter_mut().zip(b) {
                *x -= d * y;
            }
        }
        let n = v.iter().map(|x| x * x).sum::<f64>().sqrt();
        let n0 = row.iter().map(|x| x * x).sum::<f64>().sqrt();
        if n > 1e-7 * n0.max(1e-300) && basis.len() < 6 {
            basis.push(v.map(|x| x / n));
        } else {
            redundant.push(s.links.get(l.link).map(|k| k.name.clone()).unwrap_or_default());
        }
    }
    Dof { links: r.rigid.len(), rank: basis.len(), free: 6 - basis.len(), redundant }
}

/// The moving group's pose, and where the fixed points are (the manipulator may move one).
#[derive(Clone, Debug)]
pub(crate) struct Pose {
    pub r: M3,
    pub t: V3,
    pub fixed: Vec<V3>,
}

impl Pose {
    pub fn design(res: &Resolved) -> Pose {
        Pose { r: v3::IDENTITY, t: [0.0; 3], fixed: res.fixed.clone() }
    }
    pub fn world(&self, m: V3) -> V3 {
        v3::add(v3::mul(&self.r, m), self.t)
    }
    /// The increment `x = [ω·lever, δt]` applied about `c`.
    fn apply(&self, x: &[f64], lever: f64, c: V3) -> Pose {
        let w = [x[0] / lever, x[1] / lever, x[2] / lever];
        let rot = v3::rotation(w);
        let t = v3::add(v3::add(v3::mul(&rot, v3::sub(self.t, c)), c), [x[3], x[4], x[5]]);
        Pose { r: v3::matmul(&rot, &self.r), t, fixed: self.fixed.clone() }
    }
}

fn link_row(r: &Resolved, pose: &Pose, l: &RLink, c: V3) -> (f64, [f64; 6]) {
    let w = pose.world(r.moving[l.m]);
    let d = v3::sub(w, pose.fixed[l.f]);
    let len = v3::norm(d);
    let e = v3::unit(d).unwrap_or(v3::X);
    let rc = v3::cross(v3::sub(w, c), e);
    (len - l.len, [rc[0] / r.lever, rc[1] / r.lever, rc[2] / r.lever, e[0], e[1], e[2]])
}

/// The equations at manipulator value `s`: residuals and Jacobian rows.
fn system(r: &Resolved, pose: &Pose, s: f64) -> (Vec<f64>, Vec<Vec<f64>>) {
    let c = pose.world(r.moving[r.wc]);
    let mut res = Vec::with_capacity(r.rigid.len() + 1);
    let mut jac = Vec::with_capacity(r.rigid.len() + 1);
    for l in &r.rigid {
        let (v, row) = link_row(r, pose, l, c);
        res.push(v);
        jac.push(row.to_vec());
    }
    match r.target {
        RTarget::Moving(i) => {
            let w = pose.world(r.moving[i]);
            let rc = v3::cross(v3::sub(w, c), r.u);
            res.push(v3::dot(v3::sub(w, r.start), r.u) - s);
            jac.push(vec![rc[0] / r.lever, rc[1] / r.lever, rc[2] / r.lever, r.u[0], r.u[1], r.u[2]]);
        }
        RTarget::Fixed(_) => {
            // The wheel centre held at its design height.
            res.push(c[2] - r.moving[r.wc][2]);
            jac.push(vec![0.0, 0.0, 0.0, 0.0, 0.0, 1.0]);
        }
    }
    (res, jac)
}

/// Where the manipulated fixed point is at `s` (it moves parallel to the path through its
/// design position).
fn place_fixed(r: &Resolved, pose: &mut Pose, s: f64) {
    if let RTarget::Fixed(i) = r.target
        && let (Some(p), Some(d)) = (pose.fixed.get_mut(i), r.fixed.get(i))
    {
        *p = v3::add(*d, v3::scale(r.u, s - r.s0));
    }
}

const TOL: f64 = 1e-11;

/// Why a solve at one manipulator value failed.
#[derive(Clone, Debug)]
pub(crate) enum Fail {
    /// No pose meets the equations near the last one (the links can't reach).
    NoSolution(f64),
    /// A pose meets them, but the linkage is at a dead point there (the Jacobian is singular).
    Singular,
}

/// Solves for the pose at `s`, starting from `from`.
pub(crate) fn solve_at(r: &Resolved, from: &Pose, s: f64) -> Result<Pose, Fail> {
    let mut pose = from.clone();
    place_fixed(r, &mut pose, s);
    let mut lambda = 1e-9;
    let norm = |v: &[f64]| v.iter().map(|x| x * x).sum::<f64>().sqrt();
    let (mut res, mut jac) = system(r, &pose, s);
    let mut cost = norm(&res);
    for _ in 0..200 {
        if res.iter().all(|v| v.abs() < TOL) {
            let sv = linalg::singular_values(&jac, 6);
            let (lo, hi) = (sv.first().copied().unwrap_or(0.0), sv.last().copied().unwrap_or(0.0));
            if !(lo > 1e-7 * hi.max(1e-300)) {
                return Err(Fail::Singular);
            }
            return Ok(pose);
        }
        if !cost.is_finite() {
            break;
        }
        let a = linalg::normal(&jac, 6);
        let g: Vec<f64> = (0..6).map(|p| jac.iter().zip(&res).map(|(row, ri)| row[p] * ri).sum()).collect();
        let mut accepted = false;
        while lambda < 1e9 {
            let mut m = a.clone();
            for (p, row) in m.iter_mut().enumerate() {
                row[p] += lambda * (row[p].abs() + 1e-12);
            }
            let neg: Vec<f64> = g.iter().map(|v| -v).collect();
            let Some(x) = linalg::solve(&m, &neg) else {
                lambda *= 10.0;
                continue;
            };
            let c = pose.world(r.moving[r.wc]);
            let trial = pose.apply(&x, r.lever, c);
            let (tres, tjac) = system(r, &trial, s);
            let tcost = norm(&tres);
            if tcost < cost || (tcost <= cost && tcost < TOL) {
                pose = trial;
                res = tres;
                jac = tjac;
                cost = tcost;
                lambda = (lambda * 0.1).max(1e-15);
                accepted = true;
                break;
            }
            lambda *= 10.0;
        }
        if !accepted {
            break;
        }
    }
    Err(Fail::NoSolution(cost))
}

/// The rotation between two poses (radians).
fn turn(a: &Pose, b: &Pose) -> f64 {
    // angle of Rbᵀ Ra… via the trace of Ra Rbᵀ.
    let tr: f64 = (0..3).map(|i| v3::dot(a.r[i], b.r[i])).sum();
    ((tr - 1.0) / 2.0).clamp(-1.0, 1.0).acos()
}

/// Moves from `pose` at `s_from` to `s_to`, splitting the step while it fails or jumps more
/// than 5° (another assembly branch).
pub(crate) fn advance(r: &Resolved, pose: &Pose, s_from: f64, s_to: f64, depth: u32) -> Result<Pose, (f64, Fail)> {
    let max_step = 2.0f64.max(r.path_len / 400.0);
    if (s_to - s_from).abs() > max_step && depth == 0 {
        let n = ((s_to - s_from).abs() / max_step).ceil().min(100_000.0) as usize;
        let mut p = pose.clone();
        let mut at = s_from;
        for k in 1..=n {
            let next = s_from + (s_to - s_from) * k as f64 / n as f64;
            p = advance(r, &p, at, next, 1)?;
            at = next;
        }
        return Ok(p);
    }
    match solve_at(r, pose, s_to) {
        Ok(p) if turn(pose, &p) < 5f64.to_radians() => Ok(p),
        Ok(_) | Err(Fail::NoSolution(_)) if depth < 14 => {
            let mid = 0.5 * (s_from + s_to);
            let p = advance(r, pose, s_from, mid, depth + 1)?;
            advance(r, &p, mid, s_to, depth + 1)
        }
        Ok(_) => Err((s_to, Fail::NoSolution(0.0))),
        Err(f) => Err((s_to, f)),
    }
}

/// The poses along the manipulator's path, the design pose, and where (and why) the sweep
/// stopped early.
pub(crate) struct Poses {
    pub design: Pose,
    pub at: Vec<(f64, Pose)>,
    pub stopped: Option<String>,
}

pub(crate) fn poses(s: &Suspension, r: &Resolved) -> Result<Poses, Error> {
    dof_of(s, r).check()?;
    let design = Pose::design(r);
    let samples: Vec<f64> = (0..=r.steps).map(|k| r.path_len * k as f64 / r.steps as f64).collect();
    let why = |at: f64, f: Fail| match f {
        Fail::Singular => format!("the linkage reaches a dead point at {at:.1} mm along the path: the manipulator can't drive it further"),
        Fail::NoSolution(res) => format!("the links can't reach {at:.1} mm along the path: the linkage locks before it (closest miss {res:.3} mm)"),
    };
    let mut out = Poses { design: design.clone(), at: Vec::new(), stopped: None };
    // The design pose itself must be a solution (links take their lengths from it), but the
    // manipulator could sit at a dead point there.
    if let Err(f) = solve_at(r, &design, r.s0) {
        out.stopped = Some(why(r.s0, f));
        return Ok(out);
    }
    // Out from the design position to the start (it may be beyond either end).
    let Some(&first) = samples.first() else { return Ok(out) };
    let mut pose = match advance(r, &design, r.s0, first, 0) {
        Ok(p) => p,
        Err((at, f)) => {
            // Try from the other side: sweep only what can be reached from the design pose.
            out.stopped = Some(why(at, f));
            return Ok(out);
        }
    };
    let mut at = first;
    for &sk in &samples {
        match advance(r, &pose, at, sk, 0) {
            Ok(p) => pose = p,
            Err((where_, f)) => {
                out.stopped = Some(why(where_, f));
                break;
            }
        }
        at = sk;
        out.at.push((sk, pose.clone()));
    }
    Ok(out)
}
