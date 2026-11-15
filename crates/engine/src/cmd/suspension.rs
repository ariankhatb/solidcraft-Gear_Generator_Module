//! The Suspension Designer: a car corner as fixed and moving point groups and the links the
//! user draws between them (`solidcraft_suspension`), swept by a manipulator.
//!
//! `suspension.create` puts a suspension into the design as one undo step: a construction
//! point for every point (named `<set> <point>`), the rigid links as tubes with a ball-joint
//! housing and stud at each ball end (the stud along the direction the optimiser chose, or the
//! user's), bushing eyes at bushing ends, the spring as a coil, a simple upright joining the
//! moving points and a disc in the wheel plane, all in one timeline folder. What it was made
//! from is kept with the design (plugin data `suspension-designer/sets/<folder id>.json`), so
//! `suspension.update`, `.link` and `.unlink` rebuild the set from changed parameters (the
//! folder is replaced: its features are deleted and made again at the end of the history).
//! `suspension.solve` sweeps without building; `suspension.inspect` lists the sets.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use solidcraft_suspension::{
    self as susp, BallJoint, End, Group, JointOut, Kingpin, Link, LinkKind, Manipulator, Mount, Point, PoseOut, Spring, Suspension, Sweep, Target,
    Vehicle,
};

use super::CommandSpec;
use crate::params::bad;
use crate::schema::suspension::{
    SuspensionAxle, SuspensionDof, SuspensionGroup, SuspensionInspectParams, SuspensionInspectResult, SuspensionJointRow, SuspensionKingpinParam,
    SuspensionLinkCommandParams, SuspensionLinkParam, SuspensionLinkRow, SuspensionLinkType, SuspensionManipulatorParam, SuspensionMountParam,
    SuspensionParams, SuspensionPointParam, SuspensionPoseRow, SuspensionResult, SuspensionSet, SuspensionSpringRow, SuspensionSweepResult,
    SuspensionUnlinkParams, SuspensionVehicleParam, SuspensionWheelParam,
};
use crate::schema::{TypedContract, output_schema_for};
use crate::{Result, Session};

const PARAMS_CONTRACT: TypedContract<SuspensionParams> = TypedContract::new();
const LINK_CONTRACT: TypedContract<SuspensionLinkCommandParams> = TypedContract::new();
const UNLINK_CONTRACT: TypedContract<SuspensionUnlinkParams> = TypedContract::new();
const INSPECT_CONTRACT: TypedContract<SuspensionInspectParams> = TypedContract::new();

const PARAMS_DOC: &str = "template?: five_link_rear (default) | double_wishbone | empty; name?; \
    points?: [{name, group: fixed|moving, at: [x,y,z]}] (replaces the template's; fixed = chassis hard points, moving = the upright, rigid together); \
    links?: [{name, a, b: point name | {link, t} (springs: a place along a rigid link), type?: ball_ball|bushing_ball|ball_bushing|bushing_bushing|spring, \
    diameter?, cone?, cone_a?, cone_b? (ball joint half-angle, deg), stud_a?, stud_b?: [x,y,z] (stud direction; default optimised), ball_diameter?, stud_length?, \
    rate? (N/mm), free_length? | preload? (N), damping? (N·s/mm), coil_diameter?, wire_diameter?}] (replaces the template's: rigid links join a fixed and a moving point; 5 independent ones leave wheel travel); \
    wheel?: {centre (moving point), axis (outboard), radius}; manipulator?: {point (moving: driven along the path; fixed: moved along it, a steering rack), start, end: [x,y,z], steps}; \
    kingpin?: {upper: [link, link], lower: [link, link]} | no_kingpin?: true; wheel_load?: [Fx,Fy,Fz] (N at the contact patch); \
    vehicle?: {axle: front|rear, wheelbase, cg_height, brake_front}; strength_weight? (0 = studs for most travel .. 1 = along the load); \
    build?: {solids?, upright?, wheel?: bool, step? (sweep step to build at; default the design position)}. Axes X forward, Y left, Z up; mm, N, deg";

pub static COMMANDS: &[CommandSpec] = &[
    CommandSpec::new("suspension.create", "Suspension Designer", crate::checked!("suspension.create", create))
        .at("SOLID", "CREATE")
        .icon("coil")
        .contract(&PARAMS_CONTRACT)
        .output(output_schema_for::<SuspensionResult>)
        .params(PARAMS_DOC),
    CommandSpec::new("suspension.solve", "Sweep Suspension", crate::checked!("suspension.solve", solve))
        .icon("coil")
        .noundo()
        .read_only()
        .contract(&PARAMS_CONTRACT)
        .output(output_schema_for::<SuspensionSweepResult>)
        .params("the same as suspension.create, or group: a set's folder (its parameters, with any given laid over them); builds nothing: returns dof, design, poses (camber, toe, caster, kingpin inclination, scrub radius, trail, roll centre height, instant centres, anti features, springs with motion ratio and wheel rate, link lengths and forces), joints (stud directions, articulation used vs cone, load angle to the stud, binds), warnings, stopped (why the sweep ended early)"),
    CommandSpec::new("suspension.update", "Update Suspension", crate::checked!("suspension.update", update))
        .icon("coil")
        .contract(&PARAMS_CONTRACT)
        .output(output_schema_for::<SuspensionResult>)
        .params("group: the set's timeline folder; then any suspension.create parameters, laid over the ones it was made with (null takes one away). Rebuilds the set in a new folder (returns group and replaced), one undo step"),
    CommandSpec::new("suspension.link", "Link Suspension Points", crate::checked!("suspension.link", link))
        .icon("coil")
        .contract(&LINK_CONTRACT)
        .output(output_schema_for::<SuspensionResult>)
        .params("group: the set's folder; link: {name, a, b, type?, ...} as in suspension.create's links. Adds the link and rebuilds the set; refused when the link makes no sense (two fixed or two moving points, a missing point)"),
    CommandSpec::new("suspension.unlink", "Unlink Suspension Points", crate::checked!("suspension.unlink", unlink))
        .icon("coil")
        .contract(&UNLINK_CONTRACT)
        .output(output_schema_for::<SuspensionResult>)
        .params("group: the set's folder; name: the link (springs mounted on it go too). Rebuilds the set"),
    CommandSpec::new("suspension.inspect", "Inspect Suspensions", crate::checked!("suspension.inspect", inspect))
        .icon("coil")
        .noundo()
        .read_only()
        .contract(&INSPECT_CONTRACT)
        .output(output_schema_for::<SuspensionInspectResult>)
        .params("group?: one set's folder (default every set) → sets: [{group, name, features, params (explicit suspension.create parameters)}]"),
];

/// Solids are built for at most this many links.
const MAX_BUILT_LINKS: usize = 64;

fn reply<T: Serialize>(cmd: &str, r: T) -> Result<Value> {
    serde_json::to_value(r).map_err(|e| bad(cmd, e.to_string()))
}

fn read<T: serde::de::DeserializeOwned>(cmd: &str, p: &Value) -> Result<T> {
    serde_json::from_value(if p.is_null() { json!({}) } else { p.clone() }).map_err(|e| bad(cmd, e.to_string()))
}

// ---------------------------------------------------------------------------------------------
// Parameters <-> the crate's model
// ---------------------------------------------------------------------------------------------

fn mount_of(m: &SuspensionMountParam) -> Mount {
    match m {
        SuspensionMountParam::Point(n) => Mount::Point(n.trim().to_string()),
        SuspensionMountParam::OnLink { link, t } => Mount::OnLink { link: link.trim().to_string(), t: *t },
    }
}

fn mount_param(m: &Mount) -> SuspensionMountParam {
    match m {
        Mount::Point(n) => SuspensionMountParam::Point(n.clone()),
        Mount::OnLink { link, t } => SuspensionMountParam::OnLink { link: link.clone(), t: *t },
    }
}

/// A link as the crate models it.
pub fn link_of(l: &SuspensionLinkParam) -> std::result::Result<Link, String> {
    let name = l.name.trim();
    if name.is_empty() || name.len() > 128 {
        return Err("a link needs a name of 1..128 characters".into());
    }
    let a = l.a.as_ref().map(mount_of).ok_or_else(|| format!("link `{name}`: `a` is required"))?;
    let b = l.b.as_ref().map(mount_of).ok_or_else(|| format!("link `{name}`: `b` is required"))?;
    let ball = |cone: Option<f64>, stud: Option<[f64; 3]>| {
        End::Ball(BallJoint {
            cone_deg: cone.or(l.cone).unwrap_or(25.0),
            stud,
            ball_diameter: l.ball_diameter.unwrap_or(22.0),
            stud_length: l.stud_length.unwrap_or(40.0),
        })
    };
    let ends = match l.kind {
        SuspensionLinkType::Spring => {
            let free_length = l.free_length;
            let preload = if free_length.is_none() { Some(l.preload.unwrap_or(3000.0)) } else { l.preload };
            let spring = Spring {
                rate: l.rate.unwrap_or(60.0),
                free_length,
                preload,
                damping: l.damping,
                coil_diameter: l.coil_diameter.unwrap_or(90.0),
                wire_diameter: l.wire_diameter.unwrap_or(12.0),
            };
            return Ok(Link::spring(name, a, b, spring));
        }
        SuspensionLinkType::BallBall => [ball(l.cone_a, l.stud_a), ball(l.cone_b, l.stud_b)],
        SuspensionLinkType::BushingBall => [End::Bushing, ball(l.cone_b, l.stud_b)],
        SuspensionLinkType::BallBushing => [ball(l.cone_a, l.stud_a), End::Bushing],
        SuspensionLinkType::BushingBushing => [End::Bushing, End::Bushing],
    };
    Ok(Link { name: name.to_string(), a, b, kind: LinkKind::Rigid { ends, diameter: l.diameter.unwrap_or(20.0) } })
}

/// A link as parameters.
pub fn link_param(l: &Link) -> SuspensionLinkParam {
    let mut p =
        SuspensionLinkParam { name: l.name.clone(), a: Some(mount_param(&l.a)), b: Some(mount_param(&l.b)), ..SuspensionLinkParam::default() };
    match &l.kind {
        LinkKind::Spring(s) => {
            p.kind = SuspensionLinkType::Spring;
            p.rate = Some(s.rate);
            p.free_length = s.free_length;
            p.preload = s.preload;
            p.damping = s.damping;
            p.coil_diameter = Some(s.coil_diameter);
            p.wire_diameter = Some(s.wire_diameter);
        }
        LinkKind::Rigid { ends, diameter } => {
            p.diameter = Some(*diameter);
            p.kind = match ends {
                [End::Ball(_), End::Ball(_)] => SuspensionLinkType::BallBall,
                [End::Bushing, End::Ball(_)] => SuspensionLinkType::BushingBall,
                [End::Ball(_), End::Bushing] => SuspensionLinkType::BallBushing,
                [End::Bushing, End::Bushing] => SuspensionLinkType::BushingBushing,
            };
            if let End::Ball(b) = &ends[0] {
                (p.cone_a, p.stud_a, p.ball_diameter, p.stud_length) = (Some(b.cone_deg), b.stud, Some(b.ball_diameter), Some(b.stud_length));
            }
            if let End::Ball(b) = &ends[1] {
                (p.cone_b, p.stud_b) = (Some(b.cone_deg), b.stud);
                if p.ball_diameter.is_none() {
                    (p.ball_diameter, p.stud_length) = (Some(b.ball_diameter), Some(b.stud_length));
                }
            }
        }
    }
    p
}

/// The suspension the parameters describe: the template, with what they give laid over it.
pub fn suspension_of(p: &SuspensionParams) -> std::result::Result<Suspension, String> {
    let base = p.template.as_deref().map(str::trim).unwrap_or("five_link_rear");
    let mut s = susp::template(base).ok_or_else(|| format!("unknown template `{base}` ({})", susp::TEMPLATES.join(", ")))?;
    if let Some(n) = &p.name {
        let n = n.trim();
        if n.is_empty() || n.len() > 100 {
            return Err("`name` must be 1..100 characters".into());
        }
        s.name = n.to_string();
    }
    if let Some(points) = &p.points {
        if points.len() > susp::model::MAX_POINTS {
            return Err(format!("at most {} points", susp::model::MAX_POINTS));
        }
        s.points = points
            .iter()
            .map(|q| Point {
                name: q.name.trim().to_string(),
                group: match q.group {
                    SuspensionGroup::Fixed => Group::Fixed,
                    SuspensionGroup::Moving => Group::Moving,
                },
                pos: q.at,
            })
            .collect();
    }
    if let Some(links) = &p.links {
        if links.len() > susp::model::MAX_LINKS {
            return Err(format!("at most {} links", susp::model::MAX_LINKS));
        }
        s.links = links.iter().map(link_of).collect::<std::result::Result<_, _>>()?;
    }
    if let Some(w) = &p.wheel {
        if let Some(c) = &w.centre {
            s.wheel.centre = c.trim().to_string();
        }
        if let Some(a) = w.axis {
            s.wheel.axis = a;
        }
        if let Some(r) = w.radius {
            s.wheel.radius = r;
        }
    }
    if let Some(m) = &p.manipulator {
        let point = m.point.as_deref().map(str::trim).unwrap_or(s.manipulator.target.point()).to_string();
        let target = match s.point(&point).map(|q| q.group) {
            Some(Group::Fixed) => Target::Fixed(point),
            Some(Group::Moving) => Target::Moving(point),
            None => return Err(format!("the manipulator's point `{point}` doesn't exist")),
        };
        s.manipulator = Manipulator {
            target,
            start: m.start.unwrap_or(s.manipulator.start),
            end: m.end.unwrap_or(s.manipulator.end),
            steps: m.steps.map(|n| n as usize).unwrap_or(s.manipulator.steps),
        };
    }
    match (&p.kingpin, p.no_kingpin) {
        (_, Some(true)) => s.kingpin = None,
        (Some(k), _) => s.kingpin = Some(Kingpin { upper: k.upper.clone(), lower: k.lower.clone() }),
        // The template's kingpin goes when its links do.
        (None, _) => {
            let gone = s.kingpin.as_ref().is_some_and(|k| !k.upper.iter().chain(&k.lower).all(|n| s.link(n).is_some_and(Link::is_rigid)));
            if gone {
                s.kingpin = None;
            }
        }
    }
    if let Some(l) = p.wheel_load {
        s.wheel_load = l;
    }
    if let Some(v) = &p.vehicle {
        s.vehicle = Some(Vehicle {
            axle: match v.axle {
                SuspensionAxle::Front => susp::Axle::Front,
                SuspensionAxle::Rear => susp::Axle::Rear,
            },
            wheelbase: v.wheelbase,
            cg_height: v.cg_height,
            brake_front: v.brake_front,
        });
    }
    if let Some(w) = p.strength_weight {
        s.strength_weight = w;
    }
    Ok(s)
}

/// The suspension as explicit `suspension.create` parameters (every key given, on the empty
/// template), so [`suspension_of`] gives it back.
pub fn params_of(s: &Suspension) -> SuspensionParams {
    SuspensionParams {
        template: Some("empty".into()),
        name: Some(s.name.clone()),
        points: Some(
            s.points
                .iter()
                .map(|p| SuspensionPointParam {
                    name: p.name.clone(),
                    group: match p.group {
                        Group::Fixed => SuspensionGroup::Fixed,
                        Group::Moving => SuspensionGroup::Moving,
                    },
                    at: p.pos,
                })
                .collect(),
        ),
        links: Some(s.links.iter().map(link_param).collect()),
        wheel: Some(SuspensionWheelParam { centre: Some(s.wheel.centre.clone()), axis: Some(s.wheel.axis), radius: Some(s.wheel.radius) }),
        manipulator: Some(SuspensionManipulatorParam {
            point: Some(s.manipulator.target.point().to_string()),
            start: Some(s.manipulator.start),
            end: Some(s.manipulator.end),
            steps: Some(u32::try_from(s.manipulator.steps).unwrap_or(u32::MAX)),
        }),
        kingpin: s.kingpin.as_ref().map(|k| SuspensionKingpinParam { upper: k.upper.clone(), lower: k.lower.clone() }),
        no_kingpin: s.kingpin.is_none().then_some(true),
        wheel_load: Some(s.wheel_load),
        vehicle: s.vehicle.as_ref().map(|v| SuspensionVehicleParam {
            axle: match v.axle {
                susp::Axle::Front => SuspensionAxle::Front,
                susp::Axle::Rear => SuspensionAxle::Rear,
            },
            wheelbase: v.wheelbase,
            cg_height: v.cg_height,
            brake_front: v.brake_front,
        }),
        strength_weight: Some(s.strength_weight),
        build: None,
        group: None,
    }
}

/// [`params_of`] as JSON.
pub fn params_value(s: &Suspension) -> Value {
    serde_json::to_value(params_of(s)).unwrap_or(Value::Null)
}

/// The suspension a JSON parameter object describes.
pub fn suspension_of_value(v: &Value) -> std::result::Result<Suspension, String> {
    let p: SuspensionParams = serde_json::from_value(v.clone()).map_err(|e| e.to_string())?;
    suspension_of(&p)
}

fn dof_row(d: &susp::Dof) -> SuspensionDof {
    SuspensionDof { links: d.links, rank: d.rank, free: d.free, redundant: d.redundant.clone(), summary: d.summary() }
}

fn pose_row(p: &PoseOut) -> SuspensionPoseRow {
    SuspensionPoseRow {
        s: p.s,
        travel: p.travel,
        wheel_centre: p.wheel_centre,
        contact_patch: p.contact_patch,
        camber: p.camber,
        toe: p.toe,
        caster: p.caster,
        kingpin_inclination: p.kingpin_inclination,
        scrub_radius: p.scrub_radius,
        trail: p.trail,
        roll_centre_height: p.roll_centre_height,
        front_ic: p.front_ic,
        side_ic: p.side_ic,
        anti_brake: p.anti_brake,
        anti_drive: p.anti_drive,
        springs: p
            .springs
            .iter()
            .map(|s| SuspensionSpringRow {
                name: s.name.clone(),
                length: s.length,
                compression: s.compression,
                force: s.force,
                motion_ratio: s.motion_ratio,
                wheel_rate: s.wheel_rate,
                wheel_damping: s.wheel_damping,
            })
            .collect(),
        links: p.links.iter().map(|l| SuspensionLinkRow { name: l.name.clone(), length: l.length, force: l.force }).collect(),
        spring_force_needed: p.spring_force_needed,
    }
}

fn joint_row(j: &JointOut) -> SuspensionJointRow {
    SuspensionJointRow {
        link: j.link.clone(),
        end: if j.end == 0 { "a" } else { "b" }.into(),
        point: j.point.clone(),
        body: if j.body == Group::Fixed { "fixed" } else { "moving" }.into(),
        stud: j.stud,
        stud_travel: j.stud_travel,
        stud_strength: j.stud_strength,
        from_user: j.from_user,
        cone: j.cone,
        max_articulation: j.max_articulation,
        margin: j.margin,
        binds: j.binds,
        load_angle_design: j.load_angle_design,
        load_angle_max: j.load_angle.iter().flatten().copied().reduce(f64::max),
        elevation: j.elevation,
        azimuth: j.azimuth,
        articulation: j.articulation.clone(),
    }
}

// ---------------------------------------------------------------------------------------------
// The sets a design keeps
// ---------------------------------------------------------------------------------------------

const STORE: &str = "suspension-designer/sets/";
const RECORD_VERSION: u32 = 1;

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Record {
    version: u32,
    group: u64,
    name: String,
    /// The suspension as explicit parameters, with `build`.
    params: Value,
    features: Vec<u64>,
}

fn record_key(group: u64) -> String {
    format!("{STORE}{group}.json")
}

fn decode(data: &str) -> Option<Record> {
    let bytes = solidcraft_doc::canvas::base64_decode(data)?;
    serde_json::from_slice::<Record>(&bytes).ok().filter(|r| r.version == RECORD_VERSION)
}

fn records(doc: &solidcraft_doc::Document) -> Vec<Record> {
    doc.plugin_data
        .iter()
        .filter(|(k, _)| k.starts_with(STORE))
        .filter_map(|(_, d)| decode(d))
        .filter(|r| doc.timeline_groups.iter().any(|g| g.id == r.group))
        .collect()
}

/// The suspension sets in a design: (folder id, name, explicit parameters).
pub fn sets(doc: &solidcraft_doc::Document) -> Vec<(u64, String, Value)> {
    records(doc).into_iter().map(|r| (r.group, r.name, r.params)).collect()
}

fn keep(s: &mut Session, rec: &Record, warnings: &mut Vec<String>) {
    let key = record_key(rec.group);
    let live: Vec<u64> = s.doc.timeline_groups.iter().map(|g| g.id).collect();
    let dead: Vec<String> = s
        .doc
        .plugin_data
        .iter()
        .filter(|(k, d)| k.starts_with(STORE) && **k != key && decode(d).is_some_and(|r| !live.contains(&r.group)))
        .map(|(k, _)| k.clone())
        .collect();
    let Ok(bytes) = serde_json::to_vec(rec) else { return };
    let doc = s.doc_mut();
    for k in dead {
        doc.plugin_data.remove(&k);
    }
    if doc.plugin_data.len() >= solidcraft_doc::plugin_data::MAX_FILES && !doc.plugin_data.contains_key(&key) {
        warnings.push(
            "the design holds too much plugin data to keep this suspension's parameters: it can't be reopened in the Suspension Designer".into(),
        );
        return;
    }
    doc.plugin_data.insert(key, solidcraft_doc::canvas::base64_encode(&bytes));
}

fn record_of(s: &Session, cmd: &str, group: u64) -> Result<Record> {
    records(&s.doc).into_iter().find(|r| r.group == group).ok_or_else(|| bad(cmd, format!("folder {group} is not a suspension set")))
}

/// `base` with the keys of `over` laid on it (null removes a key).
fn overlay(base: &Value, over: &Value) -> Value {
    let mut out = base.clone();
    if let (Some(o), Some(m)) = (out.as_object_mut(), over.as_object()) {
        for (k, v) in m {
            if v.is_null() {
                o.remove(k);
            } else {
                o.insert(k.clone(), v.clone());
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------------------------

fn sweep_of(cmd: &str, s: &Suspension) -> Result<Sweep> {
    susp::sweep(s).map_err(|e| bad(cmd, e.to_string()))
}

fn solve(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "suspension.solve";
    let given: SuspensionParams = read(cmd, p)?;
    let params = match given.group {
        Some(g) => {
            let rec = record_of(s, cmd, g)?;
            let mut over = p.clone();
            if let Some(o) = over.as_object_mut() {
                o.remove("group");
            }
            overlay(&rec.params, &over)
        }
        None => p.clone(),
    };
    let sp: SuspensionParams = read(cmd, &params)?;
    let sus = suspension_of(&sp).map_err(|e| bad(cmd, e))?;
    let sw = sweep_of(cmd, &sus)?;
    reply(
        cmd,
        SuspensionSweepResult {
            dof: dof_row(&sw.dof),
            design: pose_row(&sw.design),
            poses: sw.poses.iter().map(pose_row).collect(),
            joints: sw.joints.iter().map(joint_row).collect(),
            warnings: sw.warnings.clone(),
            stopped: sw.stopped.clone(),
            params: params_value(&sus),
            param_warnings: Vec::new(),
        },
    )
}

fn create(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "suspension.create";
    let given: SuspensionParams = read(cmd, p)?;
    if given.group.is_some() {
        return Err(bad(cmd, "`group` is for suspension.update: this always makes a new set"));
    }
    build_set(s, cmd, &given, None)
}

fn update(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "suspension.update";
    let given: SuspensionParams = read(cmd, p)?;
    let group = given.group.ok_or_else(|| bad(cmd, "`group` (the set's timeline folder) is required"))?;
    let rec = record_of(s, cmd, group)?;
    let mut over = p.clone();
    if let Some(o) = over.as_object_mut() {
        o.remove("group");
    }
    let merged: SuspensionParams = read(cmd, &overlay(&rec.params, &over))?;
    rebuild(s, cmd, rec, &merged)
}

fn link(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "suspension.link";
    let given: SuspensionLinkCommandParams = read(cmd, p)?;
    let rec = record_of(s, cmd, given.group)?;
    let mut params: SuspensionParams = read(cmd, &rec.params)?;
    let mut sus = suspension_of(&params).map_err(|e| bad(cmd, e))?;
    let l = link_of(&given.link).map_err(|e| bad(cmd, e))?;
    sus.add_link(l).map_err(|e| bad(cmd, e.to_string()))?;
    let build = params.build.take();
    let mut next = params_of(&sus);
    next.build = build;
    rebuild(s, cmd, rec, &next)
}

fn unlink(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "suspension.unlink";
    let given: SuspensionUnlinkParams = read(cmd, p)?;
    let rec = record_of(s, cmd, given.group)?;
    let mut params: SuspensionParams = read(cmd, &rec.params)?;
    let mut sus = suspension_of(&params).map_err(|e| bad(cmd, e))?;
    sus.remove_link(given.name.trim()).map_err(|e| bad(cmd, e.to_string()))?;
    let build = params.build.take();
    let mut next = params_of(&sus);
    next.build = build;
    rebuild(s, cmd, rec, &next)
}

fn inspect(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "suspension.inspect";
    let given: SuspensionInspectParams = read(cmd, p)?;
    let mut recs = records(&s.doc);
    if let Some(g) = given.group {
        recs.retain(|r| r.group == g);
        if recs.is_empty() {
            return Err(bad(cmd, format!("folder {g} is not a suspension set")));
        }
    }
    reply(
        cmd,
        SuspensionInspectResult {
            sets: recs.into_iter().map(|r| SuspensionSet { group: r.group, name: r.name, features: r.features, params: r.params }).collect(),
            param_warnings: Vec::new(),
        },
    )
}

/// Deletes the set's folder and builds the new parameters in its place (a new folder).
fn rebuild(s: &mut Session, cmd: &str, old: Record, params: &SuspensionParams) -> Result<Value> {
    // Check the new suspension solves before anything is deleted.
    let sus = suspension_of(params).map_err(|e| bad(cmd, e))?;
    sweep_of(cmd, &sus)?;
    s.execute("timeline.delete", &json!({"groups": [old.group]}))?;
    s.doc_mut().plugin_data.remove(&record_key(old.group));
    let mut p = params.clone();
    // Keep the name the set had (the new folder takes it).
    if p.name.is_none() {
        p.name = Some(old.name.clone());
    }
    build_set(s, cmd, &p, Some(old.group))
}

/// A set name no timeline folder has yet.
fn unique_name(s: &Session, base: &str) -> String {
    let taken = |n: &str| s.doc.timeline_groups.iter().any(|g| g.name == n);
    if !taken(base) {
        return base.to_string();
    }
    (2..10_000).map(|i| format!("{base} {i}")).find(|n| !taken(n)).unwrap_or_else(|| base.to_string())
}

#[derive(Default)]
struct Built {
    features: Vec<u64>,
    bodies: Vec<String>,
    points: Vec<String>,
}

impl Built {
    fn run(&mut self, s: &mut Session, id: &str, p: Value) -> Result<Value> {
        let r = s.execute(id, &p)?;
        if let Some(f) = r.get("feature").and_then(Value::as_u64) {
            self.features.push(f);
        }
        for b in r.get("created_bodies").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
            if !self.bodies.iter().any(|x| x == b) {
                self.bodies.push(b.to_string());
            }
        }
        Ok(r)
    }
    /// A solid joined to `body`, or a body of its own named `alone` when the join fails.
    fn join(&mut self, s: &mut Session, id: &str, mut p: Value, body: &str, alone: &str) -> Result<Value> {
        p["operation"] = json!("join");
        p["targets"] = json!([body]);
        match self.run(s, id, p.clone()) {
            Ok(r) => Ok(r),
            Err(_) => {
                p["operation"] = json!("new");
                if let Some(o) = p.as_object_mut() {
                    o.remove("targets");
                }
                p["body_name"] = json!(alone);
                self.run(s, id, p)
            }
        }
    }
}

fn unit(v: [f64; 3]) -> Option<[f64; 3]> {
    susp::v3::unit(v)
}

/// Builds the suspension's construction points and solids in a new folder and keeps its record.
fn build_set(s: &mut Session, cmd: &str, given: &SuspensionParams, replaced: Option<u64>) -> Result<Value> {
    if s.active_sketch.is_some() {
        return Err(bad(cmd, "finish the sketch being edited first"));
    }
    let sus = suspension_of(given).map_err(|e| bad(cmd, e))?;
    let sw = sweep_of(cmd, &sus)?;
    let opts = given.build.clone().unwrap_or_default();
    let pose = match opts.step {
        Some(k) => sw.poses.get(k as usize).ok_or_else(|| bad(cmd, format!("build.step {k}: the sweep has {} poses", sw.poses.len())))?,
        None => &sw.design,
    };
    let solids = opts.solids.unwrap_or(true);
    if solids && sus.links.len() > MAX_BUILT_LINKS {
        return Err(bad(
            cmd,
            format!("solids are built for at most {MAX_BUILT_LINKS} links; pass build: {{solids: false}} for construction points only"),
        ));
    }
    let name = unique_name(s, &sus.name);
    let mut warnings = sw.warnings.clone();
    if let Some(why) = &sw.stopped {
        warnings.push(why.clone());
    }
    let mut b = Built::default();
    // Construction points: the fixed group grounded where it is, the moving group where the pose
    // puts it.
    for (i, pt) in sus.points.iter().enumerate() {
        let at = pose.points.get(i).copied().unwrap_or(pt.pos);
        let pname = format!("{name} {}", pt.name);
        b.run(s, "construct.point.vertex", json!({"point": {"point": at}, "name": pname}))?;
        b.points.push(pname);
    }
    if solids {
        build_solids(s, &mut b, &sus, &sw, pose, &name, &opts)?;
    }
    let group = if b.features.is_empty() {
        None
    } else {
        let r = s.execute("timeline.group", &json!({"name": name, "features": b.features}))?;
        r.get("group").and_then(Value::as_u64)
    };
    let mut kept = params_of(&sus);
    kept.build = given.build.clone();
    let kept_value = serde_json::to_value(&kept).map_err(|e| bad(cmd, e.to_string()))?;
    if let Some(group) = group {
        keep(
            s,
            &Record { version: RECORD_VERSION, group, name: name.clone(), params: kept_value.clone(), features: b.features.clone() },
            &mut warnings,
        );
    }
    reply(
        cmd,
        SuspensionResult {
            group,
            replaced,
            name,
            features: b.features,
            bodies: b.bodies,
            points: b.points,
            dof: dof_row(&sw.dof),
            design: pose_row(pose),
            joints: sw.joints.iter().map(joint_row).collect(),
            warnings,
            stopped: sw.stopped.clone(),
            params: kept_value,
            param_warnings: Vec::new(),
        },
    )
}

fn build_solids(
    s: &mut Session,
    b: &mut Built,
    sus: &Suspension,
    sw: &Sweep,
    pose: &PoseOut,
    name: &str,
    opts: &crate::schema::suspension::SuspensionBuildParam,
) -> Result<()> {
    for (li, link) in sus.links.iter().enumerate() {
        let Some(lo) = pose.links.get(li) else { continue };
        let body = format!("{name} {}", link.name);
        match &link.kind {
            LinkKind::Rigid { ends, diameter } => {
                let Some(dir) = unit(susp::v3::sub(lo.b, lo.a)) else { continue };
                b.run(
                    s,
                    "solid.cylinder",
                    json!({"diameter": diameter, "height": lo.length, "base": lo.a, "axis": dir, "operation": "new", "body_name": body, "name": format!("{body} tube")}),
                )?;
                for (end_i, end) in ends.iter().enumerate() {
                    let (at, tag) = if end_i == 0 { (lo.a, "a") } else { (lo.b, "b") };
                    match end {
                        End::Ball(bj) => {
                            b.join(
                                s,
                                "solid.sphere",
                                json!({"diameter": bj.ball_diameter * 1.6, "center": at, "name": format!("{body} housing {tag}")}),
                                &body,
                                &format!("{body} housing {tag}"),
                            )?;
                            // The stud, bolted to the body its point is on, along the chosen direction.
                            let joint = sw.joints.iter().find(|j| j.link == link.name && j.end == end_i);
                            if let Some(j) = joint {
                                let stud = if j.body == Group::Moving { susp::v3::mul(&pose.rotation, j.stud) } else { j.stud };
                                if let Some(stud) = unit(stud) {
                                    b.run(
                                        s,
                                        "solid.cylinder",
                                        json!({"diameter": bj.ball_diameter * 0.55, "height": bj.stud_length, "base": at, "axis": stud, "operation": "new",
                                               "body_name": format!("{body} stud {tag}"), "name": format!("{body} stud {tag}")}),
                                    )?;
                                }
                            }
                        }
                        End::Bushing => {
                            // A bushing eye across the link.
                            let across =
                                unit(susp::v3::cross(dir, susp::v3::Z)).or_else(|| unit(susp::v3::cross(dir, susp::v3::X))).unwrap_or(susp::v3::X);
                            let h = diameter * 1.6;
                            let base = susp::v3::sub(at, susp::v3::scale(across, h / 2.0));
                            b.join(s, "solid.cylinder", json!({"diameter": diameter * 2.2, "height": h, "base": base, "axis": across, "name": format!("{body} bushing {tag}")}), &body, &format!("{body} bushing {tag}"))?;
                        }
                    }
                }
            }
            LinkKind::Spring(sp) => {
                let Some(spo) = pose.springs.iter().find(|x| x.name == link.name) else { continue };
                let Some(dir) = unit(susp::v3::sub(spo.bottom, spo.top)) else { continue };
                b.run(
                    s,
                    "solid.coil",
                    json!({"diameter": sp.coil_diameter, "revolutions": 6, "height": spo.length, "section_size": sp.wire_diameter, "base": spo.top, "axis": dir,
                           "operation": "new", "body_name": body, "name": format!("{body} coil")}),
                )?;
            }
        }
    }
    let wc_index = sus.points.iter().position(|p| p.name == sus.wheel.centre);
    if opts.upright.unwrap_or(true)
        && let Some(wci) = wc_index
    {
        let body = format!("{name} upright");
        let wc = pose.points.get(wci).copied().unwrap_or(pose.wheel_centre);
        b.run(s, "solid.sphere", json!({"diameter": 40, "center": wc, "operation": "new", "body_name": body, "name": format!("{body} hub")}))?;
        for (i, pt) in sus.points.iter().enumerate() {
            if pt.group != Group::Moving || i == wci {
                continue;
            }
            let Some(at) = pose.points.get(i).copied() else { continue };
            let d = susp::v3::sub(at, wc);
            let len = susp::v3::norm(d);
            if let Some(dir) = unit(d).filter(|_| len > 1.0) {
                b.join(
                    s,
                    "solid.cylinder",
                    json!({"diameter": 24, "height": len, "base": wc, "axis": dir, "name": format!("{body} arm {}", pt.name)}),
                    &body,
                    &format!("{body} {}", pt.name),
                )?;
            }
        }
    }
    if opts.wheel.unwrap_or(true) {
        // A disc in the wheel plane, outboard of the hub.
        if let Some(a) = unit(pose.wheel_axis) {
            b.run(
                s,
                "solid.cylinder",
                json!({"radius": sus.wheel.radius, "height": 12, "base": pose.wheel_centre, "axis": a, "operation": "new", "body_name": format!("{name} wheel"), "name": format!("{name} wheel")}),
            )?;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "suspension_tests.rs"]
mod tests;
