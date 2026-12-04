// Modified by Socratics, 2026: defined names with fixed references are static precedents (`NameAreas`). See MODIFICATIONS.md.
use super::{Area, BinOp, Ev, Expr, Reference, SheetSel, Value, Workbook};
use gridcraft_core::{CellRef, MAX_COLS, MAX_ROWS, RangeRef};

/// SUMIF and AVERAGEIF with a sum range: Excel sizes the sum range like the criteria range.
pub(super) fn resizes_sum_range(name: &str, args: usize) -> bool {
    args == 3 && matches!(name, "SUMIF" | "AVERAGEIF")
}

/// Height and width of a single-area reference or an array argument.
pub(super) fn ev_shape(ev: &Ev) -> Option<(u32, u32)> {
    match ev {
        Ev::R(areas) => match areas.as_slice() {
            [a] => Some((a.range.height(), a.range.width())),
            _ => None,
        },
        Ev::V(Value::Array(a)) => Some((u32::try_from(a.rows).unwrap_or(u32::MAX), u32::try_from(a.cols).unwrap_or(u32::MAX))),
        Ev::V(_) => Some((1, 1)),
        Ev::L(_) => None,
    }
}

/// The range SUMIF/AVERAGEIF add up: from the sum range's top-left cell, as many rows and columns
/// as the criteria range (`height` × `width`), cut off at the sheet's edge.
pub fn resized_sum_range(sum: RangeRef, height: u32, width: u32) -> RangeRef {
    let row = sum.start.row.saturating_add(height.saturating_sub(1)).min(MAX_ROWS - 1);
    let col = sum.start.col.saturating_add(width.saturating_sub(1)).min(MAX_COLS - 1);
    RangeRef::new(sum.start, CellRef::new(row, col))
}

/// Collects the static references of an expression with their sheets resolved; `dynamic` is
/// set when the formula uses INDIRECT/OFFSET/tables, or names whose targets can change (see
/// [`name_areas`]).
pub fn precedents(wb: &Workbook, sheet: usize, e: &Expr) -> (Vec<Area>, bool) {
    precedents_with(wb, sheet, e, &mut NameAreas::default())
}

/// [`precedents`], resolving each name through `names`: one `NameAreas` for every formula of a
/// workbook that doesn't change meanwhile (rebuilding the graph) finds and parses each name once.
pub fn precedents_with(wb: &Workbook, sheet: usize, e: &Expr, names: &mut NameAreas) -> (Vec<Area>, bool) {
    precedents_at(wb, sheet, e, 0, names)
}

/// The cells defined names read ([`name_areas`]), by the sheet using the name and the name as
/// written, for formulas of one unchanged workbook.
#[derive(Default)]
pub struct NameAreas(std::collections::HashMap<usize, std::collections::HashMap<String, Option<Vec<Area>>>>);

/// Names a definition may go through to other names before a formula reading it is taken as
/// dynamic (a name defined through itself never ends).
const MAX_NAME_DEPTH: usize = 8;

/// The cells a defined name reads, used from `sheet`: those of its definition when the definition
/// holds only fixed references (`'00_Setup'!$C$5`, `Data!$A$2:$A$900`, a constant, other such
/// names). `None` makes the formula dynamic, recalculated after every edit: a name not defined (a
/// LET or LAMBDA parameter, a table), a definition with relative references (they move with the
/// cell using it), one that is itself dynamic, and a hidden name (the workbook's own data, which
/// commands rewrite without rebuilding the graph).
///
/// A formula reading a name it resolves is recalculated only when those cells change, as if it
/// held the references itself. Defining, editing and deleting a name, and every edit that rewrites
/// the references in names (inserting and deleting lines, a cut-move, renaming a sheet), are
/// structural and rebuild the graph, as do undo and redo; a LET or LAMBDA parameter that shadows a
/// defined name adds that name's cells, which only recalculates the formula more often.
fn name_areas(wb: &Workbook, sheet: usize, n: &str, depth: usize, names: &mut NameAreas) -> Option<Vec<Area>> {
    // Only a formula's own names are kept: one reached through other names may be cut off by
    // the depth limit, where used directly it isn't.
    if depth == 0 {
        if let Some(found) = names.0.get(&sheet).and_then(|m| m.get(n)) {
            return found.clone();
        }
        let found = resolve_name(wb, sheet, n, depth, names);
        names.0.entry(sheet).or_default().insert(n.to_string(), found.clone());
        return found;
    }
    resolve_name(wb, sheet, n, depth, names)
}

fn resolve_name(wb: &Workbook, sheet: usize, n: &str, depth: usize, names: &mut NameAreas) -> Option<Vec<Area>> {
    if depth >= MAX_NAME_DEPTH {
        return None;
    }
    // Sheet-qualified `Sheet1!Name`, split at the last `!` as the evaluator does.
    let (scope_sheet, bare) = match n.rsplit_once('!') {
        Some((s, b)) => (wb.sheet_index(s)?, b),
        None => (sheet, n),
    };
    let def = wb.name(bare, scope_sheet)?;
    if def.hidden {
        return None;
    }
    let expr = gridcraft_formula::parse_name(&def.formula).ok()?;
    if gridcraft_formula::adjust::has_relative_refs(&expr) {
        return None;
    }
    // Unqualified references in a definition are on its scope sheet, else on the using sheet.
    let (areas, dynamic) = precedents_at(wb, def.scope.unwrap_or(sheet), &expr, depth + 1, names);
    (!dynamic).then_some(areas)
}

fn precedents_at(wb: &Workbook, sheet: usize, e: &Expr, depth: usize, names: &mut NameAreas) -> (Vec<Area>, bool) {
    let mut out = Vec::new();
    let mut dynamic = false;
    let push = |out: &mut Vec<Area>, r: &Reference, range: RangeRef| match &r.sheet {
        SheetSel::Current => out.push(Area { sheet, range }),
        SheetSel::Named(n) => {
            if let Some(i) = wb.sheet_index(n) {
                out.push(Area { sheet: i, range });
            }
        }
        SheetSel::Span(a, b) => {
            if let (Some(i), Some(j)) = (wb.sheet_index(a), wb.sheet_index(b)) {
                for s in i.min(j)..=i.max(j) {
                    out.push(Area { sheet: s, range });
                }
            }
        }
    };
    e.walk(&mut |x| match x {
        Expr::Ref(r) => push(&mut out, r, r.range()),
        // The cells SUMIF/AVERAGEIF really read from the sum range (see `resized_sum_range`); when
        // the criteria range's size isn't known statically, recalculate the formula every time.
        Expr::Call(n, args) if resizes_sum_range(n, args.len()) => match (args.first(), args.get(2)) {
            (Some(Expr::Ref(c)), Some(Expr::Ref(s))) => {
                let (crit, sum) = (c.range(), s.range());
                push(&mut out, s, resized_sum_range(sum, crit.height(), crit.width()));
            }
            (_, Some(Expr::Number(_) | Expr::Text(_) | Expr::Bool(_) | Expr::Error(_) | Expr::Array(_) | Expr::Missing)) => {}
            _ => dynamic = true,
        },
        Expr::Call(n, _)
            if matches!(n.as_str(), "INDIRECT" | "OFFSET" | "NOW" | "TODAY" | "RAND" | "RANDBETWEEN" | "RANDARRAY" | "CELL" | "INFO") =>
        {
            dynamic = true
        }
        Expr::Name(n) => match name_areas(wb, sheet, n, depth, names) {
            Some(areas) => out.extend(areas),
            None => dynamic = true,
        },
        Expr::Struct(_) => dynamic = true,
        Expr::Call(n, _) if gridcraft_functions::lookup(n).is_none() && !is_special(n) => dynamic = true,
        // A range ending in a function's result (`A1:INDEX(B1:B9,n)`) covers the cells between
        // the references inside it, not only those references.
        Expr::Binary(BinOp::Range, a, b) if !matches!((&**a, &**b), (Expr::Ref(_), Expr::Ref(_))) => {
            let mut inner = precedents_at(wb, sheet, a, depth, names).0;
            inner.extend(precedents_at(wb, sheet, b, depth, names).0);
            let mut boxes: Vec<Area> = Vec::new();
            for area in inner {
                match boxes.iter_mut().find(|x| x.sheet == area.sheet) {
                    Some(x) => x.range = x.range.union(&area.range),
                    None => boxes.push(area),
                }
            }
            out.extend(boxes);
        }
        _ => {}
    });
    (out, dynamic)
}

fn is_special(n: &str) -> bool {
    matches!(
        n,
        "IF" | "IFS"
            | "IFERROR"
            | "IFNA"
            | "CHOOSE"
            | "SWITCH"
            | "ROW"
            | "COLUMN"
            | "ROWS"
            | "COLUMNS"
            | "AREAS"
            | "ISREF"
            | "ISFORMULA"
            | "FORMULATEXT"
            | "SHEET"
            | "SHEETS"
            | "OFFSET"
            | "INDIRECT"
            | "INDEX"
            | "CELL"
            | "TRIMRANGE"
            | "SUBTOTAL"
            | "AGGREGATE"
            | "TEXT"
            | "LET"
            | "LAMBDA"
            | "ISOMITTED"
            | "MAP"
            | "REDUCE"
            | "SCAN"
            | "BYROW"
            | "BYCOL"
            | "MAKEARRAY"
    )
}

/// Names of functions the evaluator implements itself (merged into the function list for UI).
pub const SPECIAL_FUNCTIONS: &[&str] = &[
    "IF",
    "IFS",
    "IFERROR",
    "IFNA",
    "CHOOSE",
    "SWITCH",
    "ROW",
    "COLUMN",
    "ROWS",
    "COLUMNS",
    "AREAS",
    "ISREF",
    "ISFORMULA",
    "FORMULATEXT",
    "SHEET",
    "SHEETS",
    "OFFSET",
    "INDIRECT",
    "INDEX",
    "CELL",
    "TRIMRANGE",
    "SUBTOTAL",
    "AGGREGATE",
    "TEXT",
    "LET",
    "LAMBDA",
    "ISOMITTED",
    "MAP",
    "REDUCE",
    "SCAN",
    "BYROW",
    "BYCOL",
    "MAKEARRAY",
];

pub fn is_known_function(n: &str) -> bool {
    is_special(&n.to_ascii_uppercase()) || gridcraft_functions::lookup(n).is_some()
}
