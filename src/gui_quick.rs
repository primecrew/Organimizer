//! 3.1.3+ Quick rename tab. A child module of `gui`, so it works directly
//! on `App`'s fields. Preview / Apply / Undo reuse `scan`, `ops` and `Plan`.
//! The Organize tab is not used.

use super::v3::recent_menu;
use super::*;
use organimizer::date_source::Fallback;
use organimizer::filetypes::Filter;
use organimizer::duplicates::{self, AnnotateOpts};
use organimizer::plan::DuplicateAction;
use organimizer::quick_rename::{
    CounterMode, DEFAULT_TEMPLATE, ILLEGAL_CHARS_HELP, TOKEN_LEGEND, build_plan, check_template, collect_folders,
    example_name, file_filter,
};
use organimizer::scan;
use organimizer::settings::push_recent;
use std::sync::mpsc;

#[derive(Clone, Copy, PartialEq, Eq)]
enum QuickJob {
    Preview,
    Apply,
    Undo,
}

struct QuickWorker {
    rx: Receiver<QuickMsg>,
    cancel: Arc<AtomicBool>,
    kind: QuickJob,
}

enum QuickMsg {
    Progress { text: String, frac: f32 },
    Planned { plan: Plan, scan: ScanCache, cancelled: bool },
    Applied(RunReport),
    Undone(UndoReport),
}

enum QuickConfirm {
    Apply,
    Undo { log: PathBuf, moves: usize, started: String },
}

#[derive(Default)]
pub(super) struct QuickState {
    plan: Option<Plan>,
    plan_sig: String,
    seen_sig: String,
    changed_at: Option<Instant>,
    worker: Option<QuickWorker>,
    scan_cache: Option<ScanCache>,
    pub status: String,
    pub progress: (String, f32),
    report: Option<RunReport>,
    undo_report: Option<UndoReport>,
    confirm: Option<QuickConfirm>,
    undo_cache: (String, Option<PathBuf>),
    scan_errors: Vec<(PathBuf, String)>,
    dirs_scanned: usize,
    auto_paused: bool,
    plan_cancelled: bool,
}

impl QuickState {
    pub fn busy(&self) -> bool {
        self.worker.is_some()
    }
    pub fn moving(&self) -> bool {
        matches!(self.worker.as_ref().map(|w| w.kind), Some(QuickJob::Apply | QuickJob::Undo))
    }
}

fn spawn_quick<F>(ctx: &egui::Context, kind: QuickJob, f: F) -> QuickWorker
where
    F: FnOnce(Sender<QuickMsg>, Arc<AtomicBool>, egui::Context) + Send + 'static,
{
    let (tx, rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let c2 = cancel.clone();
    let ctx2 = ctx.clone();
    std::thread::spawn(move || {
        f(tx, c2, ctx2.clone());
        ctx2.request_repaint();
    });
    QuickWorker { rx, cancel, kind }
}

impl App {
    fn quick_root(&self) -> PathBuf {
        PathBuf::from(self.s.quick.source_trimmed())
    }

    fn quick_scan_sig(&self) -> String {
        format!(
            "{:?}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{:?}",
            self.s.quick.source_trimmed(),
            self.s.quick.include_subfolders,
            self.s.quick.images,
            self.s.quick.videos,
            self.s.quick.audio,
            self.s.quick.everything,
            self.s.quick.folders,
            self.s.quick.documents,
            self.s.quick.custom,
            self.s.quick.custom_extensions,
            self.s.blacklist.entries
        )
    }

    fn quick_signature(&self) -> String {
        format!(
            "{}|{:?}|{:?}|{:?}|{}|{}|{}|{:?}",
            self.quick_scan_sig(),
            self.s.quick.prefix,
            self.s.quick.template,
            self.s.quick.counter,
            self.s.quick.fallback.key(),
            self.s.quick.check_for_duplicates,
            self.s.standardize_extensions,
            self.s.date.order
        )
    }

    fn quick_plan_current(&self) -> bool {
        self.quick.plan.is_some() && !self.quick.plan_cancelled && self.quick.plan_sig == self.quick_signature()
    }

    pub(super) fn quick_set_source(&mut self, p: &Path) {
        let p = if p.is_file() { p.parent().map(Path::to_path_buf).unwrap_or_default() } else { p.to_path_buf() };
        if self.reject_if_blocked(&p) {
            return;
        }
        self.s.quick.source = p.to_string_lossy().into_owned();
        push_recent(&mut self.s.quick.recent, &self.s.quick.source);
        self.quick.status = format!("Selected {} — the preview updates after a short pause.", p.display());
        self.status = self.quick.status.clone();
        self.save_settings();
    }

    pub(super) fn quick_browse(&mut self) {
        let mut dlg = rfd::FileDialog::new().set_title("Choose a folder to rename in place");
        let cur = self.quick_root();
        if cur.is_dir() {
            dlg = dlg.set_directory(&cur);
        }
        if let Some(p) = dlg.pick_folder() {
            self.quick_set_source(&p);
        }
    }

    pub(super) fn quick_undo_log(&mut self) -> Option<PathBuf> {
        let key = self.s.quick.source_trimmed().to_string();
        if self.quick.undo_cache.0 != key {
            let root = self.quick_root();
            let found = if key.is_empty() || !root.is_dir() { None } else { ops::find_latest_log(&root) };
            self.quick.undo_cache = (key, found);
        }
        self.quick.undo_cache.1.clone()
    }

    pub(super) fn quick_request_undo(&mut self, log: PathBuf, moves: usize, started: String) {
        self.quick.confirm = Some(QuickConfirm::Undo { log, moves, started });
    }

    fn quick_after_disk_change(&mut self) {
        self.quick.scan_cache = None;
        self.quick.plan = None;
        self.quick.plan_sig = self.quick_signature();
        self.quick.undo_cache.0 = "\0".into();
        self.invalidate_undo_cache();
    }

    fn quick_refresh(&mut self) {
        self.quick.scan_cache = None;
        self.quick.plan_sig.clear();
        self.quick.auto_paused = false;
        self.quick.changed_at = Some(Instant::now() - DEBOUNCE);
    }

    pub(super) fn quick_drive_preview(&mut self, ctx: &egui::Context) {
        let sig = self.quick_signature();
        if sig != self.quick.seen_sig {
            self.quick.seen_sig = sig.clone();
            self.quick.changed_at = Some(Instant::now());
            self.quick.auto_paused = false;
        }
        if self.quick.moving() || self.quick.auto_paused {
            return;
        }
        if self.quick.plan_sig == sig {
            return;
        }
        let root = self.quick_root();
        if self.s.quick.source_trimmed().is_empty() || !root.is_dir() || self.blocked_reason(&root).is_some() {
            return;
        }
        if !self.s.quick.selects_anything() {
            return;
        }
        let Some(t) = self.quick.changed_at else { return };
        let waited = t.elapsed();
        if waited >= DEBOUNCE {
            self.quick.changed_at = None;
            self.quick_start_preview(ctx);
        } else {
            ctx.request_repaint_after(DEBOUNCE - waited);
        }
    }

    fn quick_start_preview(&mut self, ctx: &egui::Context) {
        if let Some(w) = self.quick.worker.take() {
            if w.kind != QuickJob::Preview {
                self.quick.worker = Some(w);
                return;
            }
            w.cancel.store(true, Ordering::Relaxed);
        }
        let root = self.quick_root();
        if !root.is_dir() {
            self.quick.status = "Please choose an existing folder first.".into();
            self.status = self.quick.status.clone();
            return;
        }
        if let Some(r) = self.blocked_reason(&root) {
            self.quick.status = r;
            self.status = self.quick.status.clone();
            return;
        }
        let filter = file_filter(&self.s.quick);
        let blacklist = self.s.blacklist.clone();
        let recursive = self.s.quick.include_subfolders;
        let settings = self.s.quick.clone();
        let date = self.s.quick.date_config(self.s.date.order);
        let standardize_extensions = self.s.standardize_extensions;
        let scan_sig = self.quick_scan_sig();
        let cached = self.quick.scan_cache.clone().filter(|c| c.sig == scan_sig);
        self.quick.plan_sig = self.quick_signature();
        self.quick.progress = ("Building preview…".into(), 0.0);
        self.quick.status = "Building preview…".into();
        self.status = self.quick.status.clone();
        self.quick.worker = Some(spawn_quick(ctx, QuickJob::Preview, move |tx, cancel, ctx| {
            let sc = match cached {
                Some(c) => c,
                None => {
                    let mut t = Ticker::new();
                    let res = if settings.selects_files() {
                        scan::scan_filtered(&root, recursive, &filter, &blacklist, &cancel, &mut |n, dir| {
                            if t.due() {
                                let _ = tx.send(QuickMsg::Progress {
                                    text: format!("Scanning… {n} files found — {}", dir.display()),
                                    frac: 0.0,
                                });
                                ctx.request_repaint();
                            }
                        })
                    } else {
                        scan::ScanResult::default()
                    };
                    ScanCache {
                        sig: if cancel.load(Ordering::Relaxed) { String::new() } else { scan_sig },
                        files: Arc::new(res.files),
                        errors: res
                            .errors
                            .into_iter()
                            .chain(res.skipped_dirs.into_iter().map(|d| (d, "Blacklisted folder: skipped".to_string())))
                            .collect(),
                        dirs: res.dirs_scanned,
                    }
                }
            };
            let folder_list = if settings.folders {
                collect_folders(&root, recursive, &blacklist, &cancel)
            } else {
                Vec::new()
            };
            let mut t = Ticker::new();
            let mut plan = build_plan(&root, &sc.files, &folder_list, &settings, &date, standardize_extensions, &cancel, &mut |i, n| {
                if t.due() {
                    let _ = tx.send(QuickMsg::Progress {
                        text: format!("Planning {i} / {n}"),
                        frac: if n == 0 { 0.2 } else { 0.2 + 0.8 * i as f32 / n as f32 },
                    });
                    ctx.request_repaint();
                }
            });
            if settings.check_for_duplicates && !cancel.load(Ordering::Relaxed) {
                for it in &mut plan.items {
                    it.base_dir = root.clone();
                }
                let exts: Vec<String> = scan::MEDIA_EXTENSIONS.iter().map(|s| (*s).to_string()).collect();
                let mut t = Ticker::new();
                let _ = duplicates::annotate_plan_with(
                    &mut plan,
                    &exts,
                    &date,
                    &cancel,
                    &mut |i, n| {
                        if t.due() {
                            let _ = tx.send(QuickMsg::Progress {
                                text: format!("Checking for duplicates… {i} / {n}"),
                                frac: if n == 0 { 1.0 } else { i as f32 / n as f32 },
                            });
                            ctx.request_repaint();
                        }
                    },
                    AnnotateOpts { scan_dest_folders: false, leave_keeps_planned: true },
                );
            }
            let cancelled = cancel.load(Ordering::Relaxed);
            let _ = tx.send(QuickMsg::Planned { plan, scan: sc, cancelled });
        }));
    }

    fn quick_start_apply(&mut self, ctx: &egui::Context) {
        let Some(plan) = self.quick.plan.clone() else { return };
        self.save_settings();
        self.quick.status = "Renaming files…".into();
        self.status = self.quick.status.clone();
        let keep_dates = self.s.keep_original_dates;
        self.quick.worker = Some(spawn_quick(ctx, QuickJob::Apply, move |tx, cancel, ctx| {
            let mut t = Ticker::new();
            let rep = ops::execute_with(
                &plan,
                &cancel,
                &mut |i, n, p| {
                    if t.due() {
                        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        let _ = tx.send(QuickMsg::Progress {
                            text: format!("Processing {i} / {n}  {name}"),
                            frac: if n == 0 { 1.0 } else { i as f32 / n as f32 },
                        });
                        ctx.request_repaint();
                    }
                },
                keep_dates,
            );
            let _ = tx.send(QuickMsg::Applied(rep));
        }));
    }

    fn quick_start_undo(&mut self, ctx: &egui::Context, log: PathBuf) {
        if let Some(w) = self.quick.worker.take() {
            w.cancel.store(true, Ordering::Relaxed);
        }
        self.quick.status = "Undoing last run…".into();
        self.status = self.quick.status.clone();
        let keep_dates = self.s.keep_original_dates;
        self.quick.worker = Some(spawn_quick(ctx, QuickJob::Undo, move |tx, _cancel, ctx| {
            let mut t = Ticker::new();
            let rep = ops::undo_with(
                &log,
                &mut |i, n| {
                    if t.due() {
                        let _ = tx.send(QuickMsg::Progress {
                            text: format!("Restoring {i} / {n}"),
                            frac: if n == 0 { 1.0 } else { i as f32 / n as f32 },
                        });
                        ctx.request_repaint();
                    }
                },
                keep_dates,
            );
            let _ = tx.send(QuickMsg::Undone(rep));
        }));
    }

    pub(super) fn quick_poll(&mut self, _ctx: &egui::Context) {
        let Some(w) = &self.quick.worker else { return };
        let msgs: Vec<QuickMsg> = w.rx.try_iter().collect();
        let mut finished = false;
        for msg in msgs {
            match msg {
                QuickMsg::Progress { text, frac } => {
                    self.quick.progress = (text, frac);
                }
                QuickMsg::Planned { plan, scan, cancelled } => {
                    let c = plan.counts();
                    self.quick.status = if cancelled {
                        "Preview canceled (partial results shown; Apply is disabled). Click “Refresh preview” to run it again.".into()
                    } else {
                        format!(
                            "Preview: {} files in {} folder{} — {} would be renamed, {} unchanged, {} without a date{}{}. Nothing has been changed yet.",
                            c.total,
                            scan.dirs,
                            if scan.dirs == 1 { "" } else { "s" },
                            c.renamed,
                            c.already_sorted + c.unchanged,
                            c.no_date,
                            if c.duplicates > 0 { ", " } else { "" },
                            if c.duplicates > 0 {
                                organimizer::duplicates::DuplicateSummary {
                                    groups: 0,
                                    extras: c.duplicates,
                                    bytes: c.duplicate_bytes,
                                }
                                .label()
                            } else {
                                String::new()
                            }
                        )
                    };
                    self.quick.plan_cancelled = cancelled;
                    if cancelled {
                        self.quick.auto_paused = true;
                    }
                    self.quick.plan = Some(plan);
                    self.quick.scan_errors = scan.errors.clone();
                    self.quick.dirs_scanned = scan.dirs;
                    if !scan.sig.is_empty() {
                        self.quick.scan_cache = Some(scan);
                    }
                    self.status = self.quick.status.clone();
                    finished = true;
                }
                QuickMsg::Applied(rep) => {
                    let n = rep.moved;
                    self.quick.status = if rep.cancelled {
                        format!("Stopped after renaming {n} file{}.", if n == 1 { "" } else { "s" })
                    } else if rep.errors.is_empty() {
                        format!("Renamed {n} file{}.", if n == 1 { "" } else { "s" })
                    } else {
                        format!(
                            "Renamed {n} file{}; {} error{}.",
                            if n == 1 { "" } else { "s" },
                            rep.errors.len(),
                            if rep.errors.len() == 1 { "" } else { "s" }
                        )
                    };
                    self.quick.report = Some(rep);
                    self.quick.undo_report = None;
                    self.status = self.quick.status.clone();
                    self.quick_after_disk_change();
                    finished = true;
                }
                QuickMsg::Undone(rep) => {
                    let n = rep.restored;
                    self.quick.status = if rep.errors.is_empty() {
                        format!("Undid {n} file{}.", if n == 1 { "" } else { "s" })
                    } else {
                        format!(
                            "Undid {n} file{}; {} error{}.",
                            if n == 1 { "" } else { "s" },
                            rep.errors.len(),
                            if rep.errors.len() == 1 { "" } else { "s" }
                        )
                    };
                    self.quick.undo_report = Some(rep);
                    self.quick.report = None;
                    self.status = self.quick.status.clone();
                    self.quick_after_disk_change();
                    finished = true;
                }
            }
        }
        if finished {
            self.quick.worker = None;
            self.quick.progress = (String::new(), 0.0);
        }
    }

    pub(super) fn quick_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        self.quick_action_bar(ui, ctx);
        self.quick_setup(ui);
        egui::CentralPanel::default_margins().show(ui, |ui| {
            self.quick_table(ui);
        });
    }

    fn quick_setup(&mut self, ui: &mut egui::Ui) {
        let fs = self.s.font_size;
        let default_h = (fs * 32.0).min(ui.available_height() * 0.62).max(fs * 10.0);
        let panel = egui::Panel::top("quick-setup").resizable(true).default_size(default_h).min_size(fs * 4.0);
        panel.show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.add_space(6.0);
                let locked = self.quick.moving();
                ui.add_enabled_ui(!locked, |ui| {
                    self.quick_source_section(ui);
                    ui.add_space(6.0);
                    self.quick_names_section(ui);
                });
                ui.add_space(6.0);
            });
        });
    }

    fn quick_source_section(&mut self, ui: &mut egui::Ui) {
        let mut parts: Vec<String> = Vec::new();
        if self.s.quick.source_trimmed().is_empty() {
            parts.push("no folder chosen".into());
        } else {
            let mut folder = self.s.quick.source_trimmed().to_string();
            if self.s.quick.include_subfolders {
                folder.push_str("  (+ subfolders)");
            }
            parts.push(folder);
        }
        if self.s.quick.check_for_duplicates {
            parts.push("duplicates check on".into());
        }
        let summary = parts.join("  ·  ");
        let mut open = true;
        step_section(ui, "1", "Folder & types", &summary, &mut open, |ui| {
            ui.horizontal(|ui| {
                if ui.button("📂 Browse…").on_hover_text("File > Open Folder… (Ctrl+O)").clicked() {
                    self.quick_browse();
                }
                let star_w = self.s.font_size * 8.0;
                ui.add(
                    egui::TextEdit::singleline(&mut self.s.quick.source)
                        .hint_text("…or drop a folder here")
                        .desired_width((ui.available_width() - star_w).max(80.0)),
                )
                .on_hover_text("Folder to rename in place; type or paste a path, or drag a folder onto the window");
                if let Some(p) = recent_menu(ui, &self.s.quick.recent) {
                    self.quick_set_source(Path::new(&p));
                }
            });
            if !self.s.quick.source_trimmed().is_empty() {
                if let Some(r) = self.blocked_reason(&self.quick_root()) {
                    ui.label(RichText::new(r).color(red()).small());
                } else if !self.quick_root().is_dir() {
                    ui.label(RichText::new("Folder does not exist").color(red()).small());
                }
            }
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.s.quick.include_subfolders, "Include subfolders").on_hover_text(
                    "Off (default): only the files (and, if Folders is ticked, the folders) directly in this folder.                      On: also every subfolder; files are renamed in place. Subfolders themselves are only renamed                      when Folders is ticked (deepest first).",
                );
                if ui
                    .checkbox(&mut self.s.quick.check_for_duplicates, "Check for duplicates")
                    .on_hover_text(
                        "Off by default. When on, Organimizer looks for exact duplicate photos and videos (same bytes) among the files being renamed. Extras are still renamed in place unless you choose Move to _Duplicates. Nothing is deleted. A hash is computed in the preview; you can stop it.",
                    )
                    .changed()
                {
                    self.save_settings();
                }
                ui.separator();
                ui.label("Types");
            });
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(&mut self.s.quick.everything, "Everything").on_hover_text(
                    "All files with an extension, except protected names (programs, Organimizer.ini, undo logs, desktop.ini, Thumbs.db, steam-games.json, …). Does not include folders — tick Folders for that.",
                );
                ui.checkbox(&mut self.s.quick.folders, "Folders").on_hover_text(
                    "Rename the subfolders themselves (direct children of the chosen folder). Turn on Include subfolders to also rename deeper folders, deepest first. Date comes from the folder's modified time; {type} is folder and {ext} is empty.",
                );
                ui.checkbox(&mut self.s.quick.audio, "Audio").on_hover_text(
                    "Audio files (wav, mp3, flac, m4a, aac, ogg, opus, wma, aiff, …). Off by default.",
                );
                ui.checkbox(&mut self.s.quick.videos, "Video").on_hover_text(
                    "Video files (mp4, mov, mkv, …). On by default.",
                );
                ui.checkbox(&mut self.s.quick.images, "Images").on_hover_text(
                    "Photos and other image types (jpg, png, heic, RAW, …). On by default.",
                );
                ui.checkbox(&mut self.s.quick.documents, "Documents").on_hover_text(
                    "rtf, doc, docx, txt, pdf, odt and md. Off by default.",
                );
                ui.checkbox(&mut self.s.quick.custom, "Custom").on_hover_text(
                    "Only the extensions you type next to this box. The Organize tab's custom list is not used here.",
                );
            });
            if self.s.quick.custom {
                ui.horizontal(|ui| {
                    ui.label("Custom extensions");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.s.quick.custom_extensions)
                            .hint_text("zip, rar, nfo")
                            .desired_width((ui.available_width()).max(160.0)),
                    );
                });
            }
            if !self.s.quick.selects_anything() {
                ui.label(
                    RichText::new("Tick at least one type.")
                        .color(amber())
                        .small(),
                );
            } else if self.s.quick.includes_non_media() {
                ui.label(
                    RichText::new(
                        "Non-media types are selected — documents, folders or other files you ticked will be renamed. Hidden/system files, Organimizer.exe, its ini, undo logs, the app docs folder, steam-games.json, desktop.ini and Thumbs.db are still skipped.",
                    )
                    .color(amber())
                    .small(),
                );
            } else {
                let filter = file_filter(&self.s.quick);
                if let Filter::Exts(v) = &filter {
                    ui.label(
                        RichText::new(format!(
                            "{} media types — tick Documents, Folders, Everything or Custom to include other files",
                            v.len()
                        ))
                        .weak()
                        .small(),
                    )
                    .on_hover_text(v.join(", "));
                }
            }
            if self.s.quick.everything {
                ui.label(
                    RichText::new("Everything includes all files with an extension (not folders). Tick Folders to also rename subfolders.")
                        .weak()
                        .small(),
                );
            }
        });
    }

    fn quick_names_section(&mut self, ui: &mut egui::Ui) {
        let example = example_name(&self.s.quick.prefix, &self.s.quick.template);
        let mut open = true;
        step_section(ui, "2", "Prefix & template", &example, &mut open, |ui| {
            egui::Grid::new("quick-names").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                ui.label("Prefix")
                    .on_hover_text("Free-form text placed in front of the template, for example “My Crap From_”.");
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.s.quick.prefix)
                            .hint_text("My Crap From_")
                            .desired_width(ui.available_width().max(180.0)),
                    );
                });
                ui.end_row();
                ui.label("Template").on_hover_text(TOKEN_LEGEND);
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.s.quick.template)
                            .hint_text(DEFAULT_TEMPLATE)
                            .desired_width((ui.available_width() - 80.0).max(180.0)),
                    );
                    if ui
                        .small_button("Reset")
                        .on_hover_text(format!("Restore the default {DEFAULT_TEMPLATE}"))
                        .clicked()
                    {
                        self.s.quick.template = DEFAULT_TEMPLATE.to_string();
                    }
                });
                ui.end_row();
            });
            ui.label(RichText::new(TOKEN_LEGEND).weak().small());
            ui.label(RichText::new(ILLEGAL_CHARS_HELP).weak().small());
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Example: {example}")).strong().small());
            });
            for w in check_template(&self.s.quick.template) {
                ui.label(RichText::new(w).color(amber()).small());
            }
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.label("Counter");
                ui.radio_value(&mut self.s.quick.counter, CounterMode::Folder, CounterMode::Folder.label())
                    .on_hover_text(
                        "One rising number for the folder, files sorted by date then name. The width of {n:3} is a minimum and grows past 999.",
                    );
                ui.radio_value(&mut self.s.quick.counter, CounterMode::PerDay, CounterMode::PerDay.label())
                    .on_hover_text("Each calendar day in the folder starts again at 001.");
            });
            ui.horizontal_wrapped(|ui| {
                ui.label("If no date found").on_hover_text(
                    "Dates use Auto order: filename, EXIF, modified, created. When none of those has a date, use this fallback. The preview shows the source, and “fallback” when it was used.",
                );
                egui::ComboBox::from_id_salt("quick-fallback")
                    .width(180.0)
                    .selected_text(self.s.quick.fallback.label())
                    .show_ui(ui, |ui| {
                        for f in [Fallback::Modified, Fallback::Created, Fallback::Skip] {
                            ui.selectable_value(&mut self.s.quick.fallback, f, f.label());
                        }
                    });
                ui.label(
                    RichText::new("Auto date order: filename, EXIF, modified, created")
                        .weak()
                        .small(),
                )
                .on_hover_text(
                    "The same Auto order as Organize. The preview’s Date column shows which source was used.",
                );
            });
        });
    }

    fn quick_action_bar(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let h = self.s.font_size + 16.0;
        egui::Panel::bottom("quick-actions").show(ui, |ui| {
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("3").strong().color(accent(ui)));
                if self.quick.moving() {
                    let apply = matches!(self.quick.worker.as_ref().map(|w| w.kind), Some(QuickJob::Apply));
                    let label = if apply { "⏹ Cancel" } else { "Undo running…" };
                    if ui.add_enabled(apply, egui::Button::new(label).min_size(Vec2::new(160.0, h))).clicked()
                        && let Some(w) = &self.quick.worker
                    {
                        w.cancel.store(true, Ordering::Relaxed);
                    }
                    return;
                }
                let current = self.quick_plan_current() && self.quick.worker.is_none();
                let n = self
                    .quick
                    .plan
                    .as_ref()
                    .filter(|_| current)
                    .map(|p| p.items.iter().filter(|i| i.status == Status::Move).count())
                    .unwrap_or(0);
                let renamed = self
                    .quick
                    .plan
                    .as_ref()
                    .map(|p| p.counts().renamed)
                    .unwrap_or(0);
                let text = if n > 0 {
                    format!("✔ Apply — {n} files ({renamed} renamed)")
                } else if current {
                    "Nothing to rename".to_string()
                } else {
                    "✔ Apply".to_string()
                };
                let btn = if current && n > 0 {
                    egui::Button::new(RichText::new(text).strong().color(Color32::WHITE))
                        .fill(green().gamma_multiply(0.9))
                        .min_size(Vec2::new(280.0, h))
                } else {
                    egui::Button::new(RichText::new(text)).min_size(Vec2::new(280.0, h))
                };
                let r = ui.add_enabled(current && n > 0, btn);
                let r = if self.quick.worker.as_ref().map(|w| w.kind) == Some(QuickJob::Preview) {
                    r.on_disabled_hover_text("Preview is still updating…")
                } else if current && n == 0 {
                    r.on_disabled_hover_text("Nothing to rename (or every file already matches the template)")
                } else {
                    r.on_disabled_hover_text("Nothing to do (or the preview is not up to date)")
                };
                if r.clicked() {
                    self.quick.confirm = Some(QuickConfirm::Apply);
                }

                let log = self.quick_undo_log();
                let undo_btn = egui::Button::new("↩ Undo last run").min_size(Vec2::new(170.0, h));
                let r = ui.add_enabled(log.is_some(), undo_btn);
                let r = match &log {
                    Some(p) => r.on_hover_text(format!("Restores original names using {}", p.display())),
                    None => r.on_disabled_hover_text("No undo log (Organimizer-undo-*.json) in this folder"),
                };
                if r.clicked()
                    && let Some(p) = log
                {
                    self.request_undo(p);
                }
                if keep_dates_checkbox(ui, &mut self.s.keep_original_dates).changed() {
                    self.save_settings();
                }
                if self.quick.worker.as_ref().map(|w| w.kind) == Some(QuickJob::Preview) {
                    if ui.button("⏹ Stop preview").clicked()
                        && let Some(w) = &self.quick.worker
                    {
                        w.cancel.store(true, Ordering::Relaxed);
                    }
                } else if ui
                    .button("↻ Refresh preview")
                    .on_hover_text("Re-scan the folder (e.g. after files changed on disk)")
                    .clicked()
                {
                    self.quick_refresh();
                    let _ = ctx;
                }
                ui.add_space(8.0);
                let hint = if self.quick.plan.is_some() && !self.quick_plan_current() && self.quick.worker.is_none() {
                    RichText::new("Preview is out of date").color(amber())
                } else {
                    RichText::new(
                        "Files are renamed in place. Nothing changes on disk until you click Apply and confirm. Undo log is written first.",
                    )
                    .weak()
                    .small()
                };
                ui.add(egui::Label::new(hint).truncate());
            });
            ui.add_space(6.0);
        });
    }

    fn quick_table(&mut self, ui: &mut egui::Ui) {
        if let Some(rep) = &self.quick.report {
            let msg = if rep.errors.is_empty() {
                format!("Last apply: {} file(s) renamed.", rep.moved)
            } else {
                format!("Last apply: {} file(s) renamed, {} error(s).", rep.moved, rep.errors.len())
            };
            ui.label(RichText::new(msg).color(if rep.errors.is_empty() { green() } else { amber() }));
            for (p, e) in rep.errors.iter().take(8) {
                ui.label(RichText::new(format!("{}: {e}", p.display())).color(red()).small());
            }
        }
        if let Some(rep) = &self.quick.undo_report {
            ui.label(RichText::new(format!("Last undo: {} file(s) restored.", rep.restored)).color(green()));
            for (p, e) in rep.errors.iter().take(8) {
                ui.label(RichText::new(format!("{}: {e}", p.display())).color(red()).small());
            }
        }
        for (p, e) in self.quick.scan_errors.iter().take(6) {
            ui.label(RichText::new(format!("{}: {e}", p.display())).color(amber()).small());
        }
        let Some(plan) = &self.quick.plan else {
            ui.label(RichText::new(
                "Choose a folder — a live preview of the new names appears here. Nothing is renamed until you click Apply.",
            ).weak());
            return;
        };
        if plan.items.is_empty() {
            ui.label(RichText::new("No matching media files in this folder.").weak());
            return;
        }
        let counts = plan.counts();
        if counts.duplicates > 0 {
            ui.label(
                RichText::new(format!(
                    "{} — extras are still renamed in place (default) or moved to a _Duplicates folder. Nothing is deleted.",
                    organimizer::duplicates::DuplicateSummary {
                        groups: 0,
                        extras: counts.duplicates,
                        bytes: counts.duplicate_bytes,
                    }
                    .label()
                ))
                .color(amber())
                .small(),
            );
        }
        let fs = self.s.font_size;
        let show_actions = counts.duplicates > 0;
        let mut action_change: Option<(usize, DuplicateAction)> = None;
        {
            let items = &plan.items;
            let mut table = egui_extras::TableBuilder::new(ui)
                .striped(true)
                .resizable(true)
                .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
                .column(egui_extras::Column::initial(fs * 14.0).at_least(80.0).clip(true))
                .column(egui_extras::Column::remainder().at_least(fs * 16.0).clip(true))
                .column(egui_extras::Column::initial(fs * 10.0).at_least(70.0).clip(true))
                .column(egui_extras::Column::initial(fs * 7.0).at_least(60.0).clip(true));
            if show_actions {
                table = table.column(egui_extras::Column::initial(fs * 12.0).at_least(140.0).clip(true));
            }
            table = table.column(egui_extras::Column::initial(fs * 9.0).at_least(60.0).clip(true));
            table
                .header(fs * 1.6, |mut h| {
                    h.col(|ui| {
                        ui.strong("Current name");
                    });
                    h.col(|ui| {
                        ui.strong("New name");
                    });
                    h.col(|ui| {
                        ui.strong("Date");
                    });
                    h.col(|ui| {
                        ui.strong("Source");
                    });
                    if show_actions {
                        h.col(|ui| {
                            ui.strong("Action");
                        });
                    }
                    h.col(|ui| {
                        ui.strong("Status");
                    });
                })
                .body(|mut body| {
                    for (idx, it) in items.iter().enumerate() {
                        let h = fs * 1.7;
                        body.row(h, |mut row| {
                            row.col(|ui| {
                                let name = it.original_name();
                                let tip = it.source.display().to_string();
                                ui.add(egui::Label::new(name).truncate()).on_hover_text(tip);
                            });
                            row.col(|ui| {
                                let name = it.final_name();
                                let color = if it.status == Status::Move { accent(ui) } else { ui.visuals().text_color() };
                                let mut tip = name.to_string();
                                if it.renamed_for_collision {
                                    tip.push_str("\n(renamed to avoid a name clash)");
                                }
                                ui.add(egui::Label::new(RichText::new(name).color(color)).truncate()).on_hover_text(tip);
                            });
                            row.col(|ui| {
                                if let Some(d) = it.date {
                                    let t = d.datetime.unwrap_or_else(|| d.date.and_hms_opt(0, 0, 0).unwrap());
                                    ui.label(t.format("%Y-%m-%d %H:%M:%S").to_string());
                                } else {
                                    ui.label(RichText::new("—").weak());
                                }
                            });
                            row.col(|ui| {
                                if let Some(d) = it.date {
                                    let fb = if d.via_fallback { " (fallback)" } else { "" };
                                    ui.label(format!("{}{fb}", d.source.label()));
                                } else {
                                    ui.label(RichText::new("—").weak());
                                }
                            });
                            if show_actions {
                                row.col(|ui| {
                                    if it.duplicate.is_some() {
                                        let mut act = it.duplicate.as_ref().unwrap().action;
                                        let labels = [DuplicateAction::Leave, DuplicateAction::MoveToDuplicates];
                                        egui::ComboBox::from_id_salt(("q-dup-act", idx))
                                            .selected_text(act.label())
                                            .width(self.s.font_size * 10.0)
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
                            }
                            row.col(|ui| {
                                let (label, color) = if let Some(d) = &it.duplicate {
                                    (format!("Duplicate of {}", d.keeper_label), amber())
                                } else {
                                    let mut label = it.status.label().to_string();
                                    if it.renamed_for_collision {
                                        label.push_str("  (name clash)");
                                    }
                                    let color = match it.status {
                                        Status::Move => accent(ui),
                                        Status::Error(_) => red(),
                                        Status::NoDate => amber(),
                                        _ => ui.visuals().weak_text_color(),
                                    };
                                    (label, color)
                                };
                                let mut lab = ui.label(RichText::new(label).color(color));
                                if let Some(d) = &it.duplicate {
                                    lab = lab.on_hover_text(format!("Exact duplicate of {}", d.keeper.display()));
                                } else if !it.warnings.is_empty() {
                                    lab = lab.on_hover_text(it.warnings.join("\n"));
                                }
                                let _ = lab;
                            });
                        });
                    }
                });
        }
        if let (Some(plan), Some((i, act))) = (self.quick.plan.as_mut(), action_change) {
            organimizer::duplicates::set_action(plan, i, act);
        }
    }

    pub(super) fn quick_dialogs(&mut self, ctx: &egui::Context) {
        if let Some(c) = self.quick.confirm.take() {
            let fs = self.s.font_size;
            let mut go = false;
            let mut cancel = false;
            let (title, body, ok) = match &c {
                QuickConfirm::Apply => {
                    let plan = self.quick.plan.as_ref();
                    let n = plan.map(|p| p.items.iter().filter(|i| i.status == Status::Move && i.include).count()).unwrap_or(0);
                    let n_dup_move = plan
                        .map(|p| {
                            p.items
                                .iter()
                                .filter(|i| {
                                    i.status == Status::Move
                                        && i.duplicate.as_ref().map(|d| d.action == DuplicateAction::MoveToDuplicates).unwrap_or(false)
                                })
                                .count()
                        })
                        .unwrap_or(0);
                    let n_dup = plan.map(|p| p.counts().duplicates).unwrap_or(0);
                    let extra = if n_dup > 0 {
                        format!(
                            "\n\n{n_dup} exact duplicate(s) were found. Leave in place (the default) still renames those files in place and only flags them. {n_dup_move} will be moved to a _Duplicates folder. Nothing is deleted."
                        )
                    } else {
                        String::new()
                    };
                    (
                        "Rename files in place?".to_string(),
                        format!(
                            "{n} file{} will be renamed or moved.\n\n\
                             Existing files are never overwritten. An undo log is written first, \
                             so “Undo last run” can put everything back.{extra}",
                            if n == 1 { "" } else { "s" }
                        ),
                        "Apply",
                    )
                }
                QuickConfirm::Undo { moves, started, log } => (
                    "Undo the last run?".to_string(),
                    format!(
                        "Moves {moves} files from the run of {started} back to their original names.\n\n{}",
                        log.display()
                    ),
                    "Undo",
                ),
            };
            let m = egui::Modal::new(egui::Id::unique("quick-confirm")).show(ctx, |ui| {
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
                    QuickConfirm::Apply => self.quick_start_apply(ctx),
                    QuickConfirm::Undo { log, .. } => self.quick_start_undo(ctx, log),
                }
            } else if !cancel && !m.should_close() {
                self.quick.confirm = Some(c);
            }
        }
    }
}
