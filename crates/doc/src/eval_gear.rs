//! The Gear feature: its values make a [`solidcraft_gear`] plan on every evaluation, and each of
//! the plan's bodies is built straight with the kernel, step by step (a prism, a twisted prism, a
//! loft, a revolve or a coil, each new or joined to, cut from or intersected with the body so far),
//! the same steps `gear.create` once wrote out as sketches and features. The bodies keep the names
//! the feature stores (`body_names`, in the plan's order), so later features find them again
//! whatever the values become.

use super::*;
use solidcraft_gear::geom::{Outline, Region as GearRegion, Seg as GearSeg};
use solidcraft_gear::{Frame as GearFrame, Op as GearOp, Step as GearStep, V2};

/// Points of an outline closer than this (mm) are one point, as `gear.create` once joined them.
const JOIN: f64 = 1e-7;

pub(crate) fn eval(doc: &Document, vals: &BTreeMap<String, Value>, f: &Feature, st: &mut ModelState, warning: &mut Option<String>) -> Result<()> {
    let spec = crate::gear::spec(&f.kind, &|e, k| val(vals, e, k))?;
    let plan = crate::gear::plan(&spec)?;
    for w in &plan.warnings {
        append_warning(warning, w.clone());
    }
    for (k, body) in plan.bodies.iter().enumerate() {
        build_body(doc, f, st, k, body, warning).map_err(|e| DocError::Invalid(format!("{}: {e}", body.name)))?;
    }
    Ok(())
}

fn v3(a: [f64; 3]) -> Vec3 {
    Vec3::new(a[0], a[1], a[2])
}

fn v2(p: V2) -> Vec2 {
    Vec2::new(p.x, p.y)
}

/// The plane through `origin` with axes `x`, `y` (world).
fn plane(origin: [f64; 3], x: [f64; 3], y: [f64; 3]) -> Plane {
    Plane { origin: v3(origin), x: v3(x), y: v3(y) }
}

/// One body of the plan: its first step makes it (named by the feature's `k`th body name), the
/// rest change it.
fn build_body(doc: &Document, f: &Feature, st: &mut ModelState, k: usize, body: &solidcraft_gear::Body, warning: &mut Option<String>) -> Result<()> {
    let fr: &GearFrame = &body.frame;
    let mut name: Option<String> = None;
    for step in &body.steps {
        let op = match step {
            GearStep::Prism { op, .. } | GearStep::Loft { op, .. } | GearStep::Revolve { op, .. } | GearStep::Coil { op, .. } => *op,
        };
        match (&name, op) {
            (None, GearOp::New) => {
                let tools = step_tools(fr, step, 0.0)?;
                let made = match tools.len() {
                    0 => return Err(DocError::Invalid("the step makes nothing".into())),
                    1 => tools.into_iter().next().ok_or_else(|| DocError::Invalid("the step makes nothing".into()))?,
                    _ => kernel::union_all(&tools.iter().collect::<Vec<_>>())?,
                };
                let n = new_name(st, f, k);
                st.bodies.push(ModelBody::traced_new(n.clone(), Traced::unnamed(made), f.id));
                name = Some(n);
            }
            (None, _) => return Err(DocError::Invalid("the first step must make the body".into())),
            (Some(_), GearOp::New) => return Err(DocError::Invalid("only the first step makes the body".into())),
            (Some(n), op) => {
                let op = match op {
                    GearOp::Join => Operation::Join,
                    GearOp::Cut => Operation::Cut,
                    _ => Operation::Intersect,
                };
                if !matches!(step, GearStep::Revolve { .. }) {
                    let traced: Vec<Traced> = step_tools(fr, step, 0.0)?.into_iter().map(Traced::unnamed).collect();
                    apply_traced(doc, st, f, traced, op, std::slice::from_ref(n))?;
                    continue;
                }
                // A bevel's back and front cones: the kernel sometimes refuses the trim where the
                // cones graze a root fillet, so it is tried again a hair further along, and left
                // out with a warning if it still fails, as `gear.create` once did.
                let mut last = None;
                for nudge in [0.0, 0.0137, -0.0213, 0.0391] {
                    let before = st.clone();
                    let mut trim = || {
                        step_tools(fr, step, nudge)
                            .and_then(|tools| apply_traced(doc, st, f, tools.into_iter().map(Traced::unnamed).collect(), op, std::slice::from_ref(n)))
                    };
                    // The trim's own check runs now, not at the feature's end, so a result the
                    // check refuses is tried again here (unless checks are off altogether).
                    let tried = if EVAL_VALIDATION.get() == kernel::Validation::Off { trim() } else { kernel::validating(kernel::Validation::EachStep, trim).0 };
                    match tried {
                        Ok(()) => {
                            last = None;
                            break;
                        }
                        Err(e) => {
                            *st = before;
                            last = Some(e);
                        }
                    }
                }
                if let Some(e) = last {
                    append_warning(warning, format!("{}: the back and front cones could not be trimmed ({e}); the teeth ends are left flat", body.name));
                }
            }
        }
    }
    Ok(())
}

/// The solids one step adds, cuts or intersects with.
fn step_tools(fr: &GearFrame, step: &GearStep, nudge: f64) -> Result<Vec<Body>> {
    let (x, y, z) = (fr.x, fr.y(), fr.z);
    match step {
        GearStep::Prism { region, z0, height, twist, .. } => {
            let at = plane(fr.world([0.0, 0.0, *z0]), x, y);
            let regions = regions(region)?;
            if twist.abs() < 1e-12 {
                return Ok(kernel::extrude(&at, &regions, 0.0, *height)?);
            }
            // A twisted prism: the profile swept up a straight path, turning as it goes.
            let path = [kernel::PathSeg::Line { a: at.origin, b: v3(fr.world([0.0, 0.0, *z0 + *height])) }];
            let ctl = kernel::SweepControl { twist: *twist, ..kernel::SweepControl::default() };
            ctl.check()?;
            regions.iter().map(|r| Ok(kernel::sweep_with(&at, r, &path, &ctl)?)).collect()
        }
        GearStep::Loft { sections, .. } => {
            let mut secs = Vec::new();
            for (o, h) in sections {
                // Profiles that share an edge (an outline that touches itself) are one section.
                let rs = solidcraft_sketch::merge_regions(&regions(&GearRegion { outer: vec![o.clone()], holes: Vec::new() })?);
                let [r] = &rs[..] else { return Err(DocError::Invalid("each loft section must be one profile".into())) };
                secs.push((plane(fr.world([0.0, 0.0, *h]), x, y), r.clone()));
            }
            Ok(vec![kernel::loft_regions(&secs)?])
        }
        GearStep::Revolve { profile, .. } => {
            let at = plane(fr.origin, x, z);
            let moved: Vec<V2> = profile.iter().map(|q| V2::new(q.x, q.y + nudge)).collect();
            Ok(kernel::revolve(&at, &[polygon(&moved)?], Vec2::new(0.0, 0.0), Vec2::new(0.0, 1.0), std::f64::consts::TAU)?)
        }
        GearStep::Coil { section, pitch, height, left, .. } => {
            if !(pitch.is_finite() && pitch.abs() > 1e-9 && height.is_finite() && *height > 0.0) {
                return Err(DocError::Invalid("the thread's pitch and length must be positive".into()));
            }
            let at = plane(fr.origin, x, z);
            let k = v3(z);
            // A left-handed coil turns about −axis and climbs along +axis: mirror the pitch.
            let (axis, p) = if *left { (k * -1.0, -*pitch) } else { (k, *pitch) };
            Ok(vec![kernel::sweep_helix(&at, &polygon(section)?, v3(fr.origin), axis, p, height / pitch)?])
        }
    }
}

/// A closed polygon as a region, counter-clockwise.
fn polygon(pts: &[V2]) -> Result<Region2> {
    if pts.len() < 3 {
        return Err(DocError::Invalid("a section needs three corners or more".into()));
    }
    let mut q: Vec<Vec2> = pts.iter().map(|p| v2(*p)).collect();
    let area: f64 = (0..q.len()).map(|i| q[i].x * q[(i + 1) % q.len()].y - q[(i + 1) % q.len()].x * q[i].y).sum();
    if area < 0.0 {
        q.reverse();
    }
    Ok(Region2 { outer: solidcore_record::Loop2::polygon(&q), holes: Vec::new() })
}

/// A gear region as the kernel's regions: its outlines drawn into a sketch, read back as the
/// sketch's profiles, the outer outlines picked by a point just inside each where the region has
/// holes (the holes are profiles of their own).
fn regions(r: &GearRegion) -> Result<Vec<Region2>> {
    let mut sk = solidcraft_sketch::Sketch::new();
    {
        let mut b = sk.batch();
        let mut pts: Vec<(Vec2, usize)> = Vec::new();
        let mut pt = |b: &mut solidcraft_sketch::SketchBatch, p: V2| -> Result<usize> {
            let p = v2(p);
            if let Some((_, i)) = pts.iter().find(|(q, _)| q.dist(p) <= JOIN) {
                return Ok(*i);
            }
            let i = b.add_point(p, None)?;
            pts.push((p, i));
            Ok(i)
        };
        for o in r.outer.iter().chain(&r.holes) {
            for seg in &o.segs {
                let kind = match seg {
                    GearSeg::Line(a, c) => {
                        let (a, c) = (pt(&mut b, *a)?, pt(&mut b, *c)?);
                        (a != c).then_some(CurveKind::Line { a, b: c })
                    }
                    GearSeg::Arc { c, a, b: e, ccw } => {
                        let (a, e) = if *ccw { (*a, *e) } else { (*e, *a) };
                        let (c, a, e) = (pt(&mut b, *c)?, pt(&mut b, a)?, pt(&mut b, e)?);
                        (a != e && c != a).then_some(CurveKind::Arc { c, a, b: e })
                    }
                    GearSeg::Circle(c, rad) => Some(CurveKind::Circle { c: pt(&mut b, *c)?, r: *rad }),
                    GearSeg::Spline(fit) => {
                        let cap = solidcraft_sketch::MAX_SPLINE_POINTS;
                        let keep: Vec<V2> =
                            if fit.len() > cap { (0..cap).map(|k| fit[(k * (fit.len() - 1) + (cap - 1) / 2) / (cap - 1)]).collect() } else { fit.clone() };
                        let mut idx = Vec::new();
                        for p in keep {
                            let i = pt(&mut b, p)?;
                            if idx.last() != Some(&i) {
                                idx.push(i);
                            }
                        }
                        (idx.len() >= 2).then_some(CurveKind::Spline { pts: idx, control: false, degree: 3, periodic: false, nurbs: None, handles: Vec::new() })
                    }
                };
                if let Some(kind) = kind {
                    b.add_curve(kind, None)?;
                }
            }
        }
    }
    let profiles = find_profiles(&sk);
    if profiles.is_empty() {
        return Err(DocError::Invalid("the gear's outline does not close".into()));
    }
    if r.holes.is_empty() {
        return Ok(solidcraft_sketch::find_drawn_profiles(&sk).into_iter().map(|p| p.region).collect());
    }
    let mut out = Vec::new();
    for o in &r.outer {
        let at = inside_point(o).ok_or_else(|| DocError::Invalid("the gear's outline is empty".into()))?;
        let i = solidcraft_sketch::profile_at_point(&profiles, v2(at)).ok_or_else(|| DocError::Invalid("no profile inside the gear's outline".into()))?;
        if let Some(p) = profiles.get(i)
            && !out.contains(&p.region)
        {
            out.push(p.region.clone());
        }
    }
    Ok(out)
}

/// A point just inside an outline: by its farthest point from its middle (a tooth tip or the rim),
/// stepped in towards the middle, never inside a hole.
fn inside_point(o: &Outline) -> Option<V2> {
    let pts = o.polyline(0.01);
    let n = pts.len().max(1) as f64;
    let mid = pts.iter().fold(V2::ZERO, |a, q| a + *q) * (1.0 / n);
    let far = pts.iter().copied().max_by(|a, b| a.dist(mid).total_cmp(&b.dist(mid)))?;
    let reach = far.dist(mid);
    let step = (reach * 0.01).clamp(1e-4, 0.2);
    Some(far + (mid - far).norm() * step)
}
