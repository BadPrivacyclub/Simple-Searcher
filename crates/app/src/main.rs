//! Simple Search prototype: tray icon, Ctrl+Alt+Space overlay with apps and files.

mod win;

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use simplesearcher::{build_index, installed_apps, search_apps, App, Index, Query, Source};
use slint::{ComponentHandle, ModelRc, VecModel};

slint::include_modules!();

const MAX_APPS: usize = 4;
const MAX_RESULTS: usize = 8;

/// What a result row opens.
#[derive(Clone)]
enum Target {
    App(String),
    File(String),
}

struct Catalog {
    apps: Vec<App>,
    files: Option<Index>,
}

fn open(target: &Target, reveal: bool) {
    let mut command = std::process::Command::new("explorer");
    match (target, reveal) {
        (Target::File(path), true) => command.arg(format!("/select,{path}")),
        (Target::File(path), false) | (Target::App(path), _) => command.arg(path),
    };
    let _ = command.spawn();
}

fn search(catalog: &Catalog, text: &str) -> (Vec<ResultItem>, Vec<Target>) {
    let mut items = Vec::new();
    let mut targets = Vec::new();
    for (app, _) in search_apps(&catalog.apps, text, None, MAX_APPS) {
        items.push(ResultItem {
            title: app.name.clone().into(),
            subtitle: if app.folder.is_empty() {
                "Приложение".into()
            } else {
                app.folder.clone().into()
            },
            kind: "прил.".into(),
        });
        targets.push(Target::App(app.target.clone()));
    }
    if let Some(index) = &catalog.files {
        let mut query = Query::new(text);
        query.limit = MAX_RESULTS - items.len();
        for hit in index.search(&query) {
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
            });
            targets.push(Target::File(hit.path));
        }
    }
    (items, targets)
}

fn show_overlay(ui: &Overlay) {
    if ui.window().is_visible() {
        let _ = ui.hide();
        return;
    }
    ui.invoke_reset();
    ui.set_results(ModelRc::new(VecModel::<ResultItem>::default()));
    let _ = ui.show();
    win::apply_glass(ui.window());
    win::place(ui.window());
    win::bring_to_front(ui.window());
    ui.invoke_focus_input();
}

fn main() -> Result<(), slint::PlatformError> {
    // The OpenGL renderer draws nothing into a transparent frameless window on Windows,
    // the software renderer does. SLINT_BACKEND set by the user still wins.
    if std::env::var_os("SLINT_BACKEND").is_none() {
        std::env::set_var("SLINT_BACKEND", "winit-software");
    }
    let catalog = Arc::new(Mutex::new(Catalog {
        apps: installed_apps(),
        files: None,
    }));

    let ui = Overlay::new()?;
    let tray = Tray::new()?;
    let targets: Rc<std::cell::RefCell<Vec<Target>>> = Rc::default();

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
            let Some(ui) = weak.upgrade() else {
                return;
            };
            let (items, found) = search(&catalog.lock().unwrap(), &text);
            *targets.borrow_mut() = found;
            ui.set_results(ModelRc::new(VecModel::from(items)));
        });
    }
    {
        let targets = targets.clone();
        let weak = ui.as_weak();
        ui.on_activate(move |row, reveal| {
            if let Some(target) = targets.borrow().get(row as usize) {
                open(target, reveal);
            }
            if let Some(ui) = weak.upgrade() {
                let _ = ui.hide();
            }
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

    let weak = ui.as_weak();
    match win::listen_hotkey(move || {
        let _ = weak.upgrade_in_event_loop(|ui| show_overlay(&ui));
    }) {
        Ok(()) => println!("Simple Search: Ctrl+Alt+Space opens the search"),
        Err(e) => eprintln!("Simple Search: hotkey unavailable ({e}), use the tray icon"),
    }

    tray.show()?;
    slint::run_event_loop_until_quit()
}
