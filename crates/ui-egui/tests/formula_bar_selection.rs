// Added by Socratics, 2026. See MODIFICATIONS.md.
//! `Chrome::formula_bar_fits_selection`: on (upstream's default) the collapsed formula bar grows to show the selected
//! cell's lines; off, it stays one line while cells are only selected, so a click never moves the grid, and still grows
//! while the cell is edited.

use egui::{Event, Key, Modifiers, vec2};
use gridcraft_engine::Session;
use gridcraft_ui_egui::formula_bar::{BarLayout, one_line};
use gridcraft_ui_egui::{Chrome, Services, SheetApp, grid::Geo, theme};
use serde_json::json;

type Harness = egui_kittest::Harness<'static, SheetApp>;

/// A1 holds three lines; B1 is empty.
fn harness(fits: bool) -> Harness {
    let mut s = Session::new();
    s.new_workbook();
    s.execute("cell.set", json!({"cell": "A1", "input": "one\ntwo\nthree"})).unwrap();
    s.execute("selection.set", json!({"cell": "B1"})).unwrap();
    let mut h = egui_kittest::Harness::builder().with_size(vec2(1200.0, 800.0)).with_step_dt(1.0 / 60.0).build_ui_state(
        |ui, app: &mut SheetApp| {
            app.logic(ui.ctx());
            app.ui(ui);
        },
        {
            let mut app = SheetApp::new(s, Services::default());
            app.chrome = Chrome { formula_bar_fits_selection: fits, ..Chrome::default() };
            app
        },
    );
    settle(&mut h);
    h
}

/// Long enough for the bar's height ease to finish.
fn settle(h: &mut Harness) {
    h.run_steps(30);
}

fn bar(h: &Harness) -> BarLayout {
    BarLayout::get(&h.ctx)
}

fn one_line_height(h: &Harness) -> f32 {
    one_line(h.ctx.fonts_mut(|f| f.row_height(&theme::ui_font(13.0))))
}

/// The top of the grid's cells: where a bar that grows pushes them down.
fn cells_top(h: &Harness) -> f32 {
    let app = h.state();
    let sheet = app.session.active().unwrap().wb.active().unwrap();
    Geo::new(sheet, app.grid.rect.unwrap(), app.view().scroll).cells.top()
}

#[test]
fn upstream_default_grows_the_bar_to_the_selected_cell() {
    assert!(Chrome::default().formula_bar_fits_selection, "on unless the host turns it off");
    let mut h = harness(true);
    h.state_mut().session.execute("selection.set", json!({"cell": "A1"})).unwrap();
    settle(&mut h);
    assert!(bar(&h).height > one_line_height(&h) + 0.5, "three lines shown");
}

#[test]
fn off_selecting_a_cell_never_moves_the_grid() {
    let mut h = harness(false);
    let top = cells_top(&h);
    h.state_mut().session.execute("selection.set", json!({"cell": "A1"})).unwrap();
    settle(&mut h);
    assert!((bar(&h).height - one_line_height(&h)).abs() < 0.5, "one line while only selected: {}", bar(&h).height);
    assert!((cells_top(&h) - top).abs() < 0.5, "the grid stays where it was");
}

#[test]
fn off_the_bar_still_grows_while_the_cell_is_edited_and_shrinks_after() {
    let mut h = harness(false);
    h.state_mut().session.execute("selection.set", json!({"cell": "A1"})).unwrap();
    settle(&mut h);
    h.state_mut().begin_edit(None, true);
    settle(&mut h);
    assert!(bar(&h).height > one_line_height(&h) + 0.5, "editing shows all three lines");
    h.input_mut().events.extend([
        Event::Key { key: Key::Escape, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE },
        Event::Key { key: Key::Escape, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE },
    ]);
    settle(&mut h);
    assert!((bar(&h).height - one_line_height(&h)).abs() < 0.5, "back to one line once the edit ends");
}

#[test]
fn off_the_chevron_still_expands_the_bar() {
    let mut h = harness(false);
    h.state_mut().ui.formula_bar_expanded = true;
    settle(&mut h);
    assert!(bar(&h).height > one_line_height(&h) + 0.5);
}
