// Modified by Socratics, 2026: the `Chrome::automate`, `Chrome::sources` and `Chrome::formula_bar_fits_selection` switches, and `Services::source_click`. See MODIFICATIONS.md.
use super::printing;

type PickSave = Box<dyn Fn(&str) -> Option<String>>;
type OpenUrl = Box<dyn Fn(&str)>;
type CopyHtml = Box<dyn FnMut(&str, &str) -> Result<(), String>>;
type Download = Box<dyn Fn(&str, &[u8])>;
type PrintPdf = Box<dyn Fn(&[u8])>;

/// Host services the platform shell provides (file pickers, opening URLs).
#[derive(Default)]
pub struct Services {
    /// Desktop: discover configured printers on a worker.
    pub printers: Option<printing::Discover>,
    /// Desktop: submit the PDF with the chosen settings on a worker.
    pub print_native: Option<printing::Submit>,
    pub pick_open: Option<Box<dyn Fn() -> Option<String>>>,
    pub pick_save: Option<PickSave>,
    /// Native picture picker (PNG/JPEG), separate from workbook opening.
    pub pick_picture: Option<Box<dyn Fn() -> Option<String>>>,
    /// Browser picture picker. Each dialog owns its inbox, so canceled picks cannot
    /// insert into a subsequent dialog or open the image as a workbook.
    pub pick_picture_async: Option<Box<dyn Fn(Inbox)>>,
    pub open_url: Option<OpenUrl>,
    /// Publish HTML and its plain-text alternative together. `Ok` means the host owns the
    /// write (including any asynchronous fallback); an immediate error uses egui's text path.
    pub copy_html: Option<CopyHtml>,
    /// Read the HTML flavour of the system clipboard when the user pastes text, so cells the
    /// source spreadsheet recorded as numbers stay numbers ("Rp10,000.00" → 10000). `None` from
    /// the host pastes the plain text alone.
    pub paste_html: Option<Box<dyn FnMut() -> Option<String>>>,
    /// Read the system clipboard's plain text for the ribbon and menu Paste commands (Cmd/Ctrl+V
    /// gets it from egui's `Event::Paste`). `None` from the host, or no service (web), pastes
    /// GridCraft's own clipboard.
    pub paste_text: Option<Box<dyn FnMut() -> Option<String>>>,
    /// Read the picture on the system clipboard for the ribbon and menu Paste commands when it
    /// holds no text (Cmd/Ctrl+V gets it from egui's `Event::PasteImage`).
    pub paste_image: Option<Box<dyn FnMut() -> Option<image::RgbaImage>>>,
    /// Web: deliver a file to the user (name, bytes).
    pub download: Option<Download>,
    /// Web: start an asynchronous file pick; the bytes arrive later in `inbox`.
    pub open_async: Option<Box<dyn Fn()>>,
    /// Files delivered asynchronously (name, bytes), opened on the next frame.
    pub inbox: Option<Inbox>,
    /// Web: hand PDF bytes to the browser's print flow directly (no download,
    /// no intermediate file) — opens the system print dialog on that PDF.
    pub print: Option<PrintPdf>,
    /// A linked cell was clicked (sheet name, A1 cell, and where the cell is: left, top, width, height from the
    /// top left of the app's surface, in logical pixels — `UiRequest::SourceClick`'s UI points times the
    /// interface size, so CSS pixels of the canvas on the web); the host shows its source.
    pub source_click: Option<SourceClick>,
}

/// The host's handler for a click on a linked cell: sheet name, A1 cell, and the cell's rectangle
/// (see [`Services::source_click`]).
type SourceClick = Box<dyn Fn(&str, &str, Option<[f32; 4]>)>;

/// Shared queue of files read asynchronously (browser file picker, drag and drop).
pub type Inbox = std::sync::Arc<std::sync::Mutex<Vec<(String, Vec<u8>)>>>;

/// Which parts of the app's own window chrome are drawn. Everything is on by default; a host
/// that embeds the sheet in its own window (and owns files itself) can turn off the title bar
/// and the File tab, whose Backstage view then never opens. Not persisted: it describes the
/// host, not a user preference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chrome {
    /// The title bar: AutoSave, Home, Save, Undo/Redo, the file name, Comments, Share, Search and
    /// the theme switch.
    pub title_bar: bool,
    /// The ribbon's File tab and the Backstage view it opens (also reached by keyboard and
    /// commands such as `ui.backstage`).
    pub file_tab: bool,
    /// The ribbon's Automate tab and its dialogs (Macros, Command Palette, Agent Control, Action
    /// Journal, About), however they are reached: Alt+F8, the VBA notice, `ui.ribbonTab`.
    pub automate: bool,
    /// Cell source links on screen: the Sources switch in the sheet-tab bar, the markers, tint, hand cursor and click of the Source Inspector, and
    /// Clear Sources in the ribbon. Off by default: the tab bar is then as upstream draws it, and
    /// links stay in the workbook and its file without showing.
    pub sources: bool,
    /// Whether the collapsed formula bar grows to show all of the selected cell's lines (up to five), as upstream does.
    /// Off, it stays one line while cells are only selected, so a click never moves the grid; it still grows while a
    /// cell is edited, and the chevron still expands it.
    pub formula_bar_fits_selection: bool,
}

/// The dialogs the Automate tab opens; [`Chrome::automate`] turns them off with it. The macro authoring
/// dialogs belong here too: a keytip (Alt W M R) and the Automate tab's own buttons open them, and a
/// host without automation must not let a workbook's macros be recorded or edited.
pub const AUTOMATE_DIALOGS: [&str; 7] = ["macros", "commandSearch", "agents", "journal", "about", "recordMacro", "macroEditor"];

impl Default for Chrome {
    fn default() -> Self {
        Chrome { title_bar: true, file_tab: true, automate: true, sources: false, formula_bar_fits_selection: true }
    }
}
