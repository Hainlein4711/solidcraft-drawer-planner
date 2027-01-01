#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

#[allow(dead_code)]
mod common;
mod planner;

#[cfg(target_arch = "wasm32")]
mod component {
    wit_bindgen::generate!({ path: "wit", world: "command-plugin" });

    use craft::plugin::types::{FieldFailure, PluginError};
    use craft::plugin::{commands, forms, storage};
    use exports::craft::plugin::entry::Guest;
    use serde_json::{Value, json};

    use crate::common::{self, MeasuredBody, PlanError, Step};
    use crate::planner;

    struct Plugin;

    impl Guest for Plugin {
        fn execute(entry: String, params: String) -> Result<String, PluginError> {
            let params: Value =
                serde_json::from_str(&params).map_err(|e| invalid("params", e.to_string()))?;
            common::object(&params).map_err(from_plan)?;
            let result = match entry.as_str() {
                "drawer-grid-bins" => run_grid_bins(&params),
                "divider-grid" => run_divider_grid(&params),
                "label-tray" => run_label_tray(&params),
                "tray-stack-lid" => run_tray_stack(&params),
                "edit-last" => run_edit_last(),
                other => Err(invalid("entry", format!("unknown entry: {other}"))),
            };
            if result.is_ok() && entry != "edit-last" {
                let _ = commands::run("view.fit", "{}");
                if !is_preview() {
                    let saved = json!({ "entry": entry, "params": params });
                    let _ = storage::put_blob(
                        "last_run.json",
                        saved.to_string().as_bytes(),
                        false,
                        false,
                    );
                }
            }
            result
        }
    }

    fn is_preview() -> bool {
        commands::run("plugin.preview", "{}")
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .and_then(|v| v.get("preview")?.as_bool())
            .unwrap_or(false)
    }

    fn run_edit_last() -> Result<String, PluginError> {
        let Ok(bytes) = storage::get_blob(None, "last_run.json", 0, 1_048_576) else {
            return Err(invalid(
                "edit-last",
                "no previous drawer layout found in this design yet: create one first",
            ));
        };
        if bytes.is_empty() {
            return Err(invalid(
                "edit-last",
                "no previous drawer layout found in this design yet: create one first",
            ));
        }
        let text = String::from_utf8(bytes)
            .map_err(|e| invalid("edit-last", format!("invalid stored UTF-8: {e}")))?;
        let saved: Value = serde_json::from_str(&text)
            .map_err(|e| invalid("edit-last", format!("invalid stored JSON: {e}")))?;
        let entry = saved
            .get("entry")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| invalid("edit-last", "stored run has no entry name"))?;
        let params = saved.get("params").cloned().unwrap_or_else(|| json!({}));
        match forms::open(entry, &params.to_string()) {
            Ok(()) => Ok(json!({"opened": true, "entry": entry, "params": params}).to_string()),
            Err(_) => Ok(json!({
                "opened": false,
                "entry": entry,
                "params": params,
                "note": "Run Edit Last Layout interactively in SolidCraft to reopen the pre-filled dialog."
            })
            .to_string()),
        }
    }

    fn run_steps(steps: &[Step], mut names: Vec<String>) -> Result<Vec<String>, PluginError> {
        let mut sketches: Vec<Value> = Vec::new();
        for step in steps {
            let mut call = step.params.clone();
            common::resolve_sketch_refs(&mut call, &sketches).map_err(from_plan)?;
            if !step.creates
                && let Some(target) = names.get(step.part)
            {
                call["targets"] = json!([target]);
            }
            let reply = commands::run(step.command, &call.to_string())?;
            if step.command == common::SKETCH_CREATE {
                let id = common::sketch_id(&parse(&reply)?)
                    .ok_or_else(|| invalid("reply", "sketch.create gave no sketch id"))?;
                sketches.push(id);
            }
            if step.creates
                && let Some(slot) = names.get_mut(step.part)
            {
                *slot = created(&reply, slot);
            }
        }
        Ok(names)
    }

    fn measure_bodies() -> Result<Vec<MeasuredBody>, PluginError> {
        let measure = parse(&commands::run("inspect.measure", "{}")?)?;
        Ok(common::measured_bodies(&measure))
    }

    fn first(names: &[String]) -> &str {
        names.first().map(String::as_str).unwrap_or_default()
    }

    fn run_grid_bins(params: &Value) -> Result<String, PluginError> {
        let r = planner::grid_bins_request(params).map_err(from_plan)?;
        let bodies = measure_bodies()?;
        let x = common::origin_x(&bodies);
        let (steps, initial_names) = planner::grid_bins_steps(&r, x);
        let names = run_steps(&steps, initial_names)?;
        Ok(planner::grid_bins_reply(&r, &names).to_string())
    }

    fn run_divider_grid(params: &Value) -> Result<String, PluginError> {
        let r = planner::divider_grid_request(params).map_err(from_plan)?;
        let bodies = measure_bodies()?;
        let x = common::origin_x(&bodies);
        let names = run_steps(&planner::divider_grid_steps(&r, x), vec!["Divider Grid".into()])?;
        Ok(json!({
            "body": first(&names),
            "x_divisions": r.x_divisions,
            "y_divisions": r.y_divisions,
            "cell_width_mm": common::round(r.drawer_width_mm / r.x_divisions as f64),
            "cell_depth_mm": common::round(r.drawer_depth_mm / r.y_divisions as f64),
        })
        .to_string())
    }

    fn run_label_tray(params: &Value) -> Result<String, PluginError> {
        let r = planner::label_tray_request(params).map_err(from_plan)?;
        let bodies = measure_bodies()?;
        let x = common::origin_x(&bodies);
        let names = run_steps(&planner::label_tray_steps(&r, x), vec!["Label Tray".into()])?;
        Ok(json!({
            "body": first(&names),
            "compartments": r.compartments,
            "width_mm": r.width_mm,
            "depth_mm": r.depth_mm,
            "height_mm": r.height_mm,
        })
        .to_string())
    }

    fn run_tray_stack(params: &Value) -> Result<String, PluginError> {
        let r = planner::tray_stack_request(params).map_err(from_plan)?;
        let bodies = measure_bodies()?;
        let x = common::origin_x(&bodies);
        let initial = if r.include_lid {
            vec!["Stackable Tray".into(), "Tray Lid".into()]
        } else {
            vec!["Stackable Tray".into()]
        };
        let names = run_steps(&planner::tray_stack_steps(&r, x), initial)?;
        Ok(json!({
            "bodies": names,
            "include_lid": r.include_lid,
        })
        .to_string())
    }

    fn parse(reply: &str) -> Result<Value, PluginError> {
        serde_json::from_str(reply).map_err(|e| invalid("reply", e.to_string()))
    }

    fn created(reply: &str, default: &str) -> String {
        parse(reply)
            .ok()
            .and_then(|v| {
                v.get("created_bodies")
                    .and_then(Value::as_array)
                    .and_then(|a| a.first())
                    .and_then(Value::as_str)
                    .map(String::from)
            })
            .unwrap_or_else(|| default.to_string())
    }

    fn invalid(field: &str, reason: impl Into<String>) -> PluginError {
        PluginError::InvalidInput(FieldFailure {
            field: field.into(),
            reason: reason.into(),
        })
    }

    fn from_plan(err: PlanError) -> PluginError {
        match err {
            PlanError::Field { field, reason } => {
                PluginError::InvalidInput(FieldFailure {
                    field: field.into(),
                    reason,
                })
            }
        }
    }

    export!(Plugin);
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::planner;

    #[test]
    fn grid_bins_computes_exact_bin_dimensions_and_steps() {
        let r = planner::grid_bins_request(&json!({
            "drawer_width_mm": 241.0,
            "drawer_depth_mm": 180.5,
            "cols": 3,
            "rows": 2,
            "clearance_mm": 0.5,
            "finger_scoop": true
        }))
        .unwrap();
        let (bw, bd) = planner::bin_dimensions(
            r.drawer_width_mm,
            r.drawer_depth_mm,
            r.cols,
            r.rows,
            r.clearance_mm,
        );
        assert!((bw - 80.0).abs() < 1e-6);
        assert!((bd - 90.0).abs() < 1e-6);
        let (steps, names) = planner::grid_bins_steps(&r, 0.0);
        assert_eq!(names.len(), 6);
        assert_eq!(steps.len(), 18); // 3 steps per bin (box + pocket + scoop)
    }

    #[test]
    fn grid_bins_rejects_excessive_columns() {
        let err = planner::grid_bins_request(&json!({
            "drawer_width_mm": 80.0,
            "cols": 8,
            "wall_mm": 2.0
        }))
        .unwrap_err();
        assert!(matches!(
            err,
            crate::common::PlanError::Field { field: "cols", .. }
        ));
    }

    #[test]
    fn divider_grid_builds_outer_frame_and_internal_ribs() {
        let r = planner::divider_grid_request(&json!({
            "x_divisions": 4,
            "y_divisions": 3,
            "outer_frame": true
        }))
        .unwrap();
        let steps = planner::divider_grid_steps(&r, 0.0);
        // 5 vertical + 4 horizontal = 9 walls
        assert_eq!(steps.len(), 9);
        assert!(steps[0].creates);
        assert!(steps.iter().skip(1).all(|s| !s.creates));
    }

    #[test]
    fn divider_grid_rejects_tight_divisions() {
        let err = planner::divider_grid_request(&json!({
            "drawer_width_mm": 80.0,
            "x_divisions": 12,
            "wall_mm": 3.0
        }))
        .unwrap_err();
        assert!(matches!(
            err,
            crate::common::PlanError::Field {
                field: "x_divisions",
                ..
            }
        ));
    }

    #[test]
    fn label_tray_builds_compartments_and_front_slot() {
        let r = planner::label_tray_request(&json!({
            "compartments": 4
        }))
        .unwrap();
        let steps = planner::label_tray_steps(&r, 0.0);
        // 1 outer + 4 pockets + 1 front label slot = 6
        assert_eq!(steps.len(), 6);
    }

    #[test]
    fn tray_stack_lid_builds_two_bodies_when_lid_enabled() {
        let r = planner::tray_stack_request(&json!({
            "include_lid": true
        }))
        .unwrap();
        let steps = planner::tray_stack_steps(&r, 0.0);
        let creates_count = steps.iter().filter(|s| s.creates).count();
        assert_eq!(creates_count, 2);
    }
}
