//! Car suspension kinematics for SolidCraft's Suspension Designer: pure math, no dependencies.
//!
//! A corner is two groups of points, fixed (chassis and subframe hard points) and moving (the
//! upright: wheel centre, link outer ends, spring mount), and the links the user draws between
//! them: rigid links with a ball joint or bushing at each end, and springs/dampers. Five
//! independent rigid links leave the upright one motion, wheel travel; a manipulator sweeps it
//! (a moving point driven between two points, or a fixed point such as a rack's inner tie-rod
//! end moved along a path). [`sweep`] solves every step and reports alignment, roll centre,
//! anti features, spring motion ratio and wheel rate, link forces under the wheel load, and for
//! every ball joint the stud direction ("bolted at an angle") that keeps its articulation
//! centred in its cone, leaning towards the load line as far as the cone allows.
//!
//! See [`report`] for the definitions and references, [`solve`] for the solver.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]
#![forbid(unsafe_code)]

pub mod linalg;
pub mod model;
pub mod report;
pub mod solve;
pub mod v3;

pub use model::{
    Axle, BallJoint, End, Error, Group, Kingpin, Link, LinkKind, Manipulator, Mount, Point, Spring, Suspension, TEMPLATES, Target, Vehicle, Wheel,
    double_wishbone, empty, five_link_rear, template,
};
pub use report::{JointOut, LinkOut, PoseOut, SpringOut, Sweep, cone_centre, design, sweep};
pub use solve::{Dof, dof};

#[cfg(test)]
mod tests;
