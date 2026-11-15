//! Contracts and result types for the Suspension Designer's commands (`cmd/suspension.rs`).
//!
//! A suspension is given as a template plus what differs from it: points (fixed or moving),
//! the links drawn between them, the wheel, the manipulator, and the outputs' inputs. Lengths
//! are mm, forces N, rates N/mm, angles degrees; axes X forward, Y left, Z up.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Which group a point is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SuspensionGroup {
    /// Grounded: a chassis or subframe hard point.
    Fixed,
    /// Rigid with the other moving points: the upright.
    Moving,
}

/// A point.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct SuspensionPointParam {
    /// Its name: links refer to it by this.
    pub name: String,
    pub group: SuspensionGroup,
    /// Its design position [x, y, z] (mm).
    pub at: [f64; 3],
}

/// Where a link end attaches: a point's name, or a place along a rigid link (springs only).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(untagged)]
pub enum SuspensionMountParam {
    /// A point, by name.
    Point(String),
    /// On rigid link `link`, the fraction `t` (0..1) of the way from its fixed end.
    OnLink { link: String, t: f64 },
}

/// What a link is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SuspensionLinkType {
    /// A rigid link with a ball joint at each end.
    #[default]
    BallBall,
    /// Rigid, a bushing at `a` and a ball joint at `b`.
    BushingBall,
    /// Rigid, a ball joint at `a` and a bushing at `b`.
    BallBushing,
    /// Rigid, bushings at both ends.
    BushingBushing,
    /// A spring (and damper): not a constraint; reported along the sweep.
    Spring,
}

/// A link between two points.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct SuspensionLinkParam {
    pub name: String,
    pub a: Option<SuspensionMountParam>,
    pub b: Option<SuspensionMountParam>,
    /// Default: ball_ball.
    #[serde(default, rename = "type")]
    pub kind: SuspensionLinkType,
    /// Rigid links: the tube's diameter (mm, default 20).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diameter: Option<f64>,
    /// Ball joints: the cone half-angle at both ends (deg, default 25); `cone_a`, `cone_b` per end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cone: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cone_a: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cone_b: Option<f64>,
    /// A ball joint's stud direction at end `a` / `b`, from the ball into the body it is bolted
    /// to, in the design position. Default: the optimiser's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stud_a: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stud_b: Option<[f64; 3]>,
    /// Ball diameter and stud length (mm), for the solids (defaults 22 and 40).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ball_diameter: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stud_length: Option<f64>,
    /// Springs: rate (N/mm, default 60).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rate: Option<f64>,
    /// Springs: free length (mm); or `preload` (N at the design position, default 3000).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub free_length: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preload: Option<f64>,
    /// Springs: damping of a coaxial damper (N·s/mm).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub damping: Option<f64>,
    /// Springs: coil mean diameter and wire diameter (mm, defaults 90 and 12).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coil_diameter: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wire_diameter: Option<f64>,
}

/// The wheel the moving group carries (keys left out keep the template's).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct SuspensionWheelParam {
    /// The moving point at the wheel centre.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub centre: Option<String>,
    /// The spin axis in the design position, pointing outboard.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis: Option<[f64; 3]>,
    /// Loaded tyre radius (mm).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
}

/// The manipulator (keys left out keep the template's).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct SuspensionManipulatorParam {
    /// The point driven: a moving point is driven along the path (wheel travel), a fixed one is
    /// moved along it with the wheel centre held at its height (a steering rack).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub point: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end: Option<[f64; 3]>,
    /// Intervals from start to end (1..2000).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steps: Option<u32>,
}

/// The link pairs whose virtual ball joints make the virtual kingpin.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct SuspensionKingpinParam {
    pub upper: [String; 2],
    pub lower: [String; 2],
}

/// Front or rear.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SuspensionAxle {
    Front,
    Rear,
}

/// Vehicle data for the anti features.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct SuspensionVehicleParam {
    pub axle: SuspensionAxle,
    /// mm.
    pub wheelbase: f64,
    /// mm above ground.
    pub cg_height: f64,
    /// Front axle's share of braking, 0..1.
    pub brake_front: f64,
}

/// What `suspension.create` builds.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct SuspensionBuildParam {
    /// Link tubes, ball-joint housings and studs, the spring coil (default true). Without:
    /// construction points only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub solids: Option<bool>,
    /// A simple upright joining the moving points (default true).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub upright: Option<bool>,
    /// A plain tyre cylinder (default true).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wheel: Option<bool>,
    /// Build at this sweep step (0 = the path's start) instead of the design position.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<u32>,
}

/// A suspension: a template and what differs from it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct SuspensionParams {
    /// five_link_rear (default) | double_wishbone | empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Replaces the template's points.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub points: Option<Vec<SuspensionPointParam>>,
    /// Replaces the template's links: the linkage the solver uses.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub links: Option<Vec<SuspensionLinkParam>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wheel: Option<SuspensionWheelParam>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manipulator: Option<SuspensionManipulatorParam>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kingpin: Option<SuspensionKingpinParam>,
    /// Leave out the virtual kingpin (no caster, kingpin inclination, scrub or trail).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub no_kingpin: Option<bool>,
    /// Force on the tyre at the contact patch (N).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wheel_load: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vehicle: Option<SuspensionVehicleParam>,
    /// 0 (studs aimed for most travel) .. 1 (along the design load).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strength_weight: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build: Option<SuspensionBuildParam>,
    /// suspension.update / suspension.solve: the set's timeline folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<u64>,
}

/// `suspension.link`: add a link to a set and rebuild it.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct SuspensionLinkCommandParams {
    /// The set's timeline folder.
    pub group: u64,
    pub link: SuspensionLinkParam,
}

/// `suspension.unlink`: remove a link (and springs mounted on it) from a set and rebuild it.
#[derive(Clone, Debug, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct SuspensionUnlinkParams {
    pub group: u64,
    /// The link's name.
    pub name: String,
}

/// `suspension.inspect`.
#[derive(Clone, Debug, Default, Deserialize, JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct SuspensionInspectParams {
    /// One set's timeline folder; default every set.
    #[serde(default)]
    pub group: Option<u64>,
}

/// The DOF count.
#[derive(Clone, Debug, Default, Serialize, JsonSchema)]
pub struct SuspensionDof {
    pub links: usize,
    pub rank: usize,
    /// Free motions: 1 is right (wheel travel).
    pub free: usize,
    pub redundant: Vec<String>,
    pub summary: String,
}

#[derive(Clone, Debug, Default, Serialize, JsonSchema)]
pub struct SuspensionSpringRow {
    pub name: String,
    pub length: f64,
    pub compression: f64,
    pub force: f64,
    pub motion_ratio: Option<f64>,
    pub wheel_rate: Option<f64>,
    pub wheel_damping: Option<f64>,
}

#[derive(Clone, Debug, Default, Serialize, JsonSchema)]
pub struct SuspensionLinkRow {
    pub name: String,
    pub length: f64,
    /// Axial force under the wheel load (N, tension positive).
    pub force: Option<f64>,
}

/// The outputs at one pose.
#[derive(Clone, Debug, Default, Serialize, JsonSchema)]
pub struct SuspensionPoseRow {
    /// Along the manipulator's path (mm).
    pub s: f64,
    /// Wheel centre height change (mm, bump positive).
    pub travel: f64,
    pub wheel_centre: [f64; 3],
    pub contact_patch: [f64; 3],
    /// deg, top outboard positive.
    pub camber: f64,
    /// deg, toe-in positive.
    pub toe: f64,
    pub caster: Option<f64>,
    pub kingpin_inclination: Option<f64>,
    pub scrub_radius: Option<f64>,
    pub trail: Option<f64>,
    pub roll_centre_height: Option<f64>,
    pub front_ic: Option<[f64; 3]>,
    pub side_ic: Option<[f64; 3]>,
    /// %: front anti-dive / rear anti-lift.
    pub anti_brake: Option<f64>,
    /// %: front anti-lift / rear anti-squat.
    pub anti_drive: Option<f64>,
    pub springs: Vec<SuspensionSpringRow>,
    pub links: Vec<SuspensionLinkRow>,
    pub spring_force_needed: Option<f64>,
}

/// A ball joint over the sweep.
#[derive(Clone, Debug, Default, Serialize, JsonSchema)]
pub struct SuspensionJointRow {
    pub link: String,
    /// a | b.
    pub end: String,
    pub point: String,
    /// fixed | moving: the body the stud is bolted to.
    pub body: String,
    /// The stud direction used (design position).
    pub stud: [f64; 3],
    /// The direction that centres the articulation.
    pub stud_travel: [f64; 3],
    /// The load line at the design position.
    pub stud_strength: Option<[f64; 3]>,
    pub from_user: bool,
    pub cone: f64,
    pub max_articulation: f64,
    pub margin: f64,
    pub binds: bool,
    pub load_angle_design: Option<f64>,
    pub load_angle_max: Option<f64>,
    pub elevation: f64,
    pub azimuth: f64,
    /// Per pose (deg).
    pub articulation: Vec<f64>,
}

/// `suspension.solve`.
#[derive(Clone, Debug, Default, Serialize, JsonSchema)]
pub struct SuspensionSweepResult {
    pub dof: SuspensionDof,
    pub design: SuspensionPoseRow,
    pub poses: Vec<SuspensionPoseRow>,
    pub joints: Vec<SuspensionJointRow>,
    pub warnings: Vec<String>,
    pub stopped: Option<String>,
    /// The suspension as explicit parameters.
    pub params: Value,
    /// In the warn parameter-check mode: what the call's parameters got wrong.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub param_warnings: Vec<String>,
}

/// `suspension.create`, `.update`, `.link`, `.unlink`.
#[derive(Clone, Debug, Default, Serialize, JsonSchema)]
pub struct SuspensionResult {
    /// The set's timeline folder.
    pub group: Option<u64>,
    /// The folder it replaced (update, link, unlink).
    pub replaced: Option<u64>,
    pub name: String,
    pub features: Vec<u64>,
    pub bodies: Vec<String>,
    /// The construction points made, by name.
    pub points: Vec<String>,
    pub dof: SuspensionDof,
    pub design: SuspensionPoseRow,
    pub joints: Vec<SuspensionJointRow>,
    pub warnings: Vec<String>,
    pub stopped: Option<String>,
    pub params: Value,
    /// In the warn parameter-check mode: what the call's parameters got wrong.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub param_warnings: Vec<String>,
}

/// One set kept in the design.
#[derive(Clone, Debug, Default, Serialize, JsonSchema)]
pub struct SuspensionSet {
    pub group: u64,
    pub name: String,
    pub features: Vec<u64>,
    /// As explicit `suspension.create` parameters.
    pub params: Value,
}

/// `suspension.inspect`.
#[derive(Clone, Debug, Default, Serialize, JsonSchema)]
pub struct SuspensionInspectResult {
    pub sets: Vec<SuspensionSet>,
    /// In the warn parameter-check mode: what the call's parameters got wrong.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub param_warnings: Vec<String>,
}
