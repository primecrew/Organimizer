//! 3.2.0 Private Library wizard tab. A child module of `gui`, so it works
//! directly on `App`'s fields. Helps a basic user turn personal videos (game
//! captures, phone clips, family events) into a Plex/Jellyfin-friendly TV show:
//! `<Show>\Season YYYY\<Show> - SYYYYEnn - YYYY-MM-DD Title.ext`.

use super::v3::recent_menu;
use super::*;
use organimizer::private_lib::{
    self, DateOrigin, PosterOutcome, PrivateRow, check_filename_component,
};
use organimizer::settings::push_recent;
use std::sync::mpsc;

#[derive(Clone, Copy, PartialEq, Eq)]
enum PrivateJob {
    Scan,
    DupCheck,
    Apply,
    Undo,
}

struct PrivateWorker {
    rx: Receiver<PrivateMsg>,
    cancel: Arc<AtomicBool>,
    kind: PrivateJob,
}

enum PrivateMsg {
    Progress {
        text: String,
        frac: f32,
    },
    Scanned {
        rows: Vec<PrivateRow>,
        errors: Vec<(PathBuf, String)>,
        dirs: usize,
        cancelled: bool,
    },
    DupsFlagged {
        /// (source path, duplicate-of filename)
        flags: Vec<(PathBuf, Option<String>)>,
        cancelled: bool,
    },
    Applied {
        report: RunReport,
        poster_note: Option<String>,
    },
    Undone(UndoReport),
}

enum PrivateConfirm {
    Apply,
    Undo { log: PathBuf, moves: usize, started: String },
}

#[derive(Default)]
pub(super) struct PrivateState {
    /// Additional folders to merge into the same show (optional).
    extra_folders: Vec<PathBuf>,
    /// Editable show name (defaults to the main source folder's name).
    show_name: String,
    /// Scanned and editable rows.
    rows: Vec<PrivateRow>,
    /// Scan errors and directory count from the last scan.
    scan_errors: Vec<(PathBuf, String)>,
    dirs_scanned: usize,
    has_scanned: bool,
    /// Filter: show only rows with problems.
    problems_only: bool,
    /// New alias draft fields in the collapsed Advanced section.
    alias_from: String,
    alias_to: String,
    /// Optional poster image to copy as `poster.jpg` into the show folder.
    poster_src: Option<PathBuf>,
    replace_poster: bool,
    /// Background worker.
    worker: Option<PrivateWorker>,
    pub status: String,
    pub progress: (String, f32),
    report: Option<RunReport>,
    poster_note: Option<String>,
    undo_report: Option<UndoReport>,
    confirm: Option<PrivateConfirm>,
    undo_cache: (String, Option<PathBuf>),
    last_undo_log: Option<PathBuf>,
    /// Track last fallback_title so edits can refresh unedited rows.
    last_fallback: String,
    setup_narrow: bool,
}

impl PrivateState {
    pub fn busy(&self) -> bool {
        self.worker.is_some()
    }
    pub fn moving(&self) -> bool {
        matches!(self.worker.as_ref().map(|w| w.kind), Some(PrivateJob::Apply | PrivateJob::Undo))
    }
}

fn spawn_private<F>(ctx: &egui::Context, kind: PrivateJob, f: F) -> PrivateWorker
where
    F: FnOnce(Sender<PrivateMsg>, Arc<AtomicBool>, egui::Context) + Send + 'static,
{
    let (tx, rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let c2 = cancel.clone();
    let ctx2 = ctx.clone();
    std::thread::spawn(move || {
        f(tx, c2, ctx2.clone());
        ctx2.request_repaint();
    });
    PrivateWorker { rx, cancel, kind }
}

fn private_centered_hint(ui: &mut egui::Ui, text: &str, style: TextStyle) {
    let width = (ui.available_width() - 16.0).max(1.0);
    let mut job = egui::text::LayoutJob::simple(
        text.to_owned(),
        style.resolve(ui.style()),
        grey(),
        width,
    );
    job.halign = Align::Center;
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let (rect, response) = ui.allocate_exact_size(Vec2::new(ui.available_width(), galley.size().y), egui::Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, ui.is_enabled(), text));
    // Center-aligned galleys use their origin as the horizontal center.
    ui.painter().galley(egui::pos2(rect.center().x, rect.top()), galley, grey());
}

fn private_source_controls_width(ui: &egui::Ui, narrow: bool) -> f32 {
    let sp = ui.spacing();
    let width = |text: &str| {
        ui.painter()
            .layout_no_wrap(text.to_owned(), TextStyle::Button.resolve(ui.style()), Color32::WHITE)
            .size()
            .x
    };
    let button = |text: &str| width(text) + 2.0 * sp.button_padding.x;
    let mut total = button("Recent ⏷") + sp.item_spacing.x;
    if !narrow {
        total += width("Subfolders") + sp.icon_width + sp.icon_spacing
            + button("+ Add folder…") + 2.0 * sp.item_spacing.x;
    }
    // TextEdit margins and rounding.
    total + 14.0
}

impl App {
    fn private_root(&self) -> PathBuf {
        PathBuf::from(self.s.private.source_trimmed())
    }

    pub(super) fn private_set_source(&mut self, p: &Path, ctx: Option<&egui::Context>) {
        let s = p.to_string_lossy().into_owned();
        if self.s.private.source != s {
            self.s.private.source = s.clone();
            push_recent(&mut self.s.private.recent, &s);
            if let Some(name) = p.file_name().and_then(|n| n.to_str())
                && !name.trim().is_empty()
            {
                self.private.show_name = name.trim().to_string();
            }
            self.private.rows.clear();
            self.private.has_scanned = false;
            self.private.report = None;
            self.private.poster_note = None;
            self.private.undo_report = None;
            self.private.undo_cache = (String::new(), None);
            if let Some(c) = ctx
                && p.is_dir()
                && self.blocked_reason(p).is_none()
            {
                self.private_start_scan(c);
            }
        }
    }

    pub(super) fn private_browse(&mut self, ctx: Option<&egui::Context>) {
        let mut dlg = rfd::FileDialog::new().set_title("Choose a folder with your videos");
        let cur = self.private_root();
        if cur.is_dir() {
            dlg = dlg.set_directory(&cur);
        }
        if let Some(p) = dlg.pick_folder() {
            self.private_set_source(&p, ctx);
        }
    }

    fn private_add_extra_folder(&mut self, ctx: &egui::Context) {
        let mut dlg = rfd::FileDialog::new().set_title("Add another folder to merge into this show");
        let cur = self.private_root();
        if cur.is_dir() {
            dlg = dlg.set_directory(&cur);
        }
        if let Some(p) = dlg.pick_folder() {
            let main = self.private_root();
            if p != main && !self.private.extra_folders.contains(&p) {
                self.private.extra_folders.push(p);
                if main.is_dir() && self.blocked_reason(&main).is_none() {
                    self.private_start_scan(ctx);
                }
            }
        }
    }

    pub(super) fn private_add_dropped(&mut self, paths: &[PathBuf], ctx: &egui::Context) {
        let dirs: Vec<PathBuf> = paths.iter().filter(|p| p.is_dir()).cloned().collect();
        if dirs.is_empty() {
            self.private.status = "Drop a folder containing your videos.".into();
            self.status = self.private.status.clone();
            return;
        }
        if self.s.private.source_trimmed().is_empty() {
            self.private_set_source(&dirs[0], None);
            for d in &dirs[1..] {
                if *d != dirs[0] && !self.private.extra_folders.contains(d) {
                    self.private.extra_folders.push(d.clone());
                }
            }
            if self.blocked_reason(&dirs[0]).is_none() {
                self.private_start_scan(ctx);
            }
        } else if dirs.len() == 1 && !self.private.has_scanned {
            self.private_set_source(&dirs[0], Some(ctx));
        } else {
            let main = self.private_root();
            let mut added = false;
            for d in dirs {
                if d != main && !self.private.extra_folders.contains(&d) {
                    self.private.extra_folders.push(d);
                    added = true;
                }
            }
            if added && main.is_dir() && self.blocked_reason(&main).is_none() {
                self.private_start_scan(ctx);
            }
        }
    }

    pub(super) fn private_undo_log(&mut self) -> Option<PathBuf> {
        let root = self.private_root();
        let key = root.to_string_lossy().into_owned();
        if self.private.undo_cache.0 != key {
            let found = if root.is_dir() { ops::find_latest_log(&root) } else { None };
            self.private.undo_cache = (key, found);
        }
        self.private
            .undo_cache
            .1
            .clone()
            .or_else(|| self.private.last_undo_log.clone().filter(|p| p.is_file()))
    }

    pub(super) fn private_request_undo(&mut self, log: PathBuf, moves: usize, started: String) {
        self.private.confirm = Some(PrivateConfirm::Undo { log, moves, started });
    }

    fn private_recompute(&mut self) {
        let dest = self.private_root();
        let show = self.private.show_name.clone();
        private_lib::recompute(&mut self.private.rows, &show, &dest);
    }

    fn private_refresh_suggestions(&mut self) {
        let dest = self.private_root();
        let show = self.private.show_name.clone();
        let aliases = self.s.private.aliases.clone();
        let fallback = self.s.private.fallback_or_default().to_string();
        private_lib::refresh_suggestions(&mut self.private.rows, &show, &dest, &aliases, &fallback);
    }

    fn private_start_scan(&mut self, ctx: &egui::Context) {
        let root = self.private_root();
        if !root.is_dir() {
            self.private.status = "Choose an existing folder first.".into();
            self.status = self.private.status.clone();
            return;
        }
        if let Some(reason) = self.blocked_reason(&root) {
            self.private.status = reason;
            self.status = self.private.status.clone();
            return;
        }
        if self.private.show_name.trim().is_empty()
            && let Some(name) = root.file_name().and_then(|n| n.to_str())
        {
            self.private.show_name = name.trim().to_string();
        }
        let mut folders = vec![root.clone()];
        for extra in &self.private.extra_folders {
            if extra.is_dir() && self.blocked_reason(extra).is_none() {
                folders.push(extra.clone());
            }
        }
        let recursive = self.s.private.include_subfolders;
        let bl = self.s.blacklist.clone();
        let show_name = self.private.show_name.clone();
        let aliases = self.s.private.aliases.clone();
        let fallback = self.s.private.fallback_or_default().to_string();
        let flag_dups = self.s.private.flag_duplicates;

        self.private.report = None;
        self.private.poster_note = None;
        self.private.undo_report = None;
        self.private.progress = ("Scanning video folders…".into(), 0.0);
        self.private.status = "Scanning…".into();
        self.status = self.private.status.clone();

        self.private.worker = Some(spawn_private(ctx, PrivateJob::Scan, move |tx, cancel, ctx| {
            let mut tick = Ticker::new();
            let (files, dirs_visited, scan_errors) =
                private_lib::scan_video_folders(&folders, recursive, &bl, &cancel, &mut |found, _p| {
                    if tick.due() {
                        let _ = tx.send(PrivateMsg::Progress {
                            text: format!("Scanning… {found} videos found"),
                            frac: 0.0,
                        });
                        ctx.request_repaint();
                    }
                });
            let total = files.len();
            let mut rows = Vec::with_capacity(total);
            for (i, p) in files.iter().enumerate() {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                if tick.due() {
                    let _ = tx.send(PrivateMsg::Progress {
                        text: format!("Reading video dates… {}/{total}", i + 1),
                        frac: if total > 0 { (i + 1) as f32 / total as f32 * 0.8 } else { 0.0 },
                    });
                    ctx.request_repaint();
                }
                let mut one = private_lib::build_rows(std::slice::from_ref(p), &show_name, &root, &aliases, &fallback);
                if let Some(r) = one.pop() {
                    rows.push(r);
                }
            }
            let cancelled = cancel.load(Ordering::Relaxed);
            if !cancelled {
                private_lib::recompute(&mut rows, &show_name, &root);
                if flag_dups && rows.len() > 1 {
                    let _ = tx.send(PrivateMsg::Progress { text: "Checking for exact duplicates…".into(), frac: 0.85 });
                    ctx.request_repaint();
                    private_lib::flag_exact_duplicates(&mut rows, &cancel);
                }
            }
            let _ = tx.send(PrivateMsg::Scanned {
                rows,
                errors: scan_errors,
                dirs: dirs_visited,
                cancelled,
            });
        }));
    }

    fn private_start_dup_check(&mut self, ctx: &egui::Context) {
        if self.private.rows.len() < 2 || self.private.busy() {
            return;
        }
        let mut rows = self.private.rows.clone();
        self.private.progress = ("Checking for exact duplicates…".into(), 0.2);
        self.private.status = "Checking for exact duplicates…".into();
        self.status = self.private.status.clone();
        self.private.worker = Some(spawn_private(ctx, PrivateJob::DupCheck, move |tx, cancel, _ctx| {
            private_lib::flag_exact_duplicates(&mut rows, &cancel);
            let cancelled = cancel.load(Ordering::Relaxed);
            let flags = rows.into_iter().map(|r| (r.source, r.duplicate_of)).collect();
            let _ = tx.send(PrivateMsg::DupsFlagged { flags, cancelled });
        }));
    }

    fn private_start_apply(&mut self, ctx: &egui::Context) {
        let dest = self.private_root();
        let plan = private_lib::build_plan(&self.private.rows, &dest);
        let poster_src = self.private.poster_src.clone();
        let replace_poster = self.private.replace_poster;
        let keep_dates = self.s.keep_original_dates;
        self.private.report = None;
        self.private.poster_note = None;
        self.private.undo_report = None;
        self.private.progress = ("Moving videos…".into(), 0.0);
        self.private.status = "Applying…".into();
        self.status = self.private.status.clone();

        self.private.worker = Some(spawn_private(ctx, PrivateJob::Apply, move |tx, cancel, ctx| {
            let mut tick = Ticker::new();
            let report = ops::execute_with(
                &plan,
                &cancel,
                &mut |done, total, p| {
                    if tick.due() {
                        let frac = if total > 0 { done as f32 / total as f32 } else { 0.0 };
                        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                        let _ = tx.send(PrivateMsg::Progress {
                            text: format!("Moving {done}/{total}: {name}"),
                            frac,
                        });
                        ctx.request_repaint();
                    }
                },
                keep_dates,
            );
            let poster_note = if let Some(src) = poster_src {
                match private_lib::copy_poster(&src, &dest, replace_poster) {
                    Ok(PosterOutcome::Copied) => Some("Copied poster.jpg.".into()),
                    Ok(PosterOutcome::SkippedExists) => Some("Kept existing poster.jpg.".into()),
                    Ok(PosterOutcome::AlreadyThere) => Some("poster.jpg already in place.".into()),
                    Err(e) => Some(format!("Poster error: {e}")),
                }
            } else {
                None
            };
            let _ = tx.send(PrivateMsg::Applied { report, poster_note });
        }));
    }

    fn private_start_undo(&mut self, ctx: &egui::Context, log: PathBuf) {
        self.private.report = None;
        self.private.poster_note = None;
        self.private.undo_report = None;
        self.private.progress = ("Undoing last run…".into(), 0.0);
        self.private.status = "Undoing…".into();
        self.status = self.private.status.clone();

        let keep_dates = self.s.keep_original_dates;
        self.private.worker = Some(spawn_private(ctx, PrivateJob::Undo, move |tx, _cancel, ctx| {
            let mut tick = Ticker::new();
            let report = ops::undo_with(
                &log,
                &mut |done, total| {
                    if tick.due() {
                        let frac = if total > 0 { done as f32 / total as f32 } else { 0.0 };
                        let _ = tx.send(PrivateMsg::Progress {
                            text: format!("Restoring {done}/{total}…"),
                            frac,
                        });
                        ctx.request_repaint();
                    }
                },
                keep_dates,
            );
            let _ = tx.send(PrivateMsg::Undone(report));
        }));
    }

    pub(super) fn private_poll(&mut self, ctx: &egui::Context) {
        let mut finished = false;
        let mut rescan = false;
        if let Some(w) = &self.private.worker {
            while let Ok(msg) = w.rx.try_recv() {
                match msg {
                    PrivateMsg::Progress { text, frac } => {
                        self.private.progress = (text, frac);
                    }
                    PrivateMsg::Scanned { rows, errors, dirs, cancelled } => {
                        finished = true;
                        self.private.rows = rows;
                        self.private.scan_errors = errors;
                        self.private.dirs_scanned = dirs;
                        self.private.has_scanned = true;
                        self.private.last_fallback = self.s.private.fallback_or_default().to_string();
                        let n = self.private.rows.len();
                        let problems = self.private.rows.iter().filter(|r| !r.warnings.is_empty()).count();
                        self.private.status = if cancelled {
                            format!("Scan cancelled ({n} videos found so far).")
                        } else if n == 0 {
                            "No video files found in the selected folder(s).".into()
                        } else if problems > 0 {
                            format!("Found {n} videos ({problems} with problems to fix before Apply).")
                        } else {
                            format!("Found {n} videos. Review dates and titles, then click Apply.")
                        };
                        self.status = self.private.status.clone();
                    }
                    PrivateMsg::DupsFlagged { flags, cancelled } => {
                        finished = true;
                        let map: std::collections::HashMap<PathBuf, Option<String>> = flags.into_iter().collect();
                        let mut dups = 0usize;
                        for r in &mut self.private.rows {
                            if let Some(f) = map.get(&r.source) {
                                r.duplicate_of = f.clone();
                                if r.duplicate_of.is_some() {
                                    dups += 1;
                                }
                            }
                        }
                        self.private.status = if cancelled {
                            "Duplicate check cancelled.".into()
                        } else if dups > 0 {
                            format!("Flagged {dups} possible duplicate video(s). Nothing is deleted.")
                        } else {
                            "No exact duplicate videos found.".into()
                        };
                        self.status = self.private.status.clone();
                    }
                    PrivateMsg::Applied { report, poster_note } => {
                        finished = true;
                        self.private.undo_cache = (String::new(), None);
                        if let Some(p) = &report.undo_log {
                            self.private.last_undo_log = Some(p.clone());
                        }
                        let mut summary = format!(
                            "Moved {} video(s){}",
                            report.moved,
                            if report.errors.is_empty() {
                                ".".into()
                            } else {
                                format!(", {} error(s).", report.errors.len())
                            }
                        );
                        if let Some(note) = &poster_note {
                            summary.push_str("  ");
                            summary.push_str(note);
                        }
                        self.private.report = Some(report);
                        self.private.poster_note = poster_note;
                        self.private.status = summary;
                        self.status = self.private.status.clone();
                        rescan = true;
                    }
                    PrivateMsg::Undone(report) => {
                        finished = true;
                        self.private.undo_cache = (String::new(), None);
                        self.private.last_undo_log = None;
                        self.private.status = format!(
                            "Undo restored {} video(s){}",
                            report.restored,
                            if report.errors.is_empty() {
                                ".".into()
                            } else {
                                format!(", {} error(s).", report.errors.len())
                            }
                        );
                        self.status = self.private.status.clone();
                        self.private.undo_report = Some(report);
                        rescan = true;
                    }
                }
            }
        }
        if finished {
            self.private.worker = None;
            self.private.progress = (String::new(), 0.0);
        }
        if rescan && self.private_root().is_dir() && self.blocked_reason(&self.private_root()).is_none() {
            // Re-scan quietly so the grid reflects the post-apply/post-undo state.
            self.private_start_scan(ctx);
        }
    }

    pub(super) fn private_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        self.private_action_bar(ui, ctx);
        self.private_setup(ui, ctx);
        egui::CentralPanel::default_margins().show(ui, |ui| {
            self.private_review_grid(ui);
        });
    }

    fn private_setup(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        // Deterministic heights in logical points from the very first frame.
        // Windows display scaling changes physical pixels, not these points.
        let fs = self.s.font_size;
        let row = fs + 13.0;
        let gap = ui.spacing().item_spacing.y;
        // Keep the folder controls on one line whenever the path field still
        // has a usable width; this saves vertical space in small windows.
        let browse_w = ui.painter().layout_no_wrap(
            "📂 Browse…".to_owned(), TextStyle::Button.resolve(ui.style()), Color32::WHITE
        ).size().x + 2.0 * ui.spacing().button_padding.x;
        let path_w = ui.available_width() - 16.0 - 26.0 - 16.0 - browse_w
            - ui.spacing().item_spacing.x - private_source_controls_width(ui, false);
        let narrow = path_w < fs * 8.0;
        self.private.setup_narrow = narrow;
        let mut extra = 0usize;
        if narrow {
            extra += 1;
        }
        if !self.private.extra_folders.is_empty() {
            extra += 1;
        }
        if !self.s.private.source_trimmed().is_empty() {
            let root = self.private_root();
            if self.blocked_reason(&root).is_some() || !root.is_dir() {
                extra += 1;
            }
        }
        if !self.private.show_name.is_empty()
            && check_filename_component(self.private.show_name.trim(), "Show name").is_some()
        {
            extra += 1;
        }
        // Section header, folder row, show/scan row and collapsed Advanced,
        // including the card, panel margins and spacing.
        let normal_fit = (fs * 1.12 + 13.0) + 3.0 * row + 7.0 * gap + 26.0
            + extra as f32 * (row + gap);
        let available = ui.available_height().max(1.0);
        let review_reserve = (fs * 6.0 + 24.0).min(available * 0.38);
        // Use tighter spacing only when the window is too short for the
        // normal setup area and the review area together.
        let compact = available < normal_fit + fs * 7.0 + 30.0;
        let fit = if compact {
            let crow = fs + 8.0;
            (fs * 1.12 + 8.0) + 3.0 * crow + 7.0 * 3.0 + 26.0
                + extra as f32 * (crow + 3.0)
        } else {
            normal_fit
        };
        let max_h = (available - review_reserve).max(1.0);
        let default_h = fit.min(max_h);
        // Default shows every basic control. The user may shrink the panel
        // to give the review grid more room; the setup area then scrolls.
        let min_h = (fs * 6.0 + 20.0).min(default_h);

        let preferred = self.s.private.setup_height.unwrap_or(default_h);
        let height = preferred.clamp(min_h, max_h);

        const SALT: &str = "private-setup-resizable-v321";
        let panel_id = ui.scope_id().with(SALT);
        let resize_id = panel_id.with("__resize");
        let before = ctx.read_response(resize_id);
        let user_resizing = before
            .as_ref()
            .is_some_and(|r| r.dragged() || r.drag_stopped());
        // Use our remembered choice rather than an auto-sized panel. This
        // also preserves the choice across tab switches and temporary
        // shrinking of the window.
        let rect = egui::Rect::from_min_size(
            ui.available_rect_before_wrap().min,
            Vec2::new(ui.available_width(), height),
        );
        ctx.data_mut(|d| {
            d.insert_persisted(panel_id, egui::containers::panel::PanelState { outer_rect: rect })
        });

        let result = egui::Panel::top(SALT)
            .resizable(true)
            .default_size(height)
            .size_range(min_h..=max_h)
            .show(ui, |ui| {
                // Visible scroll bar when the setup contents overflow.
                ui.style_mut().spacing.scroll = egui::style::ScrollStyle::solid();
                if compact {
                    ui.spacing_mut().item_spacing.y = 3.0;
                    ui.spacing_mut().button_padding.y = 2.0;
                    ui.spacing_mut().interact_size.y = fs + 6.0;
                }
                let max_scroll = ui.available_height().max(0.0);
                ui.set_clip_rect(ui.clip_rect().intersect(ui.max_rect()));
                egui::ScrollArea::vertical()
                    .id_salt("private-setup-scroll")
                    .auto_shrink([false, false])
                    .min_scrolled_height(0.0)
                    .max_height(max_scroll)
                    .show(ui, |ui| {
                        ui.add_space(4.0);
                        let locked = self.private.moving();
                        ui.add_enabled_ui(!locked, |ui| {
                            self.private_source_section(ui, ctx);
                            ui.add_space(4.0);
                            self.private_advanced_section(ui, ctx);
                        });
                        ui.add_space(4.0);
                    });
            });

        let after = ctx.read_response(resize_id);
        let resized = user_resizing
            || after.as_ref().is_some_and(|r| r.dragged() || r.drag_stopped());
        if resized {
            let h = result.response.rect.height();
            if h.is_finite() && h > 0.0 && (h - height).abs() >= 0.5 {
                self.s.private.setup_height = Some(h.round());
            }
        }

        // A small grip makes the draggable divider discoverable.
        let panel_rect = result.response.rect;
        let hovered = after.as_ref().is_some_and(|r| r.hovered() || r.dragged());
        let color = if hovered { accent(ui) } else { grey() };
        let center = egui::pos2(panel_rect.center().x, panel_rect.bottom() - 2.0);
        ui.painter().line_segment(
            [center - Vec2::new(22.0, 0.0), center + Vec2::new(22.0, 0.0)],
            Stroke::new(3.0, color),
        );
        if let Some(r) = after {
            r.on_hover_text("Drag to resize the setup and review areas");
        }
    }

    fn private_folder_options(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.checkbox(&mut self.s.private.include_subfolders, "Subfolders")
            .on_hover_text("Also include videos inside subfolders");
        if ui
            .button("+ Add folder…")
            .on_hover_text("Optional: merge videos from another folder into this same show")
            .clicked()
        {
            self.private_add_extra_folder(ctx);
        }
    }

    fn private_source_section(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let mut parts: Vec<String> = Vec::new();
        if self.s.private.source_trimmed().is_empty() {
            parts.push("choose a folder".into());
        } else {
            parts.push(self.s.private.source_trimmed().to_string());
            if !self.private.extra_folders.is_empty() {
                parts.push(format!("+{} extra folder(s)", self.private.extra_folders.len()));
            }
        }
        if !self.private.show_name.trim().is_empty() {
            parts.push(format!("Show: {}", self.private.show_name.trim()));
        }
        let summary = parts.join("  ·  ");
        let mut open = true;
        step_section(ui, "1", "Source & Show", &summary, &mut open, |ui| {
            // Main folder row
            ui.horizontal(|ui| {
                if ui.button("📂 Browse…").on_hover_text("Pick the main folder containing your videos").clicked() {
                    self.private_browse(Some(ctx));
                }
                let narrow = self.private.setup_narrow;
                let extra_w = private_source_controls_width(ui, narrow);
                let r = ui
                    .add(
                        egui::TextEdit::singleline(&mut self.s.private.source)
                            .hint_text("…or drop a video folder here")
                            .desired_width((ui.available_width() - extra_w).max(40.0)),
                    )
                    .on_hover_text(
                        "Main folder for this show. Season YYYY folders are created inside it; only video files are touched.",
                    );
                if r.lost_focus() && !self.s.private.source_trimmed().is_empty() && self.private.show_name.trim().is_empty() {
                    let p = self.private_root();
                    if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                        self.private.show_name = name.trim().to_string();
                    }
                }
                if let Some(p) = recent_menu(ui, &self.s.private.recent) {
                    self.private_set_source(Path::new(&p), Some(ctx));
                }
                if !narrow {
                    self.private_folder_options(ui, ctx);
                }
            });
            // Use the outer tab width, matching private_setup.
            if self.private.setup_narrow {
                ui.horizontal(|ui| self.private_folder_options(ui, ctx));
            }

            // Extra merged folders (if any)
            if !self.private.extra_folders.is_empty() {
                let mut remove_idx = None;
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Also merging:").small().color(grey()));
                    for (i, d) in self.private.extra_folders.iter().enumerate() {
                        let label = d.file_name().and_then(|n| n.to_str()).unwrap_or("folder");
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(label).small()).on_hover_text(d.display().to_string());
                            if ui.small_button("×").on_hover_text("Remove this extra folder").clicked() {
                                remove_idx = Some(i);
                            }
                        });
                    }
                });
                if let Some(i) = remove_idx {
                    self.private.extra_folders.remove(i);
                    if self.private_root().is_dir() && self.blocked_reason(&self.private_root()).is_none() {
                        self.private_start_scan(ctx);
                    }
                }
            }

            // Show name + Scan row
            ui.horizontal(|ui| {
                ui.label(RichText::new("Show name").strong());
                let show_r = ui
                    .add(
                        egui::TextEdit::singleline(&mut self.private.show_name)
                            .hint_text("e.g. Weekend Golf")
                            .desired_width((self.s.font_size * 18.0).min(ui.available_width() * 0.4)),
                    )
                    .on_hover_text(
                        "Defaults to the folder name. Used for the locked episode prefix and stripped from suggested titles.",
                    );
                if show_r.changed() && !self.private.rows.is_empty() {
                    self.private_refresh_suggestions();
                }

                let can_scan = !self.private.busy()
                    && !self.s.private.source_trimmed().is_empty()
                    && self.private_root().is_dir()
                    && self.blocked_reason(&self.private_root()).is_none();
                let scan_btn = egui::Button::new(RichText::new("🔍 Scan videos").strong().color(Color32::WHITE))
                    .fill(accent(ui));
                if ui.add_enabled(can_scan, scan_btn).on_hover_text("Scan video files and suggest dates & titles").clicked() {
                    self.private_start_scan(ctx);
                }

                let show_preview = if self.private.show_name.trim().is_empty() {
                    "<Show>"
                } else {
                    self.private.show_name.trim()
                };
                let output = format!(
                    "Output: Season YYYY\\{show_preview} - SYYYYEnn - YYYY-MM-DD Title.ext"
                );
                ui.add(egui::Label::new(RichText::new(&output).small().color(grey())).truncate())
                    .on_hover_text(format!(
                        "{output}\nPlex & Jellyfin TV-style naming. Only video files are touched; other files are ignored."
                    ));
            });

            // Validation messages
            if !self.s.private.source_trimmed().is_empty() {
                let root = self.private_root();
                if let Some(r) = self.blocked_reason(&root) {
                    ui.label(RichText::new(r).color(red()).small());
                } else if !root.is_dir() {
                    ui.label(RichText::new("Folder does not exist.").color(red()).small());
                }
            }
            if !self.private.show_name.is_empty()
                && let Some(err) = check_filename_component(self.private.show_name.trim(), "Show name")
            {
                ui.label(RichText::new(err).color(red()).small());
            }
        });
    }

    fn private_advanced_section(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let mut badge_parts: Vec<String> = Vec::new();
        if !self.s.private.aliases.is_empty() {
            badge_parts.push(format!("{} alias(es)", self.s.private.aliases.len()));
        }
        if self.private.poster_src.is_some() {
            badge_parts.push("poster.jpg".into());
        }
        if self.s.private.flag_duplicates {
            badge_parts.push("duplicate flag on".into());
        }
        let header = if badge_parts.is_empty() {
            "Advanced  (aliases, poster.jpg, duplicates, fallback title)".to_string()
        } else {
            format!("Advanced  ({})", badge_parts.join(" · "))
        };

        egui::CollapsingHeader::new(RichText::new(header).strong())
            .id_salt("private-advanced")
            .default_open(false)
            .show(ui, |ui| {
                ui.add_space(2.0);
                // 1. Fallback title & duplicate flag
                ui.horizontal_wrapped(|ui| {
                    ui.label("Empty-title fallback:");
                    let fb_r = ui
                        .add(
                            egui::TextEdit::singleline(&mut self.s.private.fallback_title)
                                .hint_text("Episode")
                                .desired_width(self.s.font_size * 10.0),
                        )
                        .on_hover_text(
                            "Word used when nothing is left after stripping the show name and date (e.g. Episode, Gameplay, Clip).",
                        );
                    if fb_r.lost_focus() && self.s.private.fallback_or_default() != self.private.last_fallback {
                        self.private.last_fallback = self.s.private.fallback_or_default().to_string();
                        if !self.private.rows.is_empty() {
                            self.private_refresh_suggestions();
                        }
                    }

                    ui.separator();

                    let dup_r = ui
                        .checkbox(&mut self.s.private.flag_duplicates, "Flag exact duplicates (flag only, never deletes)")
                        .on_hover_text(
                            "Hashes videos with the same file size (SHA-256) and marks exact copies as “Possible duplicate”. Never deletes anything.",
                        );
                    if dup_r.changed() {
                        if self.s.private.flag_duplicates {
                            if self.private.rows.len() > 1 {
                                self.private_start_dup_check(ctx);
                            }
                        } else {
                            for r in &mut self.private.rows {
                                r.duplicate_of = None;
                            }
                        }
                    }
                });

                ui.add_space(4.0);

                // 2. Optional poster.jpg
                ui.horizontal_wrapped(|ui| {
                    ui.label("Show poster:");
                    if ui
                        .button("🖼 Pick image…")
                        .on_hover_text("Copy an image as poster.jpg into the show folder on Apply (for Plex / Jellyfin)")
                        .clicked()
                    {
                        let mut dlg = rfd::FileDialog::new()
                            .set_title("Choose a show poster image")
                            .add_filter("Images", &["jpg", "jpeg", "png", "webp"]);
                        let cur = self.private_root();
                        if cur.is_dir() {
                            dlg = dlg.set_directory(&cur);
                        }
                        if let Some(p) = dlg.pick_file() {
                            self.private.poster_src = Some(p);
                        }
                    }
                    if let Some(p) = &self.private.poster_src.clone() {
                        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("image");
                        ui.label(RichText::new(name).strong()).on_hover_text(p.display().to_string());
                        if ui.small_button("Clear").clicked() {
                            self.private.poster_src = None;
                        }
                        let exists = self.private_root().join("poster.jpg").exists();
                        ui.checkbox(&mut self.private.replace_poster, "Replace existing poster.jpg")
                            .on_hover_text("Off by default: existing poster.jpg is never overwritten unless you tick this.");
                        if exists && !self.private.replace_poster {
                            ui.label(RichText::new("(poster.jpg already exists — will keep it)").small().color(amber()));
                        }
                    } else {
                        ui.label(RichText::new("None (optional)").small().color(grey()));
                    }
                });

                ui.add_space(4.0);

                // 3. Name aliases (saved in INI)
                ui.horizontal_wrapped(|ui| {
                    ui.label("Name aliases:");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.private.alias_from)
                            .hint_text("Short (e.g. AB)")
                            .desired_width(self.s.font_size * 8.0),
                    );
                    ui.label("=>");
                    ui.add(
                        egui::TextEdit::singleline(&mut self.private.alias_to)
                            .hint_text("Full name (e.g. Alex Carter)")
                            .desired_width(self.s.font_size * 11.0),
                    );
                    let can_add =
                        !self.private.alias_from.trim().is_empty() && !self.private.alias_to.trim().is_empty();
                    if ui
                        .add_enabled(can_add, egui::Button::new("Add"))
                        .on_hover_text("Whole-word, case-insensitive replacement applied to suggested titles; saved in Organimizer.ini")
                        .clicked()
                    {
                        let f = self.private.alias_from.trim().to_string();
                        let t = self.private.alias_to.trim().to_string();
                        self.s.private.aliases.retain(|(a, _)| !a.eq_ignore_ascii_case(&f));
                        self.s.private.aliases.push((f, t));
                        self.private.alias_from.clear();
                        self.private.alias_to.clear();
                        if !self.private.rows.is_empty() {
                            self.private_refresh_suggestions();
                        }
                    }
                });
                if !self.s.private.aliases.is_empty() {
                    let mut del = None;
                    ui.horizontal_wrapped(|ui| {
                        for (i, (from, to)) in self.s.private.aliases.iter().enumerate() {
                            egui::Frame::new()
                                .fill(ui.visuals().faint_bg_color)
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(Margin::symmetric(6, 2))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(format!("{from} => {to}")).small());
                                        if ui.small_button("×").on_hover_text("Remove alias").clicked() {
                                            del = Some(i);
                                        }
                                    });
                                });
                        }
                    });
                    if let Some(i) = del {
                        self.s.private.aliases.remove(i);
                        if !self.private.rows.is_empty() {
                            self.private_refresh_suggestions();
                        }
                    }
                }
            });
    }

    fn private_review_grid(&mut self, ui: &mut egui::Ui) {
        let ready = self.private.rows.iter().filter(|r| r.will_move()).count();
        let already = self.private.rows.iter().filter(|r| !!r.warnings.is_empty() && !r.will_move()).count();
        let problems = self.private.rows.iter().filter(|r| !r.warnings.is_empty()).count();
        let dups = self.private.rows.iter().filter(|r| r.duplicate_of.is_some()).count();
        let modified = self.private.rows.iter().filter(|r| r.is_modified()).count();

        // Step 2 header + summary chips
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("2. Review & edit episodes").strong());
            if self.private.has_scanned {
                chip(ui, "Ready", ready, green());
                if already > 0 {
                    chip(ui, "Already named", already, grey());
                }
                if problems > 0 {
                    chip(ui, "Problems (skipped)", problems, red());
                    ui.checkbox(&mut self.private.problems_only, "Problems only");
                } else {
                    self.private.problems_only = false;
                }
                if dups > 0 {
                    chip(ui, "Possible duplicates", dups, amber());
                }
                if modified > 0 && ui.small_button("Reset all edits").clicked() {
                    for r in &mut self.private.rows {
                        r.reset_to_suggestion();
                    }
                    self.private_recompute();
                }
            }
        });

        if !self.private.has_scanned || self.private.rows.is_empty() {
            let scanned = self.private.has_scanned;
            egui::ScrollArea::vertical()
                .id_salt("private-empty-scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add_space(if ui.available_height() < 120.0 { 4.0 } else { 16.0 });
                    let width = ui.available_width().max(1.0);
                    ui.allocate_ui_with_layout(
                        Vec2::new(width, 0.0),
                        Layout::top_down(Align::Center),
                        |ui| {
                            ui.set_width(width);
                            if scanned {
                                private_centered_hint(
                                    ui,
                                    "No video files were found in the selected folder(s).",
                                    TextStyle::Body,
                                );
                            } else {
                                private_centered_hint(
                                    ui,
                                    "Pick a folder with your videos above and click Scan videos.",
                                    TextStyle::Body,
                                );
                                ui.add_space(4.0);
                                private_centered_hint(
                                    ui,
                                    "Dates are read from filenames first, then video metadata, then file modified time. Nothing changes until you click Apply.",
                                    TextStyle::Small,
                                );
                            }
                        },
                    );
                });
            return;
        }

        if !self.private.scan_errors.is_empty() {
            ui.label(
                RichText::new(format!(
                    "{} folder(s) could not be read during scan.",
                    self.private.scan_errors.len()
                ))
                .small()
                .color(amber()),
            );
        }

        ui.add_space(4.0);

        let fs = self.s.font_size;
        let row_h = (fs * 1.9).max(26.0);
        let locked = self.private.moving();
        let mut need_recompute = false;

        let visible_indices: Vec<usize> = self
            .private
            .rows
            .iter()
            .enumerate()
            .filter(|(_, r)| !self.private.problems_only || !r.warnings.is_empty())
            .map(|(i, _)| i)
            .collect();

        let prefix_bg = ui.visuals().faint_bg_color;
        let border_col = ui.visuals().widgets.noninteractive.bg_stroke.color;
        let dark = ui.visuals().dark_mode;

        egui::ScrollArea::horizontal().id_salt("private-grid-hscroll").show(ui, |ui| {
            TableBuilder::new(ui)
                .striped(true)
                .resizable(true)
                .cell_layout(Layout::left_to_right(Align::Center))
                .column(Column::initial(fs * 14.0).at_least(110.0)) // Original
                .column(Column::initial(fs * 6.5).at_least(70.0)) // Date source
                .column(Column::initial(fs * 7.2).at_least(92.0)) // Editable date
                .column(Column::initial(fs * 17.0).at_least(140.0)) // Locked prefix
                .column(Column::initial(fs * 13.0).at_least(110.0)) // Editable title
                .column(Column::remainder().at_least(180.0)) // Live final preview / warnings
                .column(Column::exact(fs * 4.2).at_least(54.0)) // Reset
                .header(row_h * 0.9, |mut header| {
                    header.col(|ui| {
                        ui.strong("Original file");
                    });
                    header.col(|ui| {
                        ui.strong("Date from");
                    });
                    header.col(|ui| {
                        ui.strong("Date").on_hover_text("Editable (YYYY-MM-DD). Changing a date re-sorts and renumbers episodes.");
                    });
                    header.col(|ui| {
                        ui.strong("Locked prefix").on_hover_text(
                            "Automatically built from Show name, Season/Episode number and Date. Cannot be edited directly.",
                        );
                    });
                    header.col(|ui| {
                        ui.strong("Title").on_hover_text("Editable episode title");
                    });
                    header.col(|ui| {
                        ui.strong("Final path preview");
                    });
                    header.col(|ui| {
                        ui.strong("Reset");
                    });
                })
                .body(|body| {
                    body.rows(row_h, visible_indices.len(), |mut row_ui| {
                        let idx = visible_indices[row_ui.index()];
                        let row = &mut self.private.rows[idx];
                        let src_key = row.source.clone();

                        // 1. Original filename (+ duplicate flag if any)
                        row_ui.col(|ui| {
                            ui.add(
                                egui::Label::new(&row.orig_name).truncate(),
                            )
                            .on_hover_text(row.source.display().to_string());
                            if let Some(dup_of) = &row.duplicate_of {
                                ui.label(RichText::new("DUP").small().strong().color(amber()))
                                    .on_hover_text(format!("Possible exact duplicate of {dup_of} (flag only; never deleted)"));
                            }
                        });

                        // 2. Date source
                        row_ui.col(|ui| {
                            let (lbl, col) = if row.date_edited {
                                ("Edited", accent(ui))
                            } else {
                                match row.date_origin {
                                    DateOrigin::Filename => ("Filename", green()),
                                    DateOrigin::Container => ("Video tag", accent(ui)),
                                    DateOrigin::Modified => ("Modified", grey()),
                                    DateOrigin::Edited => ("Edited", accent(ui)),
                                }
                            };
                            ui.label(RichText::new(lbl).small().color(col));
                        });

                        // 3. Editable date
                        row_ui.col(|ui| {
                            let bad_date = row.parsed_date.is_none();
                            ui.add_enabled_ui(!locked, |ui| {
                                let mut edit = egui::TextEdit::singleline(&mut row.date_text)
                                    .id_salt((&src_key, "priv-date"))
                                    .desired_width(ui.available_width() - 4.0)
                                    .hint_text("YYYY-MM-DD");
                                if bad_date {
                                    edit = edit.text_color(red());
                                }
                                let resp = ui.add(edit);
                                if resp.changed() {
                                    row.date_edited = row.date_text.trim() != row.suggested_date.format("%Y-%m-%d").to_string();
                                    row.date_origin = if row.date_edited { DateOrigin::Edited } else { row.suggested_origin };
                                    need_recompute = true;
                                }
                            });
                        });

                        // 4. Locked prefix (read-only)
                        row_ui.col(|ui| {
                            let prefix_text = if row.locked_prefix.is_empty() {
                                "—".to_string()
                            } else {
                                row.locked_prefix.clone()
                            };
                            egui::Frame::new()
                                .fill(prefix_bg)
                                .stroke(Stroke::new(0.5, border_col))
                                .corner_radius(CornerRadius::same(4))
                                .inner_margin(Margin::symmetric(5, 2))
                                .show(ui, |ui| {
                                    let col = if dark {
                                        Color32::from_rgb(185, 195, 210)
                                    } else {
                                        Color32::from_rgb(70, 80, 95)
                                    };
                                    ui.add(
                                        egui::Label::new(RichText::new(&prefix_text).monospace().small().color(col))
                                            .truncate(),
                                    )
                                    .on_hover_text(format!(
                                        "Locked prefix: {prefix_text}\nEdit the Show name or Date to change it."
                                    ));
                                });
                        });

                        // 5. Editable title
                        row_ui.col(|ui| {
                            let bad_title = check_filename_component(row.title.trim(), "Title").is_some();
                            ui.add_enabled_ui(!locked, |ui| {
                                let mut edit = egui::TextEdit::singleline(&mut row.title)
                                    .id_salt((&src_key, "priv-title"))
                                    .desired_width(ui.available_width() - 4.0)
                                    .hint_text(self.s.private.fallback_or_default());
                                if bad_title {
                                    edit = edit.text_color(red());
                                }
                                if ui.add(edit).changed() {
                                    row.title_edited = row.title != row.suggested_title;
                                    need_recompute = true;
                                }
                            });
                        });

                        // 6. Live final path preview / warnings
                        row_ui.col(|ui| {
                            if !row.warnings.is_empty() {
                                let joined = row.warnings.join(" • ");
                                ui.add(
                                    egui::Label::new(RichText::new(format!("! {joined}")).small().color(red()))
                                        .truncate(),
                                )
                                .on_hover_text(format!(
                                    "Row will be skipped on Apply:\n{}\n\nTarget: {}",
                                    row.warnings.join("\n"),
                                    row.final_rel_path
                                ));
                            } else if !row.will_move() {
                                ui.add(
                                    egui::Label::new(RichText::new(format!("OK: {}", row.final_rel_path)).small().color(grey()))
                                        .truncate(),
                                )
                                .on_hover_text("Already in the target folder with the target name.");
                            } else {
                                ui.add(
                                    egui::Label::new(RichText::new(&row.final_rel_path).small().color(green()))
                                        .truncate(),
                                )
                                .on_hover_text(row.dest_path.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| row.final_rel_path.clone()));
                            }
                        });

                        // 7. Per-row Reset to suggestion
                        row_ui.col(|ui| {
                            let can_reset = !locked && row.is_modified();
                            if ui
                                .add_enabled(can_reset, egui::Button::new("Reset").small())
                                .on_hover_text(format!(
                                    "Reset to suggested date ({}) and title ({})",
                                    row.suggested_date.format("%Y-%m-%d"), row.suggested_title
                                ))
                                .clicked()
                            {
                                row.reset_to_suggestion();
                                need_recompute = true;
                            }
                        });
                    });
                });
        });

        if need_recompute {
            self.private_recompute();
        }
    }

    fn private_action_bar(&mut self, ui: &mut egui::Ui, _ctx: &egui::Context) {
        let ready = self.private.rows.iter().filter(|r| r.will_move()).count();
        let has_poster = self.private.poster_src.is_some() && self.private_root().is_dir();
        let undo_log = self.private_undo_log();
        let busy = self.private.busy();

        egui::Panel::bottom("private-actions").show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let apply_label = if ready > 0 {
                    format!("Apply ({ready} video{})", if ready == 1 { "" } else { "s" })
                } else if has_poster {
                    "Copy poster.jpg".into()
                } else {
                    "Apply".into()
                };
                let can_apply = !busy && (ready > 0 || has_poster);
                if ui
                    .add_enabled(
                        can_apply,
                        egui::Button::new(RichText::new(apply_label).strong().color(Color32::WHITE)).fill(green()),
                    )
                    .on_hover_text(
                        "Move & rename ready videos into Season YYYY folders. Never overwrites or deletes; writes an undo log first.",
                    )
                    .clicked()
                {
                    self.private.confirm = Some(PrivateConfirm::Apply);
                }

                if ui
                    .add_enabled(!busy && undo_log.is_some(), egui::Button::new("Undo last run"))
                    .on_hover_text("Put videos from the last Private Library run back to their original paths")
                    .clicked()
                    && let Some(log) = undo_log
                {
                    self.request_undo(log);
                }

                if busy {
                    if let Some(w) = &self.private.worker {
                        if ui.button("Cancel").clicked() {
                            w.cancel.store(true, Ordering::Relaxed);
                        }
                    }
                    let (text, frac) = &self.private.progress;
                    if *frac > 0.0 {
                        ui.add(egui::ProgressBar::new(*frac).text(text).desired_width(220.0));
                    } else if !text.is_empty() {
                        ui.spinner();
                        ui.label(text);
                    }
                } else if !self.private.status.is_empty() {
                    ui.add(egui::Label::new(RichText::new(&self.private.status).small().color(grey())).truncate())
                        .on_hover_text(&self.private.status);
                }
            });
            ui.add_space(4.0);
        });
    }

    pub(super) fn private_dialogs(&mut self, ctx: &egui::Context) {
        if let Some(c) = self.private.confirm.take() {
            let fs = self.s.font_size;
            let mut go = false;
            let mut cancel = false;
            let (title, body, ok) = match &c {
                PrivateConfirm::Apply => {
                    let ready = self.private.rows.iter().filter(|r| r.will_move()).count();
                    let skipped = self.private.rows.iter().filter(|r| !r.warnings.is_empty()).count();
                    let mut text = format!(
                        "{ready} video{} will be moved and renamed into Season YYYY folders inside:\n{}\n\n\
                         Existing files are never overwritten and nothing is deleted. An undo log is written first, \
                         so “Undo last run” can put everything back.",
                        if ready == 1 { "" } else { "s" },
                        self.private_root().display(),
                    );
                    if skipped > 0 {
                        text.push_str(&format!(
                            "\n\n{skipped} row(s) with warnings will be skipped and left untouched."
                        ));
                    }
                    if let Some(p) = &self.private.poster_src {
                        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("image");
                        text.push_str(&format!("\n\nPoster: copy {name} as poster.jpg."));
                    }
                    ("Organize into Private Library?".to_string(), text, "Apply")
                }
                PrivateConfirm::Undo { moves, started, log } => (
                    "Undo the last run?".to_string(),
                    format!(
                        "Moves {moves} video(s) from the run of {started} back to their original names and folders.\n\n{}",
                        log.display()
                    ),
                    "Undo",
                ),
            };
            let m = egui::Modal::new(egui::Id::unique("private-confirm")).show(ctx, |ui| {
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
                    PrivateConfirm::Apply => self.private_start_apply(ctx),
                    PrivateConfirm::Undo { log, .. } => self.private_start_undo(ctx, log),
                }
            } else if !cancel && !m.should_close() {
                self.private.confirm = Some(c);
            }
        }
    }
}
