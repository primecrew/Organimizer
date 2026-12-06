//! 3.1.9 Tools › Find duplicates. A child module of `gui`. Scans a folder
//! for exact duplicate photos and videos, then optionally moves extras to
//! `_Duplicates`. Nothing is deleted; Undo restores moves.

use super::*;
use organimizer::date_source::DateConfig;
use organimizer::duplicates::{self, AnnotateOpts};
use organimizer::filetypes::Filter;
use organimizer::plan::DuplicateAction;
use organimizer::scan;
use std::sync::mpsc;

struct FindWorker {
    rx: Receiver<FindMsg>,
    cancel: Arc<AtomicBool>,
}

enum FindMsg {
    Progress { text: String, frac: f32 },
    Scanned { plan: Plan, cancelled: bool, files: usize, dirs: usize, errors: Vec<(PathBuf, String)> },
    Applied(RunReport),
    Undone(UndoReport),
}

enum FindConfirm {
    Apply,
    Undo { moves: usize, started: String, log: PathBuf },
}

pub(super) struct FindDupState {
    pub open: bool,
    plan: Option<Plan>,
    cancelled: bool,
    worker: Option<FindWorker>,
    progress: (String, f32),
    status: String,
    scan_errors: Vec<(PathBuf, String)>,
    report: Option<RunReport>,
    undo_report: Option<UndoReport>,
    confirm: Option<FindConfirm>,
}

impl Default for FindDupState {
    fn default() -> Self {
        FindDupState {
            open: false,
            plan: None,
            cancelled: false,
            worker: None,
            progress: (String::new(), 0.0),
            status: "Choose a folder and click Scan. Only photos and videos are compared.".into(),
            scan_errors: Vec::new(),
            report: None,
            undo_report: None,
            confirm: None,
        }
    }
}

impl FindDupState {
    fn busy(&self) -> bool {
        self.worker.is_some()
    }
}

fn spawn_find<F>(ctx: &egui::Context, f: F) -> FindWorker
where
    F: FnOnce(Sender<FindMsg>, Arc<AtomicBool>, egui::Context) + Send + 'static,
{
    let (tx, rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let c2 = cancel.clone();
    let ctx2 = ctx.clone();
    std::thread::spawn(move || {
        f(tx, c2, ctx2.clone());
        ctx2.request_repaint();
    });
    FindWorker { rx, cancel }
}

impl App {
    pub(super) fn open_find_duplicates(&mut self) {
        self.find_dups.open = true;
        if self.find_dups.status.is_empty() {
            self.find_dups.status = "Choose a folder and click Scan. Only photos and videos are compared.".into();
        }
    }

    fn find_dups_root(&self) -> PathBuf {
        PathBuf::from(self.s.find_dups.source.trim().trim_matches('"').trim_end_matches(['\\', '/']))
    }

    fn find_dups_browse(&mut self) {
        let mut dlg = rfd::FileDialog::new().set_title("Choose a folder to scan for duplicate photos and videos");
        let cur = self.find_dups_root();
        if cur.is_dir() {
            dlg = dlg.set_directory(&cur);
        }
        if let Some(p) = dlg.pick_folder() {
            if self.reject_if_blocked(&p) {
                return;
            }
            self.s.find_dups.source = p.to_string_lossy().into_owned();
            self.save_settings();
        }
    }

    fn find_dups_start_scan(&mut self, ctx: &egui::Context) {
        if let Some(w) = self.find_dups.worker.take() {
            w.cancel.store(true, Ordering::Relaxed);
        }
        let root = self.find_dups_root();
        if !root.is_dir() {
            self.find_dups.status = "Please choose an existing folder first.".into();
            return;
        }
        if let Some(r) = self.blocked_reason(&root) {
            self.find_dups.status = r;
            return;
        }
        let recursive = self.s.find_dups.include_subfolders;
        let blacklist = self.s.blacklist.clone();
        let date = DateConfig::default();
        let standardize_extensions = self.s.standardize_extensions;
        let exts: Vec<String> = scan::MEDIA_EXTENSIONS.iter().map(|s| (*s).to_string()).collect();
        let filter = Filter::Exts(exts.clone());
        self.find_dups.progress = ("Scanning…".into(), 0.0);
        self.find_dups.status = "Scanning…".into();
        self.find_dups.report = None;
        self.find_dups.undo_report = None;
        self.find_dups.worker = Some(spawn_find(ctx, move |tx, cancel, ctx| {
            let mut t = Ticker::new();
            let res = scan::scan_filtered(&root, recursive, &filter, &blacklist, &cancel, &mut |n, dir| {
                if t.due() {
                    let _ = tx.send(FindMsg::Progress {
                        text: format!("Scanning… {n} files found — {}", dir.display()),
                        frac: 0.15,
                    });
                    ctx.request_repaint();
                }
            });
            let errors: Vec<(PathBuf, String)> = res
                .errors
                .into_iter()
                .chain(res.skipped_dirs.into_iter().map(|d| (d, "Blacklisted folder: skipped".to_string())))
                .collect();
            let dirs = res.dirs_scanned;
            let files_n = res.files.len();
            if cancel.load(Ordering::Relaxed) {
                let _ = tx.send(FindMsg::Scanned {
                    plan: Plan { root, items: Vec::new() },
                    cancelled: true,
                    files: files_n,
                    dirs,
                    errors,
                });
                return;
            }
            let mut plan = duplicates::plan_for_scan(&root, &res.files, &date);
            if standardize_extensions {
                for it in &mut plan.items {
                    // Leave is still report only; new_name is updated so
                    // Move to _Duplicates uses the standard extension.
                    let _ = organimizer::plan::apply_standard_extension(it);
                }
            }
            let mut t = Ticker::new();
            let _ = duplicates::annotate_plan_with(
                &mut plan,
                &exts,
                &date,
                &cancel,
                &mut |i, n| {
                    if t.due() {
                        let _ = tx.send(FindMsg::Progress {
                            text: format!("Checking for duplicates… {i} / {n}"),
                            frac: if n == 0 { 1.0 } else { 0.2 + 0.8 * i as f32 / n as f32 },
                        });
                        ctx.request_repaint();
                    }
                },
                AnnotateOpts { scan_dest_folders: false, leave_keeps_planned: false },
            );
            let cancelled = cancel.load(Ordering::Relaxed);
            let _ = tx.send(FindMsg::Scanned { plan, cancelled, files: files_n, dirs, errors });
        }));
    }

    fn find_dups_start_apply(&mut self, ctx: &egui::Context) {
        let Some(plan) = self.find_dups.plan.clone() else { return };
        self.save_settings();
        self.find_dups.status = "Moving files…".into();
        let keep_dates = self.s.keep_original_dates;
        self.find_dups.worker = Some(spawn_find(ctx, move |tx, cancel, ctx| {
            let mut t = Ticker::new();
            let rep = ops::execute_with(
                &plan,
                &cancel,
                &mut |i, n, p| {
                    if t.due() {
                        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        let _ = tx.send(FindMsg::Progress {
                            text: format!("Processing {i} / {n}  {name}"),
                            frac: if n == 0 { 1.0 } else { i as f32 / n as f32 },
                        });
                        ctx.request_repaint();
                    }
                },
                keep_dates,
            );
            let _ = tx.send(FindMsg::Applied(rep));
        }));
    }

    fn find_dups_start_undo(&mut self, ctx: &egui::Context, log: PathBuf) {
        if let Some(w) = self.find_dups.worker.take() {
            w.cancel.store(true, Ordering::Relaxed);
        }
        self.find_dups.status = "Undoing last run…".into();
        let keep_dates = self.s.keep_original_dates;
        self.find_dups.worker = Some(spawn_find(ctx, move |tx, _cancel, ctx| {
            let mut t = Ticker::new();
            let rep = ops::undo_with(
                &log,
                &mut |i, n| {
                    if t.due() {
                        let _ = tx.send(FindMsg::Progress {
                            text: format!("Restoring {i} / {n}"),
                            frac: if n == 0 { 1.0 } else { i as f32 / n as f32 },
                        });
                        ctx.request_repaint();
                    }
                },
                keep_dates,
            );
            let _ = tx.send(FindMsg::Undone(rep));
        }));
    }

    pub(super) fn find_dups_poll(&mut self, _ctx: &egui::Context) {
        let Some(w) = &self.find_dups.worker else { return };
        let msgs: Vec<FindMsg> = w.rx.try_iter().collect();
        let mut finished = false;
        for msg in msgs {
            match msg {
                FindMsg::Progress { text, frac } => {
                    self.find_dups.progress = (text, frac);
                }
                FindMsg::Scanned { plan, cancelled, files, dirs, errors } => {
                    let c = plan.counts();
                    self.find_dups.status = if cancelled {
                        "Scan canceled.".into()
                    } else if c.duplicates == 0 {
                        format!("No exact duplicates in {files} photo/video file(s) across {dirs} folder(s).")
                    } else {
                        format!(
                            "{} among {files} files in {dirs} folders.\nLeave extras in place (report only) or move them to _Duplicates. Nothing is deleted.",
                            organimizer::duplicates::DuplicateSummary {
                                groups: 0,
                                extras: c.duplicates,
                                bytes: c.duplicate_bytes,
                            }
                            .label()
                        )
                    };
                    self.find_dups.cancelled = cancelled;
                    self.find_dups.plan = Some(plan);
                    self.find_dups.scan_errors = errors;
                    finished = true;
                }
                FindMsg::Applied(rep) => {
                    self.find_dups.status = if rep.errors.is_empty() {
                        format!("Moved {} file(s) to _Duplicates.", rep.moved)
                    } else {
                        format!("Moved {} file(s), {} error(s).", rep.moved, rep.errors.len())
                    };
                    self.find_dups.report = Some(rep);
                    self.find_dups.plan = None;
                    finished = true;
                }
                FindMsg::Undone(rep) => {
                    self.find_dups.status = format!("Undo restored {} file(s).", rep.restored);
                    self.find_dups.undo_report = Some(rep);
                    finished = true;
                }
            }
        }
        if finished {
            self.find_dups.worker = None;
            self.find_dups.progress = (String::new(), 0.0);
        }
    }

    pub(super) fn find_dups_window(&mut self, ctx: &egui::Context) {
        if !self.find_dups.open {
            return;
        }
        self.find_dups_confirm(ctx);
        let mut open = self.find_dups.open;
        let fs = self.s.font_size;
        let busy = self.find_dups.busy();
        let def_pos = [fs * 8.0, fs * 7.0];
        let def_size = [fs * 56.0, fs * 40.0];
        let min_size = [fs * 36.0, fs * 24.0];
        let pos = if self.s.remember_layout {
            match (self.s.find_dups.window_x, self.s.find_dups.window_y) {
                (Some(x), Some(y)) => [x as f32, y as f32],
                _ => def_pos,
            }
        } else {
            def_pos
        };
        let size = if self.s.remember_layout {
            match (self.s.find_dups.window_w, self.s.find_dups.window_h) {
                (Some(w), Some(h)) => [w as f32, h as f32],
                _ => def_size,
            }
        } else {
            def_size
        };
        let size = [size[0].max(min_size[0]), size[1].max(min_size[1])];
        let shown = egui::Window::new("Find duplicates")
            .id(egui::Id::unique(("find-dups", self.layout_gen)))
            .open(&mut open)
            .resizable(true)
            .default_pos(pos)
            .default_size(size)
            .min_size(min_size)
            .show(ctx, |ui| {
                ui.add_enabled_ui(!busy, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("📂 Browse…").clicked() {
                            self.find_dups_browse();
                        }
                        ui.add(
                            egui::TextEdit::singleline(&mut self.s.find_dups.source)
                                .hint_text("Folder to scan")
                                .desired_width((ui.available_width() - fs * 12.0).max(80.0)),
                        );
                    });
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .checkbox(&mut self.s.find_dups.include_subfolders, "Include subfolders")
                            .on_hover_text("On by default: also scan every folder below the one you chose.")
                            .changed()
                        {
                            self.save_settings();
                        }
                        ui.label(RichText::new("Photos and videos only.").weak().small());
                    });
                });
                ui.horizontal(|ui| {
                    let can_scan = !self.find_dups_root().as_os_str().is_empty();
                    if ui.add_enabled(can_scan && !busy, egui::Button::new("Scan")).clicked() {
                        self.save_settings();
                        self.find_dups_start_scan(ctx);
                    }
                    if busy {
                        if ui.button("Cancel").clicked() {
                            if let Some(w) = &self.find_dups.worker {
                                w.cancel.store(true, Ordering::Relaxed);
                            }
                        }
                    }
                });
                if busy {
                    ui.add(egui::ProgressBar::new(self.find_dups.progress.1).text(&self.find_dups.progress.0));
                }
                ui.add(egui::Label::new(RichText::new(&self.find_dups.status).small()).wrap());
                for (p, e) in self.find_dups.scan_errors.iter().take(6) {
                    ui.label(RichText::new(format!("{}: {e}", p.display())).color(amber()).small());
                }
                if let Some(rep) = &self.find_dups.report {
                    for (p, e) in rep.errors.iter().take(6) {
                        ui.label(RichText::new(format!("{}: {e}", p.display())).color(red()).small());
                    }
                }
                ui.add_space(4.0);
                let has_groups =
                    self.find_dups.plan.as_ref().is_some_and(|p| p.items.iter().any(|it| it.duplicate.is_some()));
                if !has_groups {
                    if self.find_dups.plan.is_some() {
                        ui.label(RichText::new("No exact duplicate photos or videos in this folder.").weak());
                    }
                    ui.allocate_space(egui::vec2(0.0, (ui.available_height() - fs * 5.0).max(fs * 10.0)));
                } else {
                    self.find_dups_table(ui);
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let n_move = self
                        .find_dups
                        .plan
                        .as_ref()
                        .map(|p| p.items.iter().filter(|i| i.status == Status::Move && i.include).count())
                        .unwrap_or(0);
                    if ui
                        .add_enabled(!busy && n_move > 0, egui::Button::new("Apply"))
                        .on_hover_text("Move the rows set to Move to _Duplicates. Leave in place is report only.")
                        .clicked()
                    {
                        self.find_dups.confirm = Some(FindConfirm::Apply);
                    }
                    let log = ops::find_latest_log(&self.find_dups_root());
                    if ui
                        .add_enabled(!busy && log.is_some(), egui::Button::new("Undo last run"))
                        .on_disabled_hover_text("No undo log in this folder")
                        .clicked()
                    {
                        if let Some(p) = log {
                            match ops::read_log(&p) {
                                Ok(l) => {
                                    self.find_dups.confirm =
                                        Some(FindConfirm::Undo { moves: l.moves.len(), started: l.started, log: p })
                                }
                                Err(e) => self.find_dups.status = format!("Cannot read undo log: {e}"),
                            }
                        }
                    }
                    if ui.link("Help").clicked() {
                        self.open_guide_page("find-duplicates");
                    }
                });
            });
        if self.s.remember_layout {
            if let Some(inner) = shown {
                let r = inner.response.rect;
                if r.width() >= 80.0 && r.height() >= 80.0 {
                    self.s.find_dups.window_x = Some(r.min.x.round() as i32);
                    self.s.find_dups.window_y = Some(r.min.y.round() as i32);
                    self.s.find_dups.window_w = Some(r.width().round() as i32);
                    self.s.find_dups.window_h = Some(r.height().round() as i32);
                }
            }
        }
        self.find_dups.open = open;
    }

    fn find_dups_table(&mut self, ui: &mut egui::Ui) {
        let mut action_change: Option<(usize, DuplicateAction)> = None;
        if let Some(plan) = &self.find_dups.plan {
            // One group at a time: the keeper, then its extras.
            let mut extras: Vec<usize> = (0..plan.items.len()).filter(|&i| plan.items[i].duplicate.is_some()).collect();
            if extras.is_empty() {
                return;
            }
            extras.sort_by(|&a, &b| {
                let da = plan.items[a].duplicate.as_ref().unwrap();
                let db = plan.items[b].duplicate.as_ref().unwrap();
                da.keeper.cmp(&db.keeper).then_with(|| plan.items[a].source.cmp(&plan.items[b].source))
            });
            let mut rows: Vec<usize> = Vec::new();
            let mut last_keeper: Option<std::path::PathBuf> = None;
            for &idx in &extras {
                let k = plan.items[idx].duplicate.as_ref().unwrap().keeper.clone();
                if last_keeper.as_ref() != Some(&k) {
                    if let Some(ki) = plan.items.iter().position(|it| it.source == k) {
                        rows.push(ki);
                    }
                    last_keeper = Some(k);
                }
                rows.push(idx);
            }
            let fs = self.s.font_size;
            {
                let items = &plan.items;
                egui_extras::TableBuilder::new(ui)
                    .striped(true)
                    .resizable(true)
                    .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                    .column(egui_extras::Column::initial(fs * 14.0).at_least(80.0).clip(true))
                    .column(egui_extras::Column::initial(fs * 14.0).at_least(80.0).clip(true))
                    .column(egui_extras::Column::initial(fs * 16.0).at_least(100.0).clip(true))
                    .column(egui_extras::Column::remainder().at_least(140.0).clip(true))
                    .header(fs * 1.6, |mut h| {
                        h.col(|ui| {
                            ui.strong("File");
                        });
                        h.col(|ui| {
                            ui.strong("Folder");
                        });
                        h.col(|ui| {
                            ui.strong("Notes");
                        });
                        h.col(|ui| {
                            ui.strong("Action");
                        });
                    })
                    .body(|mut body| {
                        for &idx in &rows {
                            let it = &items[idx];
                            body.row(fs * 1.7, |mut row| {
                                row.col(|ui| {
                                    ui.add(egui::Label::new(it.original_name()).truncate())
                                        .on_hover_text(it.source.display().to_string());
                                });
                                row.col(|ui| {
                                    let folder = it
                                        .current_dir
                                        .strip_prefix(&plan.root)
                                        .map(|p| p.display().to_string())
                                        .unwrap_or_else(|_| it.current_dir.display().to_string());
                                    let folder = if folder.is_empty() { "·".into() } else { folder };
                                    ui.add(egui::Label::new(folder).truncate())
                                        .on_hover_text(it.current_dir.display().to_string());
                                });
                                row.col(|ui| {
                                    if let Some(d) = &it.duplicate {
                                        ui.label(
                                            RichText::new(format!("Duplicate of {}", d.keeper_label)).color(amber()),
                                        );
                                    } else {
                                        ui.label(RichText::new("Keeper").strong());
                                    }
                                });
                                row.col(|ui| {
                                    if it.duplicate.is_some() {
                                        let mut act = it.duplicate.as_ref().unwrap().action;
                                        let labels = [DuplicateAction::Leave, DuplicateAction::MoveToDuplicates];
                                        egui::ComboBox::from_id_salt(("fd-dup-act", idx))
                                            .selected_text(act.label())
                                            .width(fs * 10.0)
                                            .show_ui(ui, |ui| {
                                                for a in labels {
                                                    ui.selectable_value(&mut act, a, a.label());
                                                }
                                            });
                                        if act != it.duplicate.as_ref().unwrap().action {
                                            action_change = Some((idx, act));
                                        }
                                    }
                                });
                            });
                        }
                    });
            }
        }
        if let (Some(plan), Some((i, act))) = (self.find_dups.plan.as_mut(), action_change) {
            organimizer::duplicates::set_action(plan, i, act);
        }
    }

    fn find_dups_confirm(&mut self, ctx: &egui::Context) {
        let Some(c) = self.find_dups.confirm.take() else { return };
        let fs = self.s.font_size;
        let mut go = false;
        let mut cancel = false;
        let (title, body, ok) = match &c {
            FindConfirm::Apply => {
                let n = self
                    .find_dups
                    .plan
                    .as_ref()
                    .map(|p| p.items.iter().filter(|i| i.status == Status::Move && i.include).count())
                    .unwrap_or(0);
                (
                    "Move duplicates?".to_string(),
                    format!(
                        "{n} file{} will be moved to a _Duplicates folder inside the scanned folder.\n\n\
                         Files set to Leave in place are not moved. Existing files are never overwritten \
                         or deleted. An undo log is written first.",
                        if n == 1 { "" } else { "s" }
                    ),
                    "Apply",
                )
            }
            FindConfirm::Undo { moves, started, log } => (
                "Undo the last run?".to_string(),
                format!(
                    "Moves {moves} files from the run of {started} back to their original names.\n\n{}",
                    log.display()
                ),
                "Undo",
            ),
        };
        let m = egui::Modal::new(egui::Id::unique("find-dups-confirm")).show(ctx, |ui| {
            ui.set_width((fs * 30.0).min(ctx.content_rect().width() - 60.0));
            ui.heading(title);
            ui.add_space(6.0);
            ui.label(body);
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    cancel = true;
                }
                if ui.add(egui::Button::new(ok).fill(accent(ui))).clicked() {
                    go = true;
                }
            });
        });
        if m.should_close() {
            cancel = true;
        }
        if go {
            match c {
                FindConfirm::Apply => self.find_dups_start_apply(ctx),
                FindConfirm::Undo { log, .. } => self.find_dups_start_undo(ctx, log),
            }
        } else if !cancel {
            self.find_dups.confirm = Some(c);
        }
    }
}
