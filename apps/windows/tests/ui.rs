//! The app's window, driven like a screen reader would: elements found by their accessible labels.
//! Each test thread gets its own Slint testing backend (no real window, mock time). Background
//! work (the scan) waits in a queue until the test runs it, so every in-between state can be seen.

use fettle_facts::Report;
use fettle_verdicts::Locale;
use fettle_windows::app::{Background, Clipboard, Dialogs, Job, Printer, Scanner};
use fettle_windows::print::layout::{Letterhead, PageSize};
use fettle_windows::share::{Http, Response};
use fettle_windows::state::{PrivateCard, PrivateKind};
use fettle_windows::store::{FileStore, Store};
use fettle_windows::{Deps, Fettle};
use i_slint_backend_testing::ElementHandle;
use slint::ComponentHandle;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

thread_local! {
    static READY: Cell<bool> = const { Cell::new(false) };
}

/// Jobs wait here until the test runs them.
#[derive(Default)]
struct Manual {
    jobs: RefCell<Vec<Job>>,
}

impl Background for Manual {
    fn spawn(&self, job: Job) {
        self.jobs.borrow_mut().push(job);
    }
}

impl Manual {
    fn run_all(&self, app: &Fettle) {
        let jobs: Vec<Job> = self.jobs.borrow_mut().drain(..).collect();
        for job in jobs {
            job();
        }
        app.pump();
        // Let the receipt's feed and print-in animations finish (mock time).
        i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_secs(2));
    }
}

/// Reports every source, then the given report.
struct FakeScanner(Report);

impl Scanner for FakeScanner {
    fn scan(&self, on_source: &dyn Fn(&str)) -> Report {
        for (_, sources) in fettle_windows::sections::SECTION_SOURCES {
            for s in *sources {
                on_source(s);
            }
        }
        self.0.clone()
    }
}

fn dump_report() -> Report {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../crates/fettle-receipt/tests/parity/cases");
    let file = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).find(|p| p.file_name().unwrap().to_string_lossy().starts_with("dump-dev-workstation-user")).unwrap();
    let case: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    serde_json::from_value(case["report"].clone()).unwrap()
}

/// A test's scratch folder under target/ (never Windows' Temp). It goes when the last handle to it
/// does (the test's own, and any harness holding it), which is also when the test fails or panics.
#[derive(Clone)]
struct Scratch(Arc<ScratchDir>);

struct ScratchDir(PathBuf);

impl Drop for ScratchDir {
    fn drop(&mut self) {
        remove_scratch(&self.0);
    }
}

/// Removes a test's folder, or the file a test put in its place (a data folder that can't be
/// written). The shared fettle-ui folder stays: removing it while another test creates its own
/// inside would fail that test.
fn remove_scratch(path: &std::path::Path) {
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.is_dir() => drop(std::fs::remove_dir_all(path)),
        Ok(_) => drop(std::fs::remove_file(path)),
        Err(_) => {}
    }
}

impl std::ops::Deref for Scratch {
    type Target = std::path::Path;
    fn deref(&self) -> &std::path::Path {
        &self.0.0
    }
}

impl Scratch {
    /// A folder inside this one, with a guard of its own.
    fn child(&self, name: &str) -> Scratch {
        Scratch(Arc::new(ScratchDir(self.join(name))))
    }
}

impl AsRef<std::path::Path> for Scratch {
    fn as_ref(&self) -> &std::path::Path {
        self
    }
}

/// A fresh, empty, not yet created folder for one test (`fettle-ui/<n>`, emptied first in case a
/// killed run left it).
fn temp_dir() -> Scratch {
    static N: AtomicUsize = AtomicUsize::new(0);
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("fettle-ui").join(N.fetch_add(1, Ordering::Relaxed).to_string());
    remove_scratch(&dir);
    Scratch(Arc::new(ScratchDir(dir)))
}

#[test]
fn a_tests_scratch_folder_goes_even_when_the_test_panics() {
    let dir = temp_dir();
    let path = dir.to_path_buf();
    let result = std::panic::catch_unwind(move || {
        let h = harness_in(Locale::En, dir);
        press(&h.app, "Check this PC");
        h.background.run_all(&h.app);
        panic!("a failing test");
    });
    assert!(result.is_err());
    assert!(!path.exists(), "{path:?} was left behind");
}

struct Harness {
    app: Fettle,
    background: Rc<Manual>,
    // Last, so the app (and its store) goes before the folder does.
    _dir: Scratch,
}

fn harness_in(lang: Locale, dir: Scratch) -> Harness {
    harness_with(lang, dir, |_| {})
}

/// A harness whose dependencies the test can still change (fake dialogs, clipboard…).
fn harness_with(lang: Locale, dir: Scratch, change: impl FnOnce(&mut Deps)) -> Harness {
    if !READY.get() {
        i_slint_backend_testing::init_no_event_loop();
        READY.set(true);
    }
    let background = Rc::new(Manual::default());
    let deps = Deps {
        system_lang: lang,
        scanner: Arc::new(FakeScanner(dump_report())),
        store: Rc::new(FileStore::new(dir.to_path_buf())),
        background: background.clone(),
        wake: Arc::new(|| {}),
        zone: Arc::new(|_| 120),
        now_ms: Arc::new(|| fettle_verdicts::fmt::parse_rfc3339("2026-10-09T12:00:00Z").unwrap()),
        private: Arc::new(|| PrivateCard { pc_name: Some("DESKTOP-FETTLE".into()), items: vec![(PrivateKind::Board, "SN-BOARD-123".into())] }),
        dialogs: Rc::new(FakeDialogs::default()),
        clipboard: Rc::new(FakeClipboard::default()),
        printer: Rc::new(FakePrinter::default()),
        http: Arc::new(FakeServer::default()),
        share_origin: "https://fettle.page".into(),
        open_url: Rc::new(|_| true),
        deep_scan: Arc::new(|_| Err(fettle_windows::state::DeepError::Failed)),
        system_dark: Rc::new(|| None),
        // A4, whatever this PC's region says (a US machine measures in inches and would get Letter).
        paper: Rc::new(|| PageSize::A4),
    };
    let mut deps = deps;
    change(&mut deps);
    let app = Fettle::new(deps).expect("the window builds");
    // The window's opening size (the testing backend otherwise lays out at the minimum).
    app.window().window().set_size(slint::LogicalSize::new(1240.0, 720.0));
    Harness { app, background, _dir: dir }
}

fn harness(lang: Locale) -> Harness {
    harness_in(lang, temp_dir())
}

fn has(app: &Fettle, label: &str) -> bool {
    ElementHandle::find_by_accessible_label(app.window(), label).next().is_some()
}

fn press(app: &Fettle, label: &str) {
    let button = ElementHandle::find_by_accessible_label(app.window(), label).next().unwrap_or_else(|| panic!("no element labelled {label:?}"));
    button.invoke_accessible_default_action();
}

#[test]
fn first_screen_offers_the_check_in_english() {
    let h = harness(Locale::En);
    assert!(has(&h.app, "Check this PC"));
    assert!(has(&h.app, "A blank receipt: what Fettle will check"));
}

#[test]
fn first_screen_offers_the_check_in_italian() {
    let h = harness(Locale::It);
    assert!(has(&h.app, "Controlla questo PC"));
    assert!(!has(&h.app, "Check this PC"));
}

#[test]
fn checking_this_pc_shows_progress_then_the_receipt() {
    let h = harness(Locale::En);
    press(&h.app, "Check this PC");
    // The scan waits in the queue: the checking list is up, nothing ticked yet.
    assert!(has(&h.app, "0 of 10 sections done"));
    assert!(!has(&h.app, "Check this PC"));
    h.background.run_all(&h.app);
    assert!(has(&h.app, "Fine so far, but Fettle couldn't read the disks' health."), "the receipt's summary");
    assert!(has(&h.app, "Run a Deep check to read the disks' health."), "the answer in the panel");
    assert!(has(&h.app, "Share a link"));
}

#[test]
fn the_checking_list_and_the_blank_receipt_fit_the_window() {
    // The smallest window and the opening one: all nine sections of the blank receipt are above the
    // status bar (30 px) with nothing to scroll to, each hint on one line, and so is the whole list.
    for (lang, button, blank, hints, usually) in [
        (Locale::En, "Check this PC", "A blank receipt: what Fettle will check", ["Each drive's health, wear and space", "Blue screens and sudden shutdowns", "Cable or Wi-Fi, and how fast"], "Usually takes about a second"),
        (Locale::It, "Controlla questo PC", "Uno scontrino vuoto: cosa controllerà Fettle", ["Stato, usura e spazio di ogni unità", "Schermate blu, spegnimenti improvvisi", "Cavo o Wi-Fi, e a che velocità"], "Di solito ci vuole circa un secondo"),
    ] {
        for (width, height) in [(960.0, 600.0), (1240.0, 720.0)] {
            let h = harness(lang);
            h.app.window().window().set_size(slint::LogicalSize::new(width, height));
            let bottom = |label: &str| {
                let e = ElementHandle::find_by_accessible_label(h.app.window(), label).next().unwrap_or_else(|| panic!("no {label:?} at {width}x{height}"));
                (e.absolute_position().y + e.size().height, e.size().height)
            };
            for checking in [false, true] {
                if checking {
                    press(&h.app, button);
                    assert!(bottom(usually).0 <= height - 30.0, "the list runs to {:?} at {width}x{height}", bottom(usually));
                }
                assert!(bottom(blank).0 <= height - 30.0, "the paper runs to {:?} at {width}x{height}", bottom(blank));
                for hint in hints {
                    assert!(bottom(hint).1 < 24.0, "{hint:?} wraps: {:?}", bottom(hint));
                }
            }
        }
    }
}

#[test]
fn the_last_check_comes_back_faded_at_the_next_launch() {
    let dir = temp_dir();
    let first = harness_in(Locale::En, dir.clone());
    press(&first.app, "Check this PC");
    first.background.run_all(&first.app);
    assert_eq!(FileStore::new(dir.to_path_buf()).load_checks().len(), 1, "remembered on this PC");
    drop(first);
    let again = harness_in(Locale::En, dir);
    assert!(has(&again.app, "Last time: fine so far, but Fettle couldn't read the disks' health."));
    assert!(has(&again.app, "Check again"));
    // Its label sits on the mat beside the paper, never over the receipt's lines.
    let label = ElementHandle::find_by_accessible_label(again.app.window(), "Last check · 3 days ago").next().expect("the label on the mat");
    let mat_w = 1240.0 - 373.0;
    let paper_right = (mat_w - 372.0) / 2.0 + 372.0;
    assert!(label.absolute_position().x >= paper_right, "{:?}", label.absolute_position());
    assert!(label.absolute_position().x + label.size().width <= mat_w, "{:?} {:?}", label.absolute_position(), label.size());
}


#[test]
fn the_label_stays_on_the_mat_while_the_receipt_scrolls() {
    let dir = temp_dir();
    let first = harness_in(Locale::En, dir.clone());
    press(&first.app, "Check this PC");
    first.background.run_all(&first.app);
    drop(first);
    let again = harness_in(Locale::En, dir);
    let label = || ElementHandle::find_by_accessible_label(again.app.window(), "Last check · 3 days ago").next().expect("the label on the mat");
    let before = label().absolute_position();
    // Below the printer (its top at 12 px, 24 px tall), never under it.
    assert!(before.y >= 12.0 + 24.0, "{before:?}");
    again.app.window().set_mat_scroll(-300.0);
    again.app.pump();
    assert_eq!(label().absolute_position(), before, "it stays where it was put");
}

#[test]
fn the_label_fits_beside_the_receipt_in_the_smallest_window() {
    let dir = temp_dir();
    let first = harness_in(Locale::It, dir.clone());
    press(&first.app, "Controlla questo PC");
    first.background.run_all(&first.app);
    drop(first);
    let again = harness_in(Locale::It, dir);
    again.app.window().window().set_size(slint::LogicalSize::new(960.0, 600.0));
    again.app.pump();
    let label = ElementHandle::find_by_accessible_label(again.app.window(), "Ultimo controllo · 3 giorni fa").next().expect("the label on the mat");
    let mat_w = 960.0 - 373.0;
    let paper_right = (mat_w - 372.0) / 2.0 + 372.0;
    let (at, size) = (label.absolute_position(), label.size());
    assert!(at.x >= paper_right && at.x + size.width <= mat_w, "{at:?} {size:?}");
    // Wrapped, its lines still fit inside it.
    assert!(size.height >= 40.0, "{size:?}");
}

fn checked(app: &Fettle, label: &str) -> Option<bool> {
    ElementHandle::find_by_accessible_label(app.window(), label).next().and_then(|e| e.accessible_checked())
}

#[test]
fn choosing_italian_relabels_the_app() {
    let h = harness(Locale::En);
    press(&h.app, "Settings");
    press(&h.app, "Italiano");
    assert!(has(&h.app, "Impostazioni"));
    press(&h.app, "Indietro");
    assert!(has(&h.app, "Controlla questo PC"));
}

#[test]
fn choosing_a_theme_changes_the_colours() {
    let h = harness(Locale::En);
    press(&h.app, "Settings");
    press(&h.app, "Dark");
    assert!(h.app.window().global::<fettle_windows::Theme>().get_dark());
    press(&h.app, "Light");
    assert!(!h.app.window().global::<fettle_windows::Theme>().get_dark());
    assert_eq!(checked(&h.app, "Light"), Some(true));
}

#[test]
fn turning_remember_off_deletes_the_stored_check() {
    let dir = temp_dir();
    let h = harness_in(Locale::En, dir.clone());
    press(&h.app, "Check this PC");
    h.background.run_all(&h.app);
    assert_eq!(FileStore::new(dir.to_path_buf()).load_checks().len(), 1);
    press(&h.app, "Settings");
    assert_eq!(checked(&h.app, "Remember my checks"), Some(true));
    press(&h.app, "Remember my checks");
    assert_eq!(checked(&h.app, "Remember my checks"), Some(false));
    assert!(!dir.join("checks.json").exists());
}

#[test]
fn the_privacy_switch_shows_the_details_only_while_on() {
    let h = harness(Locale::En);
    press(&h.app, "Check this PC");
    h.background.run_all(&h.app);
    assert!(!h.app.window().get_private_shown());
    press(&h.app, "Settings");
    press(&h.app, "Show this PC's name and serial numbers on this screen");
    h.background.run_all(&h.app);
    press(&h.app, "Back");
    // The card sits below the fold of the side panel's scroll area, where the testing API (unlike
    // a screen reader) doesn't look; its rows are read from the window instead.
    assert!(h.app.window().get_private_shown());
    assert_eq!(private_rows(&h.app), vec![("PC name".to_string(), "DESKTOP-FETTLE".to_string()), ("Motherboard serial".into(), "SN-BOARD-123".into())]);
    press(&h.app, "Settings");
    press(&h.app, "Show this PC's name and serial numbers on this screen");
    press(&h.app, "Back");
    assert!(!h.app.window().get_private_shown());
    assert!(private_rows(&h.app).is_empty());
}

#[test]
fn details_that_cant_be_read_still_show_the_card() {
    let h = harness_with(Locale::En, temp_dir(), |deps| deps.private = Arc::new(|| panic!("WMI broke")));
    press(&h.app, "Check this PC");
    h.background.run_all(&h.app);
    press(&h.app, "Settings");
    press(&h.app, "Show this PC's name and serial numbers on this screen");
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| h.background.run_all(&h.app)));
    h.app.pump();
    press(&h.app, "Back");
    // The card says Windows reports nothing, rather than never appearing.
    assert!(h.app.window().get_private_shown());
    assert!(private_rows(&h.app).is_empty());
}

fn private_rows(app: &Fettle) -> Vec<(String, String)> {
    use slint::Model;
    app.window().get_private_rows().iter().map(|r| (r.label.to_string(), r.value.to_string())).collect()
}

#[test]
fn settings_credit_slint_with_its_own_badge() {
    let h = harness(Locale::En);
    // Tall enough that the About part is in view (the testing API only finds what's on screen).
    h.app.window().window().set_size(slint::LogicalSize::new(1240.0, 2000.0));
    press(&h.app, "Settings");
    assert!(has(&h.app, "#MadeWithSlint"), "Slint's AboutSlint badge");
    assert!(has(&h.app, "Fonts: Bricolage Grotesque and IBM Plex Mono (OFL)"));
}

#[test]
fn settings_survive_a_restart() {
    let dir = temp_dir();
    let first = harness_in(Locale::En, dir.clone());
    press(&first.app, "Settings");
    press(&first.app, "Italiano");
    press(&first.app, "OLED");
    drop(first);
    let again = harness_in(Locale::En, dir);
    assert!(has(&again.app, "Controlla questo PC"));
    assert!(again.app.window().global::<fettle_windows::Theme>().get_oled());
}

#[derive(Default)]
struct FakeDialogs {
    answer: RefCell<Option<PathBuf>>,
    asked: RefCell<Vec<String>>,
    /// The file the open dialog picks (None: cancelled), and the file types it was asked for.
    pick: RefCell<Option<PathBuf>>,
    opened: RefCell<Vec<Vec<String>>>,
}

impl Dialogs for FakeDialogs {
    fn save(&self, _owner: &slint::Window, suggested: &str, _filters: &[(String, Vec<String>)]) -> Option<PathBuf> {
        self.asked.borrow_mut().push(suggested.to_string());
        self.answer.borrow().clone()
    }
    fn open(&self, _owner: &slint::Window, filters: &[(String, Vec<String>)]) -> Option<PathBuf> {
        self.opened.borrow_mut().push(filters.iter().flat_map(|(_, e)| e.clone()).collect());
        self.pick.borrow().clone()
    }
}

#[derive(Default)]
struct FakeClipboard(RefCell<Option<String>>);

impl Clipboard for FakeClipboard {
    fn set_text(&self, text: &str) -> bool {
        *self.0.borrow_mut() = Some(text.to_string());
        true
    }
}

struct Exports {
    h: Harness,
    dialogs: Rc<FakeDialogs>,
    clipboard: Rc<FakeClipboard>,
    dir: Scratch,
}

/// A checked PC with fake dialogs and clipboard.
fn exports() -> Exports {
    let dir = temp_dir();
    std::fs::create_dir_all(&dir).unwrap();
    let dialogs = Rc::new(FakeDialogs::default());
    let clipboard = Rc::new(FakeClipboard::default());
    let (d, c) = (dialogs.clone(), clipboard.clone());
    let h = harness_with(Locale::En, dir.child("store"), move |deps| {
        deps.dialogs = d;
        deps.clipboard = c;
    });
    press(&h.app, "Check this PC");
    h.background.run_all(&h.app);
    Exports { h, dialogs, clipboard, dir }
}

fn dock_status(app: &Fettle) -> String {
    app.window().get_dock_status().to_string()
}

#[test]
fn save_writes_the_receipt_as_a_pdf() {
    let e = exports();
    let path = e.dir.join("receipt.pdf");
    *e.dialogs.answer.borrow_mut() = Some(path.clone());
    press(&e.h.app, "Save");
    assert!(e.dialogs.asked.borrow()[0].starts_with("fettle-2026-10-0"), "{:?}", e.dialogs.asked.borrow());
    assert!(std::fs::read(&path).unwrap().starts_with(b"%PDF"));
    assert_eq!(dock_status(&e.h.app), "Saved.");
}

#[test]
fn save_writes_the_report_as_json_when_json_is_chosen() {
    let e = exports();
    let path = e.dir.join("report.json");
    *e.dialogs.answer.borrow_mut() = Some(path.clone());
    press(&e.h.app, "Save");
    let saved: Report = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(saved.engine_version.as_deref(), Some(fettle_verdicts::ENGINE_VERSION));
    assert_eq!(saved.facts, dump_report().facts, "the same redacted report");
}

#[test]
fn a_cancelled_save_says_nothing() {
    let e = exports();
    press(&e.h.app, "Save");
    assert_eq!(dock_status(&e.h.app), "");
}

#[test]
fn a_failed_save_says_so() {
    let e = exports();
    *e.dialogs.answer.borrow_mut() = Some(e.dir.join("no-such-folder").join("x.pdf"));
    press(&e.h.app, "Save");
    assert_eq!(dock_status(&e.h.app), "Something went wrong. Try again.");
}

#[test]
fn copy_puts_the_markdown_on_the_clipboard() {
    let e = exports();
    press(&e.h.app, "Copy");
    let text = e.clipboard.0.borrow().clone().expect("copied");
    assert!(text.starts_with("**Fettle** · "), "{text}");
    assert!(text.contains("**Fine so far, but Fettle couldn't read the disks' health.**"));
    assert_eq!(dock_status(&e.h.app), "Copied. Paste it where you're asking for help.");
}

/// Keeps each receipt's summary and the letterhead it was printed with.
#[derive(Default)]
struct FakePrinter(RefCell<Vec<String>>, RefCell<Vec<Letterhead>>);

impl Printer for FakePrinter {
    fn print(&self, _owner: &slint::Window, model: &fettle_receipt::ReceiptModel, head: &Letterhead) -> Result<bool, String> {
        self.0.borrow_mut().push(model.summary.clone());
        self.1.borrow_mut().push(head.clone());
        Ok(true)
    }
}

/// A PC where Windows can't print (the Print Spooler is off, or no printer is installed).
struct NoPrinting;

impl Printer for NoPrinting {
    fn available(&self) -> bool {
        false
    }
    fn print(&self, _owner: &slint::Window, _model: &fettle_receipt::ReceiptModel, _head: &Letterhead) -> Result<bool, String> {
        panic!("never asked to print");
    }
}

fn no_printing() -> Exports {
    let dir = temp_dir();
    std::fs::create_dir_all(&dir).unwrap();
    let dialogs = Rc::new(FakeDialogs::default());
    let d = dialogs.clone();
    let h = harness_with(Locale::En, dir.child("store"), move |deps| {
        deps.dialogs = d;
        deps.printer = Rc::new(NoPrinting);
    });
    press(&h.app, "Check this PC");
    h.background.run_all(&h.app);
    Exports { h, dialogs, clipboard: Rc::new(FakeClipboard::default()), dir }
}

#[test]
fn when_windows_cant_print_print_saves_a_pdf_instead() {
    let e = no_printing();
    let path = e.dir.join("receipt.pdf");
    *e.dialogs.answer.borrow_mut() = Some(path.clone());
    press(&e.h.app, "Print");
    assert!(has(&e.h.app, "Windows can't print on this PC right now, so this saves a PDF instead."));
    press(&e.h.app, "Save as PDF");
    assert_eq!(e.dialogs.asked.borrow().len(), 1, "Save opened");
    assert!(std::fs::read(&path).unwrap().starts_with(b"%PDF"));
    assert_eq!(dock_status(&e.h.app), "Windows can't print on this PC right now, so Fettle saved the receipt as a PDF instead.");
}

#[test]
fn when_windows_cant_print_and_save_is_cancelled_it_still_says_why() {
    let e = no_printing();
    press(&e.h.app, "Print");
    press(&e.h.app, "Save as PDF");
    assert_eq!(dock_status(&e.h.app), "Windows can't print on this PC right now. Save makes the same receipt as a PDF.");
}

#[test]
fn print_sends_the_receipt_to_the_printer() {
    let printer = Rc::new(FakePrinter::default());
    let p = printer.clone();
    let h = harness_with(Locale::It, temp_dir(), move |deps| deps.printer = p);
    press(&h.app, "Controlla questo PC");
    h.background.run_all(&h.app);
    press(&h.app, "Stampa");
    assert!(printer.0.borrow().is_empty(), "the preview comes first");
    assert!(has(&h.app, "Anteprima di stampa"));
    press(&h.app, "Stampa…");
    assert_eq!(*printer.0.borrow(), vec!["Tutto a posto finora, ma Fettle non è riuscito a leggere lo stato dei dischi.".to_string()], "the receipt, in the app's language");
}

#[test]
fn print_puts_the_technicians_details_on_the_page() {
    let dir = temp_dir();
    let store = FileStore::new(dir.to_path_buf());
    let technician = fettle_windows::state::Technician { business: "Example Repairs".into(), name: "Alex Sample".into(), contact: "help@example.com".into() };
    store.save_settings(&fettle_windows::state::Settings { technician: technician.clone(), ..Default::default() });
    let printer = Rc::new(FakePrinter::default());
    let p = printer.clone();
    let h = harness_with(Locale::It, dir, move |deps| deps.printer = p);
    press(&h.app, "Controlla questo PC");
    h.background.run_all(&h.app);
    press(&h.app, "Stampa");
    press(&h.app, "Stampa…");
    let heads = printer.1.borrow();
    let head = heads.first().expect("printed");
    assert_eq!((head.business.as_str(), head.name.as_str(), head.contact.as_str()), ("Example Repairs", "Alex Sample", "help@example.com"));
    assert_eq!((head.client_label.as_str(), head.notes_label.as_str()), ("Cliente", "Note"));
    assert_eq!(head.logo_png, None, "no logo chosen");
}

fn preview_pages(app: &Fettle) -> Vec<slint::Image> {
    use slint::Model;
    app.window().get_preview_pages().iter().collect()
}

#[test]
fn the_preview_uses_the_paper_windows_is_set_up_for() {
    let h = harness_with(Locale::En, temp_dir(), |deps| deps.paper = Rc::new(|| PageSize::Letter));
    press(&h.app, "Check this PC");
    h.background.run_all(&h.app);
    press(&h.app, "Print");
    let n = printed_pages(PageSize::Letter);
    assert_eq!(preview_pages(&h.app).len(), n);
    let label = h.app.window().get_preview_label().to_string();
    assert!(label.starts_with(&format!("{n} pages · ")) && label.contains("Letter"), "{label}");
}

/// How many pages the dump's receipt prints on, as the printer lays them out.
fn printed_pages(paper: PageSize) -> usize {
    let model = fettle_receipt::receipt_for(&dump_report(), Locale::En, fettle_receipt::Zone::Offset(120)).unwrap().1;
    fettle_windows::print::layout::pages(&model, paper, &Letterhead::default()).len()
}

#[test]
fn the_preview_shows_the_pages_as_they_will_print() {
    let h = harness(Locale::En);
    press(&h.app, "Check this PC");
    h.background.run_all(&h.app);
    press(&h.app, "Print");
    let pages = preview_pages(&h.app);
    let n = printed_pages(PageSize::A4);
    assert!(n >= 2, "the dump's receipt runs over a page");
    assert_eq!(pages.len(), n);
    let size = pages[0].size();
    // Portrait paper (A4 or Letter), drawn with ink on it.
    assert!(size.width > 300 && size.height as f32 / size.width as f32 > 1.25, "{size:?}");
    let label = h.app.window().get_preview_label().to_string();
    assert!(label.starts_with(&format!("{n} pages · ")), "{label}");
    key(&h.app, slint::platform::Key::Escape);
    assert!(has(&h.app, "Share a link"), "Esc goes back to the receipt");
    assert!(preview_pages(&h.app).is_empty(), "the pages aren't kept");
}

/// A share server that answers like the Worker and keeps what it was sent.
#[derive(Default)]
struct FakeServer(std::sync::Mutex<Vec<(String, String, Option<serde_json::Value>)>>);

impl Http for FakeServer {
    fn send(&self, method: &str, url: &str, _headers: &[(&str, String)], body: Option<Vec<u8>>) -> Result<Response, ()> {
        // The update check's own file isn't part of sharing: not logged, not found.
        if url.ends_with("/app/latest.json") {
            return Ok(Response { status: 404, headers: Default::default(), body: vec![] });
        }
        self.0.lock().unwrap().push((method.into(), url.into(), body.map(|b| serde_json::from_slice(&b).unwrap())));
        let created = serde_json::json!({ "id": "m0123456789abcdefg", "url": "https://fettle.page/r/m0123456789abcdefg", "deleteUrl": "https://fettle.page/r/m0123456789abcdefg/delete#tok", "deleteToken": "tok", "expiresAt": "2026-11-08T12:00:00.000Z", "locked": false });
        Ok(match method {
            "POST" => Response { status: 201, headers: Default::default(), body: created.to_string().into_bytes() },
            _ => Response { status: 204, headers: Default::default(), body: vec![] },
        })
    }
}

fn share_harness() -> (Harness, Arc<FakeServer>) {
    let server = Arc::new(FakeServer::default());
    let s = server.clone();
    let h = harness_with(Locale::En, temp_dir(), move |deps| deps.http = s);
    press(&h.app, "Check this PC");
    h.background.run_all(&h.app);
    (h, server)
}

fn value_of(app: &Fettle, label: &str) -> String {
    ElementHandle::find_by_accessible_label(app.window(), label).next().and_then(|e| e.accessible_value()).map(|v| v.to_string()).unwrap_or_default()
}

#[test]
fn sharing_makes_a_link_and_remembers_it() {
    let (h, server) = share_harness();
    press(&h.app, "Share a link");
    assert!(has(&h.app, "Share this receipt"));
    press(&h.app, "Create the link");
    h.background.run_all(&h.app);
    assert!(has(&h.app, "Your link is ready."));
    assert_eq!(value_of(&h.app, "Link"), "https://fettle.page/r/m0123456789abcdefg");
    let sent = server.0.lock().unwrap()[0].2.clone().unwrap();
    assert_eq!(sent["expires"], "30d", "a month by default");
    assert_eq!(sent["report"]["engine_version"], fettle_verdicts::ENGINE_VERSION);
    assert!(sent.get("password").is_none());
    press(&h.app, "Back");
    assert!(has(&h.app, "Shared links · 1"));
}

#[test]
fn a_locked_link_sends_the_password_once_and_shows_it_nowhere() {
    let (h, server) = share_harness();
    press(&h.app, "Share a link");
    press(&h.app, "Lock it with a password");
    let field = ElementHandle::find_by_accessible_label(h.app.window(), "Password (at least 8 characters)").next().expect("the password field");
    field.set_accessible_value("hunter22");
    press(&h.app, "Create the link");
    h.background.run_all(&h.app);
    let sent = server.0.lock().unwrap()[0].2.clone().unwrap();
    assert_eq!(sent["password"], "hunter22");
    assert!(!h.app.window().get_share_json().contains("hunter22"), "not in the JSON shown");
}

#[test]
fn a_too_short_password_is_refused_before_sending() {
    let (h, server) = share_harness();
    press(&h.app, "Share a link");
    press(&h.app, "Lock it with a password");
    ElementHandle::find_by_accessible_label(h.app.window(), "Password (at least 8 characters)").next().unwrap().set_accessible_value("short");
    press(&h.app, "Create the link");
    h.background.run_all(&h.app);
    assert!(has(&h.app, "The password needs at least 8 characters."));
    assert!(server.0.lock().unwrap().is_empty());
}

#[test]
fn a_shared_link_can_be_deleted_from_this_pc() {
    let (h, server) = share_harness();
    press(&h.app, "Share a link");
    press(&h.app, "Create the link");
    h.background.run_all(&h.app);
    press(&h.app, "Back");
    press(&h.app, "Shared links · 1");
    assert!(has(&h.app, "My shared links"));
    // Each Delete names its link for a screen reader: they'd all just be "Delete" otherwise.
    press(&h.app, "Delete https://fettle.page/r/m0123456789abcdefg");
    h.background.run_all(&h.app);
    assert!(has(&h.app, "Deleted. The link no longer works."));
    assert!(has(&h.app, "No shared links on this PC."));
    let (method, url, _) = server.0.lock().unwrap()[1].clone();
    assert_eq!((method.as_str(), url.as_str()), ("DELETE", "https://fettle.page/api/reports/m0123456789abcdefg"));
}

/// A transport that blows up: the panel must still come back with a message.
struct PanickingServer;

impl Http for PanickingServer {
    fn send(&self, _: &str, _: &str, _: &[(&str, String)], _: Option<Vec<u8>>) -> Result<Response, ()> {
        panic!("transport exploded")
    }
}

#[test]
fn a_crashing_upload_still_ends_with_a_message() {
    let h = harness_with(Locale::En, temp_dir(), |deps| deps.http = Arc::new(PanickingServer));
    press(&h.app, "Check this PC");
    h.background.run_all(&h.app);
    press(&h.app, "Share a link");
    press(&h.app, "Create the link");
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| h.background.run_all(&h.app)));
    h.app.pump();
    assert!(has(&h.app, "The link couldn't be created. Try again."));
    assert!(has(&h.app, "Create the link"), "and it can be tried again");
}

#[test]
fn a_declined_deep_check_keeps_the_quick_receipt_and_says_so() {
    let asked = Arc::new(AtomicUsize::new(0));
    let a = asked.clone();
    let h = harness_with(Locale::En, temp_dir(), move |deps| {
        deps.deep_scan = Arc::new(move |_owner| {
            a.fetch_add(1, Ordering::Relaxed);
            Err(fettle_windows::state::DeepError::Cancelled)
        })
    });
    press(&h.app, "Check this PC");
    h.background.run_all(&h.app);
    press(&h.app, "Run a Deep check");
    // Windows' prompt waits off the window's thread; meanwhile the button says so and can't ask
    // twice, and Check again (which would do nothing until it's over) is off too.
    assert_eq!(asked.load(Ordering::Relaxed), 0);
    let button = ElementHandle::find_by_accessible_label(h.app.window(), "Waiting for the Deep check…").next().expect("the button says it's waiting");
    assert_eq!(button.accessible_enabled(), Some(false));
    let again = ElementHandle::find_by_accessible_label(h.app.window(), "Check again").next().unwrap();
    assert_eq!(again.accessible_enabled(), Some(false));
    h.background.run_all(&h.app);
    assert_eq!(asked.load(Ordering::Relaxed), 1);
    let button = ElementHandle::find_by_accessible_label(h.app.window(), "Run a Deep check").next().unwrap();
    assert_eq!(button.accessible_enabled(), Some(true));
    assert_eq!(again.accessible_enabled(), Some(true));
    assert!(has(&h.app, "The Deep check was cancelled. This is still the Quick check."));
    assert!(has(&h.app, "Fine so far, but Fettle couldn't read the disks' health."), "the quick receipt stays");
}

/// Works the first time, then breaks.
struct OnceScanner(Report, AtomicUsize);

impl Scanner for OnceScanner {
    fn scan(&self, _on_source: &dyn Fn(&str)) -> Report {
        if self.1.fetch_add(1, Ordering::Relaxed) > 0 {
            panic!("the scan broke");
        }
        self.0.clone()
    }
}

#[test]
fn a_failed_re_check_keeps_the_receipt_and_says_so_above_it() {
    let h = harness_with(Locale::En, temp_dir(), |deps| deps.scanner = Arc::new(OnceScanner(dump_report(), AtomicUsize::new(0))));
    press(&h.app, "Check this PC");
    h.background.run_all(&h.app);
    press(&h.app, "Check again");
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| h.background.run_all(&h.app)));
    h.app.pump();
    assert!(has(&h.app, "The check couldn't finish. Try again."));
    assert!(has(&h.app, "Fine so far, but Fettle couldn't read the disks' health."), "the receipt stays");
    assert!(has(&h.app, "Share a link"), "and can still be shared");
}

// Keys, dispatched to the app's own (test) window: nothing reaches Windows or other apps.
fn key(app: &Fettle, k: impl Into<slint::SharedString> + Clone) {
    use slint::platform::WindowEvent;
    let w = app.window().window();
    w.dispatch_event(WindowEvent::KeyPressed { text: k.clone().into() });
    w.dispatch_event(WindowEvent::KeyReleased { text: k.into() });
}

/// A mouse click in the middle of an element, dispatched to the app's own (test) window.
fn click(app: &Fettle, e: &ElementHandle) {
    use slint::platform::{PointerEventButton, WindowEvent};
    let (pos, size) = (e.absolute_position(), e.size());
    let position = slint::LogicalPosition::new(pos.x + size.width / 2.0, pos.y + size.height / 2.0);
    let w = app.window().window();
    w.dispatch_event(WindowEvent::PointerPressed { position, button: PointerEventButton::Left });
    w.dispatch_event(WindowEvent::PointerReleased { position, button: PointerEventButton::Left });
}

fn ctrl(app: &Fettle, letter: &str) {
    use slint::platform::{Key, WindowEvent};
    let w = app.window().window();
    w.dispatch_event(WindowEvent::KeyPressed { text: Key::Control.into() });
    key(app, letter.to_string());
    w.dispatch_event(WindowEvent::KeyReleased { text: Key::Control.into() });
}

#[test]
fn enter_starts_the_check() {
    let h = harness(Locale::En);
    key(&h.app, slint::platform::Key::Return);
    assert!(has(&h.app, "0 of 10 sections done"));
}

#[test]
fn shortcuts_work_after_a_check() {
    let printer = Rc::new(FakePrinter::default());
    let dialogs = Rc::new(FakeDialogs::default());
    let (p, d) = (printer.clone(), dialogs.clone());
    let h = harness_with(Locale::En, temp_dir(), move |deps| {
        deps.printer = p;
        deps.dialogs = d;
    });
    press(&h.app, "Check this PC");
    h.background.run_all(&h.app);
    ctrl(&h.app, "p");
    assert!(has(&h.app, "Print preview"), "Ctrl+P opens the preview");
    ctrl(&h.app, "p");
    assert_eq!(printer.0.borrow().len(), 1, "Ctrl+P again prints");
    ctrl(&h.app, "s");
    assert_eq!(dialogs.asked.borrow().len(), 1, "Ctrl+S saves");
    ctrl(&h.app, "r");
    assert!(has(&h.app, "0 of 10 sections done"), "Ctrl+R checks again");
}

#[test]
fn print_and_save_shortcuts_wait_while_a_view_is_open() {
    let printer = Rc::new(FakePrinter::default());
    let dialogs = Rc::new(FakeDialogs::default());
    let (p, d) = (printer.clone(), dialogs.clone());
    let h = harness_with(Locale::En, temp_dir(), move |deps| {
        deps.printer = p;
        deps.dialogs = d;
    });
    press(&h.app, "Check this PC");
    h.background.run_all(&h.app);
    for view in ["Share a link", "Settings"] {
        press(&h.app, view);
        ctrl(&h.app, "p");
        ctrl(&h.app, "s");
        press(&h.app, "Back");
    }
    assert_eq!(printer.0.borrow().len(), 0, "no printing from a view");
    assert_eq!(dialogs.asked.borrow().len(), 0, "no saving from a view");
}

#[test]
fn escape_leaves_a_view_but_not_while_typing() {
    let h = harness(Locale::En);
    press(&h.app, "Check this PC");
    h.background.run_all(&h.app);
    press(&h.app, "Settings");
    key(&h.app, slint::platform::Key::Escape);
    assert!(!has(&h.app, "Back"), "Esc closed Settings");
    press(&h.app, "Share a link");
    press(&h.app, "Lock it with a password");
    let field = ElementHandle::find_by_accessible_label(h.app.window(), "Password (at least 8 characters)").next().unwrap();
    click(&h.app, &field);
    field.set_accessible_value("half typed");
    h.app.window().window().dispatch_event(slint::platform::WindowEvent::KeyPressed { text: slint::platform::Key::Escape.into() });
    assert!(has(&h.app, "Share this receipt"), "Esc in the field belongs to the field");
}

#[test]
fn every_control_has_a_name_for_screen_readers() {
    use i_slint_backend_testing::AccessibleRole as R;
    let (h, _) = share_harness();
    let names_everything = |view: &str| {
        let controls = i_slint_backend_testing::ElementQuery::from_root(h.app.window())
            .match_descendants()
            .match_predicate(|e| matches!(e.accessible_role(), Some(R::Button | R::Switch | R::Checkbox | R::RadioButton | R::Tab | R::TextInput)))
            .find_all();
        assert!(!controls.is_empty(), "no controls in {view}");
        for c in controls {
            assert!(c.accessible_label().is_some_and(|l| !l.trim().is_empty()), "a {:?} without a name in {view}", c.accessible_role());
        }
    };
    // Every view, checked once it's open: the receipt, Settings, Share (before and after a link is
    // made), My shared links and the print preview.
    names_everything("the receipt");
    for (press_first, view) in [("Settings", "Settings"), ("Back", "the receipt again"), ("Share a link", "Share"), ("Create the link", "Share, link made"), ("Back", "the receipt"), ("Shared links · 1", "My shared links"), ("Back", "the receipt"), ("My checks · 1", "My checks"), ("Open the check of 06/10/2026 12:30", "the receipt"), ("Print", "the print preview")] {
        press(&h.app, press_first);
        h.background.run_all(&h.app);
        names_everything(view);
    }
}

fn selected_tab(app: &Fettle) -> String {
    use i_slint_backend_testing::AccessibleRole as R;
    i_slint_backend_testing::ElementQuery::from_root(app.window())
        .match_descendants()
        .match_predicate(|e| e.accessible_role() == Some(R::Tab) && e.accessible_checked() == Some(true))
        .find_first()
        .and_then(|e| e.accessible_label())
        .map(|l| l.to_string())
        .unwrap_or_default()
}

#[test]
fn a_short_label_stays_on_one_line_beside_a_long_value() {
    // "Scheda madre" beside a long board name: the value wraps, the label doesn't ("Scheda / madre").
    let h = harness(Locale::It);
    press(&h.app, "Controlla questo PC");
    h.background.run_all(&h.app);
    let label = ElementHandle::find_by_accessible_label(h.app.window(), "Scheda madre").next().expect("the board's label");
    let cpu = ElementHandle::find_by_accessible_label(h.app.window(), "CPU").next().expect("the CPU's label");
    // Monospaced: one line of "Scheda madre" is 12 characters wide, "CPU" 3.
    let per_char = cpu.size().width / 3.0;
    assert!(label.size().width >= per_char * 11.5, "{:?} vs one character {per_char}", label.size());
}

#[test]
fn arrow_keys_move_between_a_groups_choices() {
    // Theme, language, update interval and link expiry are radio groups: the arrows choose.
    let h = harness(Locale::En);
    press(&h.app, "Settings");
    let light = ElementHandle::find_by_accessible_label(h.app.window(), "Light").next().unwrap();
    click(&h.app, &light);
    key(&h.app, slint::platform::Key::RightArrow);
    assert_eq!(checked(&h.app, "Dark"), Some(true));
    // The focus moves with the choice: Space now confirms Dark, not Light where the click was.
    key(&h.app, " ");
    assert_eq!(checked(&h.app, "Dark"), Some(true), "the focus followed the arrow");
    key(&h.app, slint::platform::Key::End);
    assert_eq!(checked(&h.app, "OLED"), Some(true));
    key(&h.app, slint::platform::Key::RightArrow);
    assert_eq!(checked(&h.app, "OLED"), Some(true), "the last choice stays the last");
    key(&h.app, slint::platform::Key::LeftArrow);
    assert_eq!(checked(&h.app, "Dark"), Some(true));
    key(&h.app, slint::platform::Key::Home);
    assert_eq!(h.app.window().global::<fettle_windows::Theme>().get_choice(), "system");
}

#[test]
fn arrow_keys_move_between_the_numbers_tabs() {
    let h = harness(Locale::En);
    press(&h.app, "Check this PC");
    h.background.run_all(&h.app);
    assert_eq!(selected_tab(&h.app), "Storage");
    let tab = ElementHandle::find_by_accessible_label(h.app.window(), "Storage").find(|e| e.accessible_role() == Some(i_slint_backend_testing::AccessibleRole::Tab)).unwrap();
    click(&h.app, &tab);
    key(&h.app, slint::platform::Key::RightArrow);
    assert_eq!(selected_tab(&h.app), "Memory");
    key(&h.app, slint::platform::Key::LeftArrow);
    key(&h.app, slint::platform::Key::LeftArrow);
    assert_eq!(selected_tab(&h.app), "Graphics", "wraps around");
    // The focus moves with the choice: Space confirms Graphics, not Storage where the click was.
    key(&h.app, " ");
    assert_eq!(selected_tab(&h.app), "Graphics", "the focus followed the arrow");
}

#[test]
fn tabbing_follows_the_reading_order_and_space_toggles_a_switch() {
    let h = harness(Locale::En);
    press(&h.app, "Settings");
    let remember = || ElementHandle::find_by_accessible_label(h.app.window(), "Remember my checks").next().unwrap().accessible_checked();
    assert_eq!(remember(), Some(true));
    // Opening Settings puts the keyboard on Back; then the four themes, the three languages, Remember.
    for _ in 0..8 {
        key(&h.app, slint::platform::Key::Tab);
    }
    key(&h.app, " ");
    assert_eq!(remember(), Some(false), "Remember was reached with Tab and toggled with Space");
}


// ---- Share links, folds, announcements and the keyboard ----

#[test]
fn an_empty_password_never_makes_an_open_link() {
    let (h, server) = share_harness();
    press(&h.app, "Share a link");
    press(&h.app, "Lock it with a password");
    press(&h.app, "Create the link");
    h.background.run_all(&h.app);
    assert!(has(&h.app, "The password needs at least 8 characters."));
    assert!(server.0.lock().unwrap().is_empty(), "nothing was sent");
}

#[test]
fn an_open_fold_stays_open_when_something_else_happens() {
    let h = harness(Locale::En);
    // Tall enough that the Storage fold is on screen: the testing backend finds only what's visible.
    h.app.window().window().set_size(slint::LogicalSize::new(1240.0, 2000.0));
    press(&h.app, "Check this PC");
    h.background.run_all(&h.app);
    let expanded = || ElementHandle::find_by_accessible_label(h.app.window(), "details: Storage").next().and_then(|e| e.accessible_expanded());
    press(&h.app, "details: Storage");
    assert_eq!(expanded(), Some(true));
    press(&h.app, "Copy");
    press(&h.app, "Settings");
    press(&h.app, "Back");
    assert_eq!(expanded(), Some(true), "the receipt wasn't rebuilt");
}

#[test]
fn status_messages_are_announced() {
    use i_slint_backend_testing::AccessibleLiveness as Live;
    let live = |app: &Fettle, label: &str| ElementHandle::find_by_accessible_label(app.window(), label).next().and_then(|e| e.accessible_live_region());
    let h = harness(Locale::En);
    press(&h.app, "Check this PC");
    assert_eq!(live(&h.app, "0 of 10 sections done"), Some(Live::Polite), "progress");
    h.background.run_all(&h.app);
    press(&h.app, "Copy");
    assert_eq!(live(&h.app, "Copied. Paste it where you're asking for help."), Some(Live::Polite), "the dock's message");
}

#[test]
fn the_json_fold_is_reachable_with_the_keyboard() {
    let (h, _) = share_harness();
    press(&h.app, "Share a link");
    let expanded = || ElementHandle::find_by_accessible_label(h.app.window(), "Advanced: show the JSON that will be sent").next().and_then(|e| e.accessible_expanded());
    assert_eq!(expanded(), Some(false));
    // Opening Share puts the keyboard on Back; then the three expiry choices, the lock switch, the fold.
    for _ in 0..5 {
        key(&h.app, slint::platform::Key::Tab);
    }
    key(&h.app, " ");
    assert_eq!(expanded(), Some(true));
}

/// The website's update file (and nothing else), counting who asks.
struct UpdateSite(&'static str, std::sync::Mutex<Vec<String>>);

impl Http for UpdateSite {
    fn send(&self, method: &str, url: &str, headers: &[(&str, String)], body: Option<Vec<u8>>) -> Result<Response, ()> {
        assert!(method == "GET" && headers.is_empty() && body.is_none(), "a plain GET");
        self.1.lock().unwrap().push(url.to_string());
        Ok(if url == "https://fettle.page/app/latest.json" { Response { status: 200, headers: Default::default(), body: self.0.as_bytes().to_vec() } } else { Response { status: 404, headers: Default::default(), body: vec![] } })
    }
}

const NEWER: &str = r#"{"version":"999.0.0","page":{"en":"https://fettle.page/download","it":"https://fettle.page/it/download"}}"#;

struct Updates {
    h: Harness,
    site: Arc<UpdateSite>,
    opened: Rc<RefCell<Vec<String>>>,
}

fn updates_in(lang: Locale, dir: Scratch) -> Updates {
    let site = Arc::new(UpdateSite(NEWER, Default::default()));
    let opened = Rc::new(RefCell::new(Vec::new()));
    let (s, o) = (site.clone(), opened.clone());
    let h = harness_with(lang, dir, move |deps| {
        deps.http = s;
        deps.open_url = Rc::new(move |url| {
            o.borrow_mut().push(url.to_string());
            true
        });
    });
    Updates { h, site, opened }
}

#[test]
fn a_newer_version_shows_in_the_status_bar_with_a_way_to_get_it() {
    let u = updates_in(Locale::En, temp_dir());
    assert!(!has(&u.h.app, "Fettle 999.0.0 is out."), "not before the website answers");
    u.h.background.run_all(&u.h.app);
    assert_eq!(*u.site.1.lock().unwrap(), vec!["https://fettle.page/app/latest.json".to_string()]);
    assert!(has(&u.h.app, "Fettle 999.0.0 is out."));
    press(&u.h.app, "Download Fettle 999.0.0");
    assert_eq!(*u.opened.borrow(), vec!["https://fettle.page/download".to_string()]);
}

#[test]
fn in_italian_the_download_page_is_the_italian_one() {
    let u = updates_in(Locale::It, temp_dir());
    u.h.background.run_all(&u.h.app);
    assert!(has(&u.h.app, "È uscito Fettle 999.0.0."));
    press(&u.h.app, "Scarica Fettle 999.0.0");
    assert_eq!(*u.opened.borrow(), vec!["https://fettle.page/it/download".to_string()]);
}

#[test]
fn the_website_is_asked_at_most_once_a_day() {
    let now = fettle_verdicts::fmt::parse_rfc3339("2026-10-09T12:00:00Z").unwrap();
    let seeded = |hours_ago: i64| {
        let dir = temp_dir();
        std::fs::create_dir_all(&dir).unwrap();
        let record = serde_json::json!({ "checked_at": now - hours_ago * 3_600_000, "latest": { "version": "999.0.0", "page_en": "https://fettle.page/download", "page_it": "https://fettle.page/it/download" } });
        std::fs::write(dir.join("update.json"), record.to_string()).unwrap();
        dir
    };
    let recent = updates_in(Locale::En, seeded(1));
    recent.h.background.run_all(&recent.h.app);
    assert!(recent.site.1.lock().unwrap().is_empty(), "asked an hour ago: not again");
    assert!(has(&recent.h.app, "Fettle 999.0.0 is out."), "what it found then still shows");
    let stale = updates_in(Locale::En, seeded(25));
    stale.h.background.run_all(&stale.h.app);
    assert_eq!(stale.site.1.lock().unwrap().len(), 1, "a day has passed");
}

#[test]
fn with_updates_off_nothing_is_sent() {
    let dir = temp_dir();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("settings.json"), r#"{"updates":false}"#).unwrap();
    let u = updates_in(Locale::En, dir);
    u.h.background.run_all(&u.h.app);
    press(&u.h.app, "Check this PC");
    u.h.background.run_all(&u.h.app);
    assert!(u.site.1.lock().unwrap().is_empty());
    assert!(!has(&u.h.app, "Fettle 999.0.0 is out."));
}

#[test]
fn a_failed_check_is_tried_again_an_hour_later_by_any_window_not_every_ten_minutes() {
    let dir = temp_dir();
    let site = Arc::new(UpdateSite("not the update file", Default::default()));
    let clock = Arc::new(std::sync::atomic::AtomicI64::new(fettle_verdicts::fmt::parse_rfc3339("2026-10-09T12:00:00Z").unwrap()));
    let window = || {
        let (s, c) = (site.clone(), clock.clone());
        harness_with(Locale::En, dir.clone(), move |deps| {
            deps.http = s;
            deps.now_ms = Arc::new(move || c.load(Ordering::SeqCst));
        })
    };
    let asks = || site.1.lock().unwrap().len();
    let minutes = |m: i64| {
        clock.fetch_add(m * 60_000, Ordering::SeqCst);
    };
    let first = window();
    first.background.run_all(&first.app);
    assert_eq!(asks(), 1);
    minutes(10);
    first.app.dispatch(fettle_windows::state::Event::UpdateTick);
    first.background.run_all(&first.app);
    assert_eq!(asks(), 1, "not again ten minutes later");
    let second = window();
    second.background.run_all(&second.app);
    assert_eq!(asks(), 1, "a second window counts the first one's try");
    minutes(50);
    second.app.dispatch(fettle_windows::state::Event::UpdateTick);
    second.background.run_all(&second.app);
    assert_eq!(asks(), 2, "an hour after the failure");
    first.app.dispatch(fettle_windows::state::Event::UpdateTick);
    first.background.run_all(&first.app);
    assert_eq!(asks(), 2, "and the other window sees that try too");
}

#[test]
fn a_data_folder_that_cant_be_written_still_asks_once_a_day() {
    // A portable copy on a read-only folder: update.json never gets written.
    let dir = temp_dir();
    std::fs::create_dir_all(dir.parent().unwrap()).unwrap();
    std::fs::write(&dir, "a file where the data folder should be").unwrap();
    let site = Arc::new(UpdateSite(NEWER, Default::default()));
    let clock = Arc::new(std::sync::atomic::AtomicI64::new(fettle_verdicts::fmt::parse_rfc3339("2026-10-09T12:00:00Z").unwrap()));
    let (s, c) = (site.clone(), clock.clone());
    let h = harness_with(Locale::En, dir.clone(), move |deps| {
        deps.http = s;
        deps.now_ms = Arc::new(move || c.load(Ordering::SeqCst));
    });
    h.background.run_all(&h.app);
    assert_eq!(site.1.lock().unwrap().len(), 1);
    clock.fetch_add(10 * 60_000, Ordering::SeqCst);
    h.app.dispatch(fettle_windows::state::Event::UpdateTick);
    h.background.run_all(&h.app);
    assert_eq!(site.1.lock().unwrap().len(), 1, "not every ten minutes");
}

fn seeded_update(hours_ago: i64, settings: &str) -> Scratch {
    let now = fettle_verdicts::fmt::parse_rfc3339("2026-10-09T12:00:00Z").unwrap();
    let dir = temp_dir();
    std::fs::create_dir_all(&dir).unwrap();
    let record = serde_json::json!({ "checked_at": now - hours_ago * 3_600_000, "latest": null });
    std::fs::write(dir.join("update.json"), record.to_string()).unwrap();
    std::fs::write(dir.join("settings.json"), settings).unwrap();
    dir
}

#[test]
fn checking_every_week_or_every_hour_is_respected() {
    let weekly = updates_in(Locale::En, seeded_update(48, r#"{"update_every":"weekly"}"#));
    weekly.h.background.run_all(&weekly.h.app);
    assert!(weekly.site.1.lock().unwrap().is_empty(), "two days into a week: not yet");
    let hourly = updates_in(Locale::En, seeded_update(2, r#"{"update_every":"hourly"}"#));
    hourly.h.background.run_all(&hourly.h.app);
    assert_eq!(hourly.site.1.lock().unwrap().len(), 1, "two hours into an hour: ask");
}

#[test]
fn settings_offer_how_often_to_check_while_the_check_is_on() {
    let dir = temp_dir();
    let h = harness_in(Locale::En, dir.clone());
    h.app.window().window().set_size(slint::LogicalSize::new(1240.0, 2000.0));
    press(&h.app, "Settings");
    assert_eq!(checked(&h.app, "Every day"), Some(true));
    press(&h.app, "Every week");
    assert_eq!(checked(&h.app, "Every week"), Some(true));
    assert_eq!(FileStore::new(dir.to_path_buf()).load_settings().update_every, fettle_windows::state::UpdateEvery::Weekly);
    press(&h.app, "Check for a new version");
    assert!(!has(&h.app, "Every week"), "no choice while the check is off");
}

#[test]
fn auto_follows_windows_light_or_dark_setting() {
    let h = harness(Locale::En);
    let theme = h.app.window().global::<fettle_windows::Theme>();
    theme.set_system_dark(true);
    assert!(theme.get_dark(), "Auto, Windows dark");
    theme.set_system_dark(false);
    assert!(!theme.get_dark(), "Auto, Windows light");
    press(&h.app, "Settings");
    press(&h.app, "Dark");
    assert!(theme.get_dark(), "Dark whatever Windows says");
}

#[test]
fn opening_the_json_fold_moves_nothing_above_it() {
    let (h, _) = share_harness();
    press(&h.app, "Share a link");
    let place = |label: &str| {
        let e = ElementHandle::find_by_accessible_label(h.app.window(), label).next().unwrap_or_else(|| panic!("no {label:?}"));
        (e.absolute_position().y, e.size().height)
    };
    let intro = "Anyone with the link can see the receipt on the left, exactly as it is. It never includes serial numbers, the PC's name, usernames or email addresses.";
    let before = [place(intro), place("7 days"), place("Lock it with a password"), place("Advanced: show the JSON that will be sent")];
    press(&h.app, "Advanced: show the JSON that will be sent");
    h.app.pump();
    let after = [place(intro), place("7 days"), place("Lock it with a password"), place("Advanced: show the JSON that will be sent")];
    assert_eq!(before, after, "the view kept its spacing above the fold");
}

/// The report of a parity case whose name starts with `prefix`.
fn case_report(prefix: &str) -> Report {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../crates/fettle-receipt/tests/parity/cases");
    let file = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).find(|p| p.file_name().unwrap().to_string_lossy().starts_with(prefix)).unwrap();
    let case: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    serde_json::from_value(case["report"].clone()).unwrap()
}

/// A tired laptop with three next steps (the website's sample report).
fn tired_report() -> Report {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../worker/test/fixtures/tired.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

/// One handle per number tab (the query can meet the same tab more than once).
fn number_tabs(app: &Fettle) -> Vec<ElementHandle> {
    use i_slint_backend_testing::AccessibleRole as R;
    let mut tabs: Vec<ElementHandle> = Vec::new();
    for t in i_slint_backend_testing::ElementQuery::from_root(app.window()).match_descendants().match_predicate(|e| e.accessible_role() == Some(R::Tab)).find_all() {
        if !tabs.iter().any(|seen| seen.accessible_label() == t.accessible_label()) {
            tabs.push(t);
        }
    }
    tabs
}

fn tab_names(tabs: &[ElementHandle]) -> Vec<String> {
    tabs.iter().map(|t| t.accessible_label().unwrap().to_string()).collect()
}

/// A laptop with something to say in every section: nine number tabs.
fn laptop_with_everything() -> Report {
    let mut report = case_report("dump-checks-laptop-user");
    report.facts.crashes = case_report("v12-three-crashes").facts.crashes;
    report.facts.network = case_report("v12-slow-cable-and-wifi").facts.network;
    report
}

#[test]
fn nine_number_tabs_take_three_rows_inside_the_panel() {
    for (lang, button, names) in [
        (Locale::En, "Check this PC", ["Storage", "Battery", "Memory", "Windows", "Startup", "Graphics", "Devices", "Crashes", "Network"]),
        (Locale::It, "Controlla questo PC", ["Dischi", "Batteria", "Memoria", "Windows", "Avvio", "Grafica", "Dispositivi", "Arresti anomali", "Rete"]),
    ] {
        let h = harness_with(lang, temp_dir(), move |deps| deps.scanner = Arc::new(FakeScanner(laptop_with_everything())));
        h.app.window().window().set_size(slint::LogicalSize::new(960.0, 2400.0));
        press(&h.app, button);
        h.background.run_all(&h.app);
        let tabs = number_tabs(&h.app);
        assert_eq!(tab_names(&tabs), names);
        let rows: std::collections::BTreeSet<i64> = tabs.iter().map(|t| t.absolute_position().y.round() as i64).collect();
        assert_eq!(rows.len(), 3, "three tabs to a row");
        for (t, name) in tabs.iter().zip(names) {
            assert!(t.size().width >= name.chars().count() as f32 * 7.0 + 16.0, "{name}: {:?}", t.size());
            assert!(t.absolute_position().x + t.size().width <= 960.0 - 26.0, "{name} runs past the panel");
        }
        // The arrows go through all nine and round again, both ways.
        click(&h.app, &tabs[0]);
        for name in names.iter().skip(1).chain([&names[0]]) {
            key(&h.app, slint::platform::Key::RightArrow);
            assert_eq!(selected_tab(&h.app), *name);
        }
        key(&h.app, slint::platform::Key::LeftArrow);
        assert_eq!(selected_tab(&h.app), names[8]);
        key(&h.app, slint::platform::Key::Home);
        assert_eq!(selected_tab(&h.app), names[0]);
    }
}

#[test]
fn a_long_name_without_spaces_stays_on_the_paper() {
    let mut report = laptop_with_everything();
    let name = "Example_Unbroken_Name_Without_Any_Spaces_0123456789_ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let devices = serde_json::json!({ "check": { "status": "ok" }, "data": { "items": [{ "name": name, "class": "USB", "code": 43 }] } });
    report.facts.devices = serde_json::from_value(devices).unwrap();
    let h = harness_with(Locale::En, temp_dir(), move |deps| deps.scanner = Arc::new(FakeScanner(report)));
    h.app.window().window().set_size(slint::LogicalSize::new(960.0, 6000.0));
    press(&h.app, "Check this PC");
    h.background.run_all(&h.app);
    h.app.window().set_open_all(true);
    h.app.pump();
    // The mat is 587 px wide and the paper 372 in its middle, with 22 px inside each edge.
    let right = (587.0 + 372.0) / 2.0 - 22.0;
    for text in [format!("Windows has a problem with {name}."), name.to_string(), "stopped by Windows (code\u{a0}43)".into()] {
        let e = ElementHandle::find_by_accessible_label(h.app.window(), &text).next().unwrap_or_else(|| panic!("no {text:?}"));
        assert!(e.absolute_position().x + e.size().width <= right + 0.5, "{text:?} runs to {}", e.absolute_position().x + e.size().width);
    }
}

#[test]
fn a_report_saved_before_1_2_shows_none_of_the_new_sections() {
    let h = harness_with(Locale::En, temp_dir(), |deps| deps.scanner = Arc::new(FakeScanner(case_report("v12-older-report"))));
    h.app.window().window().set_size(slint::LogicalSize::new(1240.0, 2400.0));
    press(&h.app, "Check this PC");
    h.background.run_all(&h.app);
    assert!(has(&h.app, "GRAPHICS"));
    for section in ["DEVICES", "CRASHES", "NETWORK"] {
        assert!(!has(&h.app, section), "{section} on the receipt");
    }
    assert!(!tab_names(&number_tabs(&h.app)).iter().any(|t| ["Devices", "Crashes", "Network"].contains(&t.as_str())));
}

#[test]
fn a_deep_check_with_fewer_sections_leaves_a_tab_chosen() {
    // The network went away between the two checks: the Network tab was the chosen one.
    let mut offline = laptop_with_everything();
    offline.elevated = true;
    offline.collected_at = "2026-10-09T11:59:00Z".into();
    offline.facts.network = case_report("v12-offline").facts.network;
    let h = harness_with(Locale::En, temp_dir(), move |deps| {
        deps.scanner = Arc::new(FakeScanner(laptop_with_everything()));
        deps.deep_scan = Arc::new(move |_| Ok((offline.clone(), 1.0)));
    });
    h.app.window().window().set_size(slint::LogicalSize::new(1240.0, 2400.0));
    press(&h.app, "Check this PC");
    h.background.run_all(&h.app);
    number_tabs(&h.app).last().unwrap().invoke_accessible_default_action();
    assert_eq!(selected_tab(&h.app), "Network");
    press(&h.app, "Run a Deep check");
    h.background.run_all(&h.app);
    assert_eq!(number_tabs(&h.app).len(), 8);
    assert_eq!(selected_tab(&h.app), "Storage");
}

#[test]
fn six_number_tabs_take_two_rows_so_none_are_squeezed() {
    let laptop = case_report("dump-laptop-win10-user");
    let h = harness_with(Locale::En, temp_dir(), move |deps| deps.scanner = Arc::new(FakeScanner(laptop)));
    // Tall enough that the side panel's numbers are on screen (the testing API only finds those).
    h.app.window().window().set_size(slint::LogicalSize::new(1240.0, 2400.0));
    press(&h.app, "Check this PC");
    h.background.run_all(&h.app);
    let tabs = number_tabs(&h.app);
    assert_eq!(tabs.len(), 6);
    let rows: std::collections::BTreeSet<i64> = tabs.iter().map(|t| t.absolute_position().y.round() as i64).collect();
    assert_eq!(rows.len(), 2, "three tabs to a row");
    // Each tab has room for its label and some to spare.
    for t in &tabs {
        let label = t.accessible_label().unwrap().to_string();
        assert!(t.size().width >= label.chars().count() as f32 * 7.0 + 16.0, "{label}: {:?}", t.size());
    }
    // The arrows still go through all six, across the rows.
    let first = tabs.iter().find(|t| t.accessible_label().unwrap() == "Storage").unwrap();
    click(&h.app, first);
    for _ in 0..3 {
        key(&h.app, slint::platform::Key::RightArrow);
    }
    assert_eq!(selected_tab(&h.app), "Windows");
}

#[test]
fn when_nothing_could_be_checked_the_panel_says_so_not_that_all_is_well() {
    // Windows answered nothing: "Nothing to do right now" beside "Fettle couldn't check much" reads
    // as if all were well.
    let mut report = dump_report();
    let failed = serde_json::json!({ "check": { "status": "failed", "code": "timed_out" } });
    report.facts = serde_json::from_value(serde_json::json!({ "system": failed, "storage": failed, "battery": failed, "memory": failed, "windows": failed, "startup": failed, "graphics": failed })).unwrap();
    let h = harness_with(Locale::En, temp_dir(), move |deps| deps.scanner = Arc::new(FakeScanner(report)));
    press(&h.app, "Check this PC");
    h.background.run_all(&h.app);
    assert_eq!(h.app.window().get_answer().as_str(), "Fettle couldn't check much on this PC.");
    // Fine so far with no step (the odd-text test scan): there's still nothing to do.
    let odd = case_report("dump-odd-text");
    let fine = harness_with(Locale::En, temp_dir(), move |deps| deps.scanner = Arc::new(FakeScanner(odd)));
    press(&fine.app, "Check this PC");
    fine.background.run_all(&fine.app);
    assert_eq!(fine.app.window().get_answer().as_str(), "Nothing to do right now.");
}

#[test]
fn every_next_step_sits_above_the_first_section() {
    let h = harness_with(Locale::En, temp_dir(), |deps| deps.scanner = Arc::new(FakeScanner(tired_report())));
    // Tall enough that the whole top of the receipt is on screen (the testing API only finds that).
    h.app.window().window().set_size(slint::LogicalSize::new(1240.0, 2400.0));
    press(&h.app, "Check this PC");
    h.background.run_all(&h.app);
    let at = |label: &str| {
        let e = ElementHandle::find_by_accessible_label(h.app.window(), label).next().unwrap_or_else(|| panic!("no {label:?}"));
        (e.absolute_position().y, e.absolute_position().y + e.size().height)
    };
    let step3 = at("NEXT STEP 3");
    let storage = at("STORAGE");
    assert!(step3.1 < storage.0, "step 3 ({step3:?}) runs into the Storage heading ({storage:?})");
}

#[test]
fn a_fresh_check_is_headed_this_check_not_last_check() {
    let h = harness(Locale::En);
    press(&h.app, "Check this PC");
    h.background.run_all(&h.app);
    assert!(has(&h.app, "THIS CHECK"));
    assert!(!has(&h.app, "LAST CHECK"), "that's the faded, remembered one");
    let it = harness(Locale::It);
    press(&it.app, "Controlla questo PC");
    it.background.run_all(&it.app);
    assert!(has(&it.app, "QUESTO CONTROLLO"));
}

#[test]
fn the_ready_link_comes_on_a_ticket_with_a_qr_code_and_both_links_copy() {
    let (h, _) = share_harness();
    press(&h.app, "Share a link");
    press(&h.app, "Create the link");
    h.background.run_all(&h.app);
    assert!(has(&h.app, "Your link is ready."));
    assert!(has(&h.app, "QR code of the link"), "a code to open it on a phone");
    assert_eq!(value_of(&h.app, "Link"), "https://fettle.page/r/m0123456789abcdefg", "the whole link, readable");
    press(&h.app, "Copy the delete link");
    assert!(has(&h.app, "Delete link copied."));
    press(&h.app, "Copy the link");
    assert!(has(&h.app, "Copied."));
    press(&h.app, "Done");
    assert!(has(&h.app, "Share a link"), "back to the receipt");
}

/// The share server for links made before: the ones whose id starts with "gone" were deleted on the
/// website.
struct LinkServer(std::sync::Mutex<Vec<String>>);

impl Http for LinkServer {
    fn send(&self, method: &str, url: &str, _headers: &[(&str, String)], _body: Option<Vec<u8>>) -> Result<Response, ()> {
        self.0.lock().unwrap().push(format!("{method} {url}"));
        let json = |status: u16, v: serde_json::Value| Response { status, headers: [("content-type".to_string(), "application/json".to_string())].into(), body: v.to_string().into_bytes() };
        Ok(if url.ends_with("/app/latest.json") {
            Response { status: 404, headers: Default::default(), body: vec![] }
        } else if url.contains("/api/reports/gone") {
            json(404, serde_json::json!({ "error": "not_found" }))
        } else {
            json(200, serde_json::json!({ "report": {}, "expiresAt": "2026-10-20T00:00:00Z" }))
        })
    }
}

#[test]
fn my_shared_links_can_check_which_still_work() {
    let dir = temp_dir();
    let saved = |id: &str| fettle_windows::store::SavedLink { id: id.into(), url: format!("https://fettle.page/r/{id}"), delete_token: "t".into(), expires_at: "2026-10-20T00:00:00Z".into() };
    FileStore::new(dir.to_path_buf()).save_links(&[saved("alive1234567890abcd"), saved("gone12345678901abcd")]);
    let server = Arc::new(LinkServer(Default::default()));
    let s = server.clone();
    let h = harness_with(Locale::En, dir.clone(), move |deps| deps.http = s);
    press(&h.app, "Shared links · 2");
    assert!(server.0.lock().unwrap().iter().all(|r| !r.contains("/api/reports/")), "nothing asked until the button");
    press(&h.app, "Check which still work");
    h.background.run_all(&h.app);
    assert!(has(&h.app, "1 link was deleted on the website, so it's gone from this list."));
    assert!(!has(&h.app, "https://fettle.page/r/gone12345678901abcd"));
    assert!(has(&h.app, "https://fettle.page/r/alive1234567890abcd"));
    assert_eq!(FileStore::new(dir.to_path_buf()).load_links(0).len(), 1, "remembered");
}

#[test]
fn italian_link_dates_read_naturally() {
    let dir = temp_dir();
    let saved = |id: &str, expires: &str| fettle_windows::store::SavedLink { id: id.into(), url: format!("https://fettle.page/r/{id}"), delete_token: "t".into(), expires_at: expires.into() };
    FileStore::new(dir.to_path_buf()).save_links(&[saved("eight1234567890abcd", "2026-11-08T10:00:00Z"), saved("first1234567890abcd", "2026-11-01T10:00:00Z")]);
    let h = harness_in(Locale::It, dir);
    h.app.dispatch(fettle_windows::state::Event::Open(fettle_windows::state::Panel::Links));
    assert!(has(&h.app, "Fino all'8 novembre 2026"));
    assert!(has(&h.app, "Fino al 1° novembre 2026"));
}

#[test]
fn a_deep_check_shows_the_users_own_startup_apps_in_the_same_window() {
    use fettle_facts::{Section, Startup, StartupItem};
    // The elevated scan ran as an administrator's account: its startup list is someone else's.
    let mut admin = dump_report();
    admin.elevated = true;
    let items = ["AdminTool", "Backup Agent", "VPN Client", "Remote Desk", "Updater", "Sync"].iter().map(|n| StartupItem { name: Some(n.to_string()), enabled: Some(true), ..Default::default() }).collect();
    admin.facts.startup = Some(Section { check: fettle_facts::Check { status: fettle_facts::CheckStatus::Ok, code: None, detail: None }, data: Some(Startup { items }) });
    let a = admin.clone();
    let h = harness_with(Locale::En, temp_dir(), move |deps| deps.deep_scan = Arc::new(move |_owner| Ok((a.clone(), 0.4))));
    // Tall enough that the whole receipt is on screen (the testing API only finds that).
    h.app.window().window().set_size(slint::LogicalSize::new(1240.0, 3000.0));
    press(&h.app, "Check this PC");
    h.background.run_all(&h.app);
    let line = |r: &Report| {
        let m = fettle_receipt::receipt_for(r, Locale::En, fettle_receipt::Zone::Utc).unwrap().1;
        m.sections.iter().find(|s| s.title == "Startup").unwrap().lines[0].headline.clone()
    };
    let (mine, theirs) = (line(&dump_report()), line(&admin));
    assert_ne!(mine, theirs);
    press(&h.app, "Run a Deep check");
    h.background.run_all(&h.app);
    assert!(has(&h.app, &mine), "the user's own startup apps: {mine}");
    assert!(!has(&h.app, &theirs), "not the administrator's: {theirs}");
    let status: Vec<String> = { use slint::Model; h.app.window().get_status_items().iter().map(|s| s.to_string()).collect() };
    assert!(status.iter().any(|s| s.starts_with("Deep check · ")), "the rest is the Deep check: {status:?}");
    assert!(has(&h.app, "Share a link"), "still this window, on the receipt");
}

#[test]
fn the_deep_checks_time_leaves_out_the_time_spent_on_windows_prompt() {
    let mut deep = dump_report();
    deep.elevated = true;
    let h = harness_with(Locale::En, temp_dir(), move |deps| {
        deps.deep_scan = Arc::new(move |_owner| {
            // The user takes a while to answer the prompt; the helper's own scan takes 0.1 s.
            std::thread::sleep(std::time::Duration::from_millis(400));
            Ok((deep.clone(), 0.1))
        })
    });
    press(&h.app, "Check this PC");
    h.background.run_all(&h.app);
    press(&h.app, "Run a Deep check");
    h.background.run_all(&h.app);
    let status: Vec<String> = { use slint::Model; h.app.window().get_status_items().iter().map(|s| s.to_string()).collect() };
    let took = status.iter().find_map(|s| s.strip_prefix("Deep check · ")).and_then(|s| s.trim_end_matches(" s").parse::<f64>().ok()).expect("a Deep check time");
    assert!(took < 0.35, "{took} s includes the prompt");
}

#[test]
fn a_deep_checks_report_is_cleaned_again_with_the_users_own_names() {
    // The elevated part ran as another account, so its privacy pass knew that account's names, not
    // the user's: the user's own name or address could still be in it. This account's name stands
    // in for the user's (the messages never print it).
    let me = std::env::var("USERNAME").unwrap();
    let mut admin = dump_report();
    admin.elevated = true;
    if let Some(disk) = admin.facts.storage.as_mut().and_then(|s| s.data.as_mut()).and_then(|d| d.disks.first_mut()) {
        disk.model = Some(format!("Backup of {me} at mario.rossi@example.com"));
    }
    let a = admin.clone();
    let dir = temp_dir();
    let h = harness_with(Locale::En, dir.clone(), move |deps| deps.deep_scan = Arc::new(move |_owner| Ok((a.clone(), 0.4))));
    press(&h.app, "Check this PC");
    h.background.run_all(&h.app);
    press(&h.app, "Run a Deep check");
    h.background.run_all(&h.app);
    let saved = std::fs::read_to_string(dir.join("checks.json")).unwrap();
    assert!(saved.contains("Backup of <user> at <email>"), "the Deep check's report, cleaned with this account's names");
    assert!(!saved.contains("mario.rossi@example.com"));
}

/// WCAG's contrast ratio between two colours.
fn contrast(a: slint::Color, b: slint::Color) -> f64 {
    let lum = |c: slint::Color| {
        let ch = |v: u8| {
            let v = v as f64 / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * ch(c.red()) + 0.7152 * ch(c.green()) + 0.0722 * ch(c.blue())
    };
    let (x, y) = (lum(a), lum(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

#[test]
fn the_main_buttons_white_text_is_readable_in_every_theme() {
    // 15 px text counts as normal-sized text, so WCAG AA asks for 4.5:1.
    let h = harness(Locale::En);
    let theme = h.app.window().global::<fettle_windows::Theme>();
    for choice in ["light", "dark", "oled"] {
        theme.set_choice(choice.into());
        let ratio = contrast(slint::Color::from_rgb_u8(255, 255, 255), theme.get_btn());
        assert!(ratio >= 4.5, "{choice}: {ratio:.2}");
    }
}

// ---- My checks, before and after, and the printout's details ----

/// Two checks saved on this PC before this run: a tired laptop on 1 October, then the workstation
/// dump on 5 October (10:00 where the tests' viewer is, UTC+2).
fn saved_checks_dir() -> Scratch {
    let dir = temp_dir();
    let at = |mut r: Report, when: &str| {
        r.collected_at = when.into();
        fettle_windows::store::SavedCheck::new(r)
    };
    FileStore::new(dir.to_path_buf()).save_checks(&[at(dump_report(), "2026-10-05T08:00:00Z"), at(tired_report(), "2026-10-01T08:00:00Z")]);
    dir
}

fn enabled(app: &Fettle, label: &str) -> Option<bool> {
    ElementHandle::find_by_accessible_label(app.window(), label).next().and_then(|e| e.accessible_enabled())
}

fn text_input(app: &Fettle, label: &str) -> ElementHandle {
    ElementHandle::find_by_accessible_label(app.window(), label).find(|e| e.accessible_role() == Some(i_slint_backend_testing::AccessibleRole::TextInput)).unwrap_or_else(|| panic!("no field labelled {label:?}"))
}

#[test]
fn my_checks_lists_the_saved_checks_and_opens_one_on_the_mat() {
    let clipboard = Rc::new(FakeClipboard::default());
    let c = clipboard.clone();
    let h = harness_with(Locale::En, saved_checks_dir(), move |deps| deps.clipboard = c);
    press(&h.app, "My checks · 2");
    assert!(has(&h.app, "05/10/2026 10:00") && has(&h.app, "01/10/2026 10:00"), "each with its date and time");
    press(&h.app, "Open the check of 01/10/2026 10:00");
    // Faded on the mat with its own label, and the dock acts on it.
    assert!(has(&h.app, "Saved check · 01/10/2026 10:00"), "its own label on the mat");
    press(&h.app, "Copy");
    let tired = fettle_receipt::receipt_for(&tired_report(), Locale::En, fettle_receipt::Zone::Offset(120)).unwrap().1;
    assert!(clipboard.0.borrow().as_deref().is_some_and(|t| t.contains(&tired.summary)), "the saved check was copied");
    press(&h.app, "Close this check");
    assert!(!has(&h.app, "Saved check · 01/10/2026 10:00"));
    assert!(has(&h.app, "Last check · 4 days ago"), "back to the first screen");
}

#[test]
fn a_saved_check_can_be_deleted_from_my_checks() {
    let dir = saved_checks_dir();
    let h = harness_in(Locale::En, dir.clone());
    press(&h.app, "My checks · 2");
    press(&h.app, "Delete the check of 01/10/2026 10:00");
    assert!(!has(&h.app, "01/10/2026 10:00"));
    assert_eq!(FileStore::new(dir.to_path_buf()).load_checks().len(), 1, "gone from this PC too");
}

#[test]
fn ticking_two_checks_compares_them_on_a_slip_and_copy_copies_the_text() {
    let clipboard = Rc::new(FakeClipboard::default());
    let c = clipboard.clone();
    let h = harness_with(Locale::En, saved_checks_dir(), move |deps| deps.clipboard = c);
    // Tall enough for the whole slip: the testing backend finds only what's on screen.
    h.app.window().window().set_size(slint::LogicalSize::new(1240.0, 3000.0));
    press(&h.app, "My checks · 2");
    assert_eq!(enabled(&h.app, "Compare the two ticked checks"), Some(false), "two are needed");
    press(&h.app, "Tick the check of 05/10/2026 10:00 to compare it");
    assert_eq!(enabled(&h.app, "Compare the two ticked checks"), Some(false));
    press(&h.app, "Tick the check of 01/10/2026 10:00 to compare it");
    assert_eq!(checked(&h.app, "Tick the check of 01/10/2026 10:00 to compare it"), Some(true));
    assert_eq!(enabled(&h.app, "Compare the two ticked checks"), Some(true));
    press(&h.app, "Compare the two ticked checks");
    // The slip: before and after, and a changed row with its value after.
    let mut before = tired_report();
    before.collected_at = "2026-10-01T08:00:00Z".into();
    let mut after = dump_report();
    after.collected_at = "2026-10-05T08:00:00Z".into();
    let expected = fettle_receipt::compare(&before, &after, Locale::En, |_| fettle_receipt::Zone::Offset(120)).unwrap();
    assert!(has(&h.app, "Before and after"), "the slip");
    let row = &expected.groups[0].rows[0];
    assert!(has(&h.app, &row.label) && has(&h.app, &row.after), "{row:?}");
    press(&h.app, "Copy as text");
    assert_eq!(clipboard.0.borrow().clone(), Some(fettle_receipt::compare_markdown(&expected)));
    assert_eq!(dock_status(&h.app), "Copied. Paste it where you're asking for help.");
    press(&h.app, "Back");
    assert!(!has(&h.app, "Copy as text"));
}

#[test]
fn after_a_check_it_can_be_compared_with_the_previous_one() {
    let h = harness_in(Locale::En, saved_checks_dir());
    press(&h.app, "Check again");
    h.background.run_all(&h.app);
    press(&h.app, "Compare with the previous check");
    assert!(has(&h.app, "Copy as text"), "the comparison is open");
}

/// The client saved with this run's check in checks.json.
fn saved_client(dir: &std::path::Path) -> String {
    FileStore::new(dir.to_path_buf()).load_checks().first().map(|c| c.client.clone()).unwrap_or_default()
}

#[test]
fn the_client_is_saved_when_the_field_is_left_never_per_keystroke() {
    let dir = temp_dir();
    let h = harness_in(Locale::En, dir.clone());
    h.app.window().window().set_size(slint::LogicalSize::new(1240.0, 3000.0));
    press(&h.app, "Check this PC");
    h.background.run_all(&h.app);
    let field = text_input(&h.app, "Client");
    click(&h.app, &field);
    field.set_accessible_value("Mario Rossi");
    assert_eq!(saved_client(&dir), "", "nothing saved while typing");
    key(&h.app, slint::platform::Key::Return);
    assert_eq!(saved_client(&dir), "Mario Rossi", "saved on Enter");
    assert!(has(&h.app, "Share a link"), "Enter in the field doesn't start a new check");
}

#[test]
fn the_technicians_details_are_saved_from_settings() {
    let dir = temp_dir();
    let h = harness_in(Locale::En, dir.clone());
    h.app.window().window().set_size(slint::LogicalSize::new(1240.0, 3000.0));
    press(&h.app, "Settings");
    let field = text_input(&h.app, "Business name");
    click(&h.app, &field);
    field.set_accessible_value("Example Repairs");
    key(&h.app, slint::platform::Key::Return);
    assert_eq!(FileStore::new(dir.to_path_buf()).load_settings().technician.business, "Example Repairs");
    // Leaving Settings keeps what was typed in another field too.
    let field = text_input(&h.app, "Your name");
    click(&h.app, &field);
    field.set_accessible_value("Alex Sample");
    press(&h.app, "Back");
    i_slint_backend_testing::mock_elapsed_time(std::time::Duration::from_millis(50));
    assert_eq!(FileStore::new(dir.to_path_buf()).load_settings().technician.name, "Alex Sample");
}

#[test]
fn a_logo_is_chosen_in_settings_and_a_wrong_file_says_why() {
    let dir = temp_dir();
    std::fs::create_dir_all(&dir).unwrap();
    let dialogs = Rc::new(FakeDialogs::default());
    let d = dialogs.clone();
    let h = harness_with(Locale::En, dir.child("store"), move |deps| deps.dialogs = d);
    h.app.window().window().set_size(slint::LogicalSize::new(1240.0, 3000.0));
    press(&h.app, "Settings");
    let text = dir.join("notes.txt");
    std::fs::write(&text, "not a picture").unwrap();
    *dialogs.pick.borrow_mut() = Some(text);
    press(&h.app, "Choose a logo");
    assert_eq!(dialogs.opened.borrow()[0], ["png", "jpg", "jpeg"]);
    assert!(has(&h.app, "Choose a PNG or JPEG picture for the logo."));
    let png = dir.join("logo.png");
    image::RgbaImage::from_pixel(40, 20, image::Rgba([31, 106, 69, 255])).save(&png).unwrap();
    *dialogs.pick.borrow_mut() = Some(png);
    press(&h.app, "Choose a logo");
    assert!(!has(&h.app, "Choose a PNG or JPEG picture for the logo."), "a new try starts clean");
    assert!(has(&h.app, "A logo is saved."));
    assert!(FileStore::new(dir.join("store")).load_logo().is_some());
    press(&h.app, "Remove the logo");
    assert!(has(&h.app, "No logo."));
}
