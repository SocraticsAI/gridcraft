# Modifications by Socratics

Each `socratics-vX.Y.Z` tag of the [SocraticsAI/gridcraft](https://github.com/SocraticsAI/gridcraft) fork is
GridCraft vX.Y.Z as released upstream ([storytold/gridcraft](https://github.com/storytold/gridcraft), Apache-2.0
OR MIT), plus the changes below. Socratics builds its spreadsheet from these tags. Every file the changes touch
carries a notice on its first line.

## Changes

1. **Product name set by the host** (2026). A new `gridcraft_core::brand` module holds the product name shown
   and saved, "GridCraft" by default. An embedding host can set it once at startup. Window and dialog titles,
   the default note author, `docProps/app.xml`'s `<Application>`, pivot `refreshedBy`, the PDF creator and
   producer, the File › Account product name, the comment on the hidden names GridCraft keeps its data in,
   and several messages read it instead of a fixed "GridCraft". Files: `crates/core` (the new
   `src/brand.rs`, `src/lib.rs`, `tests/brand.rs`), `crates/engine` (`src/cmd/{extra,file,formulas,macros,sheet,spelling,stash}.rs`,
   `src/cmd/solver/reports.rs`, `src/cmd/whatif/scenarios.rs`, `src/macros/mod.rs`, `src/io.rs`, `src/io/sylk.rs`, `src/lib.rs`,
   `src/tests.rs`, the new `tests/host_brand.rs`), `crates/model` (`src/macros.rs`), `crates/pdf` (`Cargo.toml`, `src/lib.rs`), `crates/ui-egui`
   (`src/{backstage,channel,dialogs,formula_bar}.rs` (from v0.20.0 a stable build's `channel::name` is the brand), `src/app/{commands,editing,files,prefs}.rs`,
   `src/backstage/options.rs`, `src/dialogs/{about,show}.rs`, `src/grid/{interact,menus}.rs`, `src/macro_ui.rs`,
   `src/ribbon/automate.rs`) and `crates/xlsx` (`src/extlist.rs`, `src/pivot/write.rs`, `src/write.rs`, `src/xls.rs`). From v0.20.0 the
   `.xls`, CSV and other readers moved into the shared craft-libs crates, which this fork doesn't change: their
   messages keep upstream's wording. The new `gridcraft-pdf` →
   `gridcraft-core` dependency is two crates inside layer L0, so `xtask/src/layers.rs` lists it in
   `INTRA_LAYER_ORDER` the way `core` → `numfmt` already was; without that entry `cargo xtask layers`
   (and so `cargo xtask ci`) fails. Not proposed upstream.
2. **Automate switch for the host** (2026). `Chrome` gains an `automate` field, on by default. An embedding
   host can turn it off to hide the ribbon's Automate tab and refuse its dialogs (Macros, Command Palette,
   Agent Control, Action Journal, About, and — from v0.16.0 — Record Macro and the macro editor), however
   they are reached: Alt+F8, the Alt W M R keytip, the Automate tab's own buttons, the VBA notice's link,
   `ui.ribbonTab`. The switch also stops Ctrl+Shift+letter from running a workbook's macro
   (`macro_ui::run_shortcut`): the letter comes from the file, so a received workbook could otherwise reach
   the approval prompt in a window whose user was never offered macros. For the same reason, from v0.19.1, a
   form control button assigned to a macro doesn't run it (`control_ui::press` says so instead); a button that
   runs a command still works. Files: `crates/ui-egui`
   (`src/{control_ui,lib,macro_ui,ribbon,services}.rs`, `src/app/{commands,files}.rs`, the new `tests/host_automate.rs`,
   which takes `AUTOMATE_DIALOGS` from the crate rather than copying it, and `tests/it/host_chrome.rs`, whose
   `Chrome` literals take the new field from the default) and `apps/gridcraft-web/src/web.rs` (its
   `?chrome=none` literal does the same, for this field and `sources`). Not proposed upstream yet.
3. **Cell source links** (2026). A sheet keeps a source link per cell (`Sheet::sources`: the file a
   hard-coded value came from and where in it), set by the host with the new commands `source.set`,
   `source.get`, `source.clear` and `source.clearAll` (every sheet, one undo step), and Clear Sources in the
   ribbon (`edit.clearSources`). `source.set` takes a rectangle (`range` with one row of `links` per row) or a list
   (`cells`: `{cell, link}`, each cell once), so links scattered over a sheet are written without naming every cell
   between them. Only values take links: `source.set` refuses a formula or Python cell, a cell inside
   a spill range (a dynamic-array or legacy array formula's result, e.g. `A2` under `=SEQUENCE(3)` in
   `A1`), and a `file` that isn't a plain relative path inside the folder (`SourceLink::relative_path`: no
   absolute path, drive letter, UNC share or backslash, URL scheme, `.`/`..` or empty segment, or control
   character). Links move
   with their cells (inserted and deleted rows, columns and cells, Move Columns, Sort, Remove Duplicates, cut
   and paste, drag and drop); copy and paste within the workbook copies them, a paste into another workbook doesn't; typing,
   filling or replacing over a cell, clearing its contents or merging it into a neighbour drops its link. The
   map is shared copy-on-write between a workbook and its undo snapshots (`Arc`), and links to one file share
   its name, so an edit that leaves links alone costs nothing however many there are. They are saved in the
   `.xlsx` as a custom XML part (namespace `urn:socratics:sources:2`), grouped by file: per sheet, one
   `<file path>` per file holding a `<link ref locator>` per cell; unknown attributes are ignored. Reading
   drops (and counts in a warning) links whose file isn't a relative path, links on a formula or Python cell or a cell
   inside an array formula's range or a Python result's spill in the file (what `source.set` refuses), and links past 2,000,000.
   `gridcraft_xlsx::WriteOptions { omit_sources }` (`write_xlsx_with_options`, `write_xlsx_named_with_options`;
   in the engine, `io::save_bytes_with`) saves an `.xlsx` or `.json` copy
   without links, which name internal folders and files and which Excel keeps on its own saves. A host that
   opens what a link names must still resolve it against its own root and refuse anything that leaves it.
   Source links are part of what sheet protection holds still: setting or clearing one on a locked cell of a
   protected sheet is refused, while the row and column edits protection allows still carry links along.
   On screen, only when the host sets the new `Chrome::sources` (off by default, so the tab bar is then
   upstream's): a linked hard-coded number carries a small blue marker in its top-left corner (no
   tooltip: the host shows the source on a click, so a hover never reads as the answer), and is tinted while it is the active cell; the pointer over it is a hand (with no modifier held, and not on a
   hyperlink, which a click follows instead), and a plain click on it raises
   `UiRequest::SourceClick` (sheet, cell and its rectangle), passed to the host's `Services::source_click`; a
   Sources switch in the sheet-tab bar, at the start of the horizontal scrollbar's share (its tooltip says what the blue
   corners mean and that a click shows the source), runs the UI command
   `view.sourceInspector` (on by default, saved in `UiState`) and turns markers, tint and click off.
   A workbook's view options (File › Options › Advanced, saved in the file) never hide it: with the sheet tabs
   hidden it starts the bar, with the horizontal scroll bar hidden it follows New Sheet, and with both hidden the
   bar stays for it alone.
   The switch sits just before the handle that resizes the tabs' share, so it never takes room from the tabs,
   and New Sheet is named for assistive tech. Marker, tint and switch colours are theme tokens; the new strings are translated.
   **API changes** for a host taking this fork: `Sheet::sources` (`Arc<SourceLinks>`; change it through
   `Sheet::sources_mut` / `remove_sources_in`), `SourceLink::file` (`Arc<str>`), `Chrome::sources`,
   `UiRequest::SourceClick` (a new variant: an exhaustive `match` on `UiRequest` needs an arm),
   `Services::source_click`, `Ctx::sources_moved` and `UiState::source_inspector` are new public items or fields, so struct literals built outside their constructors need
   them. Files: `crates/model` (`src/{lib,sheet}.rs`, the new `src/source_link.rs`), `crates/engine`
   (`src/{cmd,io,lib}.rs`, `src/macros/run.rs` (a macro step's `SourceClick` is ignored), `src/cmd/controls.rs`
   (so is a button command's), the new `src/source_state.rs`, `src/cmd/{edit,format,sheet}.rs`,
   `src/cmd/data/{sort,tools}.rs`, `src/cmd/edit/{clipboard,paste_special}.rs`, `src/cmd/insert/table.rs`, the
   new `src/cmd/source.rs`, `tests/it/command_sequence_fuzz.rs`, which checks every link stays on the value it
   was set on), `crates/xlsx` (`src/{lib,read,sheet_read,write}.rs`, `src/passthrough/{read,write}.rs`, the new
   `src/sources.rs`, `src/tests/passthrough_tests.rs`) and `crates/ui-egui` (`src/{app,control,lib,paper_view,services,tabs,theme,widgets}.rs`,
   `src/app/commands.rs`, `src/grid/{cursor,interact,quadrant,show}.rs`, `src/ribbon/home.rs`, `src/i18n/*.rs`
   (`ja.rs` is the master list), the new `src/source_marks.rs` and `tests/source_links.rs`). Not
   proposed upstream.
4. **Keyboard shortcut query for the host** (2026). A new `keymap::is_shortcut(key, physical, modifiers, mac)`
   says whether the grid takes a key press as a command: a `keymap::lookup` shortcut, a Command-key shortcut
   from `ribbon::shortcut`, or a key the grid handles itself (navigation, Enter, Tab, F2, Delete, Backspace,
   Escape, F9, Alt+F8, F8 and Shift+F8 (from v0.20.0), Ctrl+Home/End/Page Up/Page Down; `grid::takes_key`). A browser host uses it to stop the
   browser's own action for a grid shortcut (Ctrl+D bookmarks, Ctrl+R and F5 reload) and to drop the character
   the browser types for a shortcut press before the press itself (Shift+Space's space, Alt+='s "="). So that
   the Command-key list has one source, `ribbon::shortcut`'s key-to-action match moved into
   `ribbon/shortcuts.rs`'s `action`, which `shortcut` and `is_shortcut` both read; what each key does is
   unchanged (`action` takes the modifiers, for v0.20.0's plain-Ctrl+Q Quick Analysis). Files: `crates/ui-egui` (`src/{grid,keymap,ribbon}.rs`, `src/grid/keyboard.rs`,
   `src/ribbon/shortcuts.rs`, `tests/it/keyboard_shortcuts.rs`). Meant for upstream.
5. **Formula bar that stays put while selecting** (2026). `Chrome` gains `formula_bar_fits_selection`, on by
   default (upstream's behaviour: the collapsed bar grows to show the selected cell's lines, up to five). A host
   that turns it off keeps the collapsed bar one line while cells are only selected, so clicking a cell never moves
   the grid; it still grows while a cell is edited, and the chevron still expands it. **API change**: a new public
   field on `Chrome`, so a struct literal built without `..Chrome::default()` needs it. Files: `crates/ui-egui`
   (`src/{formula_bar,services}.rs`, the new `tests/formula_bar_selection.rs`). Not proposed upstream.

6. **Defined names with fixed references are static precedents** (2026). A formula that used any defined name was
   taken as dynamic, like one using INDIRECT or OFFSET, and so recalculated, with everything that reads it, after
   every edit anywhere in the workbook: on a model whose formulas mostly read names (a 50,000-formula databook,
   74% of them) every edit recalculated nearly everything (about 11 s). `precedents` now resolves a name whose
   definition holds only fixed references, constants or other such names into the cells it refers to, so the
   formula is recalculated when those cells change. A name with relative references, a dynamic definition, a
   hidden name (the workbook's own data, which commands rewrite without rebuilding the graph), a name defined
   through itself and a name that isn't defined (a LET or LAMBDA parameter, a table) keep the formula dynamic.
   Every edit that changes what a name refers to (defining, editing and deleting it; inserting and deleting
   lines, a cut-move and renaming a sheet, which rewrite it) is structural and rebuilds the graph, as undo and
   redo do; and a command that changes a visible name without saying it is structural rebuilds it too
   (`cmd::commit`), so a new command can't leave formulas on a name's old cells. One node budget
   (`MAX_PRECEDENT_NODES`) covers a formula and the name definitions it goes through, so names that each use
   the next many times end as dynamic instead of multiplying the work. Files: `crates/calc`
   (`src/eval/special.rs`, `src/tests.rs`), `crates/engine` (`src/cmd.rs`, `src/tests.rs`, `tests/it/main.rs`,
   the new `tests/it/static_names.rs`). Meant for upstream.

7. **Faster criteria functions over large blocks** (2026). On the same databook, 1,887 SUMIFS over the same
   11,679-row columns took about 80% of a full recalculation. Two changes, which give the same values: a text
   criterion (COUNTIF, SUMIFS, DCOUNT…) tokenizes and lower-cases its pattern once, and matches a cell without
   copying it (a pattern without wildcards is compared character by character); and the formulas of one
   recalculation pass share one array of a block of 1,024 cells or more that they read as a whole
   (`Host::range_array`, kept by `PassHost`), instead of each reading it again. A shared array is used only when
   it was read with no formula in it abandoned for a deeper one or out of stack, no circular reference met, and
   no spill laid out since; iterative calculation shares nothing. Full recalculation of the databook went from
   11.5 s to 0.7 s. Files: `crates/functions` (`src/criteria.rs`), `crates/calc` (`src/eval.rs`, `src/recalc.rs`,
   `src/recalc/pass_host.rs`, `src/tests.rs`). Meant for upstream.

8. **An index for `=` criteria over shared blocks** (2026). A model with 38,463 SUMIFS, each testing three criteria
   on every one of 58,646 payroll rows, still took 32 s to recalculate. `CriteriaIndex` files a block's cells by
   what an equality criterion compares them by: a number by its rounding to 15 significant digits (as
   `compare_numbers` decides `=`), text by its lower-cased characters, and text that reads as a number under that
   number too. COUNTIF(S), SUMIF(S), AVERAGEIF(S), MAXIFS and MINIFS look up an `=` criterion with a number or plain
   text there when the host offers an index (`Ctx::criteria_index`), take the shortest list of positions and test
   only those against their other criteria, in the original order, so sums are added in the same order as before.
   Wildcards, comparisons, blanks, booleans, errors and a block holding NaN are matched cell by cell. `PassHost`
   indexes only a block array it shares among formulas (change 7), at the second request, and keeps the array with
   its index for the pass. That model now recalculates in 1.6 s. Files: `crates/functions` (`src/lib.rs`,
   `src/criteria.rs`, `src/math/criteria.rs`), `crates/calc` (`src/eval.rs`, `src/recalc.rs`,
   `src/recalc/pass_host.rs`). Meant for upstream.

9. **ASCII text compared byte by byte; smaller blocks shared from their second read** (2026). `compare_text`
   (lookups, sorting, `=` on text) compares ASCII text by its ASCII-lower-cased bytes, which orders it exactly as
   the general comparison does (ASCII has nothing for its first two levels to tell apart). And a recalculation
   pass now shares a block of 64 or more cells from its second read, rather than one of 1,024 or more from its first:
   `MATCH($A2,Map_Key,0)` down 11,679 rows reads its 229-cell block once, and a block read by a single formula is
   no longer held for the rest of the pass. Criteria blocks are still indexed from 1,024 cells. The databook's
   full recalculation went from 0.58 s to 0.31 s. Files: `crates/core` (`src/value.rs`), `crates/calc`
   (`src/recalc.rs`, `src/recalc/pass_host.rs`). Meant for upstream.

10. **Each defined name found and parsed once per recalculation and per graph rebuild** (2026). The evaluator looked
   up a name in the workbook's list and parsed its definition at every use (twice per row of an 11,679-row
   INDEX/MATCH block), and rebuilding the graph resolved a name's cells for every formula using it. A pass now
   asks its host for a name (`Host::defined_name`, `NameDef`), and `PassHost` keeps what it found for the pass;
   `precedents_with` resolves names through a `NameAreas` kept for one rebuild or one edit. Both are keyed by the
   sheet the name is used from and the name as written, and hold only for a workbook that doesn't change
   meanwhile. The databook's full recalculation went from 0.31 s to 0.23 s, and inserting a column from 0.52 s to
   0.31 s. Files: `crates/calc` (`src/eval.rs`, `src/eval/special.rs`, `src/recalc.rs`, `src/recalc/pass_host.rs`,
   `src/tests.rs`). Meant for upstream.

11. **An index for exact lookups over shared blocks** (2026). On the databook, 35,000 `MATCH($A2,Map_Key,0)` copied
    their 229 keys and compared text with each in turn. `LookupIndex` files an array's first column or row by what
    an exact lookup compares (a number exactly, text by its lower-cased characters, booleans, errors, blanks), with
    each key's first and last position. MATCH with type 0, VLOOKUP and HLOOKUP with FALSE, and XMATCH and XLOOKUP
    with match mode 0 (or 2 without wildcards) searching from either end find their needle there when the host
    offers an index (`Ctx::lookup_index`); wildcard patterns, approximate and binary searches compare entry by
    entry as before. `PassHost` indexes a vector of 64 or more entries of a block array it shares, at the second
    request. The databook's full recalculation went from 0.23 s to 0.12 s. Files: `crates/functions` (`src/lib.rs`,
    `src/lookup.rs`), `crates/calc` (`src/eval.rs`, `src/recalc.rs`, `src/recalc/pass_host.rs`). Meant for upstream.

12. **No block is read while a suspension unwinds** (2026). A formula needed more than `MAX_NESTED` levels deep
    suspends the evaluations in progress, and what they evaluate while unwinding is thrown away. A criteria
    function reading a column of running balances (18,177 rows, each reading the one before) suspended at every
    `MAX_NESTED` levels of the chain, and while unwinding still read its other criteria columns, 18,177 cells each,
    for nothing. `PassHost::range_array` now reads nothing while unwinding. Also, criteria keep their index key
    once worked out, and whole numbers under 10^15 are keyed without the text round trip. Files: `crates/calc`
    (`src/recalc/pass_host.rs`), `crates/functions` (`src/criteria.rs`). Meant for upstream.
13. **One lookup for an `*IFS` function whose criteria are all `=`** (2026). With an index per criteria block (change
    8), each SUMIFS still tested the cells one criterion picked out against its other criteria, and parsed its
    criteria texts again on every call (reading text as a number or date first). `MultiCriteriaIndex` files the
    positions of up to four blocks of one shape by the keys of their cells together (each distinct key numbered
    once, each distinct text keyed once), so the positions where every criterion holds are one lookup;
    `Ctx::multi_criteria_index` offers it, and `PassHost` builds one for blocks it shares, at the second request.
    A text criterion of up to 255 bytes is parsed once per thread (`Criterion::parse_arg_shared`), and text with
    no ASCII digit is not tried as a number (no number, date or time reads without one). The 177,449-formula
    model's full recalculation went from 1.0 s to 0.4 s. Files: `crates/functions` (`src/lib.rs`,
    `src/criteria.rs`, `src/math/criteria.rs`), `crates/calc` (`src/eval.rs`, `src/recalc.rs`,
    `src/recalc/pass_host.rs`). Meant for upstream.
14. **A one-cell reference read directly; a formula parsed once as a file is read** (2026). Evaluating `=J7` or an
    operand like `G15` built a list of areas (two allocations) before reading the cell; `Evaluator::value` now
    reads a one-cell reference on the formula's sheet or a named one directly, after the same stack, work and
    depth checks `eval` makes. The `.xlsx` reader parsed and printed every formula's text, then parsed and printed
    it again to build the cell's formula (and parsed a shared formula's master a third time); it now keeps the
    first tree (`fmla::from_file_parsed`). Opening the 177,449-formula model takes about 8% less time. Files:
    `crates/calc` (`src/eval.rs`), `crates/xlsx` (`src/fmla.rs`, `src/sheet_read.rs`). Meant for upstream.

Two earlier changes are upstream now. The host chrome switch was merged as
[storytold/gridcraft#1877](https://github.com/storytold/gridcraft/pull/1877) and is in GridCraft from v0.10.0. The
fix that kept streamed rows out of the XML element limit (a worksheet of more than about 500,000 cells read as
damaged) came upstream as [storytold/gridcraft#2527](https://github.com/storytold/gridcraft/pull/2527) in v0.17.0,
and was dropped from the fork at v0.19.1.

The licences, `NOTICE` and `ATTRIBUTION.md` are upstream's, unchanged.
