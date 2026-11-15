//! The suspension as data: points in two groups, the links the user draws between them, the
//! wheel, the manipulator that sweeps the motion, and what the outputs need (wheel load,
//! vehicle data, which links make the virtual kingpin).
//!
//! Axes are ISO 8855 vehicle axes: X forward, Y left, Z up; lengths in mm, forces in N, spring
//! rates in N/mm, angles in degrees at the interface. The design position is where the points
//! are given; the moving group's points are rigid with each other (the upright or knuckle).

use crate::v3::{self, V3};
use std::fmt;

/// Which group a point belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    /// Grounded: chassis or subframe hard points.
    Fixed,
    /// Rigid with the other moving points: the upright (knuckle, hub carrier).
    Moving,
}

/// A named point, at its design position.
#[derive(Clone, Debug, PartialEq)]
pub struct Point {
    pub name: String,
    pub group: Group,
    pub pos: V3,
}

/// One end of a rigid link.
#[derive(Clone, Debug, PartialEq)]
pub enum End {
    /// A ball joint: the housing is in the link, its axis along the link (an axial ball joint or
    /// an in-line rod end), and the stud is bolted to the body the point belongs to.
    Ball(BallJoint),
    /// A rubber bushing: no articulation limit is checked (phase 1 treats it as a spherical
    /// joint kinematically, like a ball joint).
    Bushing,
}

/// A ball joint's limits and size.
#[derive(Clone, Debug, PartialEq)]
pub struct BallJoint {
    /// The articulation available: the cone's half-angle about the housing axis, degrees.
    pub cone_deg: f64,
    /// The stud's direction from the ball into the body it is bolted to, in the design
    /// position. `None`: the optimiser chooses it.
    pub stud: Option<V3>,
    /// The ball's diameter (mm), for the solids.
    pub ball_diameter: f64,
    /// The stud's length (mm), for the solids.
    pub stud_length: f64,
}

impl Default for BallJoint {
    fn default() -> Self {
        BallJoint { cone_deg: 25.0, stud: None, ball_diameter: 22.0, stud_length: 40.0 }
    }
}

/// A spring (and optional damper) between two points or a point and a link.
#[derive(Clone, Debug, PartialEq)]
pub struct Spring {
    /// Rate, N/mm (> 0).
    pub rate: f64,
    /// Free length (mm). With `preload` instead, the free length is the design length plus
    /// preload / rate. With both, `free_length` is used.
    pub free_length: Option<f64>,
    /// The spring's force at the design position (N, compression positive).
    pub preload: Option<f64>,
    /// Damping coefficient of a coaxial damper (N·s/mm).
    pub damping: Option<f64>,
    /// Coil mean diameter and wire diameter (mm), for the solid.
    pub coil_diameter: f64,
    pub wire_diameter: f64,
}

impl Default for Spring {
    fn default() -> Self {
        Spring { rate: 60.0, free_length: None, preload: Some(3000.0), damping: None, coil_diameter: 90.0, wire_diameter: 12.0 }
    }
}

/// What a link is.
#[derive(Clone, Debug, PartialEq)]
pub enum LinkKind {
    /// A rigid link (fixed length) between a fixed and a moving point, with an end at each
    /// (`ends[0]` at `a`, `ends[1]` at `b`).
    Rigid { ends: [End; 2], diameter: f64 },
    /// A spring/damper: not a constraint; its length, motion ratio and force are reported.
    Spring(Spring),
}

/// Where a link end attaches.
#[derive(Clone, Debug, PartialEq)]
pub enum Mount {
    /// At a point, by name.
    Point(String),
    /// On a rigid link, at the fraction `t` of the way from its fixed end to its moving end
    /// (spring ends only: a spring on a lower control arm).
    OnLink { link: String, t: f64 },
}

impl Mount {
    pub fn point(name: &str) -> Mount {
        Mount::Point(name.to_string())
    }
    pub fn label(&self) -> String {
        match self {
            Mount::Point(n) => n.clone(),
            Mount::OnLink { link, t } => format!("{link} at {t}"),
        }
    }
}

/// A link the user drew between two points.
#[derive(Clone, Debug, PartialEq)]
pub struct Link {
    pub name: String,
    pub a: Mount,
    pub b: Mount,
    pub kind: LinkKind,
}

impl Link {
    /// A rigid link with ball joints at both ends.
    pub fn ball_ball(name: &str, a: &str, b: &str) -> Link {
        Link {
            name: name.into(),
            a: Mount::point(a),
            b: Mount::point(b),
            kind: LinkKind::Rigid { ends: [End::Ball(BallJoint::default()), End::Ball(BallJoint::default())], diameter: 20.0 },
        }
    }
    /// A rigid link with a bushing at `a` (normally the chassis end) and a ball joint at `b`.
    pub fn bushing_ball(name: &str, a: &str, b: &str) -> Link {
        Link {
            name: name.into(),
            a: Mount::point(a),
            b: Mount::point(b),
            kind: LinkKind::Rigid { ends: [End::Bushing, End::Ball(BallJoint::default())], diameter: 20.0 },
        }
    }
    pub fn spring(name: &str, a: Mount, b: Mount, spring: Spring) -> Link {
        Link { name: name.into(), a, b, kind: LinkKind::Spring(spring) }
    }
    pub fn is_rigid(&self) -> bool {
        matches!(self.kind, LinkKind::Rigid { .. })
    }
}

/// The wheel carried by the moving group.
#[derive(Clone, Debug, PartialEq)]
pub struct Wheel {
    /// The moving point at the wheel centre.
    pub centre: String,
    /// The spin axis in the design position, pointing outboard (need not be unit length).
    pub axis: V3,
    /// Loaded tyre radius (mm).
    pub radius: f64,
}

/// What the manipulator drives.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    /// A moving point's progress along the path (wheel travel: the wheel centre from droop to
    /// bump). The point follows its own arc; its position along the path is what is driven.
    Moving(String),
    /// A fixed point moved along the path direction (a steering rack's inner tie-rod point),
    /// the wheel centre held at its design height.
    Fixed(String),
}

impl Target {
    pub fn point(&self) -> &str {
        match self {
            Target::Moving(n) | Target::Fixed(n) => n,
        }
    }
}

/// A driver sweeping the linkage between two points.
#[derive(Clone, Debug, PartialEq)]
pub struct Manipulator {
    pub target: Target,
    pub start: V3,
    pub end: V3,
    /// Intervals between start and end (poses = steps + 1).
    pub steps: usize,
}

/// Which axle the corner is on, for the anti features.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axle {
    Front,
    Rear,
}

/// Vehicle data for anti-dive / anti-squat.
#[derive(Clone, Debug, PartialEq)]
pub struct Vehicle {
    pub axle: Axle,
    /// Wheelbase (mm).
    pub wheelbase: f64,
    /// Centre of gravity height (mm above ground).
    pub cg_height: f64,
    /// Share of the braking force on the front axle (0..1).
    pub brake_front: f64,
}

/// The two link pairs whose virtual ball joints (the closest points between each pair's
/// lines) make the virtual kingpin. For a double wishbone each pair meets at the real ball
/// joint.
#[derive(Clone, Debug, PartialEq)]
pub struct Kingpin {
    pub upper: [String; 2],
    pub lower: [String; 2],
}

/// The whole suspension corner.
#[derive(Clone, Debug, PartialEq)]
pub struct Suspension {
    pub name: String,
    pub points: Vec<Point>,
    pub links: Vec<Link>,
    pub wheel: Wheel,
    pub manipulator: Manipulator,
    pub kingpin: Option<Kingpin>,
    /// Force on the tyre at the contact patch (N), for link forces: normally `[0, 0, Fz]`.
    pub wheel_load: V3,
    pub vehicle: Option<Vehicle>,
    /// 0 = studs aimed for the most travel, 1 = aimed along the load at the design position
    /// (strongest); the optimiser backs off towards travel when a joint would bind.
    pub strength_weight: f64,
}

/// What went wrong, in words a user can act on.
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    /// The input itself is wrong (a missing point, a bad number).
    Invalid(String),
    /// More than one free motion: `add` rigid links to add. `redundant`: links that repeat
    /// what the others already fix (they add nothing).
    UnderConstrained { free: usize, add: usize, redundant: Vec<String> },
    /// No travel left: `remove` rigid links too many; `redundant` as above.
    OverConstrained { remove: usize, redundant: Vec<String> },
}

fn redundant_note(f: &mut fmt::Formatter<'_>, redundant: &[String]) -> fmt::Result {
    match redundant {
        [] => Ok(()),
        [one] => write!(f, "; link {one} repeats what the others fix (it adds nothing)"),
        many => write!(f, "; links {} repeat what the others fix (they add nothing)", many.join(", ")),
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Invalid(m) => f.write_str(m),
            Error::UnderConstrained { free, add, redundant } => {
                write!(
                    f,
                    "under-constrained: the moving group has {free} free motions; add {add} more rigid link{} between a fixed and a moving point (a multi-link has 5, leaving only wheel travel)",
                    if *add == 1 { "" } else { "s" }
                )?;
                redundant_note(f, redundant)
            }
            Error::OverConstrained { remove, redundant } => {
                write!(
                    f,
                    "over-constrained: the links lock the moving group (no travel left); remove {remove} rigid link{}",
                    if *remove == 1 { "" } else { "s" }
                )?;
                redundant_note(f, redundant)
            }
        }
    }
}

impl std::error::Error for Error {}

pub(crate) fn invalid(m: impl Into<String>) -> Error {
    Error::Invalid(m.into())
}

pub const MAX_POINTS: usize = 256;
pub const MAX_LINKS: usize = 256;
pub const MAX_STEPS: usize = 2000;
/// Coordinates beyond this (mm) are refused: 100 m.
pub const MAX_COORD: f64 = 1e5;

impl Suspension {
    pub fn point(&self, name: &str) -> Option<&Point> {
        self.points.iter().find(|p| p.name == name)
    }
    pub fn link(&self, name: &str) -> Option<&Link> {
        self.links.iter().find(|l| l.name == name)
    }

    /// A name for a new link or point: `base`, or `base_2`, `base_3` … when taken.
    pub fn fresh_name(&self, base: &str) -> String {
        let taken = |n: &str| self.point(n).is_some() || self.link(n).is_some();
        if !taken(base) {
            return base.to_string();
        }
        (2..).map(|i| format!("{base}_{i}")).find(|n| !taken(n)).unwrap_or_else(|| base.to_string())
    }

    /// Adds a point; its name must be new.
    pub fn add_point(&mut self, p: Point) -> Result<(), Error> {
        if p.name.trim().is_empty() {
            return Err(invalid("a point needs a name"));
        }
        if self.point(&p.name).is_some() || self.link(&p.name).is_some() {
            return Err(invalid(format!("the name `{}` is taken", p.name)));
        }
        check_pos(&p)?;
        if self.points.len() >= MAX_POINTS {
            return Err(invalid(format!("at most {MAX_POINTS} points")));
        }
        self.points.push(p);
        Ok(())
    }

    /// Removes a point no link, the wheel or the manipulator uses.
    pub fn remove_point(&mut self, name: &str) -> Result<(), Error> {
        let users: Vec<&str> =
            self.links.iter().filter(|l| [&l.a, &l.b].iter().any(|m| matches!(m, Mount::Point(n) if n == name))).map(|l| l.name.as_str()).collect();
        if !users.is_empty() {
            return Err(invalid(format!("point `{name}` is used by {}: unlink it first", users.join(", "))));
        }
        if self.wheel.centre == name {
            return Err(invalid(format!("point `{name}` is the wheel centre")));
        }
        if self.manipulator.target.point() == name {
            return Err(invalid(format!("point `{name}` is driven by the manipulator")));
        }
        let before = self.points.len();
        self.points.retain(|p| p.name != name);
        if self.points.len() == before {
            return Err(invalid(format!("no point `{name}`")));
        }
        Ok(())
    }

    /// Links two points (or, for a spring, a point and a link). The link is checked on its own
    /// (its ends exist and make sense); whether the whole linkage solves is
    /// [`crate::solve::dof`]'s and the sweep's business.
    pub fn add_link(&mut self, link: Link) -> Result<(), Error> {
        if link.name.trim().is_empty() {
            return Err(invalid("a link needs a name"));
        }
        if self.link(&link.name).is_some() || self.point(&link.name).is_some() {
            return Err(invalid(format!("the name `{}` is taken", link.name)));
        }
        if self.links.len() >= MAX_LINKS {
            return Err(invalid(format!("at most {MAX_LINKS} links")));
        }
        self.check_link(&link)?;
        self.links.push(link);
        Ok(())
    }

    /// Removes a link, and any spring mounted on it; returns the springs' names.
    pub fn remove_link(&mut self, name: &str) -> Result<Vec<String>, Error> {
        if self.link(name).is_none() {
            return Err(invalid(format!("no link `{name}`")));
        }
        let on_it: Vec<String> = self
            .links
            .iter()
            .filter(|l| [&l.a, &l.b].iter().any(|m| matches!(m, Mount::OnLink { link, .. } if link == name)))
            .map(|l| l.name.clone())
            .collect();
        self.links.retain(|l| l.name != name && !on_it.contains(&l.name));
        if let Some(k) = &self.kingpin
            && k.upper.iter().chain(&k.lower).any(|n| n == name)
        {
            self.kingpin = None;
        }
        Ok(on_it)
    }

    fn group_of(&self, m: &Mount) -> Result<Group, Error> {
        match m {
            Mount::Point(n) => self.point(n).map(|p| p.group).ok_or_else(|| invalid(format!("no point `{n}`"))),
            Mount::OnLink { link, t } => {
                let l = self.link(link).ok_or_else(|| invalid(format!("no link `{link}`")))?;
                if !l.is_rigid() {
                    return Err(invalid(format!("`{link}` is a spring: mount on a rigid link")));
                }
                if !(t.is_finite() && (0.0..=1.0).contains(t)) {
                    return Err(invalid(format!("the fraction along `{link}` must be 0..1")));
                }
                // A point along a link moves with it.
                Ok(Group::Moving)
            }
        }
    }

    /// Checks one link against the points and links there are.
    pub fn check_link(&self, link: &Link) -> Result<(), Error> {
        let n = &link.name;
        let (ga, gb) = (self.group_of(&link.a)?, self.group_of(&link.b)?);
        match &link.kind {
            LinkKind::Rigid { ends, diameter } => {
                if !matches!((&link.a, &link.b), (Mount::Point(_), Mount::Point(_))) {
                    return Err(invalid(format!("link `{n}`: a rigid link joins two points")));
                }
                if ga == gb {
                    let what = if ga == Group::Fixed {
                        "two fixed points: it never moves"
                    } else {
                        "two moving points: they are rigid with each other already"
                    };
                    return Err(invalid(format!("link `{n}` joins {what}; link a fixed point to a moving point")));
                }
                if !(diameter.is_finite() && *diameter > 0.0 && *diameter < 1000.0) {
                    return Err(invalid(format!("link `{n}`: diameter must be 0..1000 mm")));
                }
                for e in ends {
                    if let End::Ball(b) = e {
                        check_ball(n, b)?;
                    }
                }
            }
            LinkKind::Spring(s) => {
                if ga == Group::Fixed && gb == Group::Fixed {
                    return Err(invalid(format!("spring `{n}` joins two fixed points: it never changes length")));
                }
                if ga == Group::Moving && gb == Group::Moving {
                    return Err(invalid(format!("spring `{n}`: one end must be on a fixed point (the chassis mount)")));
                }
                let pos = |v: Option<f64>| v.is_none_or(|v| v.is_finite() && v > 0.0);
                if !(s.rate.is_finite() && s.rate > 0.0 && s.rate < 1e7) {
                    return Err(invalid(format!("spring `{n}`: rate must be above 0 N/mm")));
                }
                if !pos(s.free_length) || !pos(s.damping) || s.preload.is_some_and(|p| !p.is_finite()) {
                    return Err(invalid(format!("spring `{n}`: free length and damping must be above 0, the preload finite")));
                }
                if !(s.coil_diameter.is_finite()
                    && s.coil_diameter > 0.0
                    && s.wire_diameter.is_finite()
                    && s.wire_diameter > 0.0
                    && s.wire_diameter < s.coil_diameter)
                {
                    return Err(invalid(format!("spring `{n}`: the wire must be thinner than the coil")));
                }
            }
        }
        Ok(())
    }
}

pub(crate) fn check_pos(p: &Point) -> Result<(), Error> {
    if !v3::finite(p.pos) || p.pos.iter().any(|c| c.abs() > MAX_COORD) {
        return Err(invalid(format!("point `{}`: coordinates must be finite and within {MAX_COORD} mm", p.name)));
    }
    Ok(())
}

fn check_ball(link: &str, b: &BallJoint) -> Result<(), Error> {
    if !(b.cone_deg.is_finite() && b.cone_deg > 0.0 && b.cone_deg < 90.0) {
        return Err(invalid(format!("link `{link}`: a ball joint's cone half-angle must be 0..90°")));
    }
    if b.stud.is_some_and(|s| !v3::finite(s) || v3::unit(s).is_none()) {
        return Err(invalid(format!("link `{link}`: a stud direction must be a non-zero vector")));
    }
    if !(b.ball_diameter.is_finite()
        && b.ball_diameter > 0.0
        && b.ball_diameter < 1000.0
        && b.stud_length.is_finite()
        && b.stud_length > 0.0
        && b.stud_length < 1000.0)
    {
        return Err(invalid(format!("link `{link}`: ball diameter and stud length must be 0..1000 mm")));
    }
    Ok(())
}

fn fixed(name: &str, pos: V3) -> Point {
    Point { name: name.into(), group: Group::Fixed, pos }
}
fn moving(name: &str, pos: V3) -> Point {
    Point { name: name.into(), group: Group::Moving, pos }
}

/// The names of the templates [`template`] knows.
pub const TEMPLATES: [&str; 3] = ["five_link_rear", "double_wishbone", "empty"];

/// A template by name: the starting point the user edits.
pub fn template(name: &str) -> Option<Suspension> {
    match name {
        "five_link_rear" => Some(five_link_rear()),
        "double_wishbone" => Some(double_wishbone()),
        "empty" => Some(empty()),
        _ => None,
    }
}

/// The default template: a five-link rear corner (left side). The hard points are
/// ILLUSTRATIVE, not taken from any production car: laid out by hand after the usual
/// arrangement of a five-link rear axle (two upper links, a lower spring link carrying the
/// coil, a lower thrust link and a toe link behind the axle), on a 1560 mm track with a 320 mm
/// loaded tyre radius and -1° static camber.
pub fn five_link_rear() -> Suspension {
    let points = vec![
        fixed("upper_front_inner", [270.0, 425.0, 470.0]),
        fixed("upper_rear_inner", [-270.0, 425.0, 495.0]),
        fixed("lower_front_inner", [263.0, 420.0, 165.0]),
        fixed("spring_link_inner", [-161.0, 400.0, 175.0]),
        fixed("toe_link_inner", [-170.0, 410.0, 270.0]),
        fixed("spring_top", [-60.0, 600.0, 520.0]),
        moving("wheel_centre", [0.0, 780.0, 320.0]),
        moving("upper_front_outer", [60.0, 705.0, 480.0]),
        moving("upper_rear_outer", [-60.0, 705.0, 488.0]),
        moving("lower_front_outer", [60.0, 725.0, 160.0]),
        moving("spring_link_outer", [-20.0, 730.0, 150.0]),
        moving("toe_link_outer", [-150.0, 715.0, 260.0]),
    ];
    let links = vec![
        Link::ball_ball("upper_front", "upper_front_inner", "upper_front_outer"),
        Link::ball_ball("upper_rear", "upper_rear_inner", "upper_rear_outer"),
        Link::ball_ball("lower_front", "lower_front_inner", "lower_front_outer"),
        Link::ball_ball("spring_link", "spring_link_inner", "spring_link_outer"),
        Link::ball_ball("toe_link", "toe_link_inner", "toe_link_outer"),
        Link::spring(
            "spring",
            Mount::point("spring_top"),
            Mount::OnLink { link: "spring_link".into(), t: 0.65 },
            Spring { rate: 90.0, free_length: None, preload: Some(5200.0), damping: Some(2.5), coil_diameter: 90.0, wire_diameter: 12.0 },
        ),
    ];
    let camber = (-1.0f64).to_radians();
    Suspension {
        name: "Five-link rear".into(),
        points,
        links,
        // Camber = asin(-axis_z): -1° tips the outboard axis up.
        wheel: Wheel { centre: "wheel_centre".into(), axis: [0.0, camber.cos(), -camber.sin()], radius: 320.0 },
        manipulator: Manipulator { target: Target::Moving("wheel_centre".into()), start: [0.0, 780.0, 240.0], end: [0.0, 780.0, 400.0], steps: 32 },
        kingpin: Some(Kingpin { upper: ["upper_front".into(), "upper_rear".into()], lower: ["lower_front".into(), "spring_link".into()] }),
        wheel_load: [0.0, 0.0, 3500.0],
        vehicle: Some(Vehicle { axle: Axle::Rear, wheelbase: 2800.0, cg_height: 520.0, brake_front: 0.65 }),
        strength_weight: 0.25,
    }
}

/// A double wishbone (left front), drawn as five ball-jointed links: each wishbone's two legs
/// meet at its ball joint, and a tie rod. Its arms pivot about axes parallel to X, so its
/// front view is a plane four-bar (the tests check it against the analytic answer). The tie
/// rod copies the upper arm's front view, so there is no bump steer. Illustrative numbers.
pub fn double_wishbone() -> Suspension {
    let points = vec![
        fixed("upper_front_inner", [120.0, 400.0, 450.0]),
        fixed("upper_rear_inner", [-120.0, 400.0, 450.0]),
        fixed("lower_front_inner", [150.0, 380.0, 150.0]),
        fixed("lower_rear_inner", [-150.0, 380.0, 150.0]),
        fixed("tie_rod_inner", [-150.0, 400.0, 450.0]),
        fixed("spring_top", [0.0, 560.0, 560.0]),
        moving("upper_ball", [0.0, 690.0, 470.0]),
        moving("lower_ball", [0.0, 720.0, 140.0]),
        moving("tie_rod_outer", [-150.0, 690.0, 470.0]),
        moving("wheel_centre", [0.0, 780.0, 310.0]),
    ];
    let links = vec![
        Link::ball_ball("upper_front", "upper_front_inner", "upper_ball"),
        Link::ball_ball("upper_rear", "upper_rear_inner", "upper_ball"),
        Link::ball_ball("lower_front", "lower_front_inner", "lower_ball"),
        Link::ball_ball("lower_rear", "lower_rear_inner", "lower_ball"),
        Link::ball_ball("tie_rod", "tie_rod_inner", "tie_rod_outer"),
        Link::spring("spring", Mount::point("spring_top"), Mount::point("lower_ball"), Spring::default()),
    ];
    Suspension {
        name: "Double wishbone".into(),
        points,
        links,
        wheel: Wheel { centre: "wheel_centre".into(), axis: [0.0, 1.0, 0.0], radius: 310.0 },
        manipulator: Manipulator { target: Target::Moving("lower_ball".into()), start: [0.0, 720.0, 80.0], end: [0.0, 720.0, 200.0], steps: 24 },
        kingpin: Some(Kingpin { upper: ["upper_front".into(), "upper_rear".into()], lower: ["lower_front".into(), "lower_rear".into()] }),
        wheel_load: [0.0, 0.0, 4000.0],
        vehicle: Some(Vehicle { axle: Axle::Front, wheelbase: 2700.0, cg_height: 500.0, brake_front: 0.7 }),
        strength_weight: 0.25,
    }
}

/// No links yet: a wheel centre on the moving group and a manipulator driving it; the user
/// adds the points and draws the links.
pub fn empty() -> Suspension {
    Suspension {
        name: "Suspension".into(),
        points: vec![moving("wheel_centre", [0.0, 780.0, 320.0])],
        links: Vec::new(),
        wheel: Wheel { centre: "wheel_centre".into(), axis: [0.0, 1.0, 0.0], radius: 320.0 },
        manipulator: Manipulator { target: Target::Moving("wheel_centre".into()), start: [0.0, 780.0, 240.0], end: [0.0, 780.0, 400.0], steps: 32 },
        kingpin: None,
        wheel_load: [0.0, 0.0, 3500.0],
        vehicle: None,
        strength_weight: 0.25,
    }
}
