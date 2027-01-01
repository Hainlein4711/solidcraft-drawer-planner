use serde_json::{Value, json};

use crate::common::{MeasuredBody, round};
use crate::planner;

pub const PANEL: &str = "drawer-cutlist";

#[derive(Debug, Clone, PartialEq)]
pub enum CellVal {
    Text(String),
    Number(f64),
    Flag(bool),
}

pub fn build_panel_data(bodies: &[MeasuredBody]) -> Vec<(String, CellVal)> {
    let mut out = Vec::new();
    let has_bodies = !bodies.is_empty();
    out.push(("/has_bodies".into(), CellVal::Flag(has_bodies)));

    let mut total_vol_cm3 = 0.0;
    for (idx, b) in bodies.iter().enumerate() {
        let prefix = format!("/bodies/{idx}");
        let sx = round((b.max[0] - b.min[0]).max(0.0));
        let sy = round((b.max[1] - b.min[1]).max(0.0));
        let sz = round((b.max[2] - b.min[2]).max(0.0));
        let vol_cm3 = round(b.volume_mm3 / 1000.0);
        let mass_g = round(vol_cm3 * 1.24);
        total_vol_cm3 += vol_cm3;
        out.push((format!("{prefix}/id"), CellVal::Text(b.name.clone())));
        out.push((format!("{prefix}/name"), CellVal::Text(b.name.clone())));
        out.push((
            format!("{prefix}/size"),
            CellVal::Text(format!("{sx:.1} × {sy:.1} × {sz:.1}")),
        ));
        out.push((format!("{prefix}/mass_g"), CellVal::Number(mass_g)));
    }

    let total_mass_g = round(total_vol_cm3 * 1.24);
    out.push((
        "/summary/state".into(),
        CellVal::Text(if bodies.is_empty() {
            "No organizer parts yet".into()
        } else {
            "Up to date".into()
        }),
    ));
    out.push((
        "/summary/totals".into(),
        CellVal::Text(format!(
            "{} part(s) | {:.1} cm³ | ~{:.1} g PLA",
            bodies.len(),
            total_vol_cm3,
            total_mass_g
        )),
    ));

    out
}

pub fn stale_panel_data() -> Vec<(String, CellVal)> {
    vec![(
        "/summary/state".into(),
        CellVal::Text("Design changed — click Refresh".into()),
    )]
}

pub fn dialog_patches(
    entry: &str,
    values: &Value,
    saved_wall: Option<f64>,
    saved_base: Option<f64>,
) -> Value {
    let mut patched = values.clone();
    if let Some(obj) = patched.as_object_mut() {
        if obj.get("wall_mm").is_none()
            && let Some(w) = saved_wall
        {
            obj.insert("wall_mm".into(), json!(w));
        }
        if obj.get("base_mm").is_none()
            && let Some(b) = saved_base
        {
            obj.insert("base_mm".into(), json!(b));
        }
    }

    let mut out = match entry {
        "drawer-grid-bins" => {
            let Ok(r) = planner::grid_bins_request(&patched) else {
                return json!({});
            };
            let (bw, bd) = planner::bin_dimensions(
                r.drawer_width_mm,
                r.drawer_depth_mm,
                r.cols,
                r.rows,
                r.clearance_mm,
            );
            let inner_w = (bw - 2.0 * r.wall_mm).max(0.0);
            let inner_d = (bd - 2.0 * r.wall_mm).max(0.0);
            json!({
                "cols": {
                    "hint": format!(
                        "{} bins | Outer: {:.1} × {:.1} mm | Inner: {:.1} × {:.1} mm",
                        r.cols * r.rows, bw, bd, inner_w, inner_d
                    )
                }
            })
        }
        "divider-grid" => {
            let Ok(r) = planner::divider_grid_request(&patched) else {
                return json!({});
            };
            let cell_w = r.drawer_width_mm / r.x_divisions as f64;
            let cell_d = r.drawer_depth_mm / r.y_divisions as f64;
            json!({
                "x_divisions": {
                    "hint": format!(
                        "{} cells | Pitch: {:.1} × {:.1} mm",
                        r.x_divisions * r.y_divisions, cell_w, cell_d
                    )
                }
            })
        }
        "label-tray" => {
            let Ok(r) = planner::label_tray_request(&patched) else {
                return json!({});
            };
            let bay_w =
                (r.width_mm - (r.compartments + 1) as f64 * r.wall_mm) / r.compartments as f64;
            let bay_d = r.depth_mm - r.label_ledge_mm - r.wall_mm;
            json!({
                "compartments": {
                    "hint": format!(
                        "{} bay(s) | Each bay: {:.1} × {:.1} mm",
                        r.compartments, bay_w, bay_d
                    )
                }
            })
        }
        "tray-stack-lid" => {
            let Ok(r) = planner::tray_stack_request(&patched) else {
                return json!({});
            };
            let inner_w = r.width_mm - 2.0 * r.wall_mm;
            let inner_d = r.depth_mm - 2.0 * r.wall_mm;
            let inner_h = r.tray_height_mm - r.base_mm - r.lip_height_mm;
            json!({
                "tray_height_mm": {
                    "hint": format!(
                        "Usable cavity: {:.1} × {:.1} × {:.1} mm | Lid: {}",
                        inner_w, inner_d, inner_h, if r.include_lid { "yes" } else { "no" }
                    )
                }
            })
        }
        _ => json!({}),
    };

    if let Some(obj) = out.as_object_mut() {
        if let Some(w) = saved_wall
            && (1.2..=5.0).contains(&w)
        {
            obj.insert("wall_mm".into(), json!({ "default": w }));
        }
        if let Some(b) = saved_base
            && (1.2..=6.0).contains(&b)
            && entry != "divider-grid"
        {
            obj.insert("base_mm".into(), json!({ "default": b }));
        }
    }

    out
}
