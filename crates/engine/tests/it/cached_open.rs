// Added by Socratics, 2026: opening from saved formula results. See MODIFICATIONS.md.
//! Opening a workbook keeps the formula results its file saved, as Excel does: synthetic, in-memory
//! XLSX checks with no Office-authored fixtures. The fixture and most cases follow
//! storytold/gridcraft#2824, which this change carries for ordinary formulas.
use std::io::{Cursor, Read, Write};

use gridcraft_core::{CellError, CellRef, Value};
use gridcraft_engine::Session;
use gridcraft_model::{Cell, Formula, Workbook};
use serde_json::{Value as Json, json};

/// A workbook with saved, stale, unsupported and missing results. The unknown function is
/// synthetic, so a function added upstream later can't change what this fixture tests.
fn fixture(full_calc: bool) -> Json {
    let mut wb = Workbook::new();
    let sheet = wb.sheet_mut(0).unwrap();
    sheet.set_value(CellRef::parse("A1").unwrap(), Value::Number(10.0));
    for (at, text, value) in [
        ("B1", "SYNTHETIC_UNSUPPORTED_CACHE(\"Suma\",A1)", Value::Number(1250.25)),
        ("C1", "B1*2", Value::Number(2500.5)),
        ("D1", "A1*3", Value::Empty),
        ("E1", "C1+D1", Value::Empty),
        ("F1", "A1+1", Value::Number(999.0)),
    ] {
        let mut cell = Cell::formula(Formula::new(text));
        cell.value = value;
        sheet.set_cell(CellRef::parse(at).unwrap(), cell);
    }
    encode("synthetic-caches.xlsx", &wb, full_calc)
}

/// `wb` as `file.open` params, with `fullCalcOnLoad` set as asked. The writer sets it on its own
/// when a formula has no saved result; these fixtures model files that don't.
fn encode(name: &str, wb: &Workbook, full_calc: bool) -> Json {
    let bytes = gridcraft_xlsx::write_xlsx(wb).unwrap();
    let mut source = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut output = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for index in 0..source.len() {
        let mut part = source.by_index(index).unwrap();
        let mut data = Vec::new();
        part.read_to_end(&mut data).unwrap();
        if part.name() == "xl/workbook.xml" {
            let xml = String::from_utf8(data).unwrap().replace(" fullCalcOnLoad=\"1\"", "");
            data = if full_calc { xml.replace("<calcPr ", "<calcPr fullCalcOnLoad=\"1\" ") } else { xml }.into_bytes();
        }
        output.start_file(part.name(), zip::write::SimpleFileOptions::default()).unwrap();
        output.write_all(&data).unwrap();
    }
    let bytes = output.finish().unwrap().into_inner();
    json!({"name": name, "base64": gridcraft_engine::io::base64_encode(&bytes)})
}

fn value(s: &Session, at: &str) -> Value {
    s.doc().unwrap().wb.sheet(0).unwrap().value(CellRef::parse(at).unwrap())
}

/// Saved results stay, even a stale one (F1) and one no function here can calculate (B1); missing
/// ones are calculated from them; an unrelated edit leaves them alone; save and reopen keep them.
#[test]
fn cached_open_keeps_saved_results_and_fills_missing_ones() {
    let mut s = Session::new();
    s.execute("file.open", fixture(false)).unwrap();
    assert_eq!(value(&s, "B1"), Value::Number(1250.25));
    assert_eq!(value(&s, "C1"), Value::Number(2500.5));
    assert_eq!(value(&s, "D1"), Value::Number(30.0));
    assert_eq!(value(&s, "E1"), Value::Number(2530.5));
    assert_eq!(value(&s, "F1"), Value::Number(999.0));
    assert!(!s.doc().unwrap().is_dirty());
    s.execute("cell.set", json!({"cell": "A10", "input": "1"})).unwrap();
    assert_eq!(value(&s, "B1"), Value::Number(1250.25), "an edit B1 doesn't read must not recalculate it");
    assert_eq!(value(&s, "C1"), Value::Number(2500.5));
    let saved = s.execute("file.saveBytes", json!({"format": "xlsx"})).unwrap();
    let mut reopened = Session::new();
    reopened.execute("file.open", json!({"name": "roundtrip.xlsx", "base64": saved["base64"]})).unwrap();
    for at in ["B1", "C1", "D1", "E1", "F1"] {
        assert_eq!(value(&reopened, at), value(&s, at), "{at} after save and reopen");
    }
}

/// Editing an input recalculates the formulas that read it, saved results included.
#[test]
fn cached_open_recalculates_what_an_edit_reaches() {
    let mut s = Session::new();
    s.execute("file.open", fixture(false)).unwrap();
    s.execute("cell.set", json!({"cell": "A1", "input": "20"})).unwrap();
    assert_eq!(value(&s, "B1"), Value::Error(CellError::Name));
    assert_eq!(value(&s, "C1"), Value::Error(CellError::Name));
    assert_eq!(value(&s, "D1"), Value::Number(60.0));
    assert_eq!(value(&s, "F1"), Value::Number(21.0));
}

/// `recalculate: true` recalculates every formula, as opening did before.
#[test]
fn cached_open_recalculates_everything_when_asked() {
    let mut s = Session::new();
    let mut params = fixture(false);
    params["recalculate"] = json!(true);
    s.execute("file.open", params).unwrap();
    assert_eq!(value(&s, "B1"), Value::Error(CellError::Name));
    assert_eq!(value(&s, "F1"), Value::Number(11.0));
}

/// A file that asks for a full recalculation on open (`fullCalcOnLoad`) gets one, unless the
/// caller says otherwise.
#[test]
fn cached_open_honours_full_calc_on_load() {
    let mut s = Session::new();
    s.execute("file.open", fixture(true)).unwrap();
    assert_eq!(value(&s, "F1"), Value::Number(11.0));
    let mut kept = Session::new();
    let mut params = fixture(true);
    params["recalculate"] = json!(false);
    kept.execute("file.open", params).unwrap();
    assert_eq!(value(&kept, "F1"), Value::Number(999.0));
}

/// The reader drops a dynamic array's spilled values, so a workbook with one is recalculated in
/// full, `recalculate: false` included, rather than opened with its spill blank.
#[test]
fn cached_open_recalculates_a_workbook_with_an_array_formula() {
    let mut wb = Workbook::new();
    let sheet = wb.sheet_mut(0).unwrap();
    let mut seq = Formula::new("SEQUENCE(3)");
    seq.dynamic = true;
    let mut cell = Cell::formula(seq);
    cell.value = Value::Number(1.0);
    sheet.set_cell(CellRef::parse("A1").unwrap(), cell);
    let mut stale = Cell::formula(Formula::new("1+1"));
    stale.value = Value::Number(7.0);
    sheet.set_cell(CellRef::parse("C1").unwrap(), stale);
    let mut params = encode("array.xlsx", &wb, false);
    params["recalculate"] = json!(false);
    let mut s = Session::new();
    s.execute("file.open", params).unwrap();
    assert_eq!(value(&s, "A3"), Value::Number(3.0), "the spill is laid out again");
    assert_eq!(value(&s, "C1"), Value::Number(2.0), "the whole workbook is recalculated");
}
