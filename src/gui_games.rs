//! 3.1.0+ Game Screenshots tab. A child module of `gui`, so it works
//! directly on `App`'s fields. Scan / Apply / Undo reuse `ops` and `Plan`.

use super::v3::{dest_text, dot_label, recent_menu};
use super::*;
use organimizer::filetypes::{Filter, TypeGroup};
use organimizer::game_template::{
    self, DEFAULT_FILENAME_TEMPLATE, DEFAULT_FOLDER_TEMPLATE, FILENAME_TOKEN_LEGEND, FOLDER_TOKEN_LEGEND,
};
use organimizer::settings::push_recent;
use organimizer::steam::{self, Confidence, FolderOptions, GameCache, Row};
use std::collections::HashMap;
use std::sync::mpsc;

#[derive(Clone, Copy, PartialEq, Eq)]
enum GameJob {
    Scan,
    Apply,
    Undo,
    Lookup,
}

struct GameWorker {
    rx: Receiver<GameMsg>,
    cancel: Arc<AtomicBool>,
    kind: GameJob,
}

enum GameMsg {
    Progress {
        text: String,
        frac: f32,
    },
    Scanned {
        root: PathBuf,
        rows: Vec<Row>,
        names: GameCache,
        skipped: Vec<PathBuf>,
        errors: Vec<(PathBuf, String)>,
        cancelled: bool,
        cache_err: Option<String>,
    },
    Name {
        id: u32,
        result: Result<Option<String>, String>,
    },
    LookupDone,
    Applied(RunReport),
    Undone(UndoReport),
}

enum GameConfirm {
    Apply,
    Undo { log: PathBuf, moves: usize, started: String },
    DeleteCatalog { id: u32, name: String },
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum CatalogSort {
    Id,
    #[default]
    Name,
    Source,
}

#[derive(Default)]
pub(super) struct GameState {
    rows: Vec<Row>,
    root: Option<PathBuf>,
    plan: Option<Plan>,
    plan_dirty: bool,
    worker: Option<GameWorker>,
    lookup: Option<GameWorker>,
    pub progress: (String, f32),
    pub status: String,
    skipped: Vec<PathBuf>,
    errors: Vec<(PathBuf, String)>,
    report: Option<RunReport>,
    undo_report: Option<UndoReport>,
    confirm: Option<GameConfirm>,
    undo_cache: (String, Option<PathBuf>),
    /// Cached Steam id → entry (session copy of steam-games.json).
    names: GameCache,
    cache_err: Option<String>,
    edit_open: bool,
    /// Draft names in the "Edit game names" view (id → text).
    edit_draft: Vec<(u32, String)>,
    lookup_status: String,
    filter: String,
    catalog_open: bool,
    catalog_filter: String,
    catalog_sort: CatalogSort,
    /// `false` (the default) = ascending.
    catalog_sort_desc: bool,
    /// Inline rename in the catalog: app id and the draft text.
    catalog_edit: Option<(u32, String)>,
}

impl GameState {
    pub fn busy(&self) -> bool {
        self.worker.is_some() || self.lookup.is_some()
    }
    pub fn moving(&self) -> bool {
        matches!(self.worker.as_ref().map(|w| w.kind), Some(GameJob::Apply | GameJob::Undo))
    }
}

fn spawn_game<F>(ctx: &egui::Context, kind: GameJob, f: F) -> GameWorker
where
    F: FnOnce(Sender<GameMsg>, Arc<AtomicBool>, egui::Context) + Send + 'static,
{
    let (tx, rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let c2 = cancel.clone();
    let ctx2 = ctx.clone();
    std::thread::spawn(move || {
        f(tx, c2, ctx2.clone());
        ctx2.request_repaint();
    });
    GameWorker { rx, cancel, kind }
}

impl App {
    fn games_root(&self) -> PathBuf {
        PathBuf::from(self.s.games.source.trim())
    }

    fn games_cache_path(&self) -> Option<PathBuf> {
        self.ini_path.as_ref().map(|p| steam::cache_path_beside_ini(p)).or_else(steam::cache_path)
    }

    fn games_opts(&self) -> FolderOptions {
        FolderOptions {
            rename_only: self.s.games.rename_only,
            in_place: self.s.games.in_place,
            dest: PathBuf::from(self.s.games.dest.trim()),
            game_folder: self.s.games.game_folder,
            date_prefix: self.s.games.date_prefix,
            year_folder: self.s.games.year_folder,
            month_folder: self.s.games.month_folder,
            filename_template: self.s.games.filename_template.clone(),
            folder_template: self.s.games.folder_template.clone(),
            standardize_extensions: self.s.standardize_extensions,
        }
    }

    fn games_dest_problem(&self) -> Option<String> {
        if self.s.games.rename_only || self.s.games.in_place {
            return None;
        }
        let d = self.s.games.dest.trim();
        if d.is_empty() {
            return Some("Choose a destination folder, or switch to “Inside source folder”.".into());
        }
        let p = PathBuf::from(d);
        if let Some(r) = self.blocked_reason(&p) {
            return Some(r);
        }
        if !p.is_dir() {
            return Some(format!("{} does not exist (or is not a folder).", p.display()));
        }
        None
    }

    pub(super) fn games_set_source(&mut self, p: &Path) {
        let p = if p.is_file() { p.parent().map(Path::to_path_buf).unwrap_or_default() } else { p.to_path_buf() };
        if self.reject_if_blocked(&p) {
            return;
        }
        self.s.games.source = p.to_string_lossy().into_owned();
        push_recent(&mut self.s.games.recent, &self.s.games.source);
        self.games.status = format!("Selected {} — click Scan to analyze it.", p.display());
        self.status = self.games.status.clone();
        self.save_settings();
    }

    pub(super) fn games_browse(&mut self) {
        let mut dlg = rfd::FileDialog::new().set_title("Choose a folder with Steam screenshots");
        let cur = self.games_root();
        if cur.is_dir() {
            dlg = dlg.set_directory(&cur);
        }
        if let Some(p) = dlg.pick_folder() {
            self.games_set_source(&p);
        }
    }

    pub(super) fn games_undo_log(&mut self) -> Option<PathBuf> {
        let key = self.s.games.source.trim().to_string();
        if self.games.undo_cache.0 != key {
            let root = self.games_root();
            let found = if key.is_empty() || !root.is_dir() { None } else { ops::find_latest_log(&root) };
            self.games.undo_cache = (key, found);
        }
        self.games.undo_cache.1.clone()
    }

    pub(super) fn games_request_undo(&mut self, log: PathBuf, moves: usize, started: String) {
        self.games.confirm = Some(GameConfirm::Undo { log, moves, started });
    }

    fn games_after_disk_change(&mut self) {
        self.games.rows.clear();
        self.games.plan = None;
        self.games.undo_cache.0 = "\0".into();
        self.scan_cache = None;
        self.invalidate_undo_cache();
    }

    pub(super) fn games_reset(&mut self) {
        if let Some(w) = self.games.worker.take() {
            w.cancel.store(true, Ordering::Relaxed);
        }
        if let Some(w) = self.games.lookup.take() {
            w.cancel.store(true, Ordering::Relaxed);
        }
        self.games = GameState::default();
    }

    fn games_rebuild_plan(&mut self) {
        self.games.plan_dirty = false;
        let Some(root) = self.games.root.clone() else {
            self.games.plan = None;
            return;
        };
        self.games.plan = Some(steam::build_plan(&root, &self.games.rows, &self.games_opts()));
        let n =
            self.games.plan.as_ref().map(|p| p.items.iter().filter(|i| i.status == Status::Move).count()).unwrap_or(0);
        let amber = self.games.rows.iter().filter(|r| r.confidence == Confidence::Medium).count();
        if n == 0 && !self.games.rows.is_empty() {
            self.games.status = "Already organized, nothing to change.".into();
        } else if !self.games.rows.is_empty() {
            self.games.status = format!(
                "{} Steam screenshot{} — {n} would be renamed.{extra}",
                self.games.rows.len(),
                if self.games.rows.len() == 1 { "" } else { "s" },
                extra = if amber > 0 {
                    format!(" {amber} still need a game name (amber, unticked).")
                } else {
                    String::new()
                }
            );
        }
        self.status = self.games.status.clone();
    }

    fn games_apply_name(&mut self, id: u32, name: String) {
        let name = name.trim().to_string();
        if name.is_empty() {
            return;
        }
        steam::set_user_name(&mut self.games.names, id, &name);
        let saved = self.games.names.get(&id).map(|e| e.name.clone()).unwrap_or(name);
        for r in &mut self.games.rows {
            if r.shot.app_id == id {
                r.game = saved.clone();
                r.confidence = Confidence::High;
                r.include = true;
                r.why = format!("Name you typed for Steam app {id}");
            }
        }
        self.games_save_cache();
        self.games.plan_dirty = true;
    }

    fn games_save_cache(&mut self) {
        if let Some(path) = self.games_cache_path()
            && let Err(e) = steam::save_cache(&path, &self.games.names)
        {
            self.games.cache_err = Some(e);
        }
    }

    fn games_reload_cache(&mut self) {
        if let Some(path) = self.games_cache_path() {
            match steam::load_cache(&path) {
                Ok(c) => {
                    self.games.names = c;
                    self.games.cache_err = None;
                }
                Err(e) => self.games.cache_err = Some(e),
            }
        }
    }

    pub(super) fn games_open_catalog(&mut self) {
        self.games_reload_cache();
        self.games.catalog_open = true;
        self.games.catalog_edit = None;
    }

    fn games_start_lookup(&mut self, ctx: &egui::Context, ids: Vec<u32>) {
        if ids.is_empty() {
            return;
        }
        if let Some(w) = self.games.lookup.take() {
            w.cancel.store(true, Ordering::Relaxed);
        }
        let n = ids.len();
        self.games.lookup_status = format!("Looking up {n} game name{} on Steam…", if n == 1 { "" } else { "s" });
        self.games.lookup = Some(spawn_game(ctx, GameJob::Lookup, move |tx, cancel, ctx| {
            let mut first = true;
            for id in ids {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                if !first {
                    std::thread::sleep(steam::REQUEST_GAP);
                }
                first = false;
                let result = steam::fetch_game_name(id);
                let _ = tx.send(GameMsg::Name { id, result });
                ctx.request_repaint();
            }
            let _ = tx.send(GameMsg::LookupDone);
        }));
    }

    fn games_scan(&mut self, ctx: &egui::Context) {
        let root = self.games_root();
        if self.s.games.source.trim().is_empty() || !root.is_dir() {
            self.dialog = Some(Dialog::Message {
                title: "Choose a folder".into(),
                text: "Choose an existing folder with Steam screenshots first (Browse… or drop a folder).".into(),
            });
            return;
        }
        if self.reject_if_blocked(&root) {
            return;
        }
        if let Some(w) = self.games.worker.take() {
            w.cancel.store(true, Ordering::Relaxed);
        }
        if let Some(w) = self.games.lookup.take() {
            w.cancel.store(true, Ordering::Relaxed);
        }
        let src = self.s.games.source.clone();
        push_recent(&mut self.s.games.recent, &src);
        self.save_settings();
        let recursive = self.s.games.include_subfolders;
        let bl = self.s.blacklist.clone();
        let filter = Filter::for_group(TypeGroup::Images, "", "");
        let cache_path = self.games_cache_path();
        self.games.report = None;
        self.games.undo_report = None;
        self.games.status = format!("Scanning {}…", root.display());
        self.status = self.games.status.clone();
        self.games.worker = Some(spawn_game(ctx, GameJob::Scan, move |tx, cancel, ctx| {
            let mut t = Ticker::new();
            let res = scan::scan_filtered(&root, recursive, &filter, &bl, &cancel, &mut |n, p| {
                if t.due() {
                    let _ = tx
                        .send(GameMsg::Progress { text: format!("Scanning… {n} files  {}", p.display()), frac: 0.0 });
                    ctx.request_repaint();
                }
            });
            let cancelled = cancel.load(Ordering::Relaxed);
            let mut cache_err = None;
            let names = match cache_path {
                Some(p) => match steam::load_cache(&p) {
                    Ok(m) => m,
                    Err(e) => {
                        cache_err = Some(e);
                        HashMap::new()
                    }
                },
                None => HashMap::new(),
            };
            let rows = steam::analyze_files(&res.files, &names);
            let _ = tx.send(GameMsg::Scanned {
                root,
                rows,
                names,
                skipped: res.skipped_dirs,
                errors: res.errors,
                cancelled,
                cache_err,
            });
        }));
    }

    fn games_start_apply(&mut self, ctx: &egui::Context) {
        if self.games.plan_dirty {
            self.games_rebuild_plan();
        }
        let Some(plan) = self.games.plan.clone() else { return };
        if let Some(w) = self.games.lookup.take() {
            w.cancel.store(true, Ordering::Relaxed);
        }
        self.save_settings();
        self.games.status =
            if self.s.games.rename_only { "Renaming files…".into() } else { "Moving files…".into() };
        self.status = self.games.status.clone();
        let keep_dates = self.s.keep_original_dates;
        self.games.worker = Some(spawn_game(ctx, GameJob::Apply, move |tx, cancel, ctx| {
            let mut t = Ticker::new();
            let rep = ops::execute_with(
                &plan,
                &cancel,
                &mut |i, n, p| {
                    if t.due() {
                        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        let _ = tx.send(GameMsg::Progress {
                            text: format!("Moving {i} / {n}  {name}"),
                            frac: if n == 0 { 1.0 } else { i as f32 / n as f32 },
                        });
                        ctx.request_repaint();
                    }
                },
                keep_dates,
            );
            let _ = tx.send(GameMsg::Applied(rep));
        }));
    }

    fn games_start_undo(&mut self, ctx: &egui::Context, log: PathBuf) {
        self.games.status = "Undoing the last run…".into();
        self.status = self.games.status.clone();
        let keep_dates = self.s.keep_original_dates;
        self.games.worker = Some(spawn_game(ctx, GameJob::Undo, move |tx, _cancel, ctx| {
            let mut t = Ticker::new();
            let rep = ops::undo_with(
                &log,
                &mut |i, n| {
                    if t.due() {
                        let _ = tx.send(GameMsg::Progress {
                            text: format!("Restoring {i} / {n}"),
                            frac: if n == 0 { 1.0 } else { i as f32 / n as f32 },
                        });
                        ctx.request_repaint();
                    }
                },
                keep_dates,
            );
            let _ = tx.send(GameMsg::Undone(rep));
        }));
    }

    pub(super) fn games_poll(&mut self, ctx: &egui::Context) {
        self.poll_one_game_worker(ctx, false);
        self.poll_one_game_worker(ctx, true);
        if self.games.plan_dirty {
            self.games_rebuild_plan();
        }
    }

    fn poll_one_game_worker(&mut self, ctx: &egui::Context, lookup: bool) {
        let rx_empty = if lookup {
            self.games.lookup.as_ref().map(|w| w.rx.try_iter().collect::<Vec<_>>())
        } else {
            self.games.worker.as_ref().map(|w| w.rx.try_iter().collect::<Vec<_>>())
        };
        let Some(msgs) = rx_empty else { return };
        if msgs.is_empty() {
            return;
        }
        let mut finished = false;
        let mut start_lookup: Option<Vec<u32>> = None;
        let mut looked = 0usize;
        let mut failed = 0usize;
        for m in msgs {
            match m {
                GameMsg::Progress { text, frac } => {
                    self.games.progress = (text.clone(), frac);
                    self.status = text;
                }
                GameMsg::Scanned { root, rows, names, skipped, errors, cancelled, cache_err } => {
                    finished = true;
                    self.games.root = Some(root);
                    self.games.rows = rows;
                    self.games.names = names;
                    self.games.skipped = skipped;
                    self.games.errors = errors;
                    self.games.cache_err = cache_err;
                    self.games.report = None;
                    if cancelled {
                        self.games.status = "Scan cancelled.".into();
                    } else if self.games.rows.is_empty() {
                        self.games.status = "No Steam screenshots in this folder (only image files named like 270880_20261121133319_1.png are picked up).".into();
                    }
                    self.games.plan_dirty = true;
                    let wanted: Vec<u32> = self.games.rows.iter().map(|r| r.shot.app_id).collect();
                    let ids = steam::uncached_ids(&wanted, &self.games.names);
                    if !cancelled {
                        start_lookup = Some(ids);
                    }
                    self.status = self.games.status.clone();
                }
                GameMsg::Name { id, result } => match result {
                    Ok(Some(name)) if !name.trim().is_empty() => {
                        looked += 1;
                        if steam::set_steam_name(&mut self.games.names, id, &name) {
                            for r in &mut self.games.rows {
                                if r.shot.app_id == id {
                                    r.game = steam::sanitize_game_name(&name);
                                    r.confidence = Confidence::High;
                                    r.include = true;
                                    r.why = format!("Name from Steam's store listing (app {id})");
                                }
                            }
                            self.games.plan_dirty = true;
                        }
                        self.games_save_cache();
                    }
                    Ok(Some(_)) | Ok(None) => {
                        failed += 1;
                        for r in &mut self.games.rows {
                            if r.shot.app_id == id && r.game.is_empty() {
                                r.why = format!("Steam has no store listing for app {id} — type a name");
                            }
                        }
                    }
                    Err(e) => {
                        failed += 1;
                        for r in &mut self.games.rows {
                            if r.shot.app_id == id && r.game.is_empty() {
                                r.why = format!("Could not look up Steam app {id}: {e}");
                            }
                        }
                    }
                },
                GameMsg::LookupDone => {
                    finished = true;
                    self.games.lookup_status.clear();
                }
                GameMsg::Applied(rep) => {
                    finished = true;
                    self.games.report = Some(rep);
                    self.games.status = {
                        let r = self.games.report.as_ref().unwrap();
                        let dates = date_warning_suffix(r.warnings.len());
                        if r.errors.is_empty() {
                            format!("Done. {} files moved or renamed.{dates} Click Scan to check the result.", r.moved)
                        } else {
                            format!("Finished with {} errors ({} files moved).{dates}", r.errors.len(), r.moved)
                        }
                    };
                    self.status = self.games.status.clone();
                    self.games_after_disk_change();
                }
                GameMsg::Undone(rep) => {
                    finished = true;
                    self.games.undo_report = Some(rep);
                    self.games.status = {
                        let r = self.games.undo_report.as_ref().unwrap();
                        format!(
                            "Undo: {} files restored.{} Click Scan to check the result.",
                            r.restored,
                            date_warning_suffix(r.warnings.len())
                        )
                    };
                    self.status = self.games.status.clone();
                    self.games_after_disk_change();
                }
            }
        }
        if looked > 0 || failed > 0 {
            self.games.lookup_status = format!(
                "Steam lookup: {looked} name{} found{}.",
                if looked == 1 { "" } else { "s" },
                if failed > 0 { format!(", {failed} unknown") } else { String::new() }
            );
        }
        if finished {
            if lookup {
                self.games.lookup = None;
                if self.games.lookup_status.is_empty() && failed == 0 && looked == 0 {
                    // cancelled or nothing to say
                }
            } else {
                self.games.worker = None;
                self.games.progress = (String::new(), 0.0);
            }
        }
        if let Some(ids) = start_lookup
            && !ids.is_empty()
        {
            self.games_start_lookup(ctx, ids);
        }
    }

    pub(super) fn games_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.games.plan_dirty {
            self.games_rebuild_plan();
        }
        self.games_action_bar(ui, ctx);
        self.games_setup(ui, ctx);
        egui::CentralPanel::default_margins().show(ui, |ui| {
            self.games_table(ui);
        });
    }

    fn games_setup(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let fs = self.s.font_size;
        let moving = self.games.moving() || self.locked();
        egui::Panel::top("games-setup").show(ui, |ui| {
            ui.add_space(6.0);
            ui.add_enabled_ui(!moving, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("1").strong().color(accent(ui)));
                    ui.label(RichText::new("Source").strong());
                    if ui.button("📂 Browse…").on_hover_text("Folder with Steam screenshots").clicked() {
                        self.games_browse();
                    }
                    let src = self.s.games.source.clone();
                    let w = (ui.available_width() - fs * 25.0).max(fs * 10.0);
                    ui.add(
                        egui::TextEdit::singleline(&mut self.s.games.source)
                            .hint_text("…or drop a folder here")
                            .desired_width(w),
                    );
                    if let Some(p) = recent_menu(ui, &self.s.games.recent) {
                        self.games_set_source(Path::new(&p));
                    }
                    self.star_button(ui, &src);
                    ui.checkbox(&mut self.s.games.include_subfolders, "Include subfolders");
                    let scanning = matches!(self.games.worker.as_ref().map(|w| w.kind), Some(GameJob::Scan));
                    if scanning {
                        if ui.button("⏹ Stop").clicked()
                            && let Some(w) = &self.games.worker
                        {
                            w.cancel.store(true, Ordering::Relaxed);
                        }
                    } else {
                        let label = if self.games.root.is_some() { "↻ Rescan" } else { "🔍 Scan" };
                        let btn = egui::Button::new(RichText::new(label).strong());
                        if ui
                            .add_enabled(!self.games.moving(), btn)
                            .on_hover_text("Read the folder and propose new names (nothing is changed)")
                            .clicked()
                        {
                            self.games_scan(ctx);
                        }
                    }
                });
                let src = self.games_root();
                if !self.s.games.source.trim().is_empty() {
                    if let Some(r) = self.blocked_reason(&src) {
                        ui.label(RichText::new(r).color(red()).small());
                    } else if !src.is_dir() {
                        ui.label(RichText::new("Folder does not exist").color(red()).small());
                    }
                }
                ui.horizontal(|ui| {
                    ui.label(RichText::new("2").strong().color(accent(ui)));
                    ui.label(RichText::new("Mode").strong());
                    let before = self.s.games.rename_only;
                    ui.radio_value(&mut self.s.games.rename_only, true, RichText::new("Rename only").strong())
                        .on_hover_text("Rename each screenshot where it is. No folders are created or moved.");
                    ui.radio_value(&mut self.s.games.rename_only, false, RichText::new("Full sort").strong())
                        .on_hover_text("Optionally put screenshots into folders from the folder template (default: {YYYY}_{MM} {game}).");
                    if before != self.s.games.rename_only {
                        self.save_settings();
                        self.games.plan_dirty = true;
                    }
                    let hint = if self.s.games.rename_only {
                        "files are renamed in their own folders"
                    } else {
                        "optional folders from the template"
                    };
                    ui.label(RichText::new(hint).weak());
                });
                if !self.s.games.rename_only {
                    ui.horizontal(|ui| {
                        ui.add_space(fs * 1.2);
                        ui.label(RichText::new("Destination").strong());
                        let before = (self.s.games.in_place, self.s.games.dest.clone());
                        ui.radio_value(&mut self.s.games.in_place, true, "Inside source folder")
                            .on_hover_text("Build game folders inside the scanned folder");
                        ui.radio_value(&mut self.s.games.in_place, false, "Choose a destination")
                            .on_hover_text("Move the renamed screenshots into a folder you pick");
                        if !self.s.games.in_place {
                            ui.add(
                                egui::TextEdit::singleline(&mut self.s.games.dest)
                                    .desired_width(fs * 16.0)
                                    .hint_text("destination folder"),
                            );
                            if ui.small_button("…").on_hover_text("Browse").clicked()
                                && let Some(p) = rfd::FileDialog::new().set_title("Destination folder").pick_folder()
                            {
                                if let Some(r) = self.blocked_reason(&p) {
                                    self.dialog = Some(Dialog::Message { title: "Folder not allowed".into(), text: r });
                                } else {
                                    self.s.games.dest = p.to_string_lossy().into_owned();
                                }
                            }
                        }
                        if before != (self.s.games.in_place, self.s.games.dest.clone()) {
                            self.save_settings();
                            self.games.plan_dirty = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.add_space(fs * 1.2);
                        ui.label(RichText::new("Folders").strong());
                        let before = (self.s.games.game_folder, self.s.games.date_prefix);
                        ui.checkbox(&mut self.s.games.game_folder, "Game folder")
                            .on_hover_text("Include the game name in the folder (on by default). Edits the folder template.");
                        ui.checkbox(&mut self.s.games.date_prefix, "Date prefix").on_hover_text(
                            "Prefix the folder with {YYYY}_{MM} so names sort by date in Explorer, e.g. 2026_11 American Truck Simulator (on by default). Edits the folder template.",
                        );
                        if before != (self.s.games.game_folder, self.s.games.date_prefix) {
                            self.s.games.folder_template = game_template::folder_template_from_flags(
                                self.s.games.game_folder,
                                self.s.games.date_prefix,
                            );
                            if self.s.games.date_prefix {
                                self.s.games.year_folder = false;
                                self.s.games.month_folder = false;
                            }
                            self.save_settings();
                            self.games.plan_dirty = true;
                        }
                    });
                    self.games_folder_template_row(ui, fs);
                }
                self.games_filename_template_row(ui, fs);
                if let Some(p) = self.games_dest_problem() {
                    ui.label(RichText::new(p).color(red()).small());
                }
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Names").strong());
                    if self.games.lookup.is_some() {
                        ui.add(egui::Spinner::new());
                        ui.label(RichText::new(&self.games.lookup_status).weak().small());
                    } else if !self.games.lookup_status.is_empty() {
                        ui.label(RichText::new(&self.games.lookup_status).weak().small());
                    } else {
                        ui.label(
                            RichText::new("Game names come from Steam's public store listing, or a name you type.")
                                .weak()
                                .small(),
                        );
                    }
                    if ui
                        .button("Game catalog…")
                        .on_hover_text(
                            "Browse every game in steam-games.json — available even when no folder is scanned",
                        )
                        .clicked()
                    {
                        self.games_open_catalog();
                    }
                    if ui
                        .button("Edit game names…")
                        .on_hover_text(
                            "List the Steam app IDs found in this folder and edit the names saved in steam-games.json",
                        )
                        .clicked()
                    {
                        self.games_open_editor();
                    }
                    if let Some(e) = &self.games.cache_err {
                        ui.label(RichText::new(e).color(amber()).small());
                    }
                });
            });
            ui.add_space(4.0);
        });
    }

    fn games_filename_template_row(&mut self, ui: &mut egui::Ui, fs: f32) {
        ui.horizontal(|ui| {
            ui.add_space(fs * 1.2);
            ui.label(RichText::new("Filename").strong()).on_hover_text(FILENAME_TOKEN_LEGEND);
            let before = self.s.games.filename_template.clone();
            ui.add(
                egui::TextEdit::singleline(&mut self.s.games.filename_template)
                    .id_salt("games-filename-template")
                    .desired_width(fs * 22.0)
                    .font(egui::TextStyle::Monospace)
                    .hint_text(DEFAULT_FILENAME_TEMPLATE),
            );
            if ui
                .small_button("Reset")
                .on_hover_text(format!("Reset to default: {DEFAULT_FILENAME_TEMPLATE}"))
                .clicked()
            {
                self.s.games.filename_template = DEFAULT_FILENAME_TEMPLATE.to_string();
            }
            if before != self.s.games.filename_template {
                self.save_settings();
                self.games.plan_dirty = true;
            }
        });
        ui.horizontal(|ui| {
            ui.add_space(fs * 1.2);
            ui.label(RichText::new("Example").weak().small());
            ui.label(
                RichText::new(game_template::filename_example(&self.s.games.filename_template))
                    .strong()
                    .small()
                    .color(accent(ui)),
            );
        });
        for w in game_template::check_filename_template(&self.s.games.filename_template) {
            ui.horizontal(|ui| {
                ui.add_space(fs * 1.2);
                ui.label(RichText::new(format!("⚠ {w}")).color(amber()).small());
            });
        }
    }

    fn games_folder_template_row(&mut self, ui: &mut egui::Ui, fs: f32) {
        ui.horizontal(|ui| {
            ui.add_space(fs * 1.2);
            ui.label(RichText::new("Template").strong()).on_hover_text(FOLDER_TOKEN_LEGEND);
            let before = self.s.games.folder_template.clone();
            ui.add(
                egui::TextEdit::singleline(&mut self.s.games.folder_template)
                    .id_salt("games-folder-template")
                    .desired_width(fs * 22.0)
                    .font(egui::TextStyle::Monospace)
                    .hint_text(DEFAULT_FOLDER_TEMPLATE),
            );
            if ui
                .small_button("Reset")
                .on_hover_text(format!("Reset to default: {DEFAULT_FOLDER_TEMPLATE} (Game folder and Date prefix on)"))
                .clicked()
            {
                self.s.games.folder_template = DEFAULT_FOLDER_TEMPLATE.to_string();
                self.s.games.game_folder = true;
                self.s.games.date_prefix = true;
                self.s.games.year_folder = false;
                self.s.games.month_folder = false;
            }
            if before != self.s.games.folder_template {
                if let Some(flags) = game_template::flags_from_folder_template(&self.s.games.folder_template) {
                    self.s.games.game_folder = flags.game;
                    self.s.games.date_prefix = flags.date_prefix;
                    if flags.date_prefix {
                        self.s.games.year_folder = false;
                        self.s.games.month_folder = false;
                    }
                }
                self.save_settings();
                self.games.plan_dirty = true;
            }
        });
        ui.horizontal(|ui| {
            ui.add_space(fs * 1.2);
            ui.label(RichText::new("Example").weak().small());
            ui.label(
                RichText::new(game_template::folder_example(&self.s.games.folder_template))
                    .strong()
                    .small()
                    .color(accent(ui)),
            );
        });
        for w in game_template::check_folder_template(&self.s.games.folder_template) {
            ui.horizontal(|ui| {
                ui.add_space(fs * 1.2);
                ui.label(RichText::new(format!("⚠ {w}")).color(amber()).small());
            });
        }
    }

    fn games_open_editor(&mut self) {
        let mut ids: Vec<u32> = self.games.rows.iter().map(|r| r.shot.app_id).collect();
        ids.sort_unstable();
        ids.dedup();
        self.games.edit_draft = ids
            .into_iter()
            .map(|id| {
                let name = self
                    .games
                    .names
                    .get(&id)
                    .map(|e| e.name.clone())
                    .or_else(|| self.games.rows.iter().find(|r| r.shot.app_id == id).map(|r| r.game.clone()))
                    .unwrap_or_default();
                (id, name)
            })
            .collect();
        self.games.edit_open = true;
    }

    fn games_action_bar(&mut self, ui: &mut egui::Ui, _ctx: &egui::Context) {
        let h = self.s.font_size + 16.0;
        egui::Panel::bottom("games-actions").show(ui, |ui| {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("3").strong().color(accent(ui)));
                if self.games.moving() {
                    let apply = matches!(self.games.worker.as_ref().map(|w| w.kind), Some(GameJob::Apply));
                    let label = if apply { "⏹ Cancel" } else { "Undo running…" };
                    if ui.add_enabled(apply, egui::Button::new(label).min_size(Vec2::new(160.0, h))).clicked()
                        && let Some(w) = &self.games.worker
                    {
                        w.cancel.store(true, Ordering::Relaxed);
                    }
                    return;
                }
                let n = self
                    .games
                    .plan
                    .as_ref()
                    .map(|p| p.items.iter().filter(|i| i.status == Status::Move).count())
                    .unwrap_or(0);
                let stale = self.games.root.is_some() && self.games.root.as_deref() != Some(self.games_root().as_path());
                let problem = if stale {
                    Some("The source folder changed: click Scan / Rescan first".to_string())
                } else {
                    self.games_dest_problem()
                };
                let ok = n > 0 && problem.is_none() && !self.games.moving() && !self.locked();
                let scanned = self.games.plan.is_some();
                let text = match (n, self.s.games.rename_only, scanned) {
                    (0, _, true) => "Already organized, nothing to change".to_string(),
                    (0, _, _) => "✔ Apply".to_string(),
                    (_, true, _) => format!("✔ Apply — rename {n} files"),
                    _ => format!("✔ Apply — rename and sort {n} files"),
                };
                let btn = if ok {
                    egui::Button::new(RichText::new(&text).strong().color(Color32::WHITE)).fill(green().gamma_multiply(0.9))
                } else {
                    egui::Button::new(&text)
                }
                .min_size(Vec2::new(300.0, h));
                let r = ui.add_enabled(ok, btn).on_disabled_hover_text(match &problem {
                    Some(p) => p.clone(),
                    None if scanned && n == 0 => "Already organized, nothing to change".into(),
                    None => "Scan a folder first (nothing to rename yet)".into(),
                });
                if r.clicked() {
                    self.games.confirm = Some(GameConfirm::Apply);
                }
                let log = self.games_undo_log();
                let r = ui.add_enabled(
                    log.is_some() && !self.games.moving() && !self.locked(),
                    egui::Button::new("↩ Undo last run").min_size(Vec2::new(170.0, h)),
                );
                let r = match &log {
                    Some(p) => r.on_hover_text(format!("Moves the files back using {}", p.display())),
                    None => r.on_disabled_hover_text(
                        "No undo log (Organimizer-undo-*.json) in the source folder or beside it",
                    ),
                };
                if r.clicked()
                    && let Some(p) = log
                {
                    match ops::read_log(&p) {
                        Ok(l) => {
                            self.games.confirm =
                                Some(GameConfirm::Undo { moves: l.moves.len(), started: l.started, log: p })
                        }
                        Err(e) => self.games.status = format!("Cannot read undo log: {e}"),
                    }
                }
                if keep_dates_checkbox(ui, &mut self.s.keep_original_dates).changed() {
                    self.save_settings();
                }
                ui.add_space(8.0);
                ui.add(
                    egui::Label::new(
                        RichText::new(
                            "Nothing changes on disk until you click Apply and confirm. Existing files are never overwritten.",
                        )
                        .weak()
                        .small(),
                    )
                    .truncate(),
                );
            });
            ui.add_space(6.0);
        });
    }

    fn games_table(&mut self, ui: &mut egui::Ui) {
        if self.games.rows.is_empty() {
            ui.add_space(30.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(organimizer::about::GAME_SCREENSHOTS_TAB).heading());
                ui.add_space(6.0);
                let text = if let Some(rep) = &self.games.report {
                    format!(
                        "Last run: {} files moved, {} errors.{} Scan again to check the result.",
                        rep.moved,
                        rep.errors.len(),
                        date_warning_suffix(rep.warnings.len())
                    )
                } else if let Some(rep) = &self.games.undo_report {
                    format!(
                        "Undo: {} files restored.{} Scan again to check the result.",
                        rep.restored,
                        date_warning_suffix(rep.warnings.len())
                    )
                } else {
                    "Choose the folder with your Steam screenshots and click Scan.\n\
                     Steam names look like 270880_20261121133319_1.png (app id, date and time, then a number).\n\
                     Only image files with that name are picked up; everything else is left alone.\n\
                     Organimizer looks up the game on Steam (or uses a name you have saved) and proposes\n\
                     names like “American Truck Simulator 20261121 001.png”, with a date-prefixed game folder by default.\n\
                     You check every proposal before anything is renamed."
                        .to_string()
                };
                ui.label(RichText::new(text).weak());
                ui.add_space(10.0);
                if ui
                    .button("Game Screenshots (User Guide)")
                    .on_hover_text("Opens the user guide at the Game Screenshots chapter")
                    .clicked()
                {
                    self.open_guide_page("game-screenshots");
                }
                if let Some(rep) = &self.games.report {
                    for (p, e) in rep.errors.iter().take(20) {
                        ui.label(RichText::new(format!("{}: {e}", p.display())).color(red()).small());
                    }
                }
            });
            return;
        }
        let known = self.games.rows.iter().filter(|r| r.confidence == Confidence::High).count();
        let amber_n = self.games.rows.len() - known;
        ui.horizontal_wrapped(|ui| {
            ui.label(format!("{} screenshots", self.games.rows.len()));
            ui.label(format!("· {known} with a game name"));
            if amber_n > 0 {
                ui.label(
                    RichText::new(format!(
                        "· {amber_n} need{} a name (amber, unticked)",
                        if amber_n == 1 { "s" } else { "" }
                    ))
                    .color(amber()),
                );
            }
            if !self.games.skipped.is_empty() {
                ui.label(
                    RichText::new(format!("· {} blacklisted folders skipped", self.games.skipped.len())).color(amber()),
                );
            }
            if !self.games.errors.is_empty() {
                ui.label(RichText::new(format!("· {} read errors", self.games.errors.len())).color(red()));
            }
        });
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.games.filter).hint_text("Filter by name…").desired_width(220.0),
            );
            ui.label(RichText::new("Type a name in an amber row to save it and include the file.").weak().small());
        });
        let Some(plan) = self.games.plan.as_ref() else { return };
        let root = self.games.root.clone().unwrap_or_default();
        let needle = self.games.filter.to_lowercase();
        let view: Vec<usize> = (0..self.games.rows.len())
            .filter(|&i| {
                if needle.is_empty() {
                    return true;
                }
                let r = &self.games.rows[i];
                let rel = r.source.strip_prefix(&root).map(|p| p.display().to_string()).unwrap_or_default();
                rel.to_lowercase().contains(&needle)
                    || r.game.to_lowercase().contains(&needle)
                    || r.shot.app_id.to_string().contains(&needle)
            })
            .collect();
        let fs = self.s.font_size;
        let row_h = (fs * 1.6).max(22.0);
        let mut toggles: Vec<(usize, bool)> = Vec::new();
        let mut name_edits: Vec<(u32, String)> = Vec::new();
        let rename_only = self.s.games.rename_only;
        let saved = self.s.layout.games_columns.clone();
        let w = |i: usize, d: f32| saved.get(i).copied().filter(|_| saved.len() == 5).unwrap_or(d);
        let mut lefts = [0.0f32; 6];
        egui_extras::TableBuilder::new(ui)
            .id_salt(("games-table", self.layout_gen))
            .striped(true)
            .resizable(true)
            .cell_layout(Layout::left_to_right(Align::Center))
            .column(egui_extras::Column::exact(28.0))
            .column(egui_extras::Column::initial(w(0, 70.0)).at_least(50.0))
            .column(egui_extras::Column::initial(w(1, 200.0)).at_least(120.0).clip(true))
            .column(egui_extras::Column::initial(w(2, 220.0)).at_least(140.0).clip(true))
            .column(egui_extras::Column::initial(w(3, 200.0)).at_least(120.0).clip(true))
            .column(egui_extras::Column::initial(w(4, 80.0)).at_least(50.0))
            .column(egui_extras::Column::remainder().at_least(80.0).clip(true))
            .header(row_h, |mut h| {
                h.col(|ui| {
                    ui.label("");
                });
                let titles = [
                    "Sure?",
                    "Current file",
                    if rename_only { "New name" } else { "New location" },
                    "Game",
                    "App ID",
                    "Notes",
                ];
                for (i, title) in titles.into_iter().enumerate() {
                    lefts[i] = h
                        .col(|ui| {
                            ui.label(RichText::new(title).strong());
                        })
                        .1
                        .rect
                        .left();
                }
            })
            .body(|body| {
                body.rows(row_h, view.len(), |mut row| {
                    let i = view[row.index()];
                    let r = &self.games.rows[i];
                    let it = plan.items.get(i);
                    row.col(|ui| {
                        let mut inc = r.include;
                        if ui.checkbox(&mut inc, "").on_hover_text("Include this file").changed() {
                            toggles.push((i, inc));
                        }
                    });
                    row.col(|ui| {
                        let c = r.confidence;
                        let color = if c == Confidence::High { green() } else { amber() };
                        dot_label(ui, color, c.label()).on_hover_text(
                            "Green = the game name is known (cache or Steam). Amber = type a name; the row stays unticked until you do.",
                        );
                    });
                    row.col(|ui| {
                        let rel = r
                            .source
                            .strip_prefix(&root)
                            .map(|p| p.display().to_string())
                            .unwrap_or_else(|_| r.source.display().to_string());
                        ui.add(egui::Label::new(rel).truncate()).on_hover_text(r.source.display().to_string());
                    });
                    row.col(|ui| match it {
                        Some(it) if it.status == Status::Move || it.status == Status::AlreadySorted => {
                            let t = dest_text(it, &root);
                            let rt = if it.status == Status::AlreadySorted {
                                RichText::new(format!("{t}  (already there)")).weak()
                            } else if it.renamed_for_collision {
                                RichText::new(t).color(amber())
                            } else {
                                RichText::new(t).color(green())
                            };
                            ui.add(egui::Label::new(rt).truncate()).on_hover_text(it.dest_path.display().to_string());
                        }
                        Some(_) if r.game.is_empty() => {
                            ui.label(RichText::new("needs a game name").color(amber()));
                        }
                        Some(it) => {
                            ui.label(RichText::new(it.status.label()).weak());
                        }
                        None => {}
                    });
                    row.col(|ui| {
                        let mut name = r.game.clone();
                        let hint = format!("app {}", r.shot.app_id);
                        let resp = ui.add(
                            egui::TextEdit::singleline(&mut name).hint_text(hint).desired_width(ui.available_width()),
                        );
                        if resp.lost_focus() && name.trim() != r.game.trim() && !name.trim().is_empty() {
                            name_edits.push((r.shot.app_id, name));
                        }
                    });
                    row.col(|ui| {
                        ui.label(r.shot.app_id.to_string());
                    });
                    row.col(|ui| {
                        let mut notes = r.why.clone();
                        if let Some(it) = it {
                            for w in &it.warnings {
                                if !notes.is_empty() {
                                    notes.push(' ');
                                }
                                notes.push_str(w);
                            }
                        }
                        let color = if it.is_some_and(|it| !it.warnings.is_empty()) { amber() } else { ui.visuals().weak_text_color() };
                        ui.add(egui::Label::new(RichText::new(&notes).color(color).small()).truncate()).on_hover_text(&notes);
                    });
                });
            });
        if let Some(v) = organimizer::window_state::widths_from_lefts(&lefts, ui.spacing().item_spacing.x) {
            if v != self.s.layout.games_columns {
                self.s.layout.games_columns = v;
            }
        }
        for (i, inc) in toggles {
            if let Some(r) = self.games.rows.get_mut(i) {
                r.include = inc;
            }
            self.games.plan_dirty = true;
        }
        for (id, name) in name_edits {
            self.games_apply_name(id, name);
        }
    }

    pub(super) fn games_dialogs(&mut self, ctx: &egui::Context) {
        if self.games.edit_open {
            self.games_edit_modal(ctx);
        }
        if self.games.catalog_open {
            self.games_catalog_window(ctx);
        }
        if let Some(c) = self.games.confirm.take() {
            let fs = self.s.font_size;
            let mut go = false;
            let mut cancel = false;
            let (title, body, ok) = match &c {
                GameConfirm::Apply => {
                    let n = self
                        .games
                        .plan
                        .as_ref()
                        .map(|p| p.items.iter().filter(|i| i.status == Status::Move).count())
                        .unwrap_or(0);
                    let dest = if self.s.games.rename_only {
                        "files will be renamed in the folders they are in now".to_string()
                    } else if self.s.games.in_place {
                        format!("files will be renamed and sorted inside {}", self.s.games.source.trim())
                    } else {
                        format!("files will be renamed and moved into {}", self.s.games.dest.trim())
                    };
                    (
                        if self.s.games.rename_only {
                            "Rename files?".to_string()
                        } else {
                            "Rename and sort files?".to_string()
                        },
                        format!(
                            "{n} {dest}.\n\nExisting files and folders are never overwritten. \
                             An undo log is written first, so “Undo last run” can put everything back."
                        ),
                        "Apply",
                    )
                }
                GameConfirm::Undo { moves, started, log } => (
                    "Undo the last run?".to_string(),
                    format!(
                        "Moves {moves} files from the run of {started} back to their original names and folders.\n\n{}",
                        log.display()
                    ),
                    "Undo",
                ),

                GameConfirm::DeleteCatalog { id, name } => {
                    let shown = if name.trim().is_empty() { format!("app {id}") } else { name.clone() };
                    (
                        "Delete this catalog entry?".to_string(),
                        format!(
                            "Remove “{shown}” (Steam app {id}) from steam-games.json.                              This does not delete any screenshot files.                              If you scan this game again, Organimizer can look the name up on Steam."
                        ),
                        "Delete entry",
                    )
                }
            };
            let m = egui::Modal::new(egui::Id::unique("games-confirm")).show(ctx, |ui| {
                ui.set_width((fs * 30.0).min(ctx.content_rect().width() - 60.0));
                ui.heading(title);
                ui.add_space(6.0);
                ui.label(body);
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(egui::Button::new(RichText::new(ok).strong().color(Color32::WHITE)).fill(green()))
                        .clicked()
                    {
                        go = true;
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                });
            });
            if go {
                match c {
                    GameConfirm::Apply => self.games_start_apply(ctx),
                    GameConfirm::Undo { log, .. } => self.games_start_undo(ctx, log),
                    GameConfirm::DeleteCatalog { id, .. } => self.games_catalog_delete(id),
                }
            } else if !cancel && !m.should_close() {
                self.games.confirm = Some(c);
            }
        }
    }

    fn games_edit_modal(&mut self, ctx: &egui::Context) {
        let fs = self.s.font_size;
        let mut close = false;
        let mut save = false;
        let m = egui::Modal::new(egui::Id::unique("games-edit-names")).show(ctx, |ui| {
            ui.set_width((fs * 32.0).min(ctx.content_rect().width() - 60.0));
            ui.set_max_height(ctx.content_rect().height() * 0.7);
            ui.heading("Edit game names");
            ui.label(
                RichText::new(
                    "These are the Steam app IDs found in the current folder. Names are saved in steam-games.json, \
                     next to Organimizer.ini, and marked as user-edited so a later Steam lookup will not overwrite them. \
                     To browse the whole cache (even with no folder scanned), use Game catalog… \
                     Game names come from Steam's public store listing; Organimizer is not affiliated with Valve.",
                )
                .weak(),
            );
            ui.add_space(6.0);
            if self.games.edit_draft.is_empty() {
                ui.label("Scan a folder first — this list is the Steam app IDs found in the current folder.");
            } else {
                egui::ScrollArea::vertical().max_height(ctx.content_rect().height() * 0.45).show(ui, |ui| {
                    egui::Grid::new("games-edit-grid").num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
                        ui.label(RichText::new("App ID").strong());
                        ui.label(RichText::new("Game name").strong());
                        ui.end_row();
                        for (id, name) in &mut self.games.edit_draft {
                            ui.label(id.to_string());
                            ui.add(egui::TextEdit::singleline(name).desired_width(fs * 22.0).hint_text("type a name"));
                            ui.end_row();
                        }
                    });
                });
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        !self.games.edit_draft.is_empty(),
                        egui::Button::new(RichText::new("Save").strong().color(Color32::WHITE)).fill(green()),
                    )
                    .clicked()
                {
                    save = true;
                }
                if ui.button("Cancel").clicked() {
                    close = true;
                }
            });
        });
        if m.should_close() {
            close = true;
        }
        if save {
            let draft = self.games.edit_draft.clone();
            for (id, name) in draft {
                if !name.trim().is_empty() {
                    self.games_apply_name(id, name);
                }
            }
            close = true;
        }
        if close {
            self.games.edit_open = false;
        }
    }

    fn games_catalog_delete(&mut self, id: u32) {
        self.games.names.remove(&id);
        if self.games.catalog_edit.as_ref().is_some_and(|(i, _)| *i == id) {
            self.games.catalog_edit = None;
        }
        for r in &mut self.games.rows {
            if r.shot.app_id == id {
                r.game.clear();
                r.confidence = Confidence::Medium;
                r.include = false;
                r.why = format!("Steam app {id} — no name yet (lookup or type one)");
            }
        }
        self.games_save_cache();
        self.games.plan_dirty = true;
    }

    fn games_catalog_window(&mut self, ctx: &egui::Context) {
        let fs = self.s.font_size;
        let mut open = self.games.catalog_open;
        let mut reveal = false;
        let mut start_edit: Option<u32> = None;
        let mut save_edit: Option<(u32, String)> = None;
        let mut cancel_edit = false;
        let mut restore: Option<u32> = None;
        let mut delete_ask: Option<(u32, String)> = None;
        let mut clicked_sort: Option<CatalogSort> = None;
        let loc = self.games_cache_path();

        egui::Window::new("Game catalog")
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width((fs * 52.0).min(ctx.content_rect().width() - 40.0))
            .default_height((fs * 30.0).min(ctx.content_rect().height() * 0.75))
            .pivot(egui::Align2::CENTER_TOP)
            .default_pos(ctx.content_rect().center_top() + Vec2::new(0.0, fs * 6.0))
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(
                        "Every name saved in steam-games.json, next to Organimizer.ini. \
                         Open this anytime — you do not need a screenshots folder selected. \
                         Renames are marked user-edited so Steam will not overwrite them. \
                         Game names come from Steam's public store listing; Organimizer is not affiliated with Valve.",
                    )
                    .weak(),
                );
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("Search");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.games.catalog_filter)
                            .id_salt("games-catalog-filter")
                            .desired_width(fs * 16.0)
                            .hint_text("name, app id, or source"),
                    );
                    if !self.games.catalog_filter.is_empty() && ui.small_button("Clear").clicked() {
                        self.games.catalog_filter.clear();
                    }
                    let total = self.games.names.len();
                    let filter = self.games.catalog_filter.trim().to_ascii_lowercase();
                    let shown =
                        self.games.names.iter().filter(|(id, e)| catalog_row_matches(filter.as_str(), **id, e)).count();
                    let count = if filter.is_empty() || shown == total {
                        if total == 1 { "1 game".to_string() } else { format!("{total} games") }
                    } else {
                        format!("Showing {shown} of {total}")
                    };
                    ui.label(RichText::new(count).weak());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add_enabled(loc.is_some(), egui::Button::new("Open file location"))
                            .on_hover_text(match &loc {
                                Some(p) => format!("Show {} in Explorer", p.display()),
                                None => "Settings are not being saved".to_string(),
                            })
                            .clicked()
                        {
                            reveal = true;
                        }
                    });
                });
                if let Some(e) = &self.games.cache_err {
                    ui.label(RichText::new(e).color(amber()).small());
                }
                ui.add_space(4.0);

                let filter = self.games.catalog_filter.trim().to_ascii_lowercase();
                let mut ids: Vec<u32> = self
                    .games
                    .names
                    .iter()
                    .filter(|(id, e)| catalog_row_matches(&filter, **id, e))
                    .map(|(id, _)| *id)
                    .collect();
                match self.games.catalog_sort {
                    CatalogSort::Id => ids.sort_unstable(),
                    CatalogSort::Name => ids.sort_by_key(|id| (self.games.names[id].name.to_ascii_lowercase(), *id)),
                    CatalogSort::Source => ids.sort_by_key(|id| {
                        let e = &self.games.names[id];
                        (e.source.label().to_string(), e.name.to_ascii_lowercase(), *id)
                    }),
                }
                if self.games.catalog_sort_desc {
                    ids.reverse();
                }

                if self.games.names.is_empty() && self.games.cache_err.is_none() {
                    ui.label(
                        RichText::new(
                            "No games cached yet. Scan a screenshots folder to look up names on Steam, \
                             or type a name after you scan. This list fills as games are identified.",
                        )
                        .weak(),
                    );
                } else {
                    let mark = |col: CatalogSort, sort: CatalogSort, desc: bool| -> String {
                        let name = match col {
                            CatalogSort::Id => "App ID",
                            CatalogSort::Name => "Name",
                            CatalogSort::Source => "Source",
                        };
                        if col != sort {
                            return name.to_string();
                        }
                        if desc { format!("{name} ↓") } else { format!("{name} ↑") }
                    };
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(mark(
                                        CatalogSort::Id,
                                        self.games.catalog_sort,
                                        self.games.catalog_sort_desc,
                                    ))
                                    .strong(),
                                )
                                .frame(false),
                            )
                            .clicked()
                        {
                            clicked_sort = Some(CatalogSort::Id);
                        }
                        ui.add_space(fs * 2.0);
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(mark(
                                        CatalogSort::Name,
                                        self.games.catalog_sort,
                                        self.games.catalog_sort_desc,
                                    ))
                                    .strong(),
                                )
                                .frame(false),
                            )
                            .clicked()
                        {
                            clicked_sort = Some(CatalogSort::Name);
                        }
                        ui.add_space(fs * 10.0);
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(mark(
                                        CatalogSort::Source,
                                        self.games.catalog_sort,
                                        self.games.catalog_sort_desc,
                                    ))
                                    .strong(),
                                )
                                .frame(false),
                            )
                            .clicked()
                        {
                            clicked_sort = Some(CatalogSort::Source);
                        }
                    });
                    ui.separator();
                    egui::ScrollArea::vertical().id_salt("games-catalog-list").auto_shrink([false, false]).show(
                        ui,
                        |ui| {
                            egui::Grid::new("games-catalog-grid")
                                .num_columns(4)
                                .spacing([12.0, 4.0])
                                .min_col_width(fs * 4.0)
                                .striped(true)
                                .show(ui, |ui| {
                                    for id in ids {
                                        let Some((name, source, can_restore)) = self
                                            .games
                                            .names
                                            .get(&id)
                                            .map(|e| (e.name.clone(), e.source.label(), e.can_restore_steam()))
                                        else {
                                            continue;
                                        };
                                        ui.label(RichText::new(id.to_string()).monospace());
                                        let editing = self.games.catalog_edit.as_ref().is_some_and(|(i, _)| *i == id);
                                        if editing {
                                            if let Some((_, draft)) =
                                                self.games.catalog_edit.as_mut().filter(|(i, _)| *i == id)
                                            {
                                                ui.vertical(|ui| {
                                                    ui.add(
                                                        egui::TextEdit::singleline(draft)
                                                            .id_salt(format!("catalog-edit-{id}"))
                                                            .desired_width(fs * 18.0)
                                                            .hint_text("type a name"),
                                                    );
                                                    for w in steam::catalog_name_warnings(draft) {
                                                        ui.label(
                                                            RichText::new(format!("⚠ {w}")).color(amber()).small(),
                                                        );
                                                    }
                                                });
                                            }
                                        } else {
                                            ui.label(&name);
                                        }
                                        ui.label(RichText::new(source).weak().small());
                                        ui.horizontal(|ui| {
                                            if editing {
                                                if ui
                                                    .add_enabled(
                                                        self.games
                                                            .catalog_edit
                                                            .as_ref()
                                                            .is_some_and(|(_, d)| !d.trim().is_empty()),
                                                        egui::Button::new("Save"),
                                                    )
                                                    .clicked()
                                                {
                                                    if let Some((_, d)) = &self.games.catalog_edit {
                                                        save_edit = Some((id, d.clone()));
                                                    }
                                                }
                                                if ui.button("Cancel").clicked() {
                                                    cancel_edit = true;
                                                }
                                            } else if ui.small_button("Rename").clicked() {
                                                start_edit = Some(id);
                                            }
                                            if can_restore
                                                && ui
                                                    .small_button("Restore Steam name")
                                                    .on_hover_text("Put the Steam store name back")
                                                    .clicked()
                                            {
                                                restore = Some(id);
                                            }
                                            if ui
                                                .small_button("Delete")
                                                .on_hover_text("Remove this entry from the cache, not from disk")
                                                .clicked()
                                            {
                                                delete_ask = Some((id, name.clone()));
                                            }
                                        });
                                        ui.end_row();
                                    }
                                });
                        },
                    );
                }
            });

        if !open {
            self.games.catalog_open = false;
            self.games.catalog_edit = None;
        }
        if let Some(col) = clicked_sort {
            if self.games.catalog_sort == col {
                self.games.catalog_sort_desc = !self.games.catalog_sort_desc;
            } else {
                self.games.catalog_sort = col;
                self.games.catalog_sort_desc = false;
            }
        }
        if reveal
            && let Some(path) = loc
            && let Err(e) = desktop::reveal_file(&path)
        {
            self.games.cache_err = Some(format!("Could not open file location: {e}"));
        }
        if let Some(id) = start_edit {
            let draft = self.games.names.get(&id).map(|e| e.name.clone()).unwrap_or_default();
            self.games.catalog_edit = Some((id, draft));
        }
        if cancel_edit {
            self.games.catalog_edit = None;
        }
        if let Some((id, draft)) = save_edit {
            if !draft.trim().is_empty() {
                self.games_apply_name(id, draft);
            }
            self.games.catalog_edit = None;
        }
        if let Some(id) = restore {
            if steam::restore_steam_name(&mut self.games.names, id) {
                if let Some(e) = self.games.names.get(&id) {
                    let name = e.name.clone();
                    for r in &mut self.games.rows {
                        if r.shot.app_id == id {
                            r.game = name.clone();
                            r.confidence = Confidence::High;
                            r.include = true;
                            r.why = format!("Name from Steam's store listing (app {id})");
                        }
                    }
                }
                self.games_save_cache();
                self.games.plan_dirty = true;
            }
            self.games.catalog_edit = None;
        }
        if let Some((id, name)) = delete_ask {
            self.games.confirm = Some(GameConfirm::DeleteCatalog { id, name });
        }
    }
}

fn catalog_row_matches(filter: &str, id: u32, e: &steam::CacheEntry) -> bool {
    if filter.is_empty() {
        return true;
    }
    e.name.to_ascii_lowercase().contains(filter)
        || id.to_string().contains(filter)
        || e.source.label().to_ascii_lowercase().contains(filter)
}
