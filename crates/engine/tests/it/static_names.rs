// Added by Socratics, 2026. See MODIFICATIONS.md.
//! A formula reading a defined name with fixed references is recalculated only when the name's
//! cells change, and follows the name through every edit that changes what it refers to.

use gridcraft_core::{CellRef, Value};
use gridcraft_engine::Session;
use serde_json::{Value as Json, json};

fn run(s: &mut Session, command: &str, params: Json) {
    s.execute(command, params).unwrap();
}

fn set(s: &mut Session, cell: &str, input: &str) {
    run(s, "cell.set", json!({"cell": cell, "input": input}));
}

fn num(s: &Session, cell: &str) -> f64 {
    let v = s.doc().unwrap().wb.active().unwrap().value(CellRef::parse(cell).unwrap());
    v.as_f64().unwrap_or_else(|| panic!("{cell} = {v:?}"))
}

/// Formulas the last edit evaluated.
fn evaluated(s: &Session) -> usize {
    s.doc().unwrap().calc.last_recalc_cells
}

#[test]
fn a_named_formula_follows_its_name_through_edits() {
    let mut s = Session::new();
    s.new_workbook();
    set(&mut s, "A1", "2");
    set(&mut s, "A2", "5");
    run(&mut s, "formulas.defineName", json!({"name": "Rate", "refersTo": "=Sheet1!$A$1"}));
    set(&mut s, "D1", "=Rate*10");
    assert_eq!(num(&s, "D1"), 20.0);
    // A cell nothing reads: no formula is evaluated.
    set(&mut s, "Z99", "1");
    assert_eq!(evaluated(&s), 0);
    set(&mut s, "A1", "3");
    assert_eq!((num(&s, "D1"), evaluated(&s)), (30.0, 1));

    // Edited to another cell: the formula reads the new one only.
    run(&mut s, "formulas.defineName", json!({"name": "Rate", "refersTo": "=Sheet1!$A$2", "oldName": "Rate"}));
    assert_eq!(num(&s, "D1"), 50.0);
    set(&mut s, "A1", "9");
    assert_eq!((num(&s, "D1"), evaluated(&s)), (50.0, 0));
    set(&mut s, "A2", "6");
    assert_eq!(num(&s, "D1"), 60.0);

    // A cut-move takes the name with the cell; edits at the new place reach the formula.
    run(&mut s, "edit.cut", json!({"range": "A2"}));
    run(&mut s, "edit.paste", json!({"at": "F5"}));
    set(&mut s, "F5", "7");
    assert_eq!(num(&s, "D1"), 70.0);
    set(&mut s, "A2", "100");
    assert_eq!(num(&s, "D1"), 70.0, "A2 is no longer the name's cell");

    // Rows inserted above move the name's cell (F5 → F7), and the formula (D1 stays).
    run(&mut s, "home.insertRows", json!({"rows": "2:3"}));
    set(&mut s, "F7", "8");
    assert_eq!(num(&s, "D1"), 80.0);

    // Undo and redo rebuild the graph from the restored workbook.
    run(&mut s, "edit.undo", json!({}));
    assert_eq!(num(&s, "D1"), 70.0);
    run(&mut s, "edit.redo", json!({}));
    set(&mut s, "F7", "9");
    assert_eq!(num(&s, "D1"), 90.0);

    // Deleted: the formula can no longer find it.
    run(&mut s, "formulas.deleteName", json!({"name": "Rate"}));
    let d1 = s.doc().unwrap().wb.active().unwrap().value(CellRef::parse("D1").unwrap());
    assert_eq!(d1, Value::Error(gridcraft_core::CellError::Name));
}
