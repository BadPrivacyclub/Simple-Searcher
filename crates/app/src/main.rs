//! Simple Search: tray icon, Ctrl+Alt+Space overlay with apps and files.

// Release builds are GUI programs without a console window. Debug builds keep the
// console for diagnostics.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod filters;
mod icons;
mod win;

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use filters::Filters;
use simplesearcher::{
    build_index, installed_apps, search_apps, AccessChecker, App, History, Hit, Index, Order,
    Query, Source,
};
use slint::{ComponentHandle, Image, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, VecModel};

slint::include_modules!();

const MAX_APPS: usize = 4;
const MAX_RESULTS: usize = 8;

/// What a result row opens.
#[derive(Clone)]
struct Target {
    path: String,
    is_file: bool,
    is_dir: bool,
}

struct Catalog {
    apps: Vec<App>,
    files: Option<Index>,
    history: History,
    history_path: PathBuf,
    /// Hides results the user may not see. None when the token cannot be opened,
    /// then nothing is hidden.
    access: Option<AccessChecker>,
}

thread_local! {
    /// Rows on screen and their search generation. Icons for an older search are dropped.
    static RESULTS: RefCell<Rc<VecModel<ResultItem>>> = RefCell::new(Rc::new(VecModel::default()));
    static GENERATION: Cell<u64> = const { Cell::new(0) };
}

fn data_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("SimpleSearch")
}

fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

fn open(target: &Target, reveal: bool) {
    let mut command = std::process::Command::new("explorer");
    if reveal && target.is_file {
        command.arg(format!("/select,{}", target.path));
    } else {
        command.arg(&target.path);
    }
    let _ = command.spawn();
}

/// Whether the user running the app may see `path`. Shell namespace targets such as
/// `shell:AppsFolder\...` are not file system paths and are always visible.
fn visible(catalog: &Catalog, path: &str) -> bool {
    match &catalog.access {
        Some(access) if !path.starts_with("shell:") => access.can_see(path),
        _ => true,
    }
}

fn file_hits(catalog: &Catalog, filters: &Filters, limit: usize) -> Vec<Hit> {
    let Some(index) = &catalog.files else {
        return Vec::new();
    };
    let keep = |hit: &Hit| filters.keeps(hit) && visible(catalog, &hit.path);
    let newest = filters.newest_first();
    let mut hits: Vec<Hit> = filters
        .queries()
        .iter()
        .flat_map(|text| {
            let mut query = Query::new(text);
            query.limit = limit;
            if newest {
                query.order = Order::Newest;
            }
            index.search_where(&query, Some(&catalog.history), keep)
        })
        .collect();
    // Several extensions without words run one query each, merged in the same order.
    if newest {
        hits.sort_by_key(|hit| std::cmp::Reverse(hit.recency()));
    } else {
        hits.sort_by(|a, b| b.score.total_cmp(&a.score));
    }
    hits.dedup_by(|a, b| a.path == b.path);
    hits.truncate(limit);
    hits
}

fn search(catalog: &Catalog, filters: &Filters) -> (Vec<ResultItem>, Vec<Target>) {
    let mut items = Vec::new();
    let mut targets = Vec::new();
    let app_limit = if filters.wants_files() {
        MAX_APPS
    } else {
        MAX_RESULTS
    };
    let apps: Vec<&App> = if !filters.wants_apps() {
        Vec::new()
    } else if filters.text.is_empty() {
        // `type:app` alone lists the programs, the most launched first.
        let mut apps: Vec<&App> = catalog.apps.iter().collect();
        apps.sort_by(|a, b| {
            let frecency = |app: &App| catalog.history.frecency(&app.target);
            frecency(b)
                .total_cmp(&frecency(a))
                .then_with(|| a.name.cmp(&b.name))
        });
        apps
    } else {
        search_apps(
            &catalog.apps,
            &filters.text,
            Some(&catalog.history),
            usize::MAX,
        )
        .into_iter()
        .map(|(app, _)| app)
        .collect()
    };
    for app in apps
        .into_iter()
        .filter(|app| visible(catalog, &app.target))
        .take(app_limit)
    {
        items.push(ResultItem {
            title: app.name.clone().into(),
            subtitle: if app.folder.is_empty() {
                "Приложение".into()
            } else {
                app.folder.clone().into()
            },
            kind: "прил.".into(),
            icon: Image::default(),
        });
        targets.push(Target {
            path: app.target.clone(),
            is_file: false,
            is_dir: false,
        });
    }
    if filters.wants_files() {
        for hit in file_hits(catalog, filters, MAX_RESULTS - items.len()) {
            let name = hit
                .path
                .rsplit('\\')
                .next()
                .unwrap_or(&hit.path)
                .to_string();
            items.push(ResultItem {
                title: name.into(),
                subtitle: hit.path.clone().into(),
                kind: if hit.is_dir { "папка" } else { "файл" }.into(),
                icon: Image::default(),
            });
            targets.push(Target {
                path: hit.path,
                is_file: true,
                is_dir: hit.is_dir,
            });
        }
    }
    (items, targets)
}

/// Filter buttons with the state taken from the query line, so typed filters light
/// up their buttons too.
fn show_chips(ui: &Overlay, text: &str) {
    let chips: Vec<ChipItem> = filters::CHIPS
        .iter()
        .map(|chip| ChipItem {
            label: chip.label.into(),
            active: filters::chip_active(text, chip),
        })
        .collect();
    ui.set_chips(ModelRc::new(VecModel::from(chips)));
}

fn show_overlay(ui: &Overlay) {
    if ui.window().is_visible() {
        let _ = ui.hide();
        return;
    }
    ui.invoke_reset();
    show_chips(ui, "");
    GENERATION.with(|g| g.set(g.get() + 1));
    RESULTS.with(|r| r.borrow().set_vec(Vec::new()));
    let _ = ui.show();
    win::apply_glass(ui.window());
    win::place(ui.window());
    win::bring_to_front(ui.window());
    ui.invoke_focus_input();
}

/// Puts the icons of a search into its rows. The whole model is replaced, because the
/// software renderer does not repaint an image changed through `set_row_data`.
fn apply_icons(generation: u64, icons: &[Option<Arc<icons::Icon>>]) {
    if GENERATION.with(Cell::get) != generation {
        return;
    }
    RESULTS.with(|results| {
        let model = results.borrow();
        let items: Vec<ResultItem> = model
            .iter()
            .zip(icons.iter().chain(std::iter::repeat(&None)))
            .map(|(mut item, icon)| {
                if let Some(icon) = icon {
                    let pixels = SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(
                        &icon.rgba,
                        icon.width,
                        icon.height,
                    );
                    item.icon = Image::from_rgba8_premultiplied(pixels);
                }
                item
            })
            .collect();
        model.set_vec(items);
    });
}

fn request_icons(icons: &Sender<icons::Request>, targets: &[Target]) {
    let _ = icons.send(icons::Request {
        generation: GENERATION.with(Cell::get),
        items: targets
            .iter()
            .map(|target| (target.path.clone(), target.is_dir))
            .collect(),
    });
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // A second start, for example from the Start menu while autostart already runs the
    // app, opens the search of the running copy instead.
    let Some(instance) = win::single_instance() else {
        return Ok(());
    };

    // The OpenGL renderer draws nothing into a transparent frameless window on Windows,
    // the software renderer does. SLINT_BACKEND set by the user still wins.
    if std::env::var_os("SLINT_BACKEND").is_none() {
        slint::BackendSelector::new()
            .backend_name("winit".into())
            .renderer_name("software".into())
            .select()?;
    }

    let history_path = data_dir().join("history.bin");
    let catalog = Arc::new(Mutex::new(Catalog {
        apps: installed_apps(),
        files: None,
        history: History::load(&history_path),
        history_path,
        access: AccessChecker::current_user()
            .inspect_err(|e| eprintln!("Simple Search: access checks unavailable ({e})"))
            .ok(),
    }));

    let ui = Overlay::new()?;
    let tray = Tray::new()?;
    let targets: Rc<RefCell<Vec<Target>>> = Rc::default();
    ui.set_results(ModelRc::from(RESULTS.with(|r| r.borrow().clone())));

    let weak = ui.as_weak();
    let icon_requests = icons::spawn(move |generation, icons| {
        let _ = weak.upgrade_in_event_loop(move |_| apply_icons(generation, &icons));
    });

    {
        let catalog = catalog.clone();
        let weak = ui.as_weak();
        std::thread::spawn(move || {
            let home = std::env::var_os("USERPROFILE").map(PathBuf::from);
            let started = std::time::Instant::now();
            let index = home.map(|h| build_index(&[h], Source::Walk).0);
            let count = index.as_ref().map_or(0, Index::len);
            catalog.lock().unwrap().files = index;
            let status = format!(
                "файлов в индексе: {count}, построен за {:.1} с",
                started.elapsed().as_secs_f32()
            );
            let _ = weak.upgrade_in_event_loop(move |ui| ui.set_status(status.into()));
        });
    }
    ui.set_status("индексирую профиль...".into());

    {
        let catalog = catalog.clone();
        let targets = targets.clone();
        let weak = ui.as_weak();
        ui.on_query_changed(move |text| {
            let filters = filters::parse(&text, unix_now());
            if let Some(ui) = weak.upgrade() {
                ui.set_hint(if filters.is_active() {
                    filters.describe().into()
                } else {
                    Default::default()
                });
                show_chips(&ui, &text);
            }
            let (items, found) = search(&catalog.lock().unwrap(), &filters);
            GENERATION.with(|g| g.set(g.get() + 1));
            RESULTS.with(|r| r.borrow().set_vec(items));
            request_icons(&icon_requests, &found);
            *targets.borrow_mut() = found;
        });
    }
    {
        let catalog = catalog.clone();
        let targets = targets.clone();
        let weak = ui.as_weak();
        ui.on_activate(move |row, reveal| {
            if let Some(target) = targets.borrow().get(row as usize) {
                open(target, reveal);
                let mut catalog = catalog.lock().unwrap();
                catalog.history.record_open(&target.path);
                let _ = catalog.history.save(&catalog.history_path);
            }
            if let Some(ui) = weak.upgrade() {
                let _ = ui.hide();
            }
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_chip_clicked(move |index| {
            let (Some(ui), Some(chip)) = (weak.upgrade(), filters::CHIPS.get(index as usize))
            else {
                return;
            };
            let line = filters::toggle_chip(&ui.get_query(), chip);
            ui.set_query(line.as_str().into());
            ui.set_selected(0);
            ui.invoke_focus_input();
            ui.invoke_caret_to_end(line.len() as i32);
            ui.invoke_query_changed(line.into());
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_dismiss(move || {
            if let Some(ui) = weak.upgrade() {
                let _ = ui.hide();
            }
        });
    }
    {
        let weak = ui.as_weak();
        tray.on_open_search(move || {
            if let Some(ui) = weak.upgrade() {
                show_overlay(&ui);
            }
        });
    }
    tray.on_quit(|| {
        let _ = slint::quit_event_loop();
    });

    let on_start = ui.as_weak();
    instance.on_show(move || {
        let _ = on_start.upgrade_in_event_loop(|ui| {
            if ui.window().is_visible() {
                win::bring_to_front(ui.window());
            } else {
                show_overlay(&ui);
            }
        });
    });

    let on_hotkey = ui.as_weak();
    let on_foreground = ui.as_weak();
    match win::listen(
        move || {
            let _ = on_hotkey.upgrade_in_event_loop(|ui| show_overlay(&ui));
        },
        // Another window becoming active closes the overlay, like a menu.
        move || {
            let _ = on_foreground.upgrade_in_event_loop(|ui| {
                if ui.window().is_visible() && !win::is_foreground(ui.window()) {
                    let _ = ui.hide();
                }
            });
        },
    ) {
        Ok(()) => println!("Simple Search: Ctrl+Alt+Space opens the search"),
        Err(e) => win::warn(&format!(
            "Сочетание Ctrl+Alt+Space уже занято другой программой ({e}).\n\
             Поиск открывается щелчком по значку Simple Search в трее."
        )),
    }

    tray.show()?;
    slint::run_event_loop_until_quit()?;
    Ok(())
}
