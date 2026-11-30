// Modified by Socratics, 2026: the key-to-action match split out as `action`, so `keymap::is_shortcut` reads the same list. See MODIFICATIONS.md.
use super::{Key, Modifiers, SheetApp, json};

/// Ctrl+Q (Control+Q in Excel for Mac): Quick Analysis. A single cell has nothing to analyse,
/// which is not worth an alert, but several areas deserve to be told why nothing opened.
pub(crate) fn quick_analysis(app: &mut SheetApp) {
    if let Err(e) = crate::quick_analysis::toggle(app, None)
        && app.session.active().is_some_and(|d| d.selection.ranges.len() > 1)
    {
        app.alert(e);
    }
}

/// What a Command-key shortcut does, before it runs against the workbook.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    /// Run a command with no parameters.
    Run(&'static str),
    Print,
    InsertLink,
    Find {
        replace: bool,
    },
    GoTo,
    FormatCells,
    /// Delete the selected rows or columns, or ask which way to shift cells.
    Delete,
    /// Insert rows or columns, or ask which way to shift cells.
    Insert,
    TodaysDate,
    QuickAnalysis,
}

/// The Command-key shortcut for `key`, if there is one. Shared by [`shortcut`] and `keymap::is_shortcut`.
pub(crate) fn action(key: Key, m: Modifiers) -> Option<Action> {
    let shift = m.shift;
    Some(match key {
        Key::B => Action::Run("home.bold"),
        Key::I => Action::Run("home.italic"),
        Key::U => Action::Run("home.underline"),
        Key::Z if shift => Action::Run("edit.redo"),
        Key::Z => Action::Run("edit.undo"),
        Key::Y => Action::Run("edit.redo"),
        Key::A => Action::Run("edit.selectAll"),
        Key::D => Action::Run("edit.fillDown"),
        Key::R => Action::Run("edit.fillRight"),
        Key::S if shift => Action::Run("file.saveAs"),
        Key::S => Action::Run("file.save"),
        Key::O => Action::Run("file.open"),
        Key::N => Action::Run("file.new"),
        Key::W => Action::Run("file.close"),
        Key::P => Action::Print,
        Key::K => Action::InsertLink,
        Key::F if shift => Action::Run("data.filter"),
        Key::F => Action::Find { replace: false },
        Key::H => Action::Find { replace: true },
        Key::G => Action::GoTo,
        Key::T if shift => Action::Run("formulas.autoSum"),
        Key::T => Action::Run("insert.table"),
        Key::E => Action::Run("edit.flashFill"),
        // Plain Ctrl+Q only: Ctrl+Shift+Q and Ctrl+Alt+Q (AltGr+Q) are not Quick Analysis.
        // Command+Q on a Mac is the native Quit item; Control+Q there goes through the keymap.
        Key::Q if !shift && !m.alt && !m.mac_cmd => Action::QuickAnalysis,
        Key::Num1 => Action::FormatCells,
        Key::Num9 if shift => Action::Run("home.unhideRows"),
        Key::Num9 => Action::Run("home.hideRows"),
        Key::Num0 if shift => Action::Run("home.unhideColumns"),
        Key::Num0 => Action::Run("home.hideColumns"),
        Key::Minus => Action::Delete,
        // The numpad's + arrives as Plus without Shift; Excel takes Ctrl with it as well.
        Key::Plus | Key::Equals if shift || key == Key::Plus => Action::Insert,
        // Ctrl+Shift+; (the time) is in `keymap::lookup`; Cmd+Shift+; on a Mac does nothing.
        Key::Semicolon if !shift => Action::TodaysDate,
        Key::Backtick => Action::Run("formulas.showFormulas"),
        _ => return None,
    })
}

/// Command-key shortcuts when the grid has focus.
pub fn shortcut(app: &mut SheetApp, key: Key, m: Modifiers) {
    let Some(action) = action(key, m) else { return };
    let id: Option<&str> = match action {
        Action::Run(id) => Some(id),
        Action::Print => {
            app.print_now(json!({}));
            None
        }
        Action::InsertLink => {
            app.open_dialog("insertLink", json!({}));
            None
        }
        Action::Find { replace } => {
            app.open_dialog("find", if replace { json!({"replace": true}) } else { json!({}) });
            None
        }
        Action::GoTo => {
            app.open_dialog("goTo", json!({}));
            None
        }
        Action::FormatCells => {
            app.open_dialog("formatCells", json!({}));
            None
        }
        // As in Excel: with whole rows or whole columns selected, Ctrl+Shift+= / Ctrl+- insert or
        // delete them at once; any other selection asks which way to shift.
        Action::Delete => match whole_lines(app) {
            Some(true) => Some("home.deleteRows"),
            Some(false) => Some("home.deleteColumns"),
            None => {
                app.open_dialog("deleteCells", json!({}));
                None
            }
        },
        // Insert works on one area at a time, so several areas still go through the dialog.
        Action::Insert => match whole_lines(app).filter(|_| single_area(app)) {
            Some(true) => Some("home.insertRows"),
            Some(false) => Some("home.insertColumns"),
            None => {
                app.open_dialog("insertCells", json!({}));
                None
            }
        },
        Action::QuickAnalysis => {
            quick_analysis(app);
            None
        }
        Action::TodaysDate => {
            let text = app
                .session
                .active()
                .map(|d| {
                    let today = gridcraft_engine::core::date::serial_in_system(d.wb.date_system, gridcraft_engine::calc::now_serial()).floor();
                    gridcraft_engine::display::format(&gridcraft_engine::core::Value::Number(today), "m/d/yyyy", &d.wb).text
                })
                .unwrap_or_default();
            app.begin_edit(Some(text), false);
            None
        }
    };
    if let Some(id) = id {
        app.run_or_alert(id, json!({}));
        app.grid.ensure_visible = true;
    }
}

/// Whether the selection is a single area.
fn single_area(app: &SheetApp) -> bool {
    app.session.active().is_some_and(|d| d.selection.ranges.len() == 1)
}

/// `Some(true)` when every selected area is whole rows, `Some(false)` when every one is whole
/// columns, `None` otherwise (including the whole sheet).
fn whole_lines(app: &SheetApp) -> Option<bool> {
    let sel = &app.session.active()?.selection;
    let rows = sel.ranges.iter().all(|r| r.is_full_rows() && !r.is_full_cols());
    let cols = sel.ranges.iter().all(|r| r.is_full_cols() && !r.is_full_rows());
    if rows {
        Some(true)
    } else if cols {
        Some(false)
    } else {
        None
    }
}
