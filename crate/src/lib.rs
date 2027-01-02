#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

#[allow(dead_code)]
mod common;
mod cut_sheet;
mod panel;
mod planner;

#[cfg(target_arch = "wasm32")]
mod component {
    wit_bindgen::generate!({ path: "wit", world: "panel-dialog-plugin-v2" });

    use craft::plugin::types::{Datum, FieldFailure, PluginError, Value as Cell};
    use craft::plugin::{commands, forms, storage, ui_v2, user_storage};
    use exports::craft::plugin::dialog_provider;
    use exports::craft::plugin::entry::Guest;
    use exports::craft::plugin::ui_provider_v2;
    use serde_json::{Value, json};

    use crate::common::{self, MeasuredBody, PlanError, Step};
    use crate::panel::CellVal;
    use crate::{cut_sheet, panel, planner};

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
                "open-cutlist" => run_open_cutlist(),
                "refresh-panel" => run_refresh_panel(&params),
                "cut-list" => run_cut_list(&params),
                "edit-last" => run_edit_last(false),
                "replace-last" => run_edit_last(true),
                other => Err(invalid("entry", format!("unknown entry: {other}"))),
            };
            if result.is_ok()
                && !matches!(
                    entry.as_str(),
                    "edit-last" | "replace-last" | "cut-list" | "open-cutlist" | "refresh-panel"
                )
            {
                let _ = commands::run("view.fit", "{}");
                if !is_preview() {
                    let saved = json!({ "entry": entry, "params": params });
                    let _ = storage::put_blob(
                        "last_run.json",
                        saved.to_string().as_bytes(),
                        false,
                        false,
                    );
                    if let Some(w) = params.get("wall_mm").and_then(Value::as_f64) {
                        let _ = user_storage::set("wall_mm", &json!(w).to_string());
                    }
                    if let Some(b) = params.get("base_mm").and_then(Value::as_f64) {
                        let _ = user_storage::set("base_mm", &json!(b).to_string());
                    }
                }
            }
            result
        }
    }

    impl dialog_provider::Guest for Plugin {
        fn update_fields(entry: String, values: String) -> Result<String, PluginError> {
            let parsed: Value =
                serde_json::from_str(&values).map_err(|e| invalid("values", e.to_string()))?;
            let get_f64 = |key: &str| -> Option<f64> {
                user_storage::get(key)
                    .ok()
                    .flatten()
                    .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                    .and_then(|v| v.as_f64())
            };
            Ok(panel::dialog_patches(
                &entry,
                &parsed,
                get_f64("wall_mm"),
                get_f64("base_mm"),
            )
            .to_string())
        }
    }

    impl ui_provider_v2::Guest for Plugin {
        fn describe() -> ui_v2::Declarations {
            declarations()
        }
        fn on_event(_event: ui_v2::UiEvent) -> Result<(), PluginError> {
            Ok(())
        }
        fn on_enter(_workspace: String) -> Result<(), PluginError> {
            Ok(())
        }
        fn on_exit(_workspace: String) -> Result<(), PluginError> {
            Ok(())
        }
    }

    fn to_data(cells: Vec<(String, CellVal)>) -> Vec<Datum> {
        cells
            .into_iter()
            .map(|(path, val)| Datum {
                path,
                value: match val {
                    CellVal::Text(t) => Cell::Text(t),
                    CellVal::Number(n) => Cell::Number(n),
                    CellVal::Flag(b) => Cell::Flag(b),
                },
            })
            .collect()
    }

    fn declarations() -> ui_v2::Declarations {
        use ui_v2::{
            ButtonSpec, Column, Declarations, DockZone, Field, FieldKind, FormSpec, Layout, Node,
            PanelSpec, SelectionMode, TableSpec, Widget,
        };
        let col = |key: &str, label: &str, unit: Option<&str>| Column {
            key: key.into(),
            label: label.into(),
            unit: unit.map(str::to_string),
        };
        let field = |key: &str, label: &str| Field {
            key: key.into(),
            label: label.into(),
            kind: FieldKind::Text,
            choices: Vec::new(),
            on_change: None,
        };
        Declarations {
            ui_version: 1,
            panels: vec![PanelSpec {
                id: panel::PANEL.into(),
                title: "Drawer Cutlist & Fit".into(),
                zones: vec![DockZone::Right, DockZone::Bottom],
                layout: Layout {
                    root: 0,
                    nodes: vec![
                        Node {
                            widget: Widget::Group(vec![1, 2, 3]),
                        },
                        Node {
                            widget: Widget::Toolbar(vec![ButtonSpec {
                                label: "Refresh".into(),
                                icon: None,
                                entry: "refresh-panel".into(),
                                enabled: None,
                            },
                            ButtonSpec {
                                label: "Print".into(),
                                icon: None,
                                entry: "cut-list".into(),
                                enabled: None,
                            }]),
                        },
                        Node {
                            widget: Widget::Form(FormSpec {
                                bind: "/summary".into(),
                                fields: vec![
                                    field("state", "Status"),
                                    field("totals", "Totals"),
                                ],
                            }),
                        },
                        Node {
                            widget: Widget::Table(TableSpec {
                                bind: "/bodies".into(),
                                row_id: "id".into(),
                                columns: vec![
                                    col("name", "Part", None),
                                    col("size", "Dimensions (mm)", None),
                                    col("mass_g", "Est. PLA (g)", None),
                                ],
                                select: SelectionMode::None,
                                on_select: None,
                                on_edit: None,
                            }),
                        },
                    ],
                },
            }],
            workspaces: Vec::new(),
        }
    }

    fn is_preview() -> bool {
        commands::run("plugin.preview", "{}")
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .and_then(|v| v.get("preview")?.as_bool())
            .unwrap_or(false)
    }

    /// Reopens the last dialog. With `replace` SolidCraft also takes back the step that made the
    /// part. It does so only while that step is the newest one, so later work is never lost.
    fn run_edit_last(replace: bool) -> Result<String, PluginError> {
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
        if replace && is_preview() {
            return Ok(json!({"opened": false, "entry": entry}).to_string());
        }
        if replace && saved.get("listed").is_some() {
            return Err(invalid("replace-last", "the newest step is the cut list, not the part: undo it first, or use Edit Last Layout to make another one"));
        }
        match forms::open(entry, &params.to_string()) {
            Ok(()) if replace => {
                commands::run("plugin.undo_own", "{}")?;
                Ok(json!({"opened": true, "replaces": true, "entry": entry, "params": params}).to_string())
            }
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

    fn run_open_cutlist() -> Result<String, PluginError> {
        let bodies = measure_bodies()?;
        ui_v2::clear_data(panel::PANEL)?;
        ui_v2::set_data(panel::PANEL, &to_data(panel::build_panel_data(&bodies)))?;
        ui_v2::show_panel(panel::PANEL, true)?;
        Ok(json!({ "body_count": bodies.len(), "panel": panel::PANEL }).to_string())
    }

    fn run_refresh_panel(params: &Value) -> Result<String, PluginError> {
        if params.get("design").is_some() {
            ui_v2::set_data(panel::PANEL, &to_data(panel::stale_panel_data()))?;
            return Ok("{}".into());
        }
        let bodies = measure_bodies()?;
        ui_v2::clear_data(panel::PANEL)?;
        ui_v2::set_data(panel::PANEL, &to_data(panel::build_panel_data(&bodies)))?;
        Ok(json!({ "body_count": bodies.len() }).to_string())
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

    fn run_cut_list(params: &Value) -> Result<String, PluginError> {
        let picked = match params.get("targets").and_then(Value::as_array) {
            Some(a) if !a.is_empty() => common::selection_bodies(params, "targets").map_err(from_plan)?,
            _ => Vec::new(),
        };
        let measure = parse(&commands::run("inspect.measure", "{}")?)?;
        let pieces = cut_sheet::bodies(&measure, &picked).map_err(from_plan)?;
        let rows = cut_sheet::rows(&pieces);
        let mut reply = json!({ "cut_list": cut_sheet::reply(&rows) });
        // a preview lists the rows without the sheet
        if !is_preview() {
            let about = json!({"timeline": "summary", "bodies": false, "sketches": false});
            let design = parse(&commands::run("document.inspect", &about.to_string())?)?;
            let drawings = parse(&commands::run("drawing.list", "{}")?)?;
            let name = cut_sheet::unique_name(&drawings, cut_sheet::NAME);
            let title = design.get("name").and_then(Value::as_str).unwrap_or_default();
            for (command, params) in cut_sheet::steps(&rows, cut_sheet::ABOUT, title, &name, "targets").map_err(from_plan)? {
                commands::run(command, &params.to_string())?;
            }
            commands::run("drawing.close", "{}")?;
            // the newest step is now the sheet, not the part: Replace Last must not take it back
            if let Ok(bytes) = storage::get_blob(None, "last_run.json", 0, 1_048_576)
                && let Ok(mut last) = serde_json::from_slice::<Value>(&bytes)
                && last.is_object()
            {
                last["listed"] = json!(true);
                storage::put_blob("last_run.json", last.to_string().as_bytes(), false, false)?;
            }
            reply["drawing"] = json!(name);
        }
        Ok(reply.to_string())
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
            PlanError::Field { field, reason } => PluginError::InvalidInput(FieldFailure {
                field: field.into(),
                reason,
            }),
        }
    }

    export!(Plugin);
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::common::MeasuredBody;
    use crate::{panel, planner};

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
        assert_eq!(steps.len(), 18);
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

    #[test]
    fn dialog_hook_computes_inner_bin_hint_and_user_wall_default() {
        let patch = panel::dialog_patches(
            "drawer-grid-bins",
            &json!({ "drawer_width_mm": 241.0, "drawer_depth_mm": 180.5, "cols": 3, "rows": 2, "clearance_mm": 0.5 }),
            Some(2.5),
            Some(2.0),
        );
        let hint = patch["cols"]["hint"].as_str().unwrap();
        assert!(hint.contains("6 bins"));
        assert!(hint.contains("Inner:"));
        assert_eq!(patch["wall_mm"]["default"], 2.5);
        assert_eq!(patch["base_mm"]["default"], 2.0);
    }

    #[test]
    fn panel_data_computes_cutlist_totals() {
        let bodies = vec![MeasuredBody {
            name: "Bin 1x1".into(),
            volume_mm3: 10_000.0,
            area_mm2: 5_000.0,
            com: [40.0, 45.0, 21.0],
            min: [0.0, 0.0, 0.0],
            max: [80.0, 90.0, 42.0],
        }];
        let data = panel::build_panel_data(&bodies);
        assert!(data.iter().any(|(p, _)| p == "/summary/totals"));
    }
}
