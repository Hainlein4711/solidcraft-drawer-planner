use serde_json::{Value, json};

use crate::common::{
    OVERRUN, PlanError, Step, block_step, boolean, field, integer, number, round,
};

#[derive(Debug, Clone, PartialEq)]
pub struct GridBinsRequest {
    pub drawer_width_mm: f64,
    pub drawer_depth_mm: f64,
    pub bin_height_mm: f64,
    pub cols: usize,
    pub rows: usize,
    pub wall_mm: f64,
    pub base_mm: f64,
    pub clearance_mm: f64,
    pub finger_scoop: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DividerGridRequest {
    pub drawer_width_mm: f64,
    pub drawer_depth_mm: f64,
    pub height_mm: f64,
    pub x_divisions: usize,
    pub y_divisions: usize,
    pub wall_mm: f64,
    pub outer_frame: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LabelTrayRequest {
    pub width_mm: f64,
    pub depth_mm: f64,
    pub height_mm: f64,
    pub compartments: usize,
    pub wall_mm: f64,
    pub base_mm: f64,
    pub label_ledge_mm: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrayStackRequest {
    pub width_mm: f64,
    pub depth_mm: f64,
    pub tray_height_mm: f64,
    pub wall_mm: f64,
    pub base_mm: f64,
    pub lip_height_mm: f64,
    pub include_lid: bool,
    pub clearance_mm: f64,
}

pub fn grid_bins_request(params: &Value) -> Result<GridBinsRequest, PlanError> {
    let drawer_width_mm = number(params, "drawer_width_mm", 240.0, (80.0, 800.0))?;
    let drawer_depth_mm = number(params, "drawer_depth_mm", 180.0, (80.0, 800.0))?;
    let bin_height_mm = number(params, "bin_height_mm", 42.0, (18.0, 150.0))?;
    let cols = integer(params, "cols", 3, (1, 8))? as usize;
    let rows = integer(params, "rows", 2, (1, 8))? as usize;
    let wall_mm = number(params, "wall_mm", 2.0, (1.2, 5.0))?;
    let base_mm = number(params, "base_mm", 2.4, (1.2, 6.0))?;
    let clearance_mm = number(params, "clearance_mm", 0.5, (0.0, 3.0))?;
    let finger_scoop = boolean(params, "finger_scoop", true)?;

    let (bin_w, bin_d) = bin_dimensions(
        drawer_width_mm,
        drawer_depth_mm,
        cols,
        rows,
        clearance_mm,
    );
    if bin_w <= 2.0 * wall_mm + 8.0 {
        return Err(field(
            "cols",
            "too many columns for the drawer width and wall thickness",
        ));
    }
    if bin_d <= 2.0 * wall_mm + 8.0 {
        return Err(field(
            "rows",
            "too many rows for the drawer depth and wall thickness",
        ));
    }
    if bin_height_mm <= base_mm + 6.0 {
        return Err(field(
            "bin_height_mm",
            "bin height must exceed base thickness by more than 6 mm",
        ));
    }

    Ok(GridBinsRequest {
        drawer_width_mm,
        drawer_depth_mm,
        bin_height_mm,
        cols,
        rows,
        wall_mm,
        base_mm,
        clearance_mm,
        finger_scoop,
    })
}

pub fn bin_dimensions(
    drawer_width_mm: f64,
    drawer_depth_mm: f64,
    cols: usize,
    rows: usize,
    clearance_mm: f64,
) -> (f64, f64) {
    let bin_w = (drawer_width_mm - (cols.saturating_sub(1) as f64) * clearance_mm) / cols as f64;
    let bin_d = (drawer_depth_mm - (rows.saturating_sub(1) as f64) * clearance_mm) / rows as f64;
    (bin_w, bin_d)
}

pub fn grid_bins_steps(r: &GridBinsRequest, x0: f64) -> (Vec<Step>, Vec<String>) {
    let (bin_w, bin_d) = bin_dimensions(
        r.drawer_width_mm,
        r.drawer_depth_mm,
        r.cols,
        r.rows,
        r.clearance_mm,
    );
    let mut steps = Vec::new();
    let mut names = Vec::new();
    let scoop_w = (bin_w * 0.45).clamp(10.0, 28.0);
    let scoop_d = ((r.bin_height_mm - r.base_mm) * 0.35).clamp(5.0, 14.0);

    for row in 0..r.rows {
        for col in 0..r.cols {
            let part = row * r.cols + col;
            let name = format!("Bin {}x{}", col + 1, row + 1);
            let bx = x0 + col as f64 * (bin_w + r.clearance_mm);
            let by = row as f64 * (bin_d + r.clearance_mm);
            steps.push(block_step(
                part,
                true,
                &name,
                [bx, by, 0.0],
                [bx + bin_w, by + bin_d, r.bin_height_mm],
                "new",
            ));
            steps.push(block_step(
                part,
                false,
                "",
                [bx + r.wall_mm, by + r.wall_mm, r.base_mm],
                [
                    bx + bin_w - r.wall_mm,
                    by + bin_d - r.wall_mm,
                    r.bin_height_mm + OVERRUN,
                ],
                "cut",
            ));
            if r.finger_scoop {
                let cx = bx + bin_w * 0.5;
                steps.push(block_step(
                    part,
                    false,
                    "",
                    [
                        cx - scoop_w * 0.5,
                        by - OVERRUN,
                        r.bin_height_mm - scoop_d,
                    ],
                    [
                        cx + scoop_w * 0.5,
                        by + r.wall_mm + OVERRUN,
                        r.bin_height_mm + OVERRUN,
                    ],
                    "cut",
                ));
            }
            names.push(name);
        }
    }
    (steps, names)
}

pub fn grid_bins_reply(r: &GridBinsRequest, names: &[String]) -> Value {
    let (bin_w, bin_d) = bin_dimensions(
        r.drawer_width_mm,
        r.drawer_depth_mm,
        r.cols,
        r.rows,
        r.clearance_mm,
    );
    json!({
        "bin_count": names.len(),
        "bin_width_mm": round(bin_w),
        "bin_depth_mm": round(bin_d),
        "bin_height_mm": round(r.bin_height_mm),
        "bodies": names,
    })
}

pub fn divider_grid_request(params: &Value) -> Result<DividerGridRequest, PlanError> {
    let drawer_width_mm = number(params, "drawer_width_mm", 240.0, (80.0, 800.0))?;
    let drawer_depth_mm = number(params, "drawer_depth_mm", 180.0, (80.0, 800.0))?;
    let height_mm = number(params, "height_mm", 45.0, (15.0, 150.0))?;
    let x_divisions = integer(params, "x_divisions", 4, (2, 12))? as usize;
    let y_divisions = integer(params, "y_divisions", 3, (2, 12))? as usize;
    let wall_mm = number(params, "wall_mm", 2.4, (1.2, 6.0))?;
    let outer_frame = boolean(params, "outer_frame", true)?;

    let cell_w = drawer_width_mm / x_divisions as f64;
    let cell_d = drawer_depth_mm / y_divisions as f64;
    if cell_w <= wall_mm * 2.0 + 4.0 {
        return Err(field(
            "x_divisions",
            "too many X divisions for drawer width and wall thickness",
        ));
    }
    if cell_d <= wall_mm * 2.0 + 4.0 {
        return Err(field(
            "y_divisions",
            "too many Y divisions for drawer depth and wall thickness",
        ));
    }

    Ok(DividerGridRequest {
        drawer_width_mm,
        drawer_depth_mm,
        height_mm,
        x_divisions,
        y_divisions,
        wall_mm,
        outer_frame,
    })
}

pub fn divider_grid_steps(r: &DividerGridRequest, x0: f64) -> Vec<Step> {
    let mut steps = Vec::new();
    let t = r.wall_mm;
    let mut first = true;

    let mut push_wall = |min: [f64; 3], max: [f64; 3]| {
        if first {
            steps.push(block_step(0, true, "Divider Grid", min, max, "new"));
            first = false;
        } else {
            steps.push(block_step(0, false, "", min, max, "join"));
        }
    };

    // Vertical ribs along Y (constant X)
    let start_i = if r.outer_frame { 0 } else { 1 };
    let end_i = if r.outer_frame {
        r.x_divisions
    } else {
        r.x_divisions - 1
    };
    for i in start_i..=end_i {
        let cx = if i == 0 {
            x0 + t * 0.5
        } else if i == r.x_divisions {
            x0 + r.drawer_width_mm - t * 0.5
        } else {
            x0 + (r.drawer_width_mm * i as f64) / r.x_divisions as f64
        };
        push_wall(
            [cx - t * 0.5, 0.0, 0.0],
            [cx + t * 0.5, r.drawer_depth_mm, r.height_mm],
        );
    }

    // Horizontal ribs along X (constant Y)
    let start_j = if r.outer_frame { 0 } else { 1 };
    let end_j = if r.outer_frame {
        r.y_divisions
    } else {
        r.y_divisions - 1
    };
    for j in start_j..=end_j {
        let cy = if j == 0 {
            t * 0.5
        } else if j == r.y_divisions {
            r.drawer_depth_mm - t * 0.5
        } else {
            (r.drawer_depth_mm * j as f64) / r.y_divisions as f64
        };
        push_wall(
            [x0, cy - t * 0.5, 0.0],
            [x0 + r.drawer_width_mm, cy + t * 0.5, r.height_mm],
        );
    }

    steps
}

pub fn label_tray_request(params: &Value) -> Result<LabelTrayRequest, PlanError> {
    let width_mm = number(params, "width_mm", 160.0, (60.0, 400.0))?;
    let depth_mm = number(params, "depth_mm", 120.0, (60.0, 400.0))?;
    let height_mm = number(params, "height_mm", 38.0, (18.0, 120.0))?;
    let compartments = integer(params, "compartments", 3, (1, 6))? as usize;
    let wall_mm = number(params, "wall_mm", 2.0, (1.2, 5.0))?;
    let base_mm = number(params, "base_mm", 2.4, (1.2, 6.0))?;
    let label_ledge_mm = number(params, "label_ledge_mm", 14.0, (8.0, 30.0))?;

    let bay_w = (width_mm - (compartments + 1) as f64 * wall_mm) / compartments as f64;
    if bay_w <= 8.0 {
        return Err(field(
            "compartments",
            "too many compartments for tray width and wall thickness",
        ));
    }
    if depth_mm <= label_ledge_mm + wall_mm * 2.0 + 10.0 {
        return Err(field(
            "label_ledge_mm",
            "label ledge leaves insufficient compartment depth",
        ));
    }
    if height_mm <= base_mm + 8.0 {
        return Err(field(
            "height_mm",
            "tray height must exceed base thickness by more than 8 mm",
        ));
    }

    Ok(LabelTrayRequest {
        width_mm,
        depth_mm,
        height_mm,
        compartments,
        wall_mm,
        base_mm,
        label_ledge_mm,
    })
}

pub fn label_tray_steps(r: &LabelTrayRequest, x0: f64) -> Vec<Step> {
    let bay_w = (r.width_mm - (r.compartments + 1) as f64 * r.wall_mm) / r.compartments as f64;
    let mut steps = vec![block_step(
        0,
        true,
        "Label Tray",
        [x0, 0.0, 0.0],
        [x0 + r.width_mm, r.depth_mm, r.height_mm],
        "new",
    )];

    for i in 0..r.compartments {
        let px0 = x0 + r.wall_mm + i as f64 * (bay_w + r.wall_mm);
        steps.push(block_step(
            0,
            false,
            "",
            [px0, r.label_ledge_mm, r.base_mm],
            [
                px0 + bay_w,
                r.depth_mm - r.wall_mm,
                r.height_mm + OVERRUN,
            ],
            "cut",
        ));
    }

    // Recessed label card slot on front face
    let slot_margin = (r.width_mm * 0.08).clamp(6.0, 18.0);
    let slot_h = (r.height_mm * 0.32).clamp(6.0, 14.0);
    steps.push(block_step(
        0,
        false,
        "",
        [
            x0 + slot_margin,
            -OVERRUN,
            r.height_mm - slot_h - 3.0,
        ],
        [x0 + r.width_mm - slot_margin, 1.0, r.height_mm - 3.0],
        "cut",
    ));

    steps
}

pub fn tray_stack_request(params: &Value) -> Result<TrayStackRequest, PlanError> {
    let width_mm = number(params, "width_mm", 150.0, (60.0, 400.0))?;
    let depth_mm = number(params, "depth_mm", 100.0, (60.0, 400.0))?;
    let tray_height_mm = number(params, "tray_height_mm", 36.0, (18.0, 120.0))?;
    let wall_mm = number(params, "wall_mm", 2.2, (1.2, 5.0))?;
    let base_mm = number(params, "base_mm", 2.4, (1.2, 6.0))?;
    let lip_height_mm = number(params, "lip_height_mm", 4.0, (2.0, 10.0))?;
    let include_lid = boolean(params, "include_lid", true)?;
    let clearance_mm = number(params, "clearance_mm", 0.3, (0.1, 1.0))?;

    if width_mm <= 2.0 * wall_mm + 12.0 || depth_mm <= 2.0 * wall_mm + 12.0 {
        return Err(field(
            "wall_mm",
            "wall thickness is too large for the tray footprint",
        ));
    }
    if tray_height_mm <= base_mm + lip_height_mm + 6.0 {
        return Err(field(
            "tray_height_mm",
            "tray height must allow base, cavity, and stacking lip",
        ));
    }

    Ok(TrayStackRequest {
        width_mm,
        depth_mm,
        tray_height_mm,
        wall_mm,
        base_mm,
        lip_height_mm,
        include_lid,
        clearance_mm,
    })
}

pub fn tray_stack_steps(r: &TrayStackRequest, x0: f64) -> Vec<Step> {
    let mut steps = vec![
        // Tray outer body
        block_step(
            0,
            true,
            "Stackable Tray",
            [x0, 0.0, 0.0],
            [x0 + r.width_mm, r.depth_mm, r.tray_height_mm],
            "new",
        ),
        // Tray inner cavity
        block_step(
            0,
            false,
            "",
            [x0 + r.wall_mm, r.wall_mm, r.base_mm],
            [
                x0 + r.width_mm - r.wall_mm,
                r.depth_mm - r.wall_mm,
                r.tray_height_mm + OVERRUN,
            ],
            "cut",
        ),
        // Top rim inner recess for stacking lid
        block_step(
            0,
            false,
            "",
            [
                x0 + r.wall_mm * 0.5,
                r.wall_mm * 0.5,
                r.tray_height_mm - r.lip_height_mm,
            ],
            [
                x0 + r.width_mm - r.wall_mm * 0.5,
                r.depth_mm - r.wall_mm * 0.5,
                r.tray_height_mm + OVERRUN,
            ],
            "cut",
        ),
    ];

    if r.include_lid {
        let lx = x0 + r.width_mm + 16.0;
        let lid_h = r.base_mm + r.lip_height_mm;
        let inset = r.wall_mm * 0.5 + r.clearance_mm;
        steps.push(block_step(
            1,
            true,
            "Tray Lid",
            [lx, 0.0, 0.0],
            [lx + r.width_mm, r.depth_mm, r.base_mm],
            "new",
        ));
        steps.push(block_step(
            1,
            false,
            "",
            [lx + inset, inset, r.base_mm - 0.1],
            [lx + r.width_mm - inset, r.depth_mm - inset, lid_h],
            "join",
        ));
        steps.push(block_step(
            1,
            false,
            "",
            [lx + inset + r.wall_mm, inset + r.wall_mm, r.base_mm],
            [
                lx + r.width_mm - inset - r.wall_mm,
                r.depth_mm - inset - r.wall_mm,
                lid_h + OVERRUN,
            ],
            "cut",
        ));
    }

    steps
}
