//! The Suspension Designer window (`suspension.create`'s ribbon button).
//!
//! The user builds the linkage: points in two groups, Fixed (chassis hard points) and Moving
//! (the upright, rigid together), and links drawn between two picked points (tick them in the
//! table or click them in the preview, choose the link type, Link). The five-link rear corner is
//! the template it starts from; Double wishbone and Empty are the others. The motion tab holds
//! the wheel, the manipulator (the point it drives and the path's two ends, and the number of
//! steps), the wheel load, vehicle data and the virtual kingpin's link pairs.
//!
//! Everything shown is worked out by `solidcraft_suspension` from the numbers in the window, on
//! every change (a sweep takes milliseconds): the DOF count and what to add or remove, a 3D
//! preview of the linkage at the chosen step drawn from the math (no kernel builds while
//! editing), the outputs at that step, a plot of one output over the travel, and every ball
//! joint's stud direction and articulation. Create (or Update, when opened on a set) runs
//! `suspension.create` / `suspension.update`, which builds the points and solids in one step.
//!
//! The preview has fixed views and a turn slider instead of camera input of its own (the one
//! camera path is the viewport's).

use egui::{Color32, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};
use serde_json::{Value, json};
use solidcraft_suspension::{self as susp, End, Group, Link, LinkKind, Mount, Point, PoseOut, Suspension, Sweep, Target};
use solidcraft_theme::Tokens;

use crate::SolveApp;
use crate::ui_kit;

/// The command's icon (the coil spring's until the designer has its own).
const ICON: &str = "coil";

const TEMPLATE_LABELS: [&str; 3] = ["Five-link rear", "Double wishbone", "Empty"];
const TABS: [&str; 5] = ["Points", "Links", "Motion", "Outputs", "Joints"];
const LINK_TYPES: [&str; 5] = ["Ball joint – ball joint", "Bushing – ball joint", "Ball joint – bushing", "Bushing – bushing", "Spring / damper"];
const VIEWS: [&str; 4] = ["Iso", "Front", "Side", "Top"];
const PLOTS: [&str; 12] = [
    "Camber",
    "Toe (bump steer)",
    "Caster",
    "Kingpin inclination",
    "Scrub radius",
    "Mechanical trail",
    "Roll centre height",
    "Motion ratio",
    "Wheel rate",
    "Spring force",
    "Anti (braking)",
    "Anti (drive)",
];

/// A point being added.
#[derive(Clone, Debug, PartialEq)]
struct NewPoint {
    name: String,
    /// 0 fixed, 1 moving.
    group: usize,
    at: [f64; 3],
}

pub struct SuspensionWindow {
    sus: Suspension,
    /// The suspension the sweep was worked out for.
    solved_for: Option<Suspension>,
    sweep: Result<Sweep, String>,
    /// The set's timeline folder when opened on one (the primary action is then Update).
    editing: Option<u64>,
    template: usize,
    tab: usize,
    /// The pose shown: an index into the sweep's poses.
    step: usize,
    playing: bool,
    view: usize,
    /// Extra turn of the Iso view (deg).
    turn: f64,
    plot: usize,
    /// Points ticked for the next link, by name, in the order they were picked.
    picked: Vec<String>,
    link_type: usize,
    new_point: NewPoint,
    build_solids: bool,
    error: Option<String>,
}

impl SuspensionWindow {
    fn new(sus: Suspension, editing: Option<u64>) -> Self {
        let template = susp::TEMPLATES.iter().position(|t| susp::template(t).is_some_and(|s| s.name == sus.name)).unwrap_or(0);
        SuspensionWindow {
            sus,
            solved_for: None,
            sweep: Err(String::new()),
            editing,
            template,
            tab: 0,
            step: 0,
            playing: false,
            view: 0,
            turn: 0.0,
            plot: 0,
            picked: Vec::new(),
            link_type: 0,
            new_point: NewPoint { name: String::new(), group: 0, at: [0.0, 400.0, 300.0] },
            build_solids: true,
            error: None,
        }
    }

    /// Works the sweep out again when the suspension changed.
    fn refresh(&mut self) {
        if self.solved_for.as_ref() == Some(&self.sus) {
            return;
        }
        let first = self.solved_for.is_none();
        self.sweep = susp::sweep(&self.sus).map_err(|e| e.to_string());
        self.solved_for = Some(self.sus.clone());
        if let Ok(sw) = &self.sweep {
            let n = sw.poses.len();
            if first || self.step >= n {
                // Start at the pose nearest the design position.
                self.step = nearest_design(sw);
            }
        }
        self.picked.retain(|n| self.sus.point(n).is_some());
    }

    /// The pose shown, and whether it is a sweep step (else the design position).
    fn pose(&self) -> Option<&PoseOut> {
        let sw = self.sweep.as_ref().ok()?;
        sw.poses.get(self.step).or(Some(&sw.design))
    }

    fn command(&self) -> (&'static str, Value) {
        let mut p = solidcraft_engine::suspension_params_value(&self.sus);
        p["build"] = json!({"solids": self.build_solids});
        match self.editing {
            Some(g) => {
                p["group"] = json!(g);
                ("suspension.update", p)
            }
            None => ("suspension.create", p),
        }
    }
}

fn nearest_design(sw: &Sweep) -> usize {
    sw.poses.iter().enumerate().min_by(|a, b| a.1.travel.abs().total_cmp(&b.1.travel.abs())).map(|(i, _)| i).unwrap_or(0)
}

/// Opens the window on the default template. A window already open stays as it is.
pub fn open(app: &mut SolveApp) {
    if app.suspension_window.is_some() {
        return;
    }
    app.suspension_window = Some(SuspensionWindow::new(susp::five_link_rear(), None));
}

/// Whether a history folder is a suspension set the window can be opened on.
pub fn is_set(app: &SolveApp, group: u64) -> bool {
    solidcraft_engine::suspension_sets(&app.session.doc).iter().any(|(g, _, _)| *g == group)
}

/// Opens the window on the suspension set of a history folder.
pub fn open_group(app: &mut SolveApp, group: u64) -> Result<(), String> {
    let sets = solidcraft_engine::suspension_sets(&app.session.doc);
    let (_, _, params) =
        sets.iter().find(|(g, _, _)| *g == group).ok_or_else(|| "That folder is not a suspension the Suspension Designer made".to_string())?;
    let sus = solidcraft_engine::suspension_of_value(params)?;
    let mut w = SuspensionWindow::new(sus, Some(group));
    w.build_solids = params.get("build").and_then(|b| b.get("solids")).and_then(Value::as_bool).unwrap_or(true);
    app.suspension_window = Some(w);
    Ok(())
}

pub fn show(app: &mut SolveApp, ctx: &egui::Context) {
    let Some(mut w) = app.suspension_window.take() else { return };
    w.refresh();
    if w.playing
        && let Ok(sw) = &w.sweep
        && !sw.poses.is_empty()
    {
        // Back and forth through the sweep, about two seconds each way.
        let n = sw.poses.len();
        let t = ctx.input(|i| i.time);
        let phase = (t * n as f64 / 2.0) as usize % (2 * n);
        w.step = if phase < n { phase } else { 2 * n - 1 - phase };
        ctx.request_repaint();
    }
    let title = solidcraft_ui_text::tr_label("Suspension Designer");
    let create = solidcraft_ui_text::tr("ui.create");
    let close = solidcraft_ui_text::tr("ui.close");
    let primary: &str = if w.editing.is_some() { "Update" } else { create };
    let valid = w.sweep.is_ok();
    let (closed, action) = ui_kit::Window::new(egui::Id::new("sc_suspension_window"), ICON, title)
        .fields()
        .cards(3.6)
        .actions(primary, close, None)
        .show(ctx, valid, |ui| {
            body(ui, &mut w);
        });
    if closed || action == ui_kit::Action::Cancel {
        return;
    }
    if action == ui_kit::Action::Ok {
        let (command, params) = w.command();
        match app.run(command, params) {
            Ok(reply) => {
                let name = reply.get("name").and_then(Value::as_str).unwrap_or("Suspension");
                app.set_status(format!("{name}: built"), false);
                return;
            }
            Err(e) => w.error = Some(e),
        }
    }
    app.suspension_window = Some(w);
}

fn dim(ui: &mut Ui, text: impl Into<String>) {
    ui.label(egui::RichText::new(text.into()).color(Tokens::get().text_dim));
}

fn colored(ui: &mut Ui, text: impl Into<String>, color: Color32) {
    ui.label(egui::RichText::new(text.into()).color(color));
}

fn heading(ui: &mut Ui, text: &str) {
    ui.add_space(Tokens::get().space_8);
    ui.label(egui::RichText::new(solidcraft_ui_text::tr_label(text)).strong());
}

fn coord(ui: &mut Ui, v: &mut f64) {
    ui_kit::compact_number_field(ui, v, -100_000.0..=100_000.0, 1.0, "");
}

fn xyz(ui: &mut Ui, v: &mut [f64; 3]) {
    for c in v.iter_mut() {
        coord(ui, c);
    }
}

fn opt(v: Option<f64>, unit: &str, digits: usize) -> String {
    match v {
        Some(x) if x.is_finite() => format!("{x:.digits$}{unit}"),
        _ => "–".into(),
    }
}

fn body(ui: &mut Ui, w: &mut SuspensionWindow) {
    let t = Tokens::get();
    ui.horizontal(|ui| {
        ui.label(solidcraft_ui_text::tr_label("Start from"));
        let mut tpl = w.template;
        if ui_kit::dropdown_picked(ui, "suspension_template", &mut tpl, &TEMPLATE_LABELS)
            && let Some(s) = susp::TEMPLATES.get(tpl).copied().and_then(susp::template)
        {
            w.sus = s;
            w.template = tpl;
            w.picked.clear();
            w.error = None;
        }
        ui.label(solidcraft_ui_text::tr_label("Name"));
        ui_kit::text_field(ui, &mut w.sus.name, "Suspension");
    });
    // What the linkage is: one free motion, or what to add or remove.
    match &w.sweep {
        Ok(sw) => {
            colored(ui, sw.dof.summary(), if sw.dof.redundant.is_empty() { t.form_success } else { t.form_error });
            if let Some(why) = &sw.stopped {
                colored(ui, why.clone(), t.form_error);
            }
            for warning in &sw.warnings {
                colored(ui, warning.clone(), t.form_error);
            }
        }
        Err(e) => colored(ui, e.clone(), t.form_error),
    }
    if let Some(e) = &w.error {
        colored(ui, e.clone(), t.form_error);
    }
    let width = ui.available_width();
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width((width * 0.5).max(320.0));
            ui_kit::segmented(ui, &mut w.tab, &TABS, Default::default());
            match w.tab {
                0 => points_tab(ui, w),
                1 => links_tab(ui, w),
                2 => motion_tab(ui, w),
                3 => outputs_tab(ui, w),
                _ => joints_tab(ui, w),
            }
        });
        ui.vertical(|ui| {
            ui.set_width((width * 0.48).max(300.0));
            preview_ui(ui, w);
            plot_ui(ui, w);
        });
    });
}

// ---------------------------------------------------------------------------------------------
// Points and linking
// ---------------------------------------------------------------------------------------------

fn toggle_pick(picked: &mut Vec<String>, name: &str) {
    if let Some(i) = picked.iter().position(|n| n == name) {
        picked.remove(i);
    } else {
        picked.push(name.to_string());
        while picked.len() > 2 {
            picked.remove(0);
        }
    }
}

fn points_tab(ui: &mut Ui, w: &mut SuspensionWindow) {
    let mut delete = None;
    let mut pick = None;
    for (group, title) in [(Group::Fixed, "Fixed (chassis)"), (Group::Moving, "Moving (upright)")] {
        heading(ui, title);
        let rows: Vec<usize> = w.sus.points.iter().enumerate().filter(|(_, p)| p.group == group).map(|(i, _)| i).collect();
        egui::Grid::new(("suspension_points", group == Group::Fixed)).num_columns(6).striped(true).show(ui, |ui| {
            for h in ["Link", "Name", "X", "Y", "Z", ""] {
                dim(ui, solidcraft_ui_text::tr_label(h));
            }
            ui.end_row();
            for i in rows {
                let Some(name) = w.sus.points.get(i).map(|p| p.name.clone()) else { continue };
                let mut ticked = w.picked.contains(&name);
                if ui_kit::checkbox(ui, "", &mut ticked).changed() {
                    pick = Some(name.clone());
                }
                ui.label(name.as_str());
                if let Some(p) = w.sus.points.get_mut(i) {
                    xyz(ui, &mut p.pos);
                }
                if ui_kit::button(ui, "Delete", ui_kit::Button::Small).clicked() {
                    delete = Some(name);
                }
                ui.end_row();
            }
        });
    }
    if let Some(n) = pick {
        toggle_pick(&mut w.picked, &n);
    }
    if let Some(n) = delete {
        w.error = w.sus.remove_point(&n).err().map(|e| e.to_string());
    }
    heading(ui, "Add a point");
    ui.horizontal(|ui| {
        ui_kit::text_field(ui, &mut w.new_point.name, "name");
        ui_kit::dropdown(ui, "suspension_new_point_group", &mut w.new_point.group, &["Fixed", "Moving"]);
        xyz(ui, &mut w.new_point.at);
        if ui_kit::button(ui, "Add", ui_kit::Button::Small).clicked() {
            let group = if w.new_point.group == 0 { Group::Fixed } else { Group::Moving };
            let name = if w.new_point.name.trim().is_empty() { w.sus.fresh_name("point") } else { w.new_point.name.trim().to_string() };
            match w.sus.add_point(Point { name: name.clone(), group, pos: w.new_point.at }) {
                Ok(()) => {
                    w.error = None;
                    w.new_point.name.clear();
                    toggle_pick(&mut w.picked, &name);
                }
                Err(e) => w.error = Some(e.to_string()),
            }
        }
    });
    link_row(ui, w);
}

/// The Link action: the two picked points, the link type, and the button.
fn link_row(ui: &mut Ui, w: &mut SuspensionWindow) {
    heading(ui, "Link two points");
    let picked = match w.picked.as_slice() {
        [] => "Tick two points (or click them in the preview)".to_string(),
        [a] => format!("{a} and …"),
        [a, b, ..] => format!("{a} and {b}"),
    };
    dim(ui, picked);
    ui.horizontal(|ui| {
        ui_kit::dropdown(ui, "suspension_link_type", &mut w.link_type, &LINK_TYPES);
        let ready = w.picked.len() == 2;
        if ui_kit::button(ui, "Link", ui_kit::Button::Enabled(ready)).clicked() && ready {
            make_link(w);
        }
    });
}

fn make_link(w: &mut SuspensionWindow) {
    let (Some(a), Some(b)) = (w.picked.first().cloned(), w.picked.get(1).cloned()) else { return };
    // The fixed point first: a bushing type puts its bushing at the chassis.
    let fixed_first = w.sus.point(&b).is_some_and(|p| p.group == Group::Fixed);
    let (a, b) = if fixed_first { (b, a) } else { (a, b) };
    let kind = w.link_type;
    let name = w.sus.fresh_name(if kind == 4 { "spring" } else { "link" });
    let link = match kind {
        1 => Link::bushing_ball(&name, &a, &b),
        2 => {
            let mut l = Link::bushing_ball(&name, &a, &b);
            if let LinkKind::Rigid { ends, .. } = &mut l.kind {
                ends.swap(0, 1);
            }
            l
        }
        3 => {
            let mut l = Link::ball_ball(&name, &a, &b);
            if let LinkKind::Rigid { ends, .. } = &mut l.kind {
                *ends = [End::Bushing, End::Bushing];
            }
            l
        }
        4 => Link::spring(&name, Mount::point(&a), Mount::point(&b), susp::Spring::default()),
        _ => Link::ball_ball(&name, &a, &b),
    };
    match w.sus.add_link(link) {
        Ok(()) => {
            w.picked.clear();
            w.error = None;
        }
        Err(e) => w.error = Some(e.to_string()),
    }
}

// ---------------------------------------------------------------------------------------------
// Links
// ---------------------------------------------------------------------------------------------

fn type_label(l: &Link) -> &'static str {
    match &l.kind {
        LinkKind::Spring(_) => "spring",
        LinkKind::Rigid { ends, .. } => match ends {
            [End::Ball(_), End::Ball(_)] => "ball – ball",
            [End::Bushing, End::Ball(_)] => "bushing – ball",
            [End::Ball(_), End::Bushing] => "ball – bushing",
            [End::Bushing, End::Bushing] => "bushing – bushing",
        },
    }
}

fn links_tab(ui: &mut Ui, w: &mut SuspensionWindow) {
    let design = w.sweep.as_ref().ok().map(|sw| sw.design.clone());
    let rigid: Vec<String> = w.sus.links.iter().filter(|l| l.is_rigid()).map(|l| l.name.clone()).collect();
    let moving: Vec<String> = w.sus.points.iter().filter(|p| p.group == Group::Moving).map(|p| p.name.clone()).collect();
    let mut delete = None;
    egui::Grid::new("suspension_links").num_columns(5).striped(true).show(ui, |ui| {
        for h in ["Link", "Between", "Type", "Length / force", ""] {
            dim(ui, solidcraft_ui_text::tr_label(h));
        }
        ui.end_row();
        for (li, l) in w.sus.links.iter_mut().enumerate() {
            ui.label(l.name.as_str());
            ui.label(format!("{} – {}", l.a.label(), l.b.label()));
            ui.label(type_label(l));
            let row = design.as_ref().and_then(|d| d.links.get(li));
            ui.label(match row {
                Some(r) => format!("{:.1} mm / {}", r.length, opt(r.force, " N", 0)),
                None => "–".into(),
            });
            if ui_kit::button(ui, "Delete", ui_kit::Button::Small).clicked() {
                delete = Some(l.name.clone());
            }
            ui.end_row();
            // The link's own numbers on the row below.
            ui.label("");
            ui.horizontal(|ui| match &mut l.kind {
                LinkKind::Rigid { ends, diameter } => {
                    dim(ui, "Ø");
                    ui_kit::compact_number_field(ui, diameter, 1.0..=200.0, 0.5, " mm");
                    for (tag, end) in ["a", "b"].iter().zip(ends.iter_mut()) {
                        if let End::Ball(b) = end {
                            dim(ui, format!("cone {tag}"));
                            ui_kit::compact_number_field(ui, &mut b.cone_deg, 1.0..=89.0, 0.5, "°");
                        }
                    }
                }
                LinkKind::Spring(s) => {
                    dim(ui, "rate");
                    ui_kit::compact_number_field(ui, &mut s.rate, 0.1..=100_000.0, 1.0, " N/mm");
                    let mut preload = s.preload.unwrap_or(0.0);
                    dim(ui, "preload");
                    if ui_kit::compact_number_field(ui, &mut preload, -1e6..=1e6, 10.0, " N").changed() {
                        s.preload = Some(preload);
                        s.free_length = None;
                    }
                    let mut damping = s.damping.unwrap_or(0.0);
                    dim(ui, "damping");
                    if ui_kit::compact_number_field(ui, &mut damping, 0.0..=1000.0, 0.1, " N·s/mm").changed() {
                        s.damping = (damping > 0.0).then_some(damping);
                    }
                }
            });
            ui.end_row();
            if let LinkKind::Spring(_) = l.kind {
                // The spring's moving end: a moving point, or along a rigid link.
                ui.label("");
                ui.horizontal(|ui| {
                    let mut options: Vec<String> = moving.clone();
                    options.extend(rigid.iter().map(|r| format!("on {r}")));
                    let current = match &l.b {
                        Mount::Point(n) => options.iter().position(|o| o == n),
                        Mount::OnLink { link, .. } => options.iter().position(|o| *o == format!("on {link}")),
                    };
                    let mut sel = current.unwrap_or(0);
                    let labels: Vec<&str> = options.iter().map(String::as_str).collect();
                    dim(ui, "lower mount");
                    if ui_kit::dropdown_picked(ui, &format!("suspension_spring_mount_{li}"), &mut sel, &labels)
                        && let Some(o) = options.get(sel)
                    {
                        l.b = match o.strip_prefix("on ") {
                            Some(link) => Mount::OnLink { link: link.to_string(), t: 0.6 },
                            None => Mount::Point(o.clone()),
                        };
                    }
                    if let Mount::OnLink { t, .. } = &mut l.b {
                        dim(ui, "along");
                        ui_kit::compact_number_field(ui, t, 0.0..=1.0, 0.01, "");
                    }
                });
                ui.end_row();
            }
        }
    });
    if let Some(n) = delete {
        match w.sus.remove_link(&n) {
            Ok(also) if !also.is_empty() => w.error = Some(format!("removed {n} and the springs on it: {}", also.join(", "))),
            Ok(_) => w.error = None,
            Err(e) => w.error = Some(e.to_string()),
        }
    }
    link_row(ui, w);
}

// ---------------------------------------------------------------------------------------------
// Motion: wheel, manipulator, loads, kingpin
// ---------------------------------------------------------------------------------------------

fn pick_name(ui: &mut Ui, id: &str, current: &mut String, options: &[String]) {
    let mut sel = options.iter().position(|o| o == current).unwrap_or(0);
    let labels: Vec<&str> = options.iter().map(String::as_str).collect();
    if ui_kit::dropdown_picked(ui, id, &mut sel, &labels)
        && let Some(o) = options.get(sel)
    {
        *current = o.clone();
    }
}

fn motion_tab(ui: &mut Ui, w: &mut SuspensionWindow) {
    let moving: Vec<String> = w.sus.points.iter().filter(|p| p.group == Group::Moving).map(|p| p.name.clone()).collect();
    let all: Vec<String> = w.sus.points.iter().map(|p| p.name.clone()).collect();
    let rigid: Vec<String> = w.sus.links.iter().filter(|l| l.is_rigid()).map(|l| l.name.clone()).collect();
    heading(ui, "Wheel");
    ui.horizontal(|ui| {
        dim(ui, "centre");
        pick_name(ui, "suspension_wheel_centre", &mut w.sus.wheel.centre, &moving);
        dim(ui, "tyre radius");
        ui_kit::compact_number_field(ui, &mut w.sus.wheel.radius, 50.0..=2000.0, 1.0, " mm");
    });
    ui.horizontal(|ui| {
        dim(ui, "spin axis (outboard)");
        xyz(ui, &mut w.sus.wheel.axis);
    });
    heading(ui, "Manipulator");
    dim(ui, "A moving point is driven along the path (wheel travel); a fixed point is moved along it with the wheel centre held (a steering rack).");
    ui.horizontal(|ui| {
        dim(ui, "drives");
        let mut name = w.sus.manipulator.target.point().to_string();
        pick_name(ui, "suspension_manipulator_point", &mut name, &all);
        if name != w.sus.manipulator.target.point() {
            w.sus.manipulator.target = match w.sus.point(&name).map(|p| p.group) {
                Some(Group::Fixed) => Target::Fixed(name),
                _ => Target::Moving(name),
            };
        }
        dim(ui, "steps");
        ui_kit::number_field(ui, &mut w.sus.manipulator.steps, 1..=susp::model::MAX_STEPS, 0.2, "");
    });
    ui.horizontal(|ui| {
        dim(ui, "from");
        xyz(ui, &mut w.sus.manipulator.start);
    });
    ui.horizontal(|ui| {
        dim(ui, "to");
        xyz(ui, &mut w.sus.manipulator.end);
    });
    if ui_kit::button(ui, "Travel ±80 mm at the driven point", ui_kit::Button::Small).clicked()
        && let Some(p) = w.sus.point(w.sus.manipulator.target.point())
    {
        let at = p.pos;
        w.sus.manipulator.start = [at[0], at[1], at[2] - 80.0];
        w.sus.manipulator.end = [at[0], at[1], at[2] + 80.0];
    }
    heading(ui, "Loads");
    ui.horizontal(|ui| {
        dim(ui, "wheel load at the contact patch (N)");
        xyz(ui, &mut w.sus.wheel_load);
    });
    let mut vehicle = w.sus.vehicle.is_some();
    if ui_kit::checkbox(ui, "Vehicle data (anti-dive, anti-squat)", &mut vehicle).changed() {
        w.sus.vehicle = vehicle.then(|| susp::Vehicle { axle: susp::Axle::Rear, wheelbase: 2800.0, cg_height: 520.0, brake_front: 0.65 });
    }
    if let Some(v) = &mut w.sus.vehicle {
        ui.horizontal(|ui| {
            let mut axle = usize::from(v.axle == susp::Axle::Rear);
            if ui_kit::dropdown_picked(ui, "suspension_axle", &mut axle, &["Front", "Rear"]) {
                v.axle = if axle == 0 { susp::Axle::Front } else { susp::Axle::Rear };
            }
            dim(ui, "wheelbase");
            ui_kit::compact_number_field(ui, &mut v.wheelbase, 100.0..=20_000.0, 5.0, " mm");
            dim(ui, "CG height");
            ui_kit::compact_number_field(ui, &mut v.cg_height, 10.0..=5000.0, 1.0, " mm");
            dim(ui, "front brakes");
            ui_kit::compact_number_field(ui, &mut v.brake_front, 0.0..=1.0, 0.01, "");
        });
    }
    heading(ui, "Virtual kingpin");
    let mut kingpin = w.sus.kingpin.is_some();
    if ui_kit::checkbox(ui, "From two link pairs (caster, kingpin inclination, scrub, trail)", &mut kingpin).changed() {
        w.sus.kingpin = match (kingpin, rigid.as_slice()) {
            (true, [a, b, c, d, ..]) => Some(susp::Kingpin { upper: [a.clone(), b.clone()], lower: [c.clone(), d.clone()] }),
            _ => None,
        };
    }
    if let Some(k) = &mut w.sus.kingpin {
        ui.horizontal(|ui| {
            dim(ui, "upper");
            let [u0, u1] = &mut k.upper;
            pick_name(ui, "suspension_kp_u0", u0, &rigid);
            pick_name(ui, "suspension_kp_u1", u1, &rigid);
        });
        ui.horizontal(|ui| {
            dim(ui, "lower");
            let [l0, l1] = &mut k.lower;
            pick_name(ui, "suspension_kp_l0", l0, &rigid);
            pick_name(ui, "suspension_kp_l1", l1, &rigid);
        });
    }
    heading(ui, "Ball-joint studs");
    ui.horizontal(|ui| {
        dim(ui, "most travel");
        ui_kit::slider(ui, &mut w.sus.strength_weight, 0.0..=1.0, ui_kit::Slider::default());
        dim(ui, "along the load");
    });
    heading(ui, "Build");
    ui_kit::checkbox(ui, "Solids (link tubes, ball joints, spring, upright); off: construction points only", &mut w.build_solids);
}

// ---------------------------------------------------------------------------------------------
// Outputs and joints
// ---------------------------------------------------------------------------------------------

fn outputs_tab(ui: &mut Ui, w: &mut SuspensionWindow) {
    let Some(p) = w.pose().cloned() else {
        dim(ui, "No sweep: see the message above.");
        return;
    };
    egui::Grid::new("suspension_outputs").num_columns(2).striped(true).show(ui, |ui| {
        let mut row = |label: &str, value: String| {
            dim(ui, solidcraft_ui_text::tr_label(label));
            ui.label(value);
            ui.end_row();
        };
        row("Wheel travel", format!("{:.1} mm", p.travel));
        row("Camber", format!("{:.3}°", p.camber));
        row("Toe (in +)", format!("{:.3}°", p.toe));
        row("Caster", opt(p.caster, "°", 2));
        row("Kingpin inclination", opt(p.kingpin_inclination, "°", 2));
        row("Scrub radius", opt(p.scrub_radius, " mm", 1));
        row("Mechanical trail", opt(p.trail, " mm", 1));
        row("Roll centre height", opt(p.roll_centre_height, " mm", 1));
        row("Anti (braking)", opt(p.anti_brake, " %", 1));
        row("Anti (drive)", opt(p.anti_drive, " %", 1));
        for s in &p.springs {
            row(format!("{}: length", s.name).as_str(), format!("{:.1} mm", s.length));
            row(format!("{}: force", s.name).as_str(), format!("{:.0} N", s.force));
            row(format!("{}: motion ratio", s.name).as_str(), opt(s.motion_ratio, "", 3));
            row(format!("{}: wheel rate", s.name).as_str(), opt(s.wheel_rate, " N/mm", 1));
            if s.wheel_damping.is_some() {
                row(format!("{}: wheel damping", s.name).as_str(), opt(s.wheel_damping, " N·s/mm", 2));
            }
        }
        row("Spring force to hold the load", opt(p.spring_force_needed, " N", 0));
        for l in p.links.iter().filter(|l| l.force.is_some()) {
            row(format!("{}: force (tension +)", l.name).as_str(), opt(l.force, " N", 0));
        }
    });
}

fn joints_tab(ui: &mut Ui, w: &mut SuspensionWindow) {
    let t = Tokens::get();
    let Ok(sw) = &w.sweep else {
        dim(ui, "No sweep: see the message above.");
        return;
    };
    dim(
        ui,
        "Each ball joint's stud is bolted to its body at the angle that centres the articulation over the sweep, leaning towards the load line as far as the cone allows. Lock keeps a stud where it is.",
    );
    let mut lock: Option<(String, usize, Option<[f64; 3]>)> = None;
    egui::Grid::new("suspension_joints").num_columns(7).striped(true).show(ui, |ui| {
        for h in ["Joint", "Stud (x, y, z)", "Tilt / plan", "Used / cone", "Load to stud", "", ""] {
            dim(ui, solidcraft_ui_text::tr_label(h));
        }
        ui.end_row();
        for j in &sw.joints {
            ui.label(format!("{} at {}", j.link, j.point));
            ui.label(format!("{:.3}, {:.3}, {:.3}", j.stud[0], j.stud[1], j.stud[2]));
            ui.label(format!("{:.1}° / {:.1}°", j.elevation, j.azimuth));
            let ink = if j.binds {
                t.form_error
            } else if j.margin < 3.0 {
                t.accent
            } else {
                t.form_success
            };
            colored(ui, format!("{:.1}° / {:.1}°", j.max_articulation, j.cone), ink);
            ui.label(opt(j.load_angle_design, "°", 1));
            ui.label(if j.binds {
                "binds"
            } else if j.from_user {
                "locked"
            } else {
                "optimised"
            });
            let label = if j.from_user { "Unlock" } else { "Lock" };
            if ui_kit::button(ui, label, ui_kit::Button::Small).clicked() {
                lock = Some((j.link.clone(), j.end, (!j.from_user).then_some(j.stud)));
            }
            ui.end_row();
        }
    });
    if let Some((link, end, stud)) = lock
        && let Some(l) = w.sus.links.iter_mut().find(|l| l.name == link)
        && let LinkKind::Rigid { ends, .. } = &mut l.kind
        && let Some(End::Ball(b)) = ends.get_mut(end)
    {
        b.stud = stud;
    }
}

// ---------------------------------------------------------------------------------------------
// The 3D preview, drawn from the math
// ---------------------------------------------------------------------------------------------

/// An orthographic view: screen right and up in model axes.
struct Camera {
    right: [f64; 3],
    up: [f64; 3],
    centre: [f64; 3],
    scale: f64,
    origin: Pos2,
}

impl Camera {
    fn new(view: usize, turn: f64, centre: [f64; 3], radius: f64, rect: Rect) -> Camera {
        let (yaw, pitch) = match view {
            1 => (0.0, 0.0),
            2 => (90.0, 0.0),
            3 => (180.0, 90.0),
            _ => (35.0 + turn, 25.0),
        };
        let (yaw, pitch) = (f64::to_radians(yaw), f64::to_radians(pitch));
        let d = [pitch.cos() * yaw.cos(), pitch.cos() * yaw.sin(), pitch.sin()];
        let right = [-yaw.sin(), yaw.cos(), 0.0];
        let up = susp::v3::unit(susp::v3::cross(d, right)).unwrap_or(susp::v3::Z);
        let scale = 0.45 * f64::from(rect.width().min(rect.height())) / radius.max(1.0);
        Camera { right, up, centre, scale, origin: rect.center() }
    }
    fn at(&self, p: [f64; 3]) -> Pos2 {
        let q = susp::v3::sub(p, self.centre);
        pos2(self.origin.x + (susp::v3::dot(q, self.right) * self.scale) as f32, self.origin.y - (susp::v3::dot(q, self.up) * self.scale) as f32)
    }
}

/// The centre and radius of everything the sweep moves through.
fn extent(sw: &Sweep, radius: f64) -> ([f64; 3], f64) {
    let (mut lo, mut hi) = ([f64::MAX; 3], [f64::MIN; 3]);
    for p in sw.poses.iter().chain(std::iter::once(&sw.design)) {
        for q in p.points.iter().chain(std::iter::once(&p.contact_patch)) {
            for ((l, h), v) in lo.iter_mut().zip(hi.iter_mut()).zip(q) {
                *l = l.min(*v);
                *h = h.max(*v);
            }
        }
    }
    if lo[0] > hi[0] {
        return ([0.0; 3], 500.0);
    }
    let c = susp::v3::scale(susp::v3::add(lo, hi), 0.5);
    (c, (susp::v3::dist(lo, hi) / 2.0).max(radius))
}

fn preview_ui(ui: &mut Ui, w: &mut SuspensionWindow) {
    let t = Tokens::get();
    ui.horizontal(|ui| {
        ui_kit::segmented(ui, &mut w.view, &VIEWS, Default::default());
        if w.view == 0 {
            ui_kit::slider(ui, &mut w.turn, -180.0..=180.0, ui_kit::Slider::default());
        }
    });
    let size = vec2(ui.available_width().max(280.0), 340.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, f32::from(t.control_radius), t.panel);
    let Ok(sw) = &w.sweep else { return };
    let Some(pose) = sw.poses.get(w.step).or(Some(&sw.design)) else { return };
    let (centre, radius) = extent(sw, w.sus.wheel.radius);
    let cam = Camera::new(w.view, w.turn, centre, radius, rect);
    let thin = Stroke::new(1.0, t.text_dim);
    // The wheel: its circle in the wheel plane, and the contact patch.
    if let Some(a) = susp::v3::unit(pose.wheel_axis) {
        let e1 = susp::v3::unit(susp::v3::cross(a, susp::v3::X)).or_else(|| susp::v3::unit(susp::v3::cross(a, susp::v3::Y))).unwrap_or(susp::v3::Z);
        let e2 = susp::v3::cross(a, e1);
        let r = w.sus.wheel.radius;
        let ring: Vec<Pos2> = (0..=48)
            .map(|k| {
                let th = std::f64::consts::TAU * f64::from(k) / 48.0;
                cam.at(susp::v3::add(pose.wheel_centre, susp::v3::add(susp::v3::scale(e1, r * th.cos()), susp::v3::scale(e2, r * th.sin()))))
            })
            .collect();
        painter.add(egui::Shape::line(ring, thin));
        painter.line_segment([cam.at(pose.wheel_centre), cam.at(susp::v3::add(pose.wheel_centre, susp::v3::scale(a, 120.0)))], thin);
    }
    painter.circle_filled(cam.at(pose.contact_patch), 3.0, t.text_dim);
    // The manipulator's path.
    painter.line_segment([cam.at(w.sus.manipulator.start), cam.at(w.sus.manipulator.end)], Stroke::new(1.0, t.sketch_accent));
    // The upright: the wheel centre to each moving point.
    let wc = pose.wheel_centre;
    for (i, p) in w.sus.points.iter().enumerate() {
        if p.group == Group::Moving
            && let Some(q) = pose.points.get(i)
        {
            painter.line_segment([cam.at(wc), cam.at(*q)], Stroke::new(2.0, t.accent_soft));
        }
    }
    // Links and springs.
    for (l, lo) in w.sus.links.iter().zip(&pose.links) {
        match &l.kind {
            LinkKind::Rigid { .. } => {
                painter.line_segment([cam.at(lo.a), cam.at(lo.b)], Stroke::new(3.0, t.text));
            }
            LinkKind::Spring(s) => {
                let (a, b) = (cam.at(lo.a), cam.at(lo.b));
                let d = b - a;
                let n = vec2(-d.y, d.x).normalized() * (s.coil_diameter * cam.scale * 0.5) as f32;
                let zig: Vec<Pos2> = (0..=24)
                    .map(|k| {
                        a + d * (k as f32 / 24.0)
                            + if k == 0 || k == 24 {
                                vec2(0.0, 0.0)
                            } else if k % 2 == 0 {
                                n
                            } else {
                                -n
                            }
                    })
                    .collect();
                painter.add(egui::Shape::line(zig, Stroke::new(1.5, t.form_success)));
            }
        }
    }
    // Ball-joint studs at their chosen angles.
    for j in &sw.joints {
        let Some(i) = w.sus.points.iter().position(|p| p.name == j.point) else { continue };
        let Some(at) = pose.points.get(i).copied() else { continue };
        let dir = if j.body == Group::Moving { susp::v3::mul(&pose.rotation, j.stud) } else { j.stud };
        let len = 40.0;
        let ink = if j.binds { t.form_error } else { t.form_primary };
        painter.line_segment([cam.at(at), cam.at(susp::v3::add(at, susp::v3::scale(dir, len)))], Stroke::new(2.0, ink));
    }
    // The virtual kingpin, ground to above the upper joint.
    if let Some((lo, up)) = pose.kingpin
        && let Some(k) = susp::v3::unit(susp::v3::sub(up, lo))
    {
        let below = susp::v3::sub(lo, susp::v3::scale(k, (lo[2] - pose.contact_patch[2]).max(0.0) / k[2].max(0.2)));
        painter.line_segment([cam.at(below), cam.at(susp::v3::add(up, susp::v3::scale(k, 60.0)))], Stroke::new(1.0, t.axis_z));
    }
    // The roll centre on the centre plane.
    if let Some(h) = pose.roll_centre_height {
        let rc = cam.at([pose.contact_patch[0], 0.0, pose.contact_patch[2] + h]);
        painter.line_segment([rc - vec2(5.0, 0.0), rc + vec2(5.0, 0.0)], Stroke::new(1.5, t.axis_z));
        painter.line_segment([rc - vec2(0.0, 5.0), rc + vec2(0.0, 5.0)], Stroke::new(1.5, t.axis_z));
    }
    // The points: fixed squares, moving circles; picked ones ringed.
    let hover = resp.hover_pos();
    let mut nearest: Option<(f32, usize)> = None;
    for (i, p) in w.sus.points.iter().enumerate() {
        let Some(q) = pose.points.get(i) else { continue };
        let s = cam.at(*q);
        match p.group {
            Group::Fixed => {
                painter.rect_filled(Rect::from_center_size(s, vec2(7.0, 7.0)), 0.0, t.text_dim);
            }
            Group::Moving => {
                painter.circle_filled(s, 4.0, t.accent);
            }
        }
        if w.picked.contains(&p.name) {
            painter.circle_stroke(s, 8.0, Stroke::new(2.0, t.form_primary));
        }
        if let Some(h) = hover {
            let d = h.distance(s);
            if d < 10.0 && nearest.is_none_or(|(best, _)| d < best) {
                nearest = Some((d, i));
            }
        }
    }
    if let Some((_, i)) = nearest
        && let (Some(p), Some(q)) = (w.sus.points.get(i), pose.points.get(i))
    {
        painter.text(cam.at(*q) + vec2(8.0, -8.0), egui::Align2::LEFT_BOTTOM, &p.name, egui::FontId::proportional(t.font_label), t.text);
    }
    if resp.clicked()
        && let Some((_, i)) = nearest
        && let Some(name) = w.sus.points.get(i).map(|p| p.name.clone())
    {
        toggle_pick(&mut w.picked, &name);
    }
    // The pose: a step through the sweep.
    let n = sw.poses.len();
    if n > 0 {
        ui.horizontal(|ui| {
            let mut step = w.step;
            ui_kit::slider(ui, &mut step, 0..=n - 1, ui_kit::Slider { integer: true, ..ui_kit::Slider::default() });
            w.step = step;
            ui_kit::checkbox(ui, "Play", &mut w.playing);
        });
        dim(ui, format!("step {} of {}: travel {:.1} mm, camber {:.2}°, toe {:.3}°", w.step, n - 1, pose.travel, pose.camber, pose.toe));
    }
}

fn plot_value(p: &PoseOut, which: usize) -> Option<f64> {
    let spring = p.springs.first();
    match which {
        0 => Some(p.camber),
        1 => Some(p.toe),
        2 => p.caster,
        3 => p.kingpin_inclination,
        4 => p.scrub_radius,
        5 => p.trail,
        6 => p.roll_centre_height,
        7 => spring.and_then(|s| s.motion_ratio),
        8 => spring.and_then(|s| s.wheel_rate),
        9 => spring.map(|s| s.force),
        10 => p.anti_brake,
        _ => p.anti_drive,
    }
}

/// One output over the wheel travel.
fn plot_ui(ui: &mut Ui, w: &mut SuspensionWindow) {
    let t = Tokens::get();
    ui.horizontal(|ui| {
        dim(ui, "Plot");
        ui_kit::dropdown(ui, "suspension_plot", &mut w.plot, &PLOTS);
    });
    let size = vec2(ui.available_width().max(280.0), 180.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, f32::from(t.control_radius), t.panel);
    let Ok(sw) = &w.sweep else { return };
    let pts: Vec<(f64, f64)> =
        sw.poses.iter().filter_map(|p| plot_value(p, w.plot).map(|v| (p.travel, v))).filter(|(x, y)| x.is_finite() && y.is_finite()).collect();
    if pts.len() < 2 {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            solidcraft_ui_text::tr_label("Not defined for this linkage"),
            egui::FontId::proportional(t.font_label),
            t.text_dim,
        );
        return;
    }
    let (x0, x1) = pts.iter().fold((f64::MAX, f64::MIN), |(a, b), (x, _)| (a.min(*x), b.max(*x)));
    let (mut y0, mut y1) = pts.iter().fold((f64::MAX, f64::MIN), |(a, b), (_, y)| (a.min(*y), b.max(*y)));
    if y1 - y0 < 1e-9 {
        y0 -= 1.0;
        y1 += 1.0;
    }
    let inner = rect.shrink2(vec2(44.0, 16.0));
    let to = |x: f64, y: f64| {
        pos2(inner.left() + ((x - x0) / (x1 - x0).max(1e-9)) as f32 * inner.width(), inner.bottom() - ((y - y0) / (y1 - y0)) as f32 * inner.height())
    };
    painter.rect_stroke(inner, 0.0, Stroke::new(1.0, t.border), egui::StrokeKind::Inside);
    if y0 < 0.0 && y1 > 0.0 {
        painter.line_segment([to(x0, 0.0), to(x1, 0.0)], Stroke::new(1.0, t.border));
    }
    painter.add(egui::Shape::line(pts.iter().map(|(x, y)| to(*x, *y)).collect(), Stroke::new(2.0, t.accent)));
    if let Some(p) = sw.poses.get(w.step)
        && let Some(v) = plot_value(p, w.plot)
    {
        painter.circle_filled(to(p.travel, v), 4.0, t.form_primary);
    }
    let font = egui::FontId::proportional(t.font_label * 0.9);
    painter.text(pos2(rect.left() + 4.0, inner.top()), egui::Align2::LEFT_TOP, format!("{y1:.3}"), font.clone(), t.text_dim);
    painter.text(pos2(rect.left() + 4.0, inner.bottom()), egui::Align2::LEFT_BOTTOM, format!("{y0:.3}"), font.clone(), t.text_dim);
    painter.text(pos2(inner.left(), rect.bottom() - 2.0), egui::Align2::LEFT_BOTTOM, format!("{x0:.0} mm"), font.clone(), t.text_dim);
    painter.text(pos2(inner.right(), rect.bottom() - 2.0), egui::Align2::RIGHT_BOTTOM, format!("{x1:.0} mm travel"), font, t.text_dim);
}
