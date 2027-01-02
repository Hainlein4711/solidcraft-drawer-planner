//! A cut list as a printable Drawing sheet in SolidCraft (A4 landscape), which prints or saves as
//! PDF. Each table column is one note with one line per row.

use serde_json::{Value, json};

use crate::common::{PlanError, field, round};

/// The new drawing's base name, numbered when the design already has one.
pub const NAME: &str = "Cut List";

const TITLE_CAP: f64 = 5.0;
const CAP: f64 = 3.0;
const PAGE_HEIGHT: f64 = 210.0;
/// Rows per sheet below the heading.
const LINES: usize = 30;
/// A plugin run may send at most 256 commands and building the parts takes some; a sheet takes 9.
const MAX_SHEETS: usize = 10;
/// What fits into the text column.
const PART_CHARS: usize = 80;

const COLUMNS: [(&str, f64, &str); 6] = [
    ("Item", 24.0, "right"),
    ("Qty", 36.0, "right"),
    ("Width X", 58.0, "right"),
    ("Depth Y", 80.0, "right"),
    ("Height Z", 104.0, "right"),
    ("Part", 110.0, "left"),
];

/// Equal pieces: how many, their size along X, Y and Z (mm) and what they are.
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    pub names: Vec<String>,
    pub qty: usize,
    pub size: [f64; 3],
    pub note: String,
}

impl Piece {
    pub fn new(name: &str, qty: usize, size: [f64; 3], note: &str) -> Piece {
        Piece { names: vec![name.to_string()], qty, size: size.map(tenth), note: note.to_string() }
    }

    fn label(&self) -> String {
        short(&self.names.join(", "), PART_CHARS)
    }
}

fn tenth(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

fn mm(v: f64) -> String {
    format!("{}", tenth(v))
}

fn short(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let cut: String = s.chars().take(max - 1).collect();
    format!("{}…", cut.trim_end_matches([' ', ',']))
}

/// "Shelf" of "Shelf 2", "Bin" of "Bin 1x3", "Left Side" of "Left Side (2)".
fn stem(name: &str) -> &str {
    let name = name.trim();
    let base = name.split_once(" (").filter(|(_, n)| n.trim_end_matches(')').parse::<u32>().is_ok()).map_or(name, |(b, _)| b);
    match base.rsplit_once(' ') {
        Some((b, n)) if n.starts_with(|c: char| c.is_ascii_digit()) && n.chars().all(|c| c.is_ascii_digit() || c == 'x') => b,
        _ => base,
    }
}

/// Pieces of one size and note as one row, longest first.
pub fn rows(pieces: &[Piece]) -> Vec<Piece> {
    let mut out: Vec<Piece> = Vec::new();
    for p in pieces {
        let names = p.names.iter().map(|n| stem(n).to_string());
        match out.iter_mut().find(|r| r.size == p.size && r.note == p.note) {
            Some(r) => {
                r.qty += p.qty;
                for n in names {
                    if !r.names.contains(&n) {
                        r.names.push(n);
                    }
                }
            }
            None => out.push(Piece { names: names.collect(), ..p.clone() }),
        }
    }
    out.sort_by(|a, b| (0..3).map(|i| b.size[i].total_cmp(&a.size[i])).find(|o| o.is_ne()).unwrap_or(std::cmp::Ordering::Equal));
    out
}

/// What the sizes on the sheet are.
pub const ABOUT: &str = "Outer size of each body in mm along X, Y and Z.";

/// Every solid body of an `inspect.measure` reply, or only the `picked` ones.
pub fn bodies(measure: &Value, picked: &[String]) -> Result<Vec<Piece>, PlanError> {
    let all: Vec<(&str, [f64; 3])> = measure
        .get("bodies")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|b| {
            let at = |end: &str, i: usize| b.pointer(&format!("/bbox/{end}/{i}")).and_then(Value::as_f64);
            let mut size = [0.0; 3];
            for (i, s) in size.iter_mut().enumerate() {
                *s = at("max", i)? - at("min", i)?;
            }
            Some((b.get("name")?.as_str()?, size))
        })
        .collect();
    if let Some(gone) = picked.iter().find(|p| !all.iter().any(|b| b.0 == p.as_str())) {
        return Err(field("targets", format!("body '{gone}' was not found in the design")));
    }
    let out: Vec<Piece> = all
        .into_iter()
        .filter(|b| picked.is_empty() || picked.iter().any(|p| p == b.0))
        .map(|(n, s)| Piece::new(n, 1, s, ""))
        .collect();
    if out.is_empty() {
        return Err(field("targets", "the design has no bodies to list yet"));
    }
    Ok(out)
}

/// The rows as a command's reply gives them.
pub fn reply(rows: &[Piece]) -> Value {
    rows.iter()
        .map(|r| {
            json!({
                "part": r.names.join(", "),
                "count": r.qty,
                "width_mm": round(r.size[0]),
                "depth_mm": round(r.size[1]),
                "height_mm": round(r.size[2]),
            })
        })
        .collect()
}

/// `base`, or `base 2`, `base 3`, ... when the design has a drawing of that name.
pub fn unique_name(drawings: &Value, base: &str) -> String {
    let taken: Vec<&str> = drawings
        .get("drawings")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|d| d.get("name").and_then(Value::as_str))
        .collect();
    std::iter::once(base.to_string())
        .chain((2..1000).map(|n| format!("{base} {n}")))
        .find(|c| !taken.contains(&c.as_str()))
        .unwrap_or_else(|| base.to_string())
}

/// The commands that draw the list. `about` says what the sizes are.
pub fn steps(rows: &[Piece], about: &str, design: &str, name: &str, option: &'static str) -> Result<Vec<(&'static str, Value)>, PlanError> {
    let sheets = rows.len().div_ceil(LINES).max(1);
    if sheets > MAX_SHEETS {
        return Err(field(option, format!("the cut list needs {sheets} sheets, at most {MAX_SHEETS} are possible")));
    }
    let title = match design.trim() {
        "" => NAME.to_string(),
        d => format!("{NAME}: {}", short(d, 60)),
    };
    let pieces: usize = rows.iter().map(|r| r.qty).sum();
    let mut out = Vec::new();
    for (i, page) in rows.chunks(LINES).enumerate() {
        let sheet = format!("{NAME} {}", i + 1);
        out.push(if i == 0 {
            (
                "drawing.create",
                json!({
                    "name": name,
                    "template": "iso-a4-part",
                    "reply": "short",
                    "first_sheet_name": sheet,
                    "first_sheet_paper": {"size": {"standard": "a4"}, "orientation": "landscape"},
                    "omit_first_sheet_title_block": true,
                }),
            )
        } else {
            ("drawing.sheet.add", json!({"name": sheet}))
        });
        let note = |x: f64, y: f64, cap: f64, align: &str, text: String| {
            let params = json!({"anchor": {"sheet": sheet}, "at": [x, y], "content": text, "cap_mm": cap, "align": align});
            ("drawing.note.add", params)
        };
        out.push(note(17.0, PAGE_HEIGHT - 20.0, TITLE_CAP, "left", title.clone()));
        let heading = format!("{pieces} pieces. {about} Sheet {} of {sheets}.", i + 1);
        out.push(note(17.0, PAGE_HEIGHT - 28.0, CAP, "left", heading));
        for (c, (head, x, align)) in COLUMNS.iter().enumerate() {
            let cells = page.iter().enumerate().map(|(k, r)| match c {
                0 => (i * LINES + k + 1).to_string(),
                1 => r.qty.to_string(),
                2..=4 => mm(r.size[c - 2]),
                _ => r.label(),
            });
            let text: Vec<String> = std::iter::once(head.to_string()).chain(cells).collect();
            // the note's point is the middle of its height
            let middle = page.len() as f64 * CAP * 5.0 / 6.0;
            out.push(note(*x, PAGE_HEIGHT - 37.0 - middle, CAP, align, text.join("\n")));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notes(cmds: &[(&'static str, Value)]) -> Vec<String> {
        cmds.iter().filter(|c| c.0 == "drawing.note.add").map(|c| c.1["content"].as_str().unwrap().to_string()).collect()
    }

    #[test]
    fn equal_sizes_share_a_row() {
        let r = rows(&[
            Piece::new("Shelf 1", 1, [564.0, 549.0, 18.0], ""),
            Piece::new("Left Side", 1, [18.0, 560.0, 720.0], ""),
            Piece::new("Shelf 2", 1, [564.0, 549.0, 18.0], ""),
            Piece::new("Right Side (2)", 1, [18.0, 560.0, 720.0], ""),
            Piece::new("Side", 1, [18.0, 560.0, 720.0], "notched"),
        ]);
        assert_eq!(r.len(), 3);
        assert_eq!((r[0].qty, r[0].label()), (2, "Shelf".to_string()));
        assert_eq!((r[1].qty, r[1].label()), (2, "Left Side, Right Side".to_string()));
        assert_eq!(r[1].size, [18.0, 560.0, 720.0]);
        assert_eq!(r[2].note, "notched");
    }

    #[test]
    fn lists_every_body_or_the_picked_ones() {
        let m = json!({"bodies": [
            {"name": "Slab Door", "bbox": {"min": [0.0, 0.0, 0.0], "max": [400.0, 700.0, 19.0]}},
            {"name": "Slab Door (2)", "bbox": {"min": [500.0, 0.0, 0.0], "max": [900.0, 700.0, 19.0]}},
            {"name": "Panel", "bbox": {"min": [0.0, 0.0, 30.0], "max": [100.0, 50.0, 36.0]}},
            {"name": "Mesh"}
        ]});
        let all = rows(&bodies(&m, &[]).unwrap());
        assert_eq!(all.iter().map(|r| (r.qty, r.label())).collect::<Vec<_>>(), [(2, "Slab Door".to_string()), (1, "Panel".to_string())]);
        assert_eq!(bodies(&m, &["Panel".into()]).unwrap().len(), 1);
        assert!(bodies(&m, &["Gone".into()]).is_err());
        assert!(bodies(&json!({"bodies": []}), &[]).is_err());
    }

    #[test]
    fn stems_drop_only_numbering() {
        for (n, s) in [("Bin 1x3", "Bin"), ("Bench Slat 12", "Bench Slat"), ("Tray Lid", "Tray Lid"), ("Door (left)", "Door (left)"), ("Plate (3)", "Plate"), ("Typ 3a", "Typ 3a")] {
            assert_eq!(stem(n), s);
        }
    }

    #[test]
    fn a_sheet_lists_every_column() {
        let r = rows(&[Piece::new("Header Beam", 1, [1800.0, 90.0, 140.04], ""), Piece::new("Brace", 2, [452.55, 63.0, 44.5], "45° ends")]);
        let n = notes(&steps(&r, "Sizes in mm.", "Carport", "Cut List", "x").unwrap());
        assert_eq!(n[0], "Cut List: Carport");
        assert_eq!(n[1], "3 pieces. Sizes in mm. Sheet 1 of 1.");
        assert_eq!(
            n[2..],
            [
                "Item\n1\n2",
                "Qty\n1\n2",
                "Width X\n1800\n452.6",
                "Depth Y\n90\n63",
                "Height Z\n140\n44.5",
                "Part\nHeader Beam\nBrace"
            ]
        );
    }

    #[test]
    fn long_lists_continue_on_more_sheets_up_to_a_limit() {
        let many = |n: usize| rows(&(0..n).map(|i| Piece::new("P", 1, [100.0 + i as f64, 20.0, 5.0], "")).collect::<Vec<_>>());
        let cmds = steps(&many(LINES + 1), "", "", "Cut List", "x").unwrap();
        assert_eq!(cmds.iter().filter(|c| c.0 == "drawing.sheet.add").count(), 1);
        assert!(notes(&cmds)[11].starts_with("Item\n31") || notes(&cmds).contains(&"Item\n31".to_string()));
        assert!(steps(&many(MAX_SHEETS * LINES + 1), "", "", "Cut List", "x").is_err());
    }

    #[test]
    fn drawing_names_stay_unique() {
        let d = json!({"drawings": [{"name": "Cut List"}, {"name": "Cut List 2"}]});
        assert_eq!(unique_name(&d, NAME), "Cut List 3");
        assert_eq!(unique_name(&json!({}), NAME), "Cut List");
    }
}
