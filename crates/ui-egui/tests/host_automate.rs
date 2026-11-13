// Added by Socratics, 2026. See MODIFICATIONS.md.
//! A host that doesn't offer GridCraft's automation can turn off the Automate tab and its dialogs.

use gridcraft_engine::Session;
// The gate's own list, never a copy of it: a copy here would pass while a dialog was missing from the gate.
use gridcraft_ui_egui::{AUTOMATE_DIALOGS, Chrome, Services, SheetApp};
use serde_json::json;

fn app(chrome: Chrome) -> SheetApp {
    let mut session = Session::new();
    session.new_workbook();
    let mut app = SheetApp::new(session, Services::default());
    app.chrome = chrome;
    app
}

#[test]
fn the_automate_tab_and_its_dialogs_are_on_by_default() {
    let mut app = app(Chrome::default());
    app.run_or_alert("ui.ribbonTab", json!({"tab": "Automate"}));
    assert_eq!(app.ui.ribbon_tab, "Automate");
    for name in AUTOMATE_DIALOGS {
        app.dialog = None;
        app.open_dialog(name, json!({}));
        assert!(app.dialog.is_some(), "{name} opens");
    }
}

#[test]
fn without_automate_the_tab_cannot_be_selected() {
    let mut app = app(Chrome { automate: false, ..Chrome::default() });
    app.run_or_alert("ui.ribbonTab", json!({"tab": "Automate"}));
    assert_eq!(app.ui.ribbon_tab, "Home", "selecting Automate lands on Home");
    app.run_or_alert("ui.ribbonTab", json!({"tab": "Data"}));
    assert_eq!(app.ui.ribbon_tab, "Data", "other tabs still select");
}

#[test]
fn without_automate_its_dialogs_never_open() {
    let mut app = app(Chrome { automate: false, ..Chrome::default() });
    for name in AUTOMATE_DIALOGS {
        app.open_dialog(name, json!({}));
        assert!(app.dialog.is_none(), "{name} stays closed");
    }
    app.open_dialog("goTo", json!({}));
    assert!(app.dialog.is_some(), "other dialogs still open");
}

#[test]
fn the_macro_authoring_dialogs_are_gated_with_the_rest() {
    // Alt W M R opens Record Macro and the Automate tab opens the editor: both write macros into the workbook.
    for name in ["recordMacro", "macroEditor"] {
        assert!(AUTOMATE_DIALOGS.contains(&name), "{name} is gated by Chrome::automate");
        let mut app = app(Chrome { automate: false, ..Chrome::default() });
        app.open_dialog(name, json!({}));
        assert!(app.dialog.is_none(), "{name} stays closed without automate");
    }
}

#[test]
fn without_automate_a_workbooks_macro_shortcut_runs_nothing() {
    let shortcut = |automate: bool| {
        let mut app = app(Chrome { automate, ..Chrome::default() });
        let m = gridcraft_engine::model::Macro { name: "Stamp".into(), shortcut: Some("Ctrl+Shift+M".into()), steps: vec![], ..Default::default() };
        std::sync::Arc::make_mut(&mut app.session.active_mut().unwrap().wb).macros.push(m);
        gridcraft_ui_egui::macro_ui::run_shortcut(&mut app, egui::Key::M)
    };
    assert!(shortcut(true), "the shortcut runs the macro when automation is offered");
    assert!(!shortcut(false), "a received workbook's shortcut runs nothing without automate");
}

#[test]
fn without_automate_a_button_runs_no_macro_but_still_runs_a_command() {
    let press = |automate: bool, action: serde_json::Value| {
        let mut app = app(Chrome { automate, ..Chrome::default() });
        let save = json!({"name": "Mark", "inputs": [{"name": "Input", "kind": "range"}], "steps": [{"command": "cell.set", "params": {"cell": "Input.cell(1,1)", "input": "done"}}], "output": {"onConflict": "overwrite"}});
        app.run("macro.save", save).unwrap();
        let button = app.run("insert.button", action).unwrap()["control"].clone();
        app.run("selection.set", json!({"range": "C3"})).unwrap();
        gridcraft_ui_egui::control_ui::press(&mut app, json!({"id": button}));
        let sheet = app.session.active().unwrap().wb.sheet(0).unwrap().clone();
        (sheet.value(gridcraft_engine::core::CellRef::new(2, 2)), app.message.is_some())
    };
    let done = gridcraft_engine::core::Value::text("done");
    assert_eq!(press(true, json!({"macro": "Mark"})), (done.clone(), false), "the button runs its macro when automation is offered");
    let (value, told) = press(false, json!({"macro": "Mark"}));
    assert!(value.is_empty() && told, "a received workbook's button runs no macro without automate, and says so");
    let command = json!({"command": "cell.set", "params": {"cell": "C3", "input": "done"}});
    assert_eq!(press(false, command), (done, false), "a button that runs a command still works");
}
