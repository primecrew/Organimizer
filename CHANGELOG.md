# Changelog

All versions are Windows 10/11 builds (portable exe; from 2.0.5 also an
installer). None of them is code-signed, and so far they have been tested on
Linux and under Wine only, not on a real Windows PC.

## 3.2.1 – Private Library: resizable setup area (branch `v3-organimizer`, pre-release)
- Fixed the Private Library setup area collapsing and hiding controls on Windows. The first frame now uses a fixed initial height that fits the basic setup rows at 100%, 125% and 150% display scaling.
- Drag the divider between the setup area and the review grid to resize them. The chosen height is saved in `Organimizer.ini` when Remember window position and layout is on.
- The setup area scrolls when Advanced is expanded or the window is small. Narrow windows or large text place the folder options on a separate row, and empty-state hints wrap and stay centered. On this tab, the header and status bar reserve room for the controls on the right.

## 3.2.0 – Private Library wizard tab for personal videos (branch `v3-organimizer`, pre-release)
- **New Private Library tab**: turns personal videos (game captures, phone clips, family events) into a Plex/Jellyfin-friendly TV-style show (`<Show>\Season YYYY\<Show> - SYYYYEnn - YYYY-MM-DD Title.ext`), numbered in date order within each year (ties keep a stable order by original filename).
- **Multi-folder source & Show name**: pick a main folder and optionally merge additional folders into the same show; Show name defaults to the folder name and is editable. Only video files are touched; other files are ignored.
- **Smart date & title suggestions**: extracts dates from filenames first (`YYYYMMDD`, `YYYY-MM-DD`, `YYYY-M-D`, `YYYY_MM_DD`, `YYYY.MM.DD`), then MP4/MOV `mvhd` creation time, then file modified time, showing the date source per row. Cleans titles by stripping the show name, date, separators, and trailing junk punctuation, tidying capitalization while preserving acronyms/CamelCase, and using a configurable fallback word (default `Episode`) when empty.
- **Editable review grid with locked prefix**: each row shows the original filename, date source, editable date (editing a date re-sorts and renumbers episodes automatically), read-only locked prefix (`<Show> - SYYYYEnn - YYYY-MM-DD `), editable title, live final-path preview, warnings for illegal Windows characters / invalid dates / duplicate final names / existing-file collisions, and a per-row **Reset** button. Rows with warnings are skipped on Apply.
- **Collapsed Advanced section**: configurable empty-title fallback, whole-word case-insensitive name aliases saved in `Organimizer.ini` (`[PrivateLibrary]`), optional `poster.jpg` copy into the show folder (never overwrites unless **Replace existing poster.jpg** is ticked), and exact-duplicate flagging (same size + SHA-256; flag only, never deletes).
- **Apply & Undo**: reuses Organimizer's standard non-overwriting Apply and Undo log.
- **Help & guide**: added **Help › Private Library…** and `docs/guide/private-library.md`, including a Plex & Jellyfin setup tip (**Plex Series Scanner** + **Personal Media Shows** agent + `poster.jpg`).

## 3.1.17 – Movies & TV: Select all / Select none fixes, TV episode assignment for DVD rips, Auto / TV shows / Movies (branch `v3-organimizer`, pre-release)
- **Select none** and the tick box in the table header now untick every
  file, including a file you ticked by hand that would not change (for
  example one that is "(already there)"). The header tick box follows the
  rows: it shows a dash when some files are ticked, also when the only
  ticked files would not change. Clicking a ticked or dashed header box
  unticks every file. When **Select all** finds nothing to tick, a short
  note next to the buttons says so.
- **Files with no usable names** (DVD rips such as `VIDEO TS-1.mp4`,
  `VIDEO TS-2.mp4`, …): assign them to TV episodes by searching TMDB by
  show name and year, choosing the show, the season and "Start at
  episode". Files are taken in name order (`VIDEO TS-2` before
  `VIDEO TS-11`) and get the episode numbers and titles of that season. A
  warning appears when the number of files does not match the episodes;
  untick, move Up / Down or pick another episode. For movies, search by
  title and year. Nothing changes until **OK - use these names**, and
  nothing on disk until Apply.
- **What is in the folder?**: **Auto** (default), **TV shows**, **Movies**.
  Auto detects movies and episodes from the names, as before. TV shows
  treats every file as a TV episode and looks up TV shows; Movies treats
  every file as a movie and looks up movies. Counts and lookup controls
  follow the choice; what does not apply is hidden. The choice lasts until
  Organimizer is closed.
- **Help / guide:** updated, with screenshots. The note on moves to another
  drive says the copy is checked by size.

## 3.1.16 – Movies & TV: specials without SxxEyy, SxxE00, show years; help note on moves to another drive (branch `v3-organimizer`, pre-release)
- **Show name + episode title, no SxxEyy** (for example
  `Doctor.Who.The.Time.Of.The.Doctor.2013.1080p.BluRay...`): when other files
  in the scan are episodes of that show, or the show was picked on TMDB, the
  file becomes a special of that show (Season 00) instead of a movie. Films
  such as `Doctor Who The Movie (1996)` and `Doctor.Who.1996...` stay movies.
- **`SxxE00`** (for example `Doctor.Who.2005.S13E00.The.Power.Of.The.Doctor`)
  is a special: Season 00. No number is invented; the row is amber ("needs a
  look") and starts unticked.
- **TMDB season 0 by title:** after the show is picked on TMDB, specials
  without a number get the TMDB season 0 number as a suggestion (still
  amber). Numbered specials are compared with TMDB season 0 by title, and a
  difference is shown in Why; the proposed name is not changed.
- **Show without a year** (`Doctor Who S09E01 The Magicians Apprentice...`)
  joins the show year used by the other files in the scan
  (`Doctor Who (2005)`). If the scan has several years for that show, the row
  is amber and asks you to check.
- **Help / guide:** note on moves to another drive or network share.

## 3.1.15 – Movies & TV: files ticked after a manual TMDB match; Select all / Select none (branch `v3-organimizer`, pre-release)
- **Movies & TV: a manual TMDB match now ticks the files it names.**
  When you picked the right title with **Look up** (a movie, a TV season,
  from a line in "What you have" or from **Look up the selected file**) and
  clicked **OK - use these names**, the names went into the preview but the
  files stayed unticked if detection had left them unticked, so nothing was
  applied until you ticked them one by one. Now the confirmed files that
  would be renamed or moved are ticked:
  - a file you unticked in the match window is not changed and stays unticked;
  - files that are already correct, skipped or not identified stay unticked;
  - the high-confidence subtitles of a ticked file are ticked with it; amber
    SDH / forced subtitles stay unticked;
  - a folder rename the match brings in follows the normal rules: an own
    folder renamed in place is ticked, the scanned folder itself stays
    unticked, and folders with other files stay as they are.
  The status line says how many files were named and how many were ticked.
  Nothing is renamed until Apply, as before.
- **Movies & TV: Select all / Select none.** The filter line above the file
  list has **Tick: Select all | Select none**, and the tick box in the table
  header is a master tick box: ticked when every file that can change is
  ticked, a dash when only some are. Select all (or the header box) ticks
  every file that would be renamed or moved and leaves already-correct,
  skipped and unidentified files unticked; Select none unticks every file.
  Folder renames have their own ticks and are not changed by these controls.

## 3.1.14 – Movies & TV: rename own folders in place; Plex artwork export (branch `v3-organimizer`, pre-release)
- **Movies & TV: a movie's or show's own folder is renamed in place.**
  When a folder already holds just one movie (for example
  `Some.Movie.2010.1080p.BluRay\` with the movie, its subtitles, an `.nfo`
  and artwork) or one show, Organimizer now renames **that folder** to
  `Some Movie (2010)` (or `Show (Year)`) instead of creating a new
  `Some Movie (2010)\` folder and moving the file into it. In Full sort,
  `Season NN` folders are still created inside a show folder. Works in
  both modes.
- These renames are listed under **Folder renames** above the file list,
  **ticked** by default (untick one to keep that folder name). The scanned
  folder itself is still offered unticked, as before. They are renamed
  after the files, deepest first, and **Undo last run** puts the old names
  back.
- Only folders whose contents are video, subtitles, `.nfo`, images and
  theme music are renamed. A folder that also holds other files (for
  example `setup.exe` or a `.txt`) is shown in amber with the file names
  and left as it is; its video is handled the way it was before.
- Loose files and folders that hold several movies still get a new
  `Title (Year)` folder each (unchanged). Full sort into separate
  **Library folders** is unchanged too.
- Never overwrites: if the new folder name already exists, the row is
  amber, the folder is not renamed, and the files are still renamed inside
  it.
- New option next to **Episode titles**: **Rename own folders in place**
  (on by default; `[Plex] rename_own_folders` in the ini). Off brings back
  the old behaviour (always a new folder).
- **Tools › Plex artwork export… (advanced).** Enter your Plex server
  address (for example `http://truenas:32400`) and your Plex token
  (X-Plex-Token; short instructions next to the field), pick a movie
  library and click **Preview**. Organimizer lists every movie with the
  file it would write: `poster.jpg` and `fanart.jpg` in the movie's
  folder, or `<video name>.jpg` and `<video name>-fanart.jpg` when several
  movies share a folder (or the movie lies directly in the library
  folder).
- **Path mappings** turn the paths Plex sees on the server into the same
  folders on this PC, for example `/mnt/pool/movie` ⏵ `\\NAS\movie`. Add
  as many as you need (`movie`, `movie2`, …); the longest match wins.
  Movies without a matching mapping are listed as skipped, with their Plex
  path.
- Existing artwork is **never overwritten**: by default those rows are
  skipped. **Replace existing artwork** (off) copies the old file to a
  backup folder in the settings folder first. **Undo last export** deletes
  only the files that export created (and only if they are unchanged) and
  puts the backups back.
- The token is stored only in `Organimizer.ini` on this PC
  (`[PlexArtwork]`), masked in the window (Show / Forget buttons), sent
  only to your server in a request header (never in a web address), and
  never written to an undo log or status line. Clear messages for a wrong
  token (401) or an unreachable address. 5 s connect / 20 s read timeouts.
- TV libraries are not supported by the artwork export yet (movie
  libraries only).
- This is a pre-release on `v3-organimizer`. The Latest GitHub release
  remains 3.1.12. `master` is unchanged.

## 3.1.13 – Quick rename: dropped files list (branch `v3-organimizer`, pre-release)
- **Quick rename** has a **Source** choice at the top of step 1: **Folder**
  (the existing behaviour) or **Dropped files**. Drag photos, videos or
  folders from Explorer onto the Quick rename tab and they go into a
  **files list**; the source switches to **Dropped files** automatically.
  **Add files…** opens a multi-select file picker for the same list.
- A dropped folder adds its image and video files (and subfolders when
  **Include subfolders** is on). Other files are skipped with a short note,
  for example “3 skipped (not photo/video)”. Files already in the list are
  ignored. Files can come from different folders; each is renamed in place
  in its own folder.
- List controls: an empty-state hint “Drag files here”, **Remove selected**,
  **Clear**, **Add files…**, and **Sort** by As dropped, Name or Date.
  Tick files and use **▲ Up** / **▼ Down** to reorder them by hand.
  Numbering and counters follow the list order (counters stay per
  containing folder, or per folder and day).
- The preview, clash suffixes, no-overwrite, **Use standard extensions**,
  **Check for duplicates** (Move to `_Duplicates` lands beside each file)
  and **Undo last run** work with the list. Files that are missing or moved
  at Apply time are skipped with a note instead of an error. After Apply or
  Undo the list follows the new names, so it can be used again.
- The list and source choice are kept for the current session only.
- Documentation: the 3.1.12 notes no longer call 3.1.12 a pre-release
  (it is the released Latest).
- This is a pre-release on `v3-organimizer`. The Latest GitHub release
  remains 3.1.12. `master` is unchanged. No OpenSubtitles support in
  this release.

## 3.1.12 – UI layout polish (official Latest release)
- **Organize** setup panel (steps 1–3) grows with the rules list so the
  Output folder stays visible, up to a cap that leaves room for the
  preview. You no longer need to drag the splitter after adding rules.
  A height you do drag is still remembered. Reset window layout returns
  to automatic sizing.
- **Find duplicates:** the scan summary is two short wrapping lines
  instead of one tight paragraph. The window’s size and position are
  saved in Organimizer.ini under `[FindDuplicates]` when **Remember
  window position and layout** is on, and cleared by Reset window layout.
- **Quick rename:** the New name column starts wider (it uses the leftover
  table width), stays resizable, and shows the full name on hover.
- **Options:** a tighter layout, with File dates beside File names and
  TMDB beside Date detection when the window is wide enough, so those
  groups need less scrolling. On a narrow window the groups still stack.
- Clipped-text pass at the 760×480 minimum and 1280×900 default: wrapping
  on the Organize source and Apply rows, the top tab bar, and the preview
  filter row, so labels stay readable without changing behaviour.
- Released as the official Latest release (3.1.12). No OpenSubtitles
  support in this release.

## 3.1.11 – Official release of 3.1.9–3.1.10
- Official Latest release of the 3.1.9 and 3.1.10 features: **Check for
  duplicates** on Quick rename, **Tools › Find duplicates…**, **Use
  standard extensions** in Tools › Options › File names, and recognition
  of `.jfif` / `.jfi` / `.jif` / `.jpe` and `.mpe`.
- Help and screenshots updated for those features (main tabs, Find
  duplicates, Options › File names, Help menu).
- Small UI polish: the Find duplicates window keeps a usable size with a
  short hint before you scan; the Options window is a little wider so
  the File names preference fits; the Tools › Options tooltip covers
  every group; the File dates caption mentions Quick rename.

## 3.1.10 – Standard JPEG and MPEG extensions (branch `v3-organimizer`, pre-release)
- **Use standard extensions: .jpeg/.jfif/etc. to .jpg, .mpeg/.mpe to .mpg**
  in Tools › Options › File names (on by default, saved in Organimizer.ini).
  A global preference, not a rename rule. Photos named `.jpeg`, `.jfif`,
  `.jpe`, `.jif` or `.jfi` (any case, including `.JPG` and `.JPEG`) are
  planned with the extension `.jpg`. Videos named `.mpeg` or `.mpe` (any
  case, including `.MPG`) are planned with `.mpg`. Other video types such
  as `.mp4`, `.m2ts`, `.ts` and `.m2v` are left alone. Only the extension
  is changed; file bytes are not. The preview shows the change; clashes
  use the usual ` (n)` suffix; Undo restores the original name and
  extension. Applies on Organize (including when there are no rename
  rules), Quick rename and Game Screenshots. Turn it off to keep the
  original extensions.
- `.jfif`, `.jfi`, `.jif`, `.jpe` and `.mpe` are recognized as image /
  video types everywhere (Organize, Quick rename, Find duplicates, Game
  Screenshots, and the default Images & videos list).

## 3.1.9 – Duplicate checks on Quick rename, and Tools › Find duplicates (branch `v3-organimizer`, pre-release)
- **Quick rename:** optional **Check for duplicates**, immediately to the
  right of **Include subfolders** (off by default; own ini key
  `quick_rename_check_for_duplicates` in `[QuickRename]`). Uses the same
  exact-match (size, prefix hash, SHA-256) and keeper rule as Organize,
  comparing files in the Quick rename selection against each other only
  (photos and videos). Extras are marked “Duplicate of &lt;keeper&gt;”.
  **Leave in place** (default) still applies the planned in-place rename
  and only flags the extra; **Move to `_Duplicates`** puts it under a
  `_Duplicates` folder inside the source folder, keeping relative
  subfolders, with ` (n)` on a name clash. Nothing is deleted; Undo
  restores names and moves.
- **Tools › Find duplicates…:** a standalone window. Pick a folder
  (**Include subfolders** on by default), click **Scan**, and preview
  each group (keeper plus extras). Same matching and keeper rule; image
  and video files only; progress and cancel. **Leave in place** is
  report only; **Move to `_Duplicates`** uses a `_Duplicates` folder
  inside the scanned folder. Nothing is deleted or overwritten; Undo
  restores moves. The last folder and Include subfolders setting are
  saved in `[FindDuplicates]`.
- Help covers both: the Quick rename chapter, a new Find duplicates
  chapter, and this README.

## 3.1.8 – Official release of 3.1.0–3.1.7 (branch `v3-organimizer`, also on `master`)
- First Latest GitHub release since 3.0.9. Behaviour matches 3.1.7; help
  and end-user docs now cover everything added after 3.0.9:
  Game Screenshots (Steam names, templates, Game catalog), remember
  window position and layout (Tools › Options, on by default), Quick
  rename (mixed folders, prefix and date/counter template), Move
  subtitles next to videos on Movies & TV (on by default, including
  Subs / Subtitles folders), and Check for duplicates on Organize
  (Source step, next to Include subfolders, off by default; Leave in
  place or Move to `_Duplicates`; nothing is deleted; Undo restores
  moves).
- No OpenSubtitles support in this release (that work stays on
  `feature/opensubtitles`).

## 3.1.7 – Check for duplicates next to Include subfolders (branch `v3-organimizer`)
- On the Organize tab, **Check for duplicates** is in step 1 (Source &
  filter), immediately to the right of **Include subfolders**, so it is
  easier to find. Behaviour, tooltip, the ini key and the off-by-default
  setting are unchanged. The collapsed Source summary mentions
  “duplicates check on” when the option is on. Leave in place / Move to
  `_Duplicates` stays in the preview Action column.

## 3.1.6 – Optional duplicate check on Organize (branch `v3-organimizer`)
- **Check for duplicates** on the Organize tab only (off by default, saved
  in Organimizer.ini). Finds exact duplicate photos and videos (same
  bytes) among the files being sorted and already in the destination
  Month YYYY folders they would land in, so re-running the same card
  does not create a ` (1)` copy.
- Files are grouped by size, then a short prefix hash, then a streamed
  SHA-256, on the existing preview worker, with progress and cancel.
  The keeper is the earliest resolved date, then the shortest path,
  then alphabetical; a file already at the destination always wins.
- Extras are marked “Duplicate of &lt;keeper&gt;”. Action: Leave in place
  (default) or Move to `_Duplicates` (inside the destination root,
  source-relative subfolders kept, ` (n)` on a name clash). Per-row
  untick works. Nothing is deleted; Undo restores moves. The preview
  shows how many duplicates were found and the space they take.

## 3.1.4 – Subtitle pickup on Movies & TV (branch `v3-organimizer`, not released yet)
- **Move subtitles next to videos** (on by default) on the Movies & TV tab.
  `Subs` / `Subtitles` is not a Plex or Jellyfin standard; those apps want
  a sidecar next to the video named `<video>.<lang>[.sdh|.forced].ext`
  (for example `Star Trek Prodigy S02E01.en.srt` and
  `Star Trek Prodigy S02E01.en.sdh.srt`). Organimizer now looks in the
  active folder and in child folders (any depth, including RARBG-style
  `Subs/<episode name>/2_English.srt`) plus loose scene-named files beside
  the videos, for `.srt` / `.ass` / `.ssa` / `.vtt` / `.sub`+`.idx`.
  Each file is matched to a video by `SxxExx`, the episode folder name,
  or a unique movie title / the only video in the folder. Language and
  SDH / HI / forced flags are taken from the name (`eng` / `English` / `en`
  → `en`). Unmatched files are listed and left where they are.
- The preview shows a clear from → to row for each move; you can untick
  rows. When a video is being renamed, its subtitles follow the new name.
  Existing files are never overwritten: a second English track uses `.eng`
  or `.en.1`, not `en (1).srt`. Undo puts everything back.
- Emptied `Subs` folders are left in place. An optional **Remove empty**
  row is offered, unticked, and Apply removes that folder only if it is
  actually empty. Turn **Move subtitles next to videos** off to keep the
  pre-3.1.4 Rename-only behaviour (subtitles stay in their own folder).

## 3.1.3 – Quick rename (branch `v3-organimizer`, published as a GitHub pre-release; Latest remains 3.0.9)
- New **Quick rename** tab for a mixed folder of random-named photos, videos
  and (optionally) audio. Type a free-form prefix (`My Crap From_`) and a
  one-line template; files are renamed in place. The default template
  `{YYYY}{MM}{DD} {n:3}` turns that prefix and a 30 July 2025 photo into
  `My Crap From_20250730 001.jpg`. The Organize tab (rules, type picker,
  date folders) is unchanged.
- Template tokens match Game Screenshots where they overlap (`{YYYY}`,
  `{MM}`, `{DD}`, `{HH}`, `{mm}`, `{ss}`, `{n}` / `{n:3}`), plus `{name}`
  (original stem), `{type}` (photo / video / audio / document / folder / file) and `{ext}`. The
  original extension is kept if `{ext}` is omitted. `{n:3}` is a minimum
  width and grows past 999. Illegal characters in the prefix are replaced
  with `_` (`\ / : * ? " < > |` and control characters).
- Dates use Auto order (filename, EXIF, modified, created); the preview
  shows the source and when a fallback was used. Counter: one sequence
  per folder (sorted by date then name) or restart each day.
- Everything-style type checkboxes on Quick rename only: Everything,
  Folders, Audio, Video, Images, Documents (rtf, doc, docx, txt, pdf, odt,
  md) and Custom. Images and Video stay on by default; Audio and the
  others are off. Everything means all files with an extension (not
  folders — tick Folders separately). A visible note appears when a
  non-media type is selected. Hidden/system files, Organimizer.exe, its
  ini, undo logs, the app docs folder, steam-games.json, desktop.ini and
  Thumbs.db are always skipped. The Organize type picker is unchanged.
- Folders are renamed in place (direct children, or deeper when Include
  subfolders is on, deepest first). Date is the folder's modified time;
  `{type}` is `folder` and `{ext}` is empty. Files in a run are renamed
  first and folders last so Undo can restore folders first.
- Same safety as the other tabs: live preview, ` (n)` collision handling,
  no overwrite, undo log, Keep original dates. Settings persist in
  `[QuickRename]` in the portable INI.

## 3.1.2 – Remember window position and layout (branch `v3-organimizer`, not released yet)
- **Remember window position and layout** (Tools › Options › Appearance, on
  by default, including for older INI files) saves and restores the window's
  position, size and maximized state, the Organize setup-panel height, the
  Movies & TV side-editor width, preview column widths on every tab, which
  sections are open, and the last active tab. Saved in `[Window]` of the
  portable `Organimizer.ini` (on exit and about 1.5 seconds after a change),
  never in AppData or the registry. A window that would open off-screen or
  too small is centered at the default size; a window partly off the screen,
  or bigger than it, is moved or shrunk onto a connected monitor.
- **Reset window layout** still puts the window back to the defaults
  immediately. Turning the option off stops saving and clears the saved
  layout (theme and text size are kept).

## 3.1.1 – Game Screenshots templates and catalog (branch `v3-organimizer`, not released yet)
- The Game Screenshots tab has user-editable **filename** and **folder**
  templates, using the same token style as Organize folder names (`{YYYY}`,
  `{MMMM}`, `{MM}`, `{DD}`, `{/}` for a subfolder). The default filename
  `{game} {YYYY}{MM}{DD} {n}` still produces `GameName yyyymmdd nnn.ext`.
  `{mm}` is minutes (so it does not clash with `{MM}` for month); `{n:4}`
  sets the counter padding (it still grows past that width). The extension
  is always appended.
- The folder template default is `{YYYY}_{MM} {game}` (Game folder and Date
  prefix on): a single folder that sorts by date in Explorer, e.g.
  `2026_11 American Truck Simulator`. The two checkboxes edit the template
  (Game only is `{game}`; Date prefix only is `{YYYY}_{MM}`; both off means
  no extra folders). A typed `\` is the same as `{/}`. Nested layouts such
  as `{game}{/}{YYYY}{/}{MMMM} {YYYY}` can still be typed by hand. Editing
  the text by hand overrides the checkboxes; they follow the template where
  they can. Existing 3.1.0 INI files keep their previous Game / Year / Month
  layout.
- **Game catalog…** (on the tab and under Tools) is always available, even
  with no folder scanned. It lists every entry in `steam-games.json` (App
  ID, Name, Source), with search, sortable columns and a count. The list is
  view-only until you Rename a row; saves use the same character rules, keep
  a `.bak`, and mark the name user-edited so Steam will not overwrite it.
  Restore Steam name is offered when the store title was kept; Delete asks
  for confirmation and removes the cache entry only, never screenshot files.
  Open file location shows the JSON in Explorer. A missing or empty file
  says “No games cached yet.” **Edit game names…** stays folder-scoped.
  The JSON still reads old plain id → name maps; new writes use objects with
  `name`, `source` and optional `steam_name`.
- Each field has a live example, a Reset to default button, and validation
  (unknown token, empty name, illegal characters). If the filename has no
  `{n}` and no time token (`{HH}`, `{mm}`, `{ss}`), Organimizer warns and
  appends `{n}` so names stay unique. Both templates are saved in
  Organimizer.ini.
- Counter continuation still works with a custom filename template: existing
  files that match the template set the next number for that game. Existing
  files are never overwritten.
- **Keep original dates** (on by default, one setting for all tabs, saved in
  Organimizer.ini) restores each file’s Created, Modified and Accessed times
  after a move or rename, and again on Undo. Same-volume renames usually keep
  them already; a copy-across-drives fallback writes the times back
  explicitly. A restore failure is noted in the results and does not fail
  the move. Folders the app creates are not stamped. The user guide covers
  NTFS vs exFAT / FAT precision.


## 3.1.0 – Game Screenshots tab (branch `v3-organimizer`, not released yet)
- A third tab, **Game Screenshots**, sits beside Organize and Movies & TV. It
  finds Steam screenshot names (`270880_20261121133319_1.png`: app id, date
  and time, then a number), looks up the game on Steam's public store listing
  (no API key; one request at a time, throttled, User-Agent set, in the
  background), and proposes `GameName yyyymmdd nnn.ext`. Only image files with
  that Steam name are picked up; everything else is left alone.
- Game names are cached in `steam-games.json` beside Organimizer.ini, as a
  plain id → name map you can edit. A cached id is never looked up again.
  Unknown or failed ids show as amber, unticked rows with an editable name;
  a name you type is saved to the JSON. **Edit game names…** lists the ids
  found in the current folder.
- The number `nnn` counts per game (not per day), in chronological order,
  zero-padded to 3 digits and growing to 4+ after 999. Re-running a folder
  that already has renamed files continues after the highest existing number
  for that game. Existing files are never overwritten.
- Folder options (Full sort): a Game folder (on by default) with optional Year
  and optional Month (`Month YYYY`, same wording as Organize). Destination is
  inside the source folder or a folder you choose. **Rename only** keeps files
  where they are.
- Same safety as the other tabs: preview first, amber rows start unticked,
  Apply asks for confirmation, an undo log is written, nothing is overwritten
  or deleted, and **Already organized** when there is nothing to change.
- The packaged user guide has a Game Screenshots chapter. Game names come
  from Steam; Organimizer is not affiliated with Valve.
- After **Help › Check for updates…** reports that you are up to date (or
  that a check failed), the status bar no longer stays on “Checking for
  updates…”.

## 3.0.9 – in-place updater and recaptured user-guide screenshots (branch `v3-organimizer`)
- **Help › Check for updates…** asks GitHub for the latest Organimizer release
  (`https://api.github.com/repos/primecrew/Organimizer/releases/latest`,
  unauthenticated). A release is offered only when its tag is a stable
  semver (`v3.0.9` style) newer than this build, it is not a draft or
  prerelease, and it ships the official `Organimizer-vX.Y.Z-setup.exe`,
  `-win64.zip` and `SHA256SUMS` assets. An older tag (for example
  PhotoSorter `v2.0.5`) never triggers a downgrade.
- **Automatically check for updates** is on by default (Tools › Options ›
  Updates, saved in Organimizer.ini only). When on, the check runs in the
  background at most once a day at startup and fails silently. Help ›
  Check for updates… always reports the result (“You're up to date”, an
  error, or what's new). Nothing is downloaded or installed until you
  click **Update now**.
- **Installed (setup):** the official setup.exe is downloaded to a temp
  folder, its SHA-256 is checked against the release SHA256SUMS, then it
  is run silently in the same folder (`/S /D=<current dir>`). The
  installer waits for the running exe to close and relaunches Organimizer.
  Organimizer.ini and user data are not touched.
- **Portable zip:** the official zip is downloaded, verified the same way,
  and only the shipped files (exe, docs, licenses) are extracted beside
  the exe. The running exe is renamed to `Organimizer.exe.old` and cleaned
  up on the next start. Organimizer.ini and other user files are kept.
- A checksum mismatch aborts; no file is installed.
- Packaged user-guide screenshots that still showed “for Plex” / “New name
  (Plex)” were recaptured in Dark theme.

## 3.0.8 – packaged user guide, starting-folder awareness, extras left in place (branch `v3-organimizer`, not released yet)
- **Help › User Guide** (F1) opens an offline HTML guide next to the program
  (`docs\index.html`), with dark-mode screenshots, the same way Encode FFS
  does. The installer and portable zip ship the guide. If that copy is
  missing, the app opens the online guide on GitHub. **Movies & TV naming…**
  and the TMDB key link open the matching guide pages.
- The guide covers rename rules and presets (with worked examples), the
  Movies & TV tab (Rename only, Full sort, folder fixes, Episode titles,
  amber and red rows, subtitle flags, undo) and photo/video sorting.
- **Starting-folder awareness:** Full sort no longer nests a second
  `Show (Year)` / `Movie (Year)` folder when you scan a folder that is
  already the show or movie root. Season folders (or the movie file) go
  directly inside it. If that folder is clearly the right title but the
  name is a little off (no year, wrong case, dots), an **unticked**
  folder-fix row offers to rename it. The undo log for a ticked starting-folder
  rename is written in the parent (not inside the folder being renamed),
  files are moved first, the folder is renamed last, and the Source path
  is updated so Undo still finds the log.
- **Already organized:** when a scan has nothing to move or rename, Apply
  is disabled and the button and status say “Already organized, nothing to change”.
- **Extras folders** (Deleted Scenes, Featurettes, Behind The Scenes,
  Interviews, Scenes, Shorts, Trailers, Other, Extras) are left in place,
  even when the files have `SxxExx` names. They are shown as extras with a
  Why note; they are never treated as episodes. Specials remains season 0
  (`Season 00`), not an extras folder.
- Server-neutral wording: the header, About description, and Movies & TV
  columns / buttons say “library layout” / “Plex, Jellyfin, and Emby”
  instead of “for Plex” or “New name (Plex)”.
- GitHub repository URLs now use `primecrew/Organimizer` (capital O).

## 3.0.7 – SDH/forced subtitle detection, Movies & TV tab (branch `v3-organimizer`, not released yet)
- Subtitles that have no SDH / forced flag in the file name are read (first 2 MB;
  UTF-8, UTF-16 or Windows-1252). A track is tagged `.sdh` when at least 10 cues
  and 3% of all cues are sound descriptions (`[…]`, letter-starting `(…)`, or ♪).
  A same-language sibling with under 25% of the longest track's cue count is
  tagged `.forced`. Naming is then `.en`, `.en.sdh` or `.en.forced`; only if two
  unmarked files of the same language still collide do they use `.en` / `.eng`.
  The Why column shows the reason, for example `SDH: 59 sound cues`.
  A fallback name (`.eng` or `.en.1`) means content could not tell the tracks
  apart: that row is amber, starts unticked, and Why says e.g. `Second English
  track; couldn't tell if SDH or forced, named .eng`. Content-detected SDH and
  forced rows stay ticked.
- The **Plex Media** tab is renamed **Movies & TV**. Help says it works with
  Plex, Jellyfin, Emby and Kodi (Plex-style names).
- Medium and Low confidence (amber / red) rows start **unticked** in both
  Rename only and Full sort; subtitles follow their video. Green (High)
  stays ticked.
- HELP.md: the user-guide link no longer says "with screenshots".
- README.md: the SmartScreen warning paragraph is removed.
- **Episode titles** checkbox on the Movies & TV tab (on by default, saved
  in Organimizer.ini). On: new names are `Show (Year) - s01e03 - Title`
  (title sanitized). Once TMDB confirms a show for any file, titles are
  filled for every episode of that show from the season list (one request
  per season, cached for the session). Off: episode titles are left out of
  new names, including titles that were in the source file name. A failed
  season fetch keeps the previous name and notes it in Why. Subtitles
  follow the video. Rename only and Full sort. Preview first; Apply / Undo
  unchanged.

## 3.0.6 – Plex "Rename only" mode, Recent folders (branch `v3-organimizer`, not released yet)
- Plex tab: new **Mode** choice at the top. **Rename only** is the default
  (most libraries already have the right folders): each video and subtitle
  is renamed inside the folder it is in, using the show folder
  (title, year, `{tmdb-ID}`), the `Season NN` folder and the movie folder.
  Nothing moves and no folder is created. Works when you choose a Season
  folder, a show / movie folder or a whole library folder. Extras in an
  extras folder keep it; extras next to a movie keep Plex's inline suffix.
  Doubtful folders (a Season folder outside a show folder, a movie not in
  its own folder, file and folder naming different titles) are
  flagged amber for Look up / the type-the-name prompt instead of guessed.
  A missing year alone is not flagged: the Why column notes that Plex
  folders are widely named `Show Title (yyyy)` / `Movie Title (yyyy)`,
  and an unticked folder fix adds the year when it is known.
- Rename only offers **folder name fixes** (`Season 2` -> `Season 02`,
  `Specials` -> `Season 00`, adding the year / `{tmdb-ID}`, official extras
  folder names) as separate preview rows, **unticked** by default. Ticked
  folders are renamed after the files (deepest first), never onto an
  existing name, never the chosen folder itself; Undo restores the old
  folder names.
- **Full sort** is the 3.0.5 behavior; its "In place" destination is now
  called **Inside source folder**. Changing the mode asks for a Rescan.
- The Source boxes (Organize and Plex Media) start **empty** on every
  launch. A **Recent** list next to each holds the last 4 folders used
  (most recent first, no duplicates, missing folders greyed out), stored
  as `recent1..recent4` in `Organimizer.ini`; the last folder of an older
  INI is moved into Recent.
- Help (HELP.md) explains the two modes; README.txt updated.
- Plex tab: two subtitle files for the same video no longer become
  `Name.en.srt` and `Name.en (1).srt` (Plex then shows the second as
  Unknown). Official flags from the source (`.sdh`, `.cc`, `.hi`,
  `.forced`) are kept; two unmarked files of the same language use the
  other official ISO code (`.en` / `.eng`). Same in Rename only.

## 3.0.5 – Plex naming Help, official extras and stacked files (branch `v3-organimizer`, not released yet)
- Help (F1) now has a **Plex tab** chapter that explains official Plex Media
  Server naming for movies, the eight extras folders and inline suffixes,
  TV shows (specials, multi-episode, date-based), common mistakes taken
  from Organimizer's own tests, and a cheat sheet. Rules are taken from
  Plex's support articles, not invented. **Help > Plex naming conventions...**
  and a **Plex naming conventions (Help)** button on an empty Plex tab
  open the same file; F1 from the Plex tab points at that chapter in
  Contents (Windows cannot jump to a Markdown heading in Notepad).
- Plex naming now keeps official stacked / split suffixes (`- pt1`,
  `- cd1`, `- disc1`, `- disk1`, `- dvd1`, `- part1`, parts 1-8) on
  movies and episodes, recognizes numbered extras suffixes such as
  `-deleted1`, and keeps a date-based episode in its existing `Season NN`
  folder instead of using the air-date year as the season.
- Installer `Organimizer-v3.0.5-setup.exe` and portable zip
  `Organimizer-v3.0.5-win64.zip`.

## 3.0.4 – type the name when TMDB lookup is unsure (branch `v3-organimizer`, not released yet)
- On the Plex tab, Look up asks you to type the movie or TV show name (and
  an optional 4-digit year) when the filename confidence is not High
  (Medium or Low) or when TMDB returns no matches. Movie / TV show is
  pre-filled from what was detected. The results window also has
  **Search for something else...** at any time. Enter searches, Esc
  cancels and leaves the preview unchanged. A typed name is remembered
  for that folder until the app is closed. Matching still goes through
  the usual preview, then Apply and Undo; nothing is renamed from the
  prompt.
- Installer `Organimizer-v3.0.4-setup.exe` and portable zip
  `Organimizer-v3.0.4-win64.zip`.

## 3.0.3 – LICENSE is the official GPL v3 text; COPYRIGHT file (branch `v3-organimizer`, not released yet)
- `LICENSE` is once again the unmodified official GNU GPL v3 text
  (byte-identical to `origin/master` and gnu.org `gpl-3.0.txt`), so GitHub
  can detect the license. The program copyright is in a new `COPYRIGHT`
  file (Organimizer, Copyright (C) 2026 PrimeCrew Software, GPL-3.0-or-later,
  pointing to LICENSE) and in the README. Both LICENSE and COPYRIGHT ship
  in the portable zip and the installer (and are removed by uninstall).
- Installer `Organimizer-v3.0.3-setup.exe` and portable zip
  `Organimizer-v3.0.3-win64.zip`.

## 3.0.2 – visible name Organimizer, About aligned (branch `v3-organimizer`, not released yet)
- The visible name is now **Organimizer** (capital O, same as the GitHub
  repo). Window title, header, Help > About, version-info ProductName /
  FileDescription, installer, Start Menu
  `PrimeCrew Software\Organimizer.lnk`, Add/Remove Programs "Organimizer",
  and docs. The publisher stays **PrimeCrew Software**. Install folder and
  settings path (`%APPDATA%\PrimeCrew Software\Organimizer`) are unchanged.
- Setup over 3.0.0/3.0.1 shows "Updating existing installation: Organimizer
  v3.0.1 → v3.0.2", writes the new shortcut, and deletes leftover
  `PrimeCrew Organimizer.lnk` (in the PrimeCrew Software folder, at the
  Start Menu root, and on the desktop). The Add/Remove key stays
  `Uninstall\Organimizer` (DisplayName is updated; no second entry).
  PhotoSorter 2.x leftover cleanup is unchanged.
- Help > About matches the other PrimeCrew apps (Tweakinator layout: centred
  window, 72 px icon, app name, "Version …", "by PrimeCrew Software",
  short description, copyright, license; Close). TMDB attribution is kept.
- Installer `Organimizer-v3.0.2-setup.exe` and portable zip
  `Organimizer-v3.0.2-win64.zip`.

## 3.0.1 – version bump, lookup and recognition build (branch `v3-organimizer`, not released yet)
- Version bump of the 3.0.0 build already given for Windows testing: the
  smarter per-file Plex recognition with the Why column, and the TMDB
  lookup windows (Mp3tag / Discogs style). No other feature changes.
- Installer `Organimizer-3.0.1-setup.exe` and portable zip
  `Organimizer-3.0.1-win64.zip`. An in-place upgrade from 3.0.0 shows
  "Updating existing installation: PrimeCrew Organimizer v3.0.0 → v3.0.1"
  and keeps the install folder.

## 3.0.0 – PrimeCrew Organimizer (branch `v3-organimizer`, not released yet)
- **Renamed** PhotoSorter → **PrimeCrew Organimizer**: window title,
  header, About, `Organimizer.exe` (version info ProductName "PrimeCrew
  Organimizer"), `Organimizer.ini`, `Organimizer-undo-*.json`, installer,
  Start Menu `PrimeCrew Software\PrimeCrew Organimizer.lnk`, Add/Remove
  Programs "PrimeCrew Organimizer", docs. Repository renamed to
  `primecrew/organimizer`.
- **Settings migration**: on first start `PhotoSorter.ini` (beside the exe
  or in `%APPDATA%\PrimeCrew Software\PhotoSorter`) is imported once with
  all presets; the old file is never modified or deleted. Undo also finds
  `PhotoSorter-undo-*.json` logs.
- **Installer** `Organimizer-3.0.0-setup.exe`: detects an installed
  PhotoSorter (HKCU/HKLM uninstall entry) and treats it as an upgrade with
  the shared banner "Updating existing installation: PhotoSorter v2.0.5 →
  PrimeCrew Organimizer v3.0.0"; installs next to it
  (`…\Programs\Organimizer`, same mode) and then removes only the old
  PhotoSorter program files, its shortcuts and its uninstall entry
  (settings, undo logs and user files are kept). Portable zip
  `Organimizer-3.0.0-win64.zip`.
- **Plex Media tab**: scan a folder, analyze movies / TV episodes / extras /
  subtitles, propose the Plex layout (in place or into Movies / TV library
  folders), per-file confidence (green / amber / red), editable overrides
  (type, title, year, edition, season, episode, last episode, episode
  title, extra type / name / movie-or-show), include checkboxes, filter,
  preview / Apply / Undo with the same never-overwrite and undo-log
  guarantees as the Organize tab.
- **Optional TMDB lookup** (off by default): the user's own key (API Read
  Access Token or v3 API key) stored only in `Organimizer.ini`; matches are
  listed for the user to confirm; TV matches fill the episode title;
  offline otherwise, friendly messages for network errors, 401 and 429.
  HTTPS via `ureq` + `rustls` (feature `net`). Help > About shows the TMDB
  logo and "This product uses the TMDB API but is not endorsed or certified
  by TMDB."; THIRD-PARTY-NOTICES has a TMDB section.
- **HELP.md** rewritten for 3.0 with a step-by-step "Getting a TMDB API
  key" section; Tools > Options links to it next to the key field.
- **File types**: Images & videos (default, unchanged 2.x list), Images,
  Videos, Audio, Documents, Archives, All files, Custom list (Tools >
  Options). Hard protections in every mode: executables, libraries,
  installers, scripts, shortcuts, system files, Organimizer/PhotoSorter
  settings and undo logs, hidden/system files and VCS / recycle-bin /
  System Volume Information folders. Rules can change an extension only
  between image/video types.
- **Folder blacklist** (Tools > Folder Blacklist…): defaults from the
  environment (SystemRoot/windir, ProgramFiles*, ProgramData, profile
  AppData, Default / All Users, Windows.old, Recovery, `$Recycle.Bin`,
  System Volume Information, EFI, drive roots, …); add / edit / remove,
  test a path, Reset to defaults. Case-insensitive, component-wise
  (prefix-safe) matching with `*` and `*:` wildcards. Blocked folders
  cannot be selected ("Folder not allowed") and are skipped in recursion.
- **Favorites**: ☆/★ toggle next to the folder field (Organize and Plex),
  Favorites menu, Manage Favorites window (add, rename, edit path, remove,
  reorder).
- **Fix (found in Windows testing):** Ctrl+V did not paste text copied in
  another program into any text field (e.g. the TMDB key in Tools > Options):
  the GUI was built without the system clipboard (eframe `clipboard`
  feature), so only an in-app clipboard existed. Copy and paste now use the
  Windows clipboard in every field (Options, blacklist and favorites editors,
  Plex "Correct this file" panel, main window).
- **Smarter Plex recognition** with a **Why** column: every row says in
  plain words why it got its name and folder (file name, sibling files,
  parent / grandparent folders, disc-rip structure, runtime, TMDB).
  "Almost right" names are normalised to exact Plex syntax (separators,
  year without parentheses or in brackets, editions, `S2 E5`, `2x05`,
  `Season 2 Episode 5`, `Season2` / `S02` / `Series 3` folders, unpadded
  numbers, a shorter show name in the file than in the folder). Extras lose
  the movie title in their name (`alien making of.mkv` ->
  `Behind The Scenes\Making of.mkv`, `Featurette - The Beast Within` ->
  `The Beast Within`); a keyword wins inside a generic `Extras` folder.
  Subtitles follow a video with the same name and other separators. Disc
  rips: MakeMKV `LABEL_t00` / `title_t00`, `B1_t03`, `BDMV` / `VIDEO_TS`;
  the longest file of a title is the main movie, shorter ones become extras
  by keyword or runtime. Media duration is read from MP4/MOV, MKV/WebM and
  AVI headers (pure Rust).
- **TMDB lookup windows** (Plex tab, optional, own key): "What you have"
  groups (movie + extras + subtitles, TV show per season) with Look up
  buttons; results with poster thumbnails, original title, overview and
  TMDB id, editable search and Movie / TV switch; a side-by-side match
  window (auto-match by season / episode, TMDB videos as name hints for
  extras, drop-down / Up / Down / untick); OK writes the names into the
  preview ("TMDB" in the Match column, "Confirmed on TMDB" in Why). Option
  "Add {tmdb-ID} to the folder name" (default on). Session cache, request
  pacing and one retry after HTTP 429. Self-contained modules
  (`lookup.rs`, `gui_lookup.rs`) so it can be backed out.
- Tests: 147 unit tests (Plex parser and recognition, duration headers,
  lookup grouping / matching / JSON fixtures, blacklist, protected types,
  favorites, settings migration, plus all 2.x tests), 111 near-miss name
  fixtures (`tests/near_miss.rs`) and 3 text-input regression tests
  (`tests/text_input.rs`); a Wine UI flow against a local mock TMDB
  (`tests/wine_lookup_flow.sh`, `tests/mock_tmdb.py`).

## 2.0.5 (git tag `v2.0.5`, 2026-11-21)
- Help > About: app icon (64x64), version, publisher (PrimeCrew Software),
  short description, portable / unsigned note, license line.
- Main-window header now shows the app icon, name and version.
- New `HELP.md` beside the exe (quick start + section stubs). Help (F1)
  opens it, or `README.txt` if HELP.md is missing.
- License is now GPL-3.0-or-later; `LICENSE` ships in the zip.
- Exe version info: CompanyName PrimeCrew Software, ProductName and
  FileDescription PhotoSorter, version 2.0.5. Release builds remap
  build-machine paths (`scripts/build-release.sh`).
- Wording: "Undo Last Run…" in the File menu (matches the Undo button),
  "date folders" instead of "Month folders" in the preview summary, US
  spelling (color, canceled, recognized), "Help file not found" dialog.
- More hover help: Open Folder, Undo Last Run, folder path field, preset
  Delete, Clear all, Sort into date folders, Date source, If no date found.
- Windows installer `PhotoSorter-2.0.5-setup.exe` (NSIS, modelled on the
  Encode FFS one): per-user (`%LOCALAPPDATA%\Programs\PhotoSorter`) or
  for everyone (Program Files), Start Menu shortcut in the shared
  "PrimeCrew Software" folder, optional desktop shortcut, Add/Remove
  Programs entry (publisher PrimeCrew Software), in-place upgrade without
  duplicate shortcuts. Uninstall removes only the installed files and
  shortcuts (the brand folder only when empty); photos, undo logs,
  settings and presets are never deleted.
- Setup shows clearly whether it updates or installs, in the same look as
  the other PrimeCrew Software installers. Upgrade: the first page and the
  Ready to install page start with "Updating existing installation:
  PhotoSorter v<old> → v<new>", followed by "Installed in: <path>" as plain
  text (no Browse; an update never moves the folder, and a per-user or
  all-users install stays that way). Fresh install: "New installation",
  folder page labelled "Install to:" with Browse. New Ready to install page
  (who, folder, shortcuts). Finish page: "Updated to v<new> in <path>" or
  "Installed v<new> to <path>".
- Installed mode: setup writes `PhotoSorter.installed` next to the exe and
  the app then keeps `PhotoSorter.ini` in
  `%APPDATA%\PrimeCrew Software\PhotoSorter`. A writable INI or a
  `PhotoSorter.portable` file next to the exe keeps portable mode, so the
  zip behaves as before. Undo logs stay in the sorted photo folder.
- Larger default window (1280 x 900); Browse / drop folds step 1 to its
  summary so steps 2 and 3 fit without scrolling.
- Preview counters with 0 are hidden (Files is always shown).
- "Clear all…" rules asks for confirmation.
- Theme button shows Light / Dark text instead of sun / moon glyphs.
- `THIRD-PARTY-NOTICES.txt` (crate licenses and notices, embedded font
  licenses: Ubuntu Font Licence 1.0, SIL OFL 1.1) in the zip and the
  installer.
- Fixed the two clippy warnings in `rename.rs` (regex compiled per Padding
  rule, identity map).
- No change to how files are renamed, moved or undone. "Include subfolders"
  stays off by default.

## 2.0.4 (git tag `v2.0.4`, 2026-10-27)
- "Include subfolders" is now **off** by default on a fresh start (no INI);
  a missing or invalid `include_subfolders` value also means off.
- An existing `PhotoSorter.ini` that saved `include_subfolders = true` keeps
  that choice; untick the box once to switch.

## 2.0.3 (`v2.0.3`, 2026-10-27)
- Remembers window position, size, maximized state, top-panel height,
  preview column widths and open/collapsed sections (`[Window]` in the INI),
  clamped so it never opens off-screen; "Reset window layout" in Options.
- Tools > Options > Appearance: Dark / Light / Follow system theme.
- Folder-name builder: ready-made layouts with a live example, "Build your
  own" controls, and an "Advanced" raw template field kept in sync.
- New `{/}` token for nested folders (e.g. `2024\03 March`); undo removes
  every created level.

## 2.0.2 (`v2.0.2`, 2026-10-27)
- Menu bar: File (New Project Ctrl+N, Open Folder Ctrl+O, Undo Last Apply,
  Exit), Presets (Load, Save, Manage), Tools (Options, Open Settings Folder,
  Open Undo Log Folder), Help (F1 opens README.txt, About placeholder).
- Extension list and Auto date priority moved to Tools > Options; the main
  window shows a one-line summary.
- Manage Presets: view, edit, duplicate, rename, delete; presets can load
  rules, folder options or both (`scope`).
- INI saved via a temp file, previous copy kept as `PhotoSorter.ini.bak`.

## 2.0.1 (`v2.0.1`, 2026-10-27)
- New app icon (orange folder with papers). No functional changes.

## 2.0 (`v2.0`, 2026-10-25)
- Ordered rename-rule list modelled on den4b ReNamer Pro (Insert, Delete,
  Remove, Replace, Rearrange, Extension, Strip, Case, Serialize, Randomize,
  Padding, Clean up, Translit, Reformat date, Regular expressions, plus
  Insert date, Insert folder name, Extension case), run before the folder step.
- Live before/after preview of names and destination folders.
- Video support (MP4/MOV creation date) and a media-only extension allowlist
  (images, camera RAW, video); everything else is ignored.
- Windows name validation (illegal characters, reserved names, trailing
  dots/spaces, path length); same-batch collision handling; undo restores
  names and locations.
- Named presets stored as `[Preset:Name]` sections in `PhotoSorter.ini`.

## 0.1.0 (git tag `v1.0`, 2026-10-25)
- First release: moves images into `Month YYYY` folders inside each image's
  own folder, with date from filename / EXIF / modified / created (Auto
  priority order), preview first, confirmation, JSON undo log + Undo,
  collision-safe ` (1)` suffixes, commented portable INI, dark/light theme.
