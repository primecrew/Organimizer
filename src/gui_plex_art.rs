//! 3.1.14 Tools › Plex artwork export (advanced). A child module of `gui`.
//! Asks a Plex Media Server for its movie posters and backgrounds and saves
//! them as poster.jpg / fanart.jpg next to the movie files. Preview first;
//! nothing is overwritten unless "Replace" is ticked (then the old file is
//! backed up); Undo removes only the files the export created.
//!
//! The token is masked in the window, kept only in the ini, sent only in a
//! request header and never written to a log or a status line.

use super::*;
use organimizer::plex_art::{self, Action, ArtRow, ArtUndoReport, ExportReport, Fetch, Item, Mapping, Section};
use std::sync::mpsc;

struct ArtWorker {
    rx: Receiver<ArtMsg>,
    cancel: Arc<AtomicBool>,
}

enum ArtMsg {
    Progress { text: String, frac: f32 },
    Sections(Result<Vec<Section>, String>),
    Planned(Result<(Vec<Item>, Vec<ArtRow>), String>),
    Exported(ExportReport),
    Undone(Result<ArtUndoReport, String>),
}

enum ArtConfirm {
    Export,
    Undo { created: usize, restored: usize, started: String, log: PathBuf },
}

pub(super) struct PlexArtState {
    pub open: bool,
    show_token: bool,
    sections: Vec<Section>,
    items: usize,
    rows: Vec<ArtRow>,
    /// The mappings / library the preview was built with.
    planned_with: Option<(Vec<Mapping>, String, bool)>,
    replace: bool,
    worker: Option<ArtWorker>,
    progress: (String, f32),
    status: String,
    errors: Vec<(String, String)>,
    confirm: Option<ArtConfirm>,
}

impl Default for PlexArtState {
    fn default() -> Self {
        PlexArtState {
            open: false,
            show_token: false,
            sections: Vec::new(),
            items: 0,
            rows: Vec::new(),
            planned_with: None,
            replace: false,
            worker: None,
            progress: (String::new(), 0.0),
            status: String::new(),
            errors: Vec::new(),
            confirm: None,
        }
    }
}

fn spawn_art<F>(ctx: &egui::Context, f: F) -> ArtWorker
where
    F: FnOnce(Sender<ArtMsg>, Arc<AtomicBool>, egui::Context) + Send + 'static,
{
    let (tx, rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let c2 = cancel.clone();
    let ctx2 = ctx.clone();
    std::thread::spawn(move || {
        f(tx, c2, ctx2.clone());
        ctx2.request_repaint();
    });
    ArtWorker { rx, cancel }
}

/// The HTTP client for the current URL / token (feature `net`).
fn client(base: &str, token: &str) -> Result<Box<dyn Fetch + Send>, String> {
    #[cfg(feature = "net")]
    {
        Ok(Box::new(plex_art::http::PlexHttp::new(base, token)))
    }
    #[cfg(not(feature = "net"))]
    {
        let _ = (base, token);
        Err("This build of Organimizer has no network support".into())
    }
}

const TOKEN_HELP: &str = "Where to find your token: open Plex Web (app.plex.tv or http://your-server:32400/web), \
click … (More) on any movie › Get Info › View XML. The address of the page that opens ends in X-Plex-Token=…; \
copy the part after the = and paste it here (pasting the whole address works too). \
The token works like a password: it is saved only in Organimizer.ini on this PC and sent only to your server.";

impl App {
    pub(super) fn open_plex_artwork(&mut self) {
        self.plex_art.open = true;
        if self.plex_art.status.is_empty() {
            self.plex_art.status = "Enter your Plex address and token, then click Connect.".into();
        }
    }

    fn art_log_dir(&self) -> Option<PathBuf> {
        self.ini_path.as_ref().and_then(|p| p.parent().map(Path::to_path_buf))
    }

    fn art_base_and_token(&mut self) -> Option<(String, String)> {
        let token = plex_art::clean_token(&self.s.plex_art.token);
        self.s.plex_art.token = token.clone();
        match plex_art::normalize_base_url(&self.s.plex_art.server_url) {
            Err(e) => {
                self.plex_art.status = e;
                None
            }
            Ok(_) if token.is_empty() => {
                self.plex_art.status = "Paste your Plex token first (see “Where to find your token”).".into();
                None
            }
            Ok(u) => Some((u, token)),
        }
    }

    fn art_connect(&mut self, ctx: &egui::Context) {
        let Some((base, token)) = self.art_base_and_token() else { return };
        self.save_settings();
        self.plex_art.status = format!("Connecting to {base}…");
        self.plex_art.errors.clear();
        self.plex_art.worker = Some(spawn_art(ctx, move |tx, _cancel, _ctx| {
            let res = client(&base, &token)
                .and_then(|c| plex_art::list_sections(c.as_ref()))
                .map_err(|e| plex_art::scrub(&e, &token));
            let _ = tx.send(ArtMsg::Sections(res));
        }));
    }

    fn art_preview(&mut self, ctx: &egui::Context) {
        let Some((base, token)) = self.art_base_and_token() else { return };
        let section = self.s.plex_art.section.clone();
        if section.is_empty() {
            self.plex_art.status = "Choose a movie library first.".into();
            return;
        }
        let maps: Vec<Mapping> = self
            .s
            .plex_art
            .mappings
            .iter()
            .filter(|m| !m.plex.trim().is_empty() && !m.local.trim().is_empty())
            .cloned()
            .collect();
        self.save_settings();
        let replace = self.plex_art.replace;
        self.plex_art.planned_with = Some((maps.clone(), section.clone(), replace));
        self.plex_art.status = "Reading the library from Plex…".into();
        self.plex_art.errors.clear();
        self.plex_art.worker = Some(spawn_art(ctx, move |tx, _cancel, ctx| {
            let res = client(&base, &token)
                .and_then(|c| plex_art::list_items(c.as_ref(), &section))
                .map_err(|e| plex_art::scrub(&e, &token))
                .map(|items| {
                    let _ = tx.send(ArtMsg::Progress {
                        text: format!("Checking {} movie folders…", items.len()),
                        frac: 0.5,
                    });
                    ctx.request_repaint();
                    let rows = plex_art::plan(&items, &maps, replace, &plex_art::Probe::disk());
                    (items, rows)
                });
            let _ = tx.send(ArtMsg::Planned(res));
        }));
    }

    fn art_export(&mut self, ctx: &egui::Context) {
        let Some((base, token)) = self.art_base_and_token() else { return };
        let Some(log_dir) = self.art_log_dir() else {
            self.plex_art.status = "No settings folder for the undo log; export is not possible.".into();
            return;
        };
        let rows = self.plex_art.rows.clone();
        self.plex_art.status = "Downloading artwork…".into();
        self.plex_art.errors.clear();
        self.plex_art.worker = Some(spawn_art(ctx, move |tx, cancel, ctx| {
            let c = match client(&base, &token) {
                Ok(c) => c,
                Err(e) => {
                    let mut rep = ExportReport::default();
                    rep.errors.push(("Plex".into(), e));
                    let _ = tx.send(ArtMsg::Exported(rep));
                    return;
                }
            };
            let mut t = Ticker::new();
            let mut rep = plex_art::export(&rows, c.as_ref(), &log_dir, &cancel, &mut |i, n, name| {
                if t.due() {
                    let _ = tx.send(ArtMsg::Progress {
                        text: format!("Saving {i} / {n}  {name}"),
                        frac: if n == 0 { 1.0 } else { i as f32 / n as f32 },
                    });
                    ctx.request_repaint();
                }
            });
            for e in rep.errors.iter_mut() {
                e.1 = plex_art::scrub(&e.1, &token);
            }
            let _ = tx.send(ArtMsg::Exported(rep));
        }));
    }

    fn art_undo(&mut self, ctx: &egui::Context, log: PathBuf) {
        self.plex_art.status = "Undoing the last export…".into();
        self.plex_art.worker = Some(spawn_art(ctx, move |tx, _cancel, _ctx| {
            let _ = tx.send(ArtMsg::Undone(plex_art::undo(&log)));
        }));
    }

    pub(super) fn plex_art_poll(&mut self) {
        let Some(w) = &self.plex_art.worker else { return };
        let msgs: Vec<ArtMsg> = w.rx.try_iter().collect();
        let mut finished = false;
        for m in msgs {
            match m {
                ArtMsg::Progress { text, frac } => self.plex_art.progress = (text, frac),
                ArtMsg::Sections(res) => {
                    finished = true;
                    match res {
                        Ok(secs) => {
                            let movies: Vec<&Section> = secs.iter().filter(|s| s.kind == "movie").collect();
                            self.plex_art.status = if movies.is_empty() {
                                format!(
                                    "Connected, but no movie libraries were found ({} other librar{}). TV libraries are not supported yet.",
                                    secs.len(),
                                    if secs.len() == 1 { "y" } else { "ies" }
                                )
                            } else {
                                format!(
                                    "Connected: {} movie librar{}. Choose one, check the path mappings, then click Preview.",
                                    movies.len(),
                                    if movies.len() == 1 { "y" } else { "ies" }
                                )
                            };
                            if !movies.iter().any(|s| s.key == self.s.plex_art.section)
                                && let Some(first) = movies.first()
                            {
                                self.s.plex_art.section = first.key.clone();
                            }
                            self.plex_art.sections = secs;
                            self.save_settings();
                        }
                        Err(e) => self.plex_art.status = e,
                    }
                }
                ArtMsg::Planned(res) => {
                    finished = true;
                    match res {
                        Ok((items, rows)) => {
                            let w = rows.iter().filter(|r| r.action.writes()).count();
                            let unmapped = rows.iter().filter(|r| r.action == Action::SkipNoMapping).count() / 2;
                            let mut s = format!(
                                "{} movies: {w} image{} to save, {} skipped.",
                                items.len(),
                                if w == 1 { "" } else { "s" },
                                rows.len() - w
                            );
                            if unmapped > 0 {
                                s.push_str(&format!(
                                    " {unmapped} movie{} not covered by a path mapping (see the Plex path in the list).",
                                    if unmapped == 1 { " is" } else { "s are" }
                                ));
                            }
                            self.plex_art.status = s;
                            self.plex_art.items = items.len();
                            self.plex_art.rows = rows;
                        }
                        Err(e) => {
                            self.plex_art.status = e;
                            self.plex_art.rows.clear();
                        }
                    }
                }
                ArtMsg::Exported(rep) => {
                    finished = true;
                    self.plex_art.status = format!(
                        "{}Saved {} new file{}{}{}. Undo last export removes them again.",
                        if rep.cancelled { "Canceled. " } else { "" },
                        rep.written,
                        if rep.written == 1 { "" } else { "s" },
                        if rep.replaced > 0 { format!(", replaced {} (old files backed up)", rep.replaced) } else { String::new() },
                        if rep.errors.is_empty() { String::new() } else { format!(", {} error(s)", rep.errors.len()) },
                    );
                    self.plex_art.errors = rep.errors;
                    self.plex_art.rows.clear();
                    self.plex_art.planned_with = None;
                }
                ArtMsg::Undone(res) => {
                    finished = true;
                    match res {
                        Ok(u) => {
                            self.plex_art.status = format!(
                                "Undo removed {} file(s) and put back {} old file(s).{}",
                                u.deleted,
                                u.restored,
                                if u.kept.is_empty() {
                                    String::new()
                                } else {
                                    format!(" {} file(s) changed since the export were left alone.", u.kept.len())
                                }
                            );
                            self.plex_art.errors =
                                u.errors.into_iter().map(|(p, e)| (p.display().to_string(), e)).collect();
                        }
                        Err(e) => self.plex_art.status = e,
                    }
                }
            }
        }
        if finished {
            self.plex_art.worker = None;
            self.plex_art.progress = (String::new(), 0.0);
        }
    }

    pub(super) fn plex_art_window(&mut self, ctx: &egui::Context) {
        if !self.plex_art.open {
            return;
        }
        self.plex_art_confirm(ctx);
        let mut open = self.plex_art.open;
        let fs = self.s.font_size;
        let busy = self.plex_art.worker.is_some();
        let mut connect = false;
        let mut preview = false;
        egui::Window::new("Plex artwork export (advanced)")
            .id(egui::Id::unique(("plex-art", self.layout_gen)))
            .open(&mut open)
            .resizable(true)
            .default_pos([fs * 6.0, fs * 4.0])
            .default_size([fs * 70.0, fs * 46.0])
            .min_size([fs * 36.0, fs * 26.0])
            .show(ctx, |ui| {
                ui.label(
                    RichText::new(
                        "Saves the posters and backgrounds Plex already has as poster.jpg / fanart.jpg next to each movie file, \
                         so Jellyfin, Kodi, Emby (and Plex itself) find them in the folder. Nothing is overwritten.",
                    )
                    .weak(),
                );
                ui.add_space(4.0);
                ui.add_enabled_ui(!busy, |ui| {
                    egui::Grid::new("plex-art-grid").num_columns(2).spacing([fs * 0.6, fs * 0.35]).show(ui, |ui| {
                        ui.label(RichText::new("Plex server").strong());
                        ui.horizontal(|ui| {
                            let r = ui.add(
                                egui::TextEdit::singleline(&mut self.s.plex_art.server_url)
                                    .hint_text("http://truenas:32400")
                                    .desired_width(fs * 22.0),
                            );
                            if r.lost_focus() {
                                self.save_settings();
                            }
                            ui.label(RichText::new("address and port (usually 32400)").weak().small());
                        });
                        ui.end_row();
                        ui.label(RichText::new("Plex token").strong());
                        ui.horizontal(|ui| {
                            let r = ui.add(
                                egui::TextEdit::singleline(&mut self.s.plex_art.token)
                                    .password(!self.plex_art.show_token)
                                    .hint_text("paste your X-Plex-Token")
                                    .desired_width(fs * 22.0),
                            );
                            if r.lost_focus() {
                                self.s.plex_art.token = plex_art::clean_token(&self.s.plex_art.token);
                                self.save_settings();
                            }
                            let eye = if self.plex_art.show_token { "Hide" } else { "Show" };
                            if ui.small_button(eye).on_hover_text("Show or hide the token while you check it").clicked() {
                                self.plex_art.show_token = !self.plex_art.show_token;
                            }
                            if !self.s.plex_art.token.trim().is_empty() {
                                ui.label(
                                    RichText::new(format!("saved ({})", plex_art::masked(&self.s.plex_art.token)))
                                        .color(green())
                                        .small(),
                                );
                                if ui.small_button("Forget").on_hover_text("Remove the token from Organimizer.ini").clicked() {
                                    self.s.plex_art.token.clear();
                                    self.save_settings();
                                }
                            }
                        });
                        ui.end_row();
                        ui.label("");
                        ui.add(egui::Label::new(RichText::new(TOKEN_HELP).weak().small()).wrap());
                        ui.end_row();
                    });
                    ui.add_space(4.0);
                    ui.label(RichText::new("Path mappings").strong()).on_hover_text(
                        "Plex reports the paths it sees on the server. Tell Organimizer where the same folder is on this PC. \
                         The longest matching Plex path wins.",
                    );
                    ui.label(
                        RichText::new("Folder as Plex sees it  ⏵  the same folder on this PC, e.g. /mnt/pool/movie ⏵ \\\\NAS\\movie")
                            .weak()
                            .small(),
                    );
                    let mut remove: Option<usize> = None;
                    let mut edited = false;
                    for (i, m) in self.s.plex_art.mappings.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            let a = ui.add(
                                egui::TextEdit::singleline(&mut m.plex)
                                    .hint_text("/mnt/pool/movie")
                                    .desired_width(fs * 16.0),
                            );
                            ui.label("⏵");
                            let b = ui.add(
                                egui::TextEdit::singleline(&mut m.local)
                                    .hint_text("\\\\NAS\\movie")
                                    .desired_width(fs * 16.0),
                            );
                            if a.lost_focus() || b.lost_focus() {
                                edited = true;
                            }
                            if ui.small_button("✖").on_hover_text("Remove this mapping").clicked() {
                                remove = Some(i);
                            }
                        });
                    }
                    if let Some(i) = remove {
                        self.s.plex_art.mappings.remove(i);
                        edited = true;
                    }
                    if self.s.plex_art.mappings.len() < organimizer::settings::MAX_ART_MAPPINGS
                        && ui.button("+ Add mapping").clicked()
                    {
                        self.s.plex_art.mappings.push(Mapping::default());
                    }
                    if edited {
                        self.save_settings();
                    }
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui.button("Connect").on_hover_text("Check the address and token and list the libraries").clicked() {
                            connect = true;
                        }
                        let movies: Vec<Section> =
                            self.plex_art.sections.iter().filter(|s| s.kind == "movie").cloned().collect();
                        ui.label("Library");
                        let cur = movies
                            .iter()
                            .find(|s| s.key == self.s.plex_art.section)
                            .map(|s| s.title.clone())
                            .unwrap_or_else(|| {
                                if movies.is_empty() { "(click Connect)".into() } else { "(choose)".into() }
                            });
                        ui.add_enabled_ui(!movies.is_empty(), |ui| {
                            egui::ComboBox::from_id_salt("plex-art-lib").selected_text(cur).width(fs * 14.0).show_ui(
                                ui,
                                |ui| {
                                    for s in &movies {
                                        ui.selectable_value(&mut self.s.plex_art.section, s.key.clone(), &s.title);
                                    }
                                },
                            );
                        });
                        ui.checkbox(&mut self.plex_art.replace, "Replace existing artwork").on_hover_text(
                            "Off (default): a folder that already has poster.jpg / fanart.jpg is skipped. \
                             On: the old file is copied to the backup folder first and put back by Undo.",
                        );
                        if ui
                            .add_enabled(!self.s.plex_art.section.is_empty(), egui::Button::new("Preview"))
                            .on_hover_text("List what would be written and what is skipped. Nothing is saved yet.")
                            .clicked()
                        {
                            preview = true;
                        }
                    });
                });
                if busy {
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::ProgressBar::new(self.plex_art.progress.1)
                                .text(&self.plex_art.progress.0)
                                .desired_width(ui.available_width() - fs * 6.0),
                        );
                        if ui.button("Cancel").clicked()
                            && let Some(w) = &self.plex_art.worker
                        {
                            w.cancel.store(true, Ordering::Relaxed);
                        }
                    });
                }
                ui.add(egui::Label::new(RichText::new(&self.plex_art.status).small()).wrap());
                for (who, e) in self.plex_art.errors.iter().take(6) {
                    ui.label(RichText::new(format!("{who}: {e}")).color(red()).small());
                }
                let stale = self.plex_art.planned_with.as_ref().is_some_and(|(m, s, r)| {
                    let now: Vec<Mapping> = self
                        .s
                        .plex_art
                        .mappings
                        .iter()
                        .filter(|m| !m.plex.trim().is_empty() && !m.local.trim().is_empty())
                        .cloned()
                        .collect();
                    *m != now || *s != self.s.plex_art.section || *r != self.plex_art.replace
                });
                if stale && !self.plex_art.rows.is_empty() {
                    ui.label(RichText::new("Settings changed since the preview: click Preview again.").color(amber()).small());
                }
                ui.add_space(4.0);
                let table_h = (ui.available_height() - fs * 3.0).max(fs * 6.0);
                if self.plex_art.rows.is_empty() {
                    ui.label(
                        RichText::new("The preview list appears here: what is written, what is skipped and why.")
                            .weak()
                            .small(),
                    );
                    ui.add_space(fs);
                } else {
                    self.plex_art_table(ui, table_h, busy);
                }
                ui.horizontal(|ui| {
                    let n = self.plex_art.rows.iter().filter(|r| r.include && r.action.writes()).count();
                    if ui
                        .add_enabled(!busy && n > 0 && !stale, egui::Button::new(format!("Export {n} image{}", if n == 1 { "" } else { "s" })))
                        .on_hover_text("Download the ticked images from Plex and save them. An undo log is written.")
                        .clicked()
                    {
                        self.plex_art.confirm = Some(ArtConfirm::Export);
                    }
                    let log = self.art_log_dir().and_then(|d| plex_art::find_latest_log(&d));
                    if ui
                        .add_enabled(!busy && log.is_some(), egui::Button::new("Undo last export"))
                        .on_disabled_hover_text("No artwork export to undo")
                        .on_hover_text("Delete the files the last export created and put back any replaced files")
                        .clicked()
                        && let Some(p) = log
                    {
                        match plex_art::read_log(&p) {
                            Ok(l) => {
                                self.plex_art.confirm = Some(ArtConfirm::Undo {
                                    created: l.created.len(),
                                    restored: l.backups.len(),
                                    started: l.started,
                                    log: p,
                                })
                            }
                            Err(e) => self.plex_art.status = e,
                        }
                    }
                    if ui.link("Help").clicked() {
                        self.open_guide_page("plex-artwork");
                    }
                });
            });
        self.plex_art.open = open;
        if connect {
            self.art_connect(ctx);
        }
        if preview {
            self.art_preview(ctx);
        }
    }

    fn plex_art_table(&mut self, ui: &mut egui::Ui, height: f32, busy: bool) {
        let fs = self.s.font_size;
        let rows = &mut self.plex_art.rows;
        egui_extras::TableBuilder::new(ui)
            .id_salt("plex-art-table")
            .striped(true)
            .resizable(true)
            .max_scroll_height(height)
            .min_scrolled_height(height)
            .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
            .column(egui_extras::Column::exact(fs * 1.8))
            .column(egui_extras::Column::initial(fs * 13.0).at_least(80.0).clip(true))
            .column(egui_extras::Column::initial(fs * 6.0).at_least(50.0).clip(true))
            .column(egui_extras::Column::initial(fs * 12.5).at_least(80.0).clip(true))
            .column(egui_extras::Column::remainder().at_least(140.0).clip(true))
            .header(fs * 1.6, |mut h| {
                h.col(|_| {});
                for t in ["Movie", "Image", "Action", "Saved as"] {
                    h.col(|ui| {
                        ui.strong(t);
                    });
                }
            })
            .body(|body| {
                body.rows(fs * 1.6, rows.len(), |mut row| {
                    let r = &mut rows[row.index()];
                    row.col(|ui| {
                        if r.action.writes() {
                            ui.add_enabled(!busy, egui::Checkbox::without_text(&mut r.include));
                        }
                    });
                    row.col(|ui| {
                        let l = ui.add(egui::Label::new(&r.item).truncate());
                        if let Some(f) = &r.plex_file {
                            l.on_hover_text(format!("Plex path: {f}"));
                        }
                    });
                    row.col(|ui| {
                        ui.label(r.kind.label());
                    });
                    row.col(|ui| {
                        let c = match r.action {
                            Action::Write => green(),
                            Action::Replace => amber(),
                            _ => ui.visuals().weak_text_color(),
                        };
                        ui.label(RichText::new(r.action.label()).color(c));
                    });
                    row.col(|ui| {
                        let t = match (&r.dest, &r.plex_file) {
                            (Some(d), _) => d.display().to_string(),
                            (None, Some(f)) => format!("Plex path: {f}"),
                            _ => String::new(),
                        };
                        ui.add(egui::Label::new(t.clone()).truncate()).on_hover_text(t);
                    });
                });
            });
    }

    fn plex_art_confirm(&mut self, ctx: &egui::Context) {
        let Some(c) = self.plex_art.confirm.take() else { return };
        let fs = self.s.font_size;
        let mut go = false;
        let mut cancel = false;
        let (title, body, ok) = match &c {
            ArtConfirm::Export => {
                let rows = &self.plex_art.rows;
                let n = rows.iter().filter(|r| r.include && r.action.writes()).count();
                let rep = rows.iter().filter(|r| r.include && r.action == Action::Replace).count();
                (
                    "Save artwork from Plex?".to_string(),
                    format!(
                        "{n} image{} will be downloaded from Plex and saved next to the movie files.{}\n\n\
                         Existing files are never overwritten{}. An undo log is written to the settings folder.",
                        if n == 1 { "" } else { "s" },
                        match rep {
                            0 => String::new(),
                            1 => " 1 existing file is replaced; it is backed up first.".to_string(),
                            r => format!(" {r} existing files are replaced; they are backed up first."),
                        },
                        if rep > 0 { " without a backup copy" } else { "" }
                    ),
                    "Export",
                )
            }
            ArtConfirm::Undo { created, restored, started, log } => (
                "Undo the last artwork export?".to_string(),
                format!(
                    "Deletes the {created} file(s) the export of {started} created (only if unchanged since) \
                     and puts back {restored} replaced file(s).\n\n{}",
                    log.display()
                ),
                "Undo",
            ),
        };
        let m = egui::Modal::new(egui::Id::unique("plex-art-confirm")).show(ctx, |ui| {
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
                ArtConfirm::Export => self.art_export(ctx),
                ArtConfirm::Undo { log, .. } => self.art_undo(ctx, log),
            }
        } else if !cancel {
            self.plex_art.confirm = Some(c);
        }
    }
}
