# Organimizer 3.2.1

By PrimeCrew Software. Formerly **PhotoSorter** (2.x; the last PhotoSorter
release is [v2.0.5](https://github.com/primecrew/Organimizer/releases/tag/v2.0.5)).

Organimizer is a free, open-source Windows 10/11 **batch file renamer**,
**photo organizer**, and **Plex / Jellyfin / Emby / Kodi media organizer**
(Rust + eframe/egui), with Steam screenshot renaming, subtitle matching, and
exact duplicate finding. It ships as a portable zip (one exe you can run from
any folder) and an optional installer, with five tabs:

- **Organize** – renames files with an ordered, ReNamer Pro-style rule list
  and then, optionally, moves them into date folders such as `March 2024`
  inside each file's own folder (the PhotoSorter pipeline).
- **Movies & TV** – analyzes movies, TV episodes, extras and subtitles and
  names them the way Plex, Jellyfin, Emby and Kodi expect. **Rename only**
  (default) renames files inside the folders they are already in; **Full sort**
  builds the library folders, inside the chosen folder or in your library
  folders. **Move subtitles next to videos** (3.1.4, on by default) picks up
  files from a `Subs` / `Subtitles` folder (and loose scene-named files) and
  places them next to their video as `<video>.<lang>[.sdh|.forced].ext`.
  **Rename own folders in place** (3.1.14, on by default) renames a folder
  that already holds one movie or show (`Some.Movie.2010.1080p.BluRay\`)
  to `Some Movie (2010)\` instead of nesting a new folder inside it.
- **Private Library** (3.2.0) – wizard for turning your own videos (game captures, phone clips, family events) into a Plex/Jellyfin-friendly TV show (`<Show>\Season YYYY\<Show> - SYYYYEnn - YYYY-MM-DD Title.ext`). Reads dates from filenames first, then MP4/MOV metadata, then file modified time; cleans titles; lets you edit dates and titles in a review grid while keeping the `<Show> - SYYYYEnn - YYYY-MM-DD ` prefix locked; re-sorts and renumbers automatically when you edit a date; skips rows with warnings; and keeps power-user extras (saved name aliases, `poster.jpg` copy, configurable empty-title fallback, and exact-duplicate flagging) behind a collapsed **Advanced** section.
- **Game Screenshots** (3.1.1) – finds Steam screenshot names
  (`270880_20261121133319_1.png`), looks up the game on Steam's public store
  listing (no API key; results cached in `steam-games.json` beside the INI),
  and renames them with an editable template (default `GameName yyyymmdd nnn.ext`),
  with an editable folder template (default `{YYYY}_{MM} {game}`, so folders sort by date; Game folder / Date prefix checkboxes, or your own).
  A name you type is saved and never looked up again. **Game catalog…** browses the whole cache even when no folder is scanned.
- **Quick rename** (3.1.3) – rename a mixed folder in place with a free-form
  prefix and a date / counter template (default `{YYYY}{MM}{DD} {n:3}`), with
  optional audio. The Organize rule editor is unchanged. Optional **Check for
  duplicates** (3.1.9, next to Include subfolders, off by default, own ini
  key) flags exact duplicate photos and videos; Leave in place still
  renames them, or extras can move to `_Duplicates` in the source folder.

Everything is shown in a preview first, nothing is ever overwritten or
deleted, and the last run can be undone.

> **Branch note:** 3.1.12 (UI layout polish) is the official Latest release.
> 3.1.13 (Quick rename: dropped files list), 3.1.14 (Movies & TV:
> rename own folders in place; Tools › Plex artwork export) and 3.1.15
> (Movies & TV: files are ticked after a manual TMDB match; Select all /
> Select none), 3.1.16 (Movies & TV: Doctor Who specials and show
> years) 3.1.17 (Movies & TV: Select all / none fixes, TV episode
> assignment for DVD rips, Auto / TV shows / Movies) 3.2.0 (new **Private Library** wizard tab for personal videos) and **3.2.1** (Private Library: resizable setup area and wrapped, centered hints) are pre-releases on `v3-organimizer`.
> OpenSubtitles stays on `feature/opensubtitles` and is not in this
> release.
>
> **User guide:** [docs/guide/README.md](docs/guide/README.md)

## Features

- **Rename rules** modelled on den4b ReNamer Pro: stack rules in order
  (insert, delete, remove, replace, regex, serialize/number, case, clean up,
  insert date, insert folder name and more), each with on/off, reorder,
  duplicate and delete.
- **Check for duplicates** (Organize tab, 3.1.6, moved next to Include subfolders in 3.1.7, off by default): finds
  exact duplicate photos and videos (same bytes) among the files being
  sorted and already in the destination date folders. Preview marks extras
  as Duplicate of the keeper; Leave in place (default) or Move to
  `_Duplicates`. Nothing is deleted; Undo restores moves.
- **Check for duplicates** on Quick rename (3.1.9, off by default, own
  setting): same matching among the files being renamed. Leave in place
  still applies the planned new name and only flags the extra; or Move to
  `_Duplicates` in the source folder.
- **Find duplicates…** (Tools menu, 3.1.9): scan a folder (Include
  subfolders on by default) for exact duplicate photos and videos.
  Leave in place is report only; or Move to `_Duplicates` in that folder.
  Progress and cancel; nothing is deleted; Undo restores moves.
- **Plex artwork export… (advanced)** (Tools menu, 3.1.14): reads the movie
  posters and backgrounds from your Plex Media Server (address + your
  X-Plex-Token) and saves them as `poster.jpg` / `fanart.jpg` next to each
  movie (`<video>.jpg` / `<video>-fanart.jpg` when movies share a folder).
  Path mappings (`/mnt/pool/movie` ⏵ `\\NAS\movie`), preview first, never
  overwrites (optional replace with backup), Undo last export. The token
  is stored only in the ini, masked in the window, sent only as a request
  header and never logged. Movie libraries only.
- **Use standard extensions** (Tools › Options › File names, 3.1.10, on
  by default): `.jpeg` / `.jfif` / `.jpe` / `.jif` / `.jfi` (and
  uppercase `.JPG` / `.JPEG`) become `.jpg`; `.mpeg` / `.mpe` (and
  uppercase `.MPG`) become `.mpg`. Not a rename rule. Only the
  extension is changed; Undo restores it.
- **Date folders**: `Month YYYY` by default, other ready-made layouts, a
  folder-name builder, an Advanced template field, and nested folders
  (`2024\03 March`). Dates come from filename, EXIF / video metadata,
  modified or created time, in a configurable priority order.
- **Movies & TV tab** (3.0): movie / episode / extra / subtitle detection
  (`Title.2010.1080p…`, `S01E02`, `1x02`, Season folders, Specials,
  date-based shows, multi-episode files, editions, `-trailer` and extras
  folders, `Subs` folders and language / forced / SDH tags, including SDH
  and forced detected from the subtitle text when the name has no flag,
  samples skipped), names such as `Heat (1995)\Heat (1995).mkv` and
  `Show\Season 01\Show - s01e02 - Title.mkv`, a confidence per file
  (green / amber / red), and an editor for type, title, year, edition,
  season, episode, episode title and extra type.
- **Subtitle pickup** (Movies & TV tab, 3.1.4, on by default): finds
  `.srt` / `.ass` / `.ssa` / `.vtt` / `.sub`+`.idx` in `Subs` /
  `Subtitles` (any depth, including RARBG-style packs) and loose
  scene-named files, matches them to a video by `SxxExx` or title, and
  moves them next to it as `<video>.<lang>[.sdh|.forced].ext`. Preview
  first, untick to skip, unmatched files are listed and left, never
  overwrites (`.eng` / `.en.1`). Empty `Subs` folders stay unless you
  tick an optional Remove empty row. Turn the option off to leave
  Rename-only subtitles in their own folder.
- **Episode titles** (Movies & TV tab, on by default): new names are
  `Show (Year) - s01e03 - Title`. A TMDB confirm of one episode fills
  titles for the rest of that show from the season list. Turn the
  checkbox off to drop episode titles from new names.
- **Game Screenshots tab** (3.1.1): detects Steam screenshot file names,
  looks up the game on Steam's public store listing (politely, in the
  background, no key), and proposes names from a filename template (default
  `{game} {YYYY}{MM}{DD} {n}`, i.e. `GameName yyyymmdd nnn.ext`). Tokens match
  the Organize tab (`{YYYY}`, `{MMMM}`, `{MM}`, `{n}` / `{n:4}`, `{/}` folders;
  `{mm}` is minutes). Names are cached in `steam-games.json` beside
  Organimizer.ini (the cache wins; you can edit it). Amber rows need a name;
  a name you type is saved. Folder options: a folder template (default `{YYYY}_{MM} {game}`) edited by
  the Game folder / Date prefix checkboxes, or by hand. **Game catalog…**
  (also under Tools) lists every cached game even when no folder is scanned;
  you can rename, restore the Steam name, or delete a cache entry (never
  files). Rename only keeps files where they are. Same preview / confirm /
  undo safety as the other tabs. Organimizer is not affiliated with Valve.
- **Quick rename tab** (3.1.3): rename a mixed folder in place with a
  free-form prefix and a date / counter template (default `{YYYY}{MM}{DD} {n:3}`).
  Tokens match Game Screenshots, plus `{name}`, `{type}` and `{ext}`.
  Images and Video are on by default; tick Audio, Documents, Folders,
  Everything or Custom for those types. The Organize tab and its rule
  editor are unchanged. Same preview, collision suffix, undo log and
  Keep original dates as the other tabs.
- **Optional TMDB lookup** (off by default): with your own free TMDB key
  (stored only in your INI) Organimizer lists TMDB matches for you to
  confirm; offline otherwise. HTTPS via `ureq` + `rustls`. The packaged user guide explains
  step by step how to get a key.
- **File types**: Images & videos (default, the 2.x list), Images, Videos,
  Audio, Documents, Archives, All files or a custom list. Programs, scripts,
  shortcuts, system and hidden files are always protected.
- **Folder blacklist** (Tools > Folder Blacklist…): Windows system folders
  by default (from the environment: SystemRoot, Program Files, ProgramData,
  AppData, …, plus drive roots); add / edit / remove / reset. Blocked
  folders cannot be chosen and are skipped while scanning; matching is
  case-insensitive and component-wise (`C:\Windows` ≠ `C:\WindowsStuff`).
- **Favorites**: a ☆/★ toggle next to the folder field, a Favorites menu
  and a Manage Favorites window (rename, edit, reorder, remove).
- **Live preview**, **undo** (JSON undo log written before anything moves),
  **collision safety** (never overwrites; ` (1)` suffixes; Windows name
  rules checked), **presets**, Dark / Light / Follow system theme and
  window memory.
- **In-place updates** (3.0.9): Help › Check for updates… (and, unless you
  turn it off in Options, an automatic check at most once a day) looks at
  the latest GitHub release. A newer stable Organimizer is offered with its
  notes; nothing is installed until you click **Update now**. The official
  setup or zip is SHA-256-checked against the release SHA256SUMS, then
  applied in the same folder. Organimizer.ini and user files are kept.
  Older releases such as PhotoSorter v2.0.5 are never treated as an update.
- **Settings** in a commented `Organimizer.ini`: beside the exe for the
  portable zip, `%APPDATA%\PrimeCrew Software\Organimizer` when installed
  (no registry). PhotoSorter's `PhotoSorter.ini` is imported on first start
  and never modified.

**Download (this pre-release, 3.1.17):** `Organimizer-v3.1.17-win64.zip` (portable) or
`Organimizer-v3.1.17-setup.exe`. Official Latest remains [v3.1.12](https://github.com/primecrew/Organimizer/releases/tag/v3.1.12). (installer: Start Menu › PrimeCrew Software ›
Organimizer, Add/Remove Programs "Organimizer"; it upgrades an installed
PhotoSorter 2.x or Organimizer 3.0.0/3.0.1 and removes leftover program
files, the old "PrimeCrew Organimizer" shortcut and a duplicate Add/Remove
entry). Both contain README.txt, the offline user guide in `docs\`, LICENSE, COPYRIGHT and
THIRD-PARTY-NOTICES.txt.

End-user docs: `dist/v3.1.17/README.txt` (shipped as `README.txt` with a 3.1.17 build) and the packaged
HTML guide built from `docs/guide/` (shipped as `docs\index.html` next to the exe),
together with `LICENSE`, `COPYRIGHT` and `dist/v3.1.0/THIRD-PARTY-NOTICES.txt` (generated at release; older copies are no longer kept in the tree); older versions' README.txt under `dist/v2.*` and `dist/v3.*`,
v1 docs: `dist/README.txt`. Version history: [CHANGELOG.md](CHANGELOG.md).
User guide: [docs/guide/README.md](docs/guide/README.md) (the packaged HTML is built from this folder).
Test notes: `docs/v2/TEST-SUMMARY.md`, `docs/v3/TEST-SUMMARY.md`.
Current guide screenshots: `docs/guide/images/`. Unique historical 3.0 shots (lookup, favorites, blacklist, installer, first-start) remain in `docs/v3/screenshots/`.

TMDB: This product uses the TMDB API but is not endorsed or certified by
TMDB.

## Window layout (top to bottom) and why

0. **Header** – the app icon, "Organimizer", the version and a
   one-line description, with the theme toggle and A−/A+ text size on the
   right. **Menu bar** – File (New Project Ctrl+N, Open Folder… Ctrl+O, Undo
   Last Run…, Exit), Presets (Load ▸, Save current as preset…, Manage
   Presets…), Favorites (add/remove current folder, the favorites, Manage
   Favorites…), Tools (Options…: file types, custom list, TMDB key, Auto
   date priority; Folder Blacklist…; Manage Favorites…; Open Settings / Undo
   Log Folder), Help (F1 → User Guide, `docs\index.html` next to the exe, or the online GitHub
   guide if that copy is missing, via `ShellExecuteW`; About… with the TMDB attribution).
   **Tabs** – Organize (steps 1–5 below) | Movies & TV (source, destination,
   TMDB status; table with confidence dots; "Correct this file" panel;
   Apply / Undo bar).
1. **Source & filter** – folder with the ☆/★ favorite toggle, include
   subfolders (off by default since 2.0.4), "Check for duplicates"
   (off by default, immediately to the right of Include subfolders),
   file-type picker with a summary + "Options…" button.
2. **Rename rules** – ReNamer-style list: checkbox per rule, ⏶/⏷ reorder,
   duplicate, delete, ✏ inline editor, "➕ Add rule" menu, presets row.
3. **Output folder** – "Sort into date folders" toggle + date source; a
   folder-name builder (ready-made layouts with a live example, "Build your
   own…" Year / Month / Day / order / separator controls, and an "Advanced"
   raw template field with a token legend, kept in sync; inline warnings);
   fallback, ambiguous dates and the Auto priority summary under "More
   options".
4. **Live preview** – Before / After name, current and destination folder,
   date, action and notes (validation warnings); "By destination" and
   "Results / errors" tabs.
5. **Apply + Undo** – always visible bar at the bottom.

The order is the order of the pipeline (pick files → rename → choose folder →
check → commit), so the window reads like the data flows and nothing below a
step can be affected by something further down. Steps 1–3 sit in one
resizable, collapsible, scrollable panel so the preview keeps most of the
height; Apply/Undo is pinned so it is never scrolled away, and Apply is only
enabled when the preview is current and no rule has an error.
Rarely-changed settings (the 26-entry extension list and the Auto priority
editor) live in Tools > Options since 2.0.2 to keep the main window short.

Since 2.0.3 the window remembers its position, size, maximized state, the
height of the top panel, the preview column widths and which sections are
collapsed (`[Window]` in `Organimizer.ini`; saved on exit and ~1.5 s after a
change, clamped on restore so it is never off-screen or tiny). 3.1.2 adds
**Remember window position and layout** in Options (on by default, including
for older INI files), the Movies & TV side-editor width, preview columns on
every tab, and the last active tab. Turning the option off stops saving and
clears the saved layout (theme and text size stay). Tools >
Options > Appearance has Dark / Light / Follow system, text size, the
remember checkbox and "Reset window layout"; the ☀/🌙 icon in the top bar
stays as a quick toggle.
Folder templates may contain `{/}` to make nested folders such as
`{YYYY}{/}{MM} {MMMM}` → `2024\03 March`; each level is sanitised on its own
and every created level is recorded in the undo log.

## Include subfolders: off by default (since 2.0.4)

A fresh start (no `Organimizer.ini`) now has "Include subfolders" unticked,
so the preview and Apply only touch the files directly inside the chosen
folder; tick the box to also scan every subfolder (each folder with photos
then gets its own date folders). A missing or invalid `include_subfolders`
value in `[General]` or in a `[Preset:Name]` section also means off.
**Upgrading:** an INI saved by an older version normally contains
`include_subfolders = true` (the old default); that saved choice is kept,
not overridden. To switch to the new default, untick the box (it is saved on
exit), set the line to `false`, delete the line, or delete the INI. Presets
that store an explicit value keep it. File > New Project still keeps the
current "Include subfolders" setting.

## Code layout

| Path | Purpose |
|---|---|
| `src/lib.rs` | core library (no GUI), fully unit tested |
| `src/scan.rs` | folder walk (no symlink following, protected / hidden / blacklisted folders skipped), extension filter |
| `src/filetypes.rs` | file type groups, custom list, protected extensions / names / folders |
| `src/blacklist.rs` | folder blacklist: defaults from the environment, component-wise case-insensitive matching with `*` / `*:` |
| `src/favorites.rs` | favorites list (add / toggle / edit / reorder, INI lines) |
| `src/plex.rs` | Plex analysis (movies, episodes, extras, subtitles, confidence), Plex paths, plan building |
| `src/tmdb.rs` | optional TMDB lookup (key detection, URLs, JSON parsing; HTTPS with `ureq` + `rustls` behind the `net` feature) |
| `src/filename_date.rs` | smart filename date parser |
| `src/date_source.rs` | Filename / EXIF (+ MP4/MOV creation time) / Modified / Created, Auto priority, fallback |
| `src/template.rs` | folder template `{MMMM} {YYYY}` (+ `{/}` nested levels), ready-made layouts, builder ⇄ template mapping, warnings, "already sorted" detection |
| `src/rename.rs` | rename rules (`RuleSpec` data + compiled `Box<dyn RenameRule>`), INI encoding, Windows name validation/sanitising |
| `src/plan.rs` | pipeline `RenameStage` (rules) → `FolderStage` (Month YYYY); collision resolution incl. same-batch renames |
| `src/ops.rs` | apply (rename, case-only rename, copy+verify+delete across volumes), undo log written first, undo |
| `src/settings.rs` | commented `Organimizer.ini` (beside the exe, or `%APPDATA%` when installed: `choose_ini_path`) incl. `[Rules]`, `[Preset:Name]` (+ `scope`), `[Blacklist]`, `[Favorites]`, `[Plex]`; one-time import of `PhotoSorter.ini`; atomic save with `.bak` |
| `src/window_state.rs` | `[Window]` layout values: parse, validate and clamp the restored placement to the monitors' work areas |
| `src/session.rs` | File > New Project reset + confirmation reasons, preset summaries |
| `src/about.rs` | product, publisher (PrimeCrew Software), version and license strings for About and the header |
| `src/desktop.rs` | open the offline user guide (`docs\\index.html`) or folders with the default app (`ShellExecuteW`, no shell), monitor work areas |
| `src/gui.rs`, `src/gui_v3.rs`, `src/main.rs` | egui front-end (Organize tab; Plex tab, blacklist editor, favorites in `gui_v3.rs`), background workers, debounced live preview |
| `examples/e2e.rs` | headless driver used for end-to-end tests (not shipped) |

With no rule enabled the rename stage is a no-op and behaviour is identical
to v1 (covered by `no_enabled_rules_is_identical_to_v1`).

## Rules (den4b ReNamer names)

Insert, Delete, Remove, Replace, Rearrange, Extension (set to another
image/video extension or detect from file content), Strip, Case, Serialize,
Randomize, Padding, Clean up, Translit, Reformat date, Regular expressions,
plus Insert date (plan / filename / EXIF / modified / created date with a
strftime format), Insert folder name and Extension case. Not implemented:
Pascal Script (runs code), User Input / Mapping (manual name lists).

## Build (cross-compile from Linux)

```sh
rustup target add x86_64-pc-windows-gnu
sudo apt install gcc-mingw-w64-x86-64-posix        # linker + windres
cargo test --no-default-features                    # core tests on Linux
cargo build --release --target x86_64-pc-windows-gnu
scripts/build-release.sh   # release: exe (--remap-path-prefix), notices, zip, NSIS setup.exe, SHA256SUMS
# run the core tests as a Windows binary under Wine
CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUNNER=wine64 cargo test --no-default-features --target x86_64-pc-windows-gnu
# headless end-to-end run with a preset from an INI
cargo run --no-default-features --example e2e -- <folder> <Organimizer.ini> --preset "Name" [--apply] [--undo]
```

The release build links statically (`+crt-static`, `-static`; see
`scripts/build-release.sh`), so the exe only imports DLLs that ship with
Windows, and remaps build-machine paths so none end up in the exe. The
version resource names PrimeCrew Software as the company.

## Installer

`installer/installer.nsi` (NSIS 3, built by `scripts/build-release.sh`
with `makensis`) follows the shared PrimeCrew installer look (Encode FFS,
Tweakinator): per-user by default (`%LOCALAPPDATA%\Programs\Organimizer`,
no admin rights) or for everyone (`Program Files\Organimizer`), Start Menu
shortcut `PrimeCrew Software\Organimizer.lnk` (shared brand
folder; leftover `PrimeCrew Organimizer.lnk` from 3.0.0/3.0.1 is removed),
optional desktop shortcut, Add/Remove Programs entry
"Organimizer" under `...\Uninstall\Organimizer`, in-place
upgrade with the "Updating existing installation: … v<old> → v<new>"
banner. An installed PhotoSorter 2.x (`...\Uninstall\PhotoSorter`) is
detected as an upgrade ("PhotoSorter v2.0.5 → Organimizer
v3.0.7"); after installing, setup removes the old PhotoSorter program
files, shortcuts and uninstall entry (never settings, undo logs or user
files). It writes `Organimizer.installed` next to the exe;
`settings::choose_ini_path` then uses
`%APPDATA%\PrimeCrew Software\Organimizer\Organimizer.ini`. The
uninstaller removes only what setup installed and the brand folder only
when it is empty. `scripts/gen-third-party-notices.py` writes
THIRD-PARTY-NOTICES.txt from `cargo metadata`.

## Changelog

See [CHANGELOG.md](CHANGELOG.md): 0.1.0 (v1.0), 2.0, 2.0.1, 2.0.2, 2.0.3, 2.0.4, 2.0.5, 3.0.0, 3.0.1, 3.0.2, 3.0.3, 3.0.4, 3.0.5, 3.0.6, 3.0.7, 3.0.8, 3.0.9, 3.1.0, 3.1.1, 3.1.2, 3.1.3, 3.1.4, 3.1.6, 3.1.7, 3.1.8, 3.1.9, 3.1.10, 3.1.11, 3.1.12, 3.1.13, 3.1.14.

## License

Copyright (C) 2026 PrimeCrew Software. Licensed under the GNU General Public License v3.0 or later. See LICENSE and COPYRIGHT.

The TMDB logo in `assets/tmdb/` is TMDB's approved attribution logo, a
trademark of TMDB, and not covered by the GPL.

