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

/// Most expression nodes [`precedents`] visits before giving up and marking the formula dynamic,
/// counting the nodes of the name definitions it goes through.
const MAX_PRECEDENT_NODES: usize = 1_000_000;

/// Collects the static references of an expression with their sheets resolved; `dynamic` is
/// set when the formula uses INDIRECT/OFFSET/tables, or names whose targets can change (see
/// [`name_areas`]).
///
/// Every node is visited once (#2183: range-operator chains used to re-walk shared operands,
/// costing 2^k for k operands), with an explicit stack, so a flat chain as long as Excel allows
/// (`1+1+…`, about 4,000 levels deep) never recurses. Past [`MAX_PRECEDENT_NODES`] the result
/// is conservative: `dynamic` is set so the formula recalculates every time.
pub fn precedents(wb: &Workbook, sheet: usize, e: &Expr) -> (Vec<Area>, bool) {
    precedents_with(wb, sheet, e, &mut NameAreas::default())
}

/// [`precedents`], resolving each name through `names`: one `NameAreas` for every formula of a
/// workbook that doesn't change meanwhile (rebuilding the graph) finds and parses each name once.
pub fn precedents_with(wb: &Workbook, sheet: usize, e: &Expr, names: &mut NameAreas) -> (Vec<Area>, bool) {
    names.nodes_left = MAX_PRECEDENT_NODES;
    precedents_at(wb, sheet, e, 0, names)
}

/// The cells defined names read ([`name_areas`]), by the sheet using the name and the name as
/// written, for formulas of one unchanged workbook.
#[derive(Default)]
pub struct NameAreas {
    by_sheet: std::collections::HashMap<usize, std::collections::HashMap<String, Option<Vec<Area>>>>,
    /// Nodes the current formula may still visit, its names' definitions included: names that
    /// each use the next many times can't multiply the work past [`MAX_PRECEDENT_NODES`].
    nodes_left: usize,
}

fn precedents_at(wb: &Workbook, sheet: usize, e: &Expr, depth: usize, names: &mut NameAreas) -> (Vec<Area>, bool) {
    let mut c = Precedents { wb, sheet, depth, names, out: Vec::new(), dynamic: false, boxes: Vec::new() };
    c.collect(e);
    (c.out, c.dynamic)
}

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
        if let Some(found) = names.by_sheet.get(&sheet).and_then(|m| m.get(n)) {
            return found.clone();
        }
        let found = resolve_name(wb, sheet, n, depth, names);
        names.by_sheet.entry(sheet).or_default().insert(n.to_string(), found.clone());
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

/// Grows the per-sheet bounding box in `boxes` to cover `area`.
fn union_box(boxes: &mut Vec<Area>, area: Area) {
    match boxes.iter_mut().find(|x| x.sheet == area.sheet) {
        Some(x) => x.range = x.range.union(&area.range),
        None => boxes.push(area),
    }
}

/// One entry of [`Precedents::collect`]'s explicit stack. `boxes` indexes
/// [`Precedents::boxes`]: the bounding boxes of the innermost enclosing range operator, if any.
enum PrecedentStep<'e> {
    /// Visit an expression and queue its children.
    Visit(&'e Expr, Option<usize>),
    /// Both operands of a range operator have been visited: record the bounding boxes they
    /// collected in `inner`, growing the `outer` operator's boxes too.
    Close { inner: usize, outer: Option<usize> },
}

struct Precedents<'w> {
    wb: &'w Workbook,
    names: &'w mut NameAreas,
    sheet: usize,
    /// How many names deep this collection is (a name's definition is collected as `depth + 1`).
    depth: usize,
    out: Vec<Area>,
    dynamic: bool,
    /// Per-sheet bounding boxes, one list per range operator (`A1:INDEX(…)`) met so far.
    boxes: Vec<Vec<Area>>,
}

impl Precedents<'_> {
    /// Records `area`, also growing the bounding boxes of the enclosing range operator, if any.
    fn add(&mut self, area: Area, boxes: Option<usize>) {
        if let Some(b) = boxes.and_then(|i| self.boxes.get_mut(i)) {
            union_box(b, area);
        }
        self.out.push(area);
    }

    fn push(&mut self, r: &Reference, range: RangeRef, boxes: Option<usize>) {
        match &r.sheet {
            SheetSel::Current => self.add(Area { sheet: self.sheet, range }, boxes),
            SheetSel::Named(n) => {
                if let Some(i) = self.wb.sheet_index(n) {
                    self.add(Area { sheet: i, range }, boxes);
                }
            }
            SheetSel::Span(a, b) => {
                if let (Some(i), Some(j)) = (self.wb.sheet_index(a), self.wb.sheet_index(b)) {
                    for s in i.min(j)..=i.max(j) {
                        self.add(Area { sheet: s, range }, boxes);
                    }
                }
            }
        }
    }

    /// Visits every node of `root` once, parents before children, left to right. Areas found
    /// inside a range operator (`A1:INDEX(…)`) also grow that operator's per-sheet bounding boxes.
    fn collect(&mut self, root: &Expr) {
        let mut pending = vec![PrecedentStep::Visit(root, None)];
        while let Some(step) = pending.pop() {
            let (x, boxes) = match step {
                PrecedentStep::Visit(x, boxes) => (x, boxes),
                PrecedentStep::Close { inner, outer } => {
                    let areas = self.boxes.get_mut(inner).map(std::mem::take).unwrap_or_default();
                    for area in areas {
                        self.add(area, outer);
                    }
                    continue;
                }
            };
            if self.names.nodes_left == 0 {
                self.dynamic = true;
                return;
            }
            self.names.nodes_left -= 1;
            self.visit(x, boxes, &mut pending);
        }
    }

    /// Handles one node for [`Precedents::collect`], queueing the children still to visit.
    fn visit<'e>(&mut self, x: &'e Expr, boxes: Option<usize>, pending: &mut Vec<PrecedentStep<'e>>) {
        match x {
            Expr::Ref(r) => self.push(r, r.range(), boxes),
            // The cells SUMIF/AVERAGEIF really read from the sum range (see `resized_sum_range`); when
            // the criteria range's size isn't known statically, recalculate the formula every time.
            Expr::Call(n, args) if resizes_sum_range(n, args.len()) => match (args.first(), args.get(2)) {
                (Some(Expr::Ref(c)), Some(Expr::Ref(s))) => {
                    let (crit, sum) = (c.range(), s.range());
                    self.push(s, resized_sum_range(sum, crit.height(), crit.width()), boxes);
                }
                (_, Some(Expr::Number(_) | Expr::Text(_) | Expr::Bool(_) | Expr::Error(_) | Expr::Array(_) | Expr::Missing)) => {}
                _ => self.dynamic = true,
            },
            // GETPIVOTDATA reads the report cells, so it depends on the whole report its reference
            // points into (pivot commands recalculate everything). Any other reference is dynamic.
            Expr::Call(n, args) if n == "GETPIVOTDATA" => match args.get(1) {
                Some(Expr::Ref(r)) => {
                    let si = match &r.sheet {
                        SheetSel::Current => Some(self.sheet),
                        SheetSel::Named(name) => self.wb.sheet_index(name),
                        SheetSel::Span(..) => None,
                    };
                    let report = si
                        .and_then(|i| self.wb.sheet(i))
                        .and_then(|sh| sh.pivots.iter().find_map(|p| p.last_range.filter(|lr| lr.intersects(&r.range()))));
                    match report {
                        Some(lr) => self.push(r, lr, boxes),
                        None => self.dynamic = true,
                    }
                }
                _ => self.dynamic = true,
            },
            Expr::Call(n, _)
                if matches!(n.as_str(), "INDIRECT" | "OFFSET" | "NOW" | "TODAY" | "RAND" | "RANDBETWEEN" | "RANDARRAY" | "CELL" | "INFO") =>
            {
                self.dynamic = true
            }
            Expr::Name(n) => match name_areas(self.wb, self.sheet, n, self.depth, self.names) {
                Some(areas) => {
                    for area in areas {
                        self.add(area, boxes);
                    }
                }
                None => self.dynamic = true,
            },
            Expr::Struct(_) => self.dynamic = true,
            Expr::Call(n, _) if gridcraft_functions::lookup(n).is_none() && !is_special(n) => self.dynamic = true,
            // A range ending in a function's result (`A1:INDEX(B1:B9,n)`), or a chain of plain
            // references the parser can't fold into one (`A1:B2:C3`), covers the cells between the
            // references inside it, not only those references. Both operands are visited once,
            // collecting their bounding boxes on the way, which `Close` then records.
            Expr::Binary(BinOp::Range, a, b) => {
                let inner = self.boxes.len();
                self.boxes.push(Vec::new());
                pending.push(PrecedentStep::Close { inner, outer: boxes });
                pending.push(PrecedentStep::Visit(b, Some(inner)));
                pending.push(PrecedentStep::Visit(a, Some(inner)));
                return;
            }
            _ => {}
        }
        // Children are pushed in reverse so they pop left to right.
        let visit = |e: &'e Expr| PrecedentStep::Visit(e, boxes);
        match x {
            Expr::Array(rows) => pending.extend(rows.iter().flatten().rev().map(visit)),
            Expr::Unary(_, e) | Expr::Paren(e) => pending.push(visit(e)),
            Expr::Binary(_, a, b) => {
                pending.push(visit(b));
                pending.push(visit(a));
            }
            Expr::Call(_, args) => pending.extend(args.iter().rev().map(visit)),
            Expr::Invoke(c, args) => {
                pending.extend(args.iter().rev().map(visit));
                pending.push(visit(c));
            }
            _ => {}
        }
    }
}

pub(super) fn is_special(n: &str) -> bool {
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
            | "GETPIVOTDATA"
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
    "GETPIVOTDATA",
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
