Organimizer 3.1.17  -  file renamer, date sorter, movie / TV organizer, Steam screenshot renamer and Quick rename
===============================================================================
PrimeCrew Software, for Windows 10/11. Formerly PhotoSorter (2.x).
Quick start and help: Help > User Guide (F1) opens the offline guide in docs\index.html
  (shipped next to Organimizer.exe). Online: https://github.com/primecrew/Organimizer/blob/v3-organimizer/docs/guide/README.md

WHAT IT DOES
  Organize tab (the PhotoSorter pipeline):
  1. Renames files with an ordered list of rules (modelled on den4b
     ReNamer: Insert, Delete, Remove, Replace, Serialize, ...). Images &
     videos by default; other file types can be picked (see FILE TYPES).
  2. Optionally moves them into date folders (default "Month YYYY", e.g.
     "March 2024"; other layouts such as "2024-03" or nested "2024\03
     March") created inside each file's OWN folder. Optional "Check
     for duplicates" (off by default, next to Include subfolders)
     finds exact duplicate photos and videos among the files being
     sorted and already in the destination date folders. Extras: Leave
     in place (default) or Move to _Duplicates. Nothing is deleted;
     Undo restores moves.
  Movies & TV tab (3.0; was "Plex Media"):
  3. Analyzes movies, TV episodes, extras and subtitles and proposes the
     folder layout Plex, Jellyfin, Emby and Kodi expect, in place or in
     your library folders, with a confidence per file and editable
     corrections (see MOVIES & TV TAB). "Move subtitles next to videos"
     (on by default) picks up files from a Subs / Subtitles folder
     (and loose scene-named files) and places them next to their video.
  Game Screenshots tab (3.1.1):
  4. Finds Steam screenshot names (app id, date and time, then a number),
     looks up the game on Steam's public store listing (no API key;
     results cached in steam-games.json beside Organimizer.ini) and
     renames them with an editable template (default "GameName yyyymmdd
     nnn.ext") and an optional date-prefixed game folder (see GAME
     SCREENSHOTS TAB).
  Quick rename tab (3.1.3):
  5. Renames a mixed folder in place with a free-form prefix (for
     example "My Crap From_") and a date / counter template (default
     "{YYYY}{MM}{DD} {n:3}"). Type checkboxes are Everything-style
     (Everything, Folders, Audio, Video, Images, Documents, Custom).
     Optional "Check for duplicates" (3.1.9, off by default, next to
     Include subfolders) flags exact duplicate photos and videos;
     Leave in place still renames them, or extras can move to
     _Duplicates in the source folder. The Organize tab is unchanged
     (see QUICK RENAME TAB).
  Find duplicates (Tools menu, 3.1.9):
  6. Scans a folder you choose for exact duplicate photos and videos
     (Include subfolders on by default). Leave in place is report
     only; or move extras to a _Duplicates folder. Nothing is deleted;
     Undo restores moves (see FIND DUPLICATES).
  Plex artwork export (Tools menu, 3.1.16, advanced):
  7. Reads the movie posters and backgrounds from your Plex Media
     Server and saves them as poster.jpg / fanart.jpg next to each
     movie file (see PLEX ARTWORK EXPORT).
  Everything is shown in a preview first; nothing changes on disk until
  you click Apply and confirm, and the last run can always be undone.

INSTALL
  Two ways, same program:
  * Portable (Organimizer-v3.1.17-win64.zip): put Organimizer.exe in any
    folder (or on a USB stick) and run it. No runtime, no DLLs, no
    registry entries. Settings live in Organimizer.ini next to the
    exe. A PhotoSorter.ini in the same folder is imported on first start
    (and left as it is).
  * Optional installer (Organimizer-v3.1.17-setup.exe): installs just for you
    (%LOCALAPPDATA%\Programs\Organimizer, no administrator rights) or for
    everyone (Program Files). Start Menu shortcut "Organimizer"
    in the "PrimeCrew Software" folder (next to Encode FFS), optional
    desktop shortcut, listed in Add/Remove Programs as "Organimizer"
    (publisher PrimeCrew Software). Settings live in
    %APPDATA%\PrimeCrew Software\Organimizer\Organimizer.ini.
    Running a newer (or the same) setup again upgrades in place, without
    duplicate shortcuts. Uninstall removes the program files and
    shortcuts only; your files, undo logs, settings and presets stay.
    Silent: setup.exe /S [/ALLUSERS] [/DESKTOP] [/D=folder].
  * Upgrading from Organimizer 3.0.0/3.0.1: the visible name is now
    Organimizer (publisher stays PrimeCrew Software). Setup keeps the same
    folder and settings, shows "Updating existing installation: Organimizer
    v3.0.1 -> v3.0.2", and removes leftover "PrimeCrew Organimizer"
    Start Menu / desktop shortcuts.
  * Upgrading from PhotoSorter 2.x: setup finds the installed PhotoSorter
    and shows "Updating existing installation: PhotoSorter v2.0.5 ->
    Organimizer v3.1.17". Organimizer is installed next to it
    (...\Programs\Organimizer, same mode); then setup removes the old
    Organimizer.exe and the other files its setup installed, the
    "PhotoSorter" Start Menu / desktop shortcuts and the PhotoSorter
    Add/Remove Programs entry. Organimizer imports
    %APPDATA%\PrimeCrew Software\PhotoSorter\PhotoSorter.ini (settings and
    presets) on first start and never changes or deletes the old file.

THE WINDOW (top to bottom = the order things happen)
  Menu bar           File / Presets / Favorites / Tools / Help (see MENU
                     BAR below).
  Tabs               Organize (steps 1-5 below), Quick rename (see
                     QUICK RENAME TAB), Movies & TV (see MOVIES & TV
                     TAB) and Game Screenshots (see GAME SCREENSHOTS
                     TAB). The last tab is remembered.
  1 Source & filter  Browse... or drag a folder onto the window. The box
                     starts empty on every launch; "Recent" next to it
                     lists the last 4 folders you used (missing ones are
                     greyed out). The star
                     next to the folder adds it to Favorites. "Include
                     subfolders" (OFF by default: only the files directly
                     in the chosen folder; tick it to also process every
                     subfolder). "Check for duplicates" (off by default)
                     is immediately to the right of Include subfolders.
                     "File types": Images & videos (default),
                     Images, Videos, Audio, Documents, Archives, All files
                     or Custom list, with a summary and an "Options..."
                     button (see FILE TYPES).
  2 Rename rules     The rule list. Each row: checkbox (on/off), name,
                     summary, Edit, move up/down, duplicate, delete.
                     "+ Add rule" adds a rule at the end; "Clear all..."
                     removes every rule (asks first; no files touched). Rules run top to
                     bottom on the name WITHOUT its extension. Presets row:
                     choose / Load / Delete, or type a name and "Save as
                     preset" (stores the rules + options of steps 1 and 3),
                     "Manage..." (see PRESETS below).
  3 Output folder    "Sort into date folders" (untick = rename in place
                     only) and the date source (Auto priority / Filename /
                     EXIF or video date / Modified / Created).
                     Folder name: pick a ready-made layout; "Example:"
                     always shows the result for 5 March 2024. See FOLDER
                     NAMES below. "More options" (click to open) holds what
                     to do if no date is found, ambiguous dates (US / Intl)
                     and, with "Auto", a one-line summary of the priority
                     order (change it in Tools > Options).
  4 Live preview     Updates automatically while you edit. Columns: Before,
                     After, Current folder, Destination folder, Date used,
                     Action, Notes. Amber names got a " (1)" suffix to avoid
                     a clash; Notes (!) show validation fixes (invalid
                     characters, reserved names, long paths, extension
                     changes). Click headers to sort; filter by text/status.
                     "By destination" lists target folders, "Results /
                     errors" shows what the last Apply / Undo did.
  5 Apply / Undo     Apply (enabled only when the preview is current and no
                     rule has an error) and "Undo last run".
  The window remembers its position, size, maximized state, panel sizes,
  preview column widths on every tab, open or collapsed sections and the
  last tab, when "Remember window position and layout" is on (the default).
  It is never restored off-screen or smaller than 760 x 480; if the saved
  place no longer fits a screen (e.g. a monitor was unplugged) it opens
  centred. Turning the option off stops saving and clears the saved layout
  (theme and text size are kept). Tools > Options > "Reset window layout"
  puts everything back to the defaults immediately.

FOLDER NAMES  (step 3, "Folder name")
  Ready-made layouts (the first one is the default):
    March 2024                 {MMMM} {YYYY}      (default)
    Mar 2024                   {MMM} {YYYY}
    2024-03                    {YYYY}-{MM}        (sorts by date)
    2024_03                    {YYYY}_{MM}
    2024-03 March              {YYYY}-{MM} {MMMM}
    2024 \ March               {YYYY}{/}{MMMM}     (year folder)
    2024 \ 03 March            {YYYY}{/}{MM} {MMMM}
    2024-03-05                 {YYYY}-{MM}-{DD}   (one folder per day)
    March 05 2024              {MMMM} {DD} {YYYY}
  Build your own...  choose Year (2024 / 24), Month (March / Mar / 03 /
                     3), Day (on/off), the order (year first /
                     month first) and the separator (space, -, _, ., none,
                     subfolder, or Custom... up to 5 characters, no
                     \ / : * ? " < > | { }).
  Advanced           shows the raw template, which you can type directly.
                     Tokens: {YYYY} 2024  {YY} 24  {MMMM} March  {MMM} Mar
                     {MM} 03  {M} 3  {DD} 05  {/} = new subfolder level.
                     The template and the controls stay in sync; a
                     template the controls cannot express shows "Custom
                     template".
  Warnings are shown under the field at once: empty template, unknown
  {token}, unclosed {, characters Windows forbids (/ and \ become "_"; use
  {/} for subfolders), no date or no year token, trailing dots/spaces,
  reserved names (CON, NUL, ...), more than 4 levels. Every folder level is
  cleaned like a file name, so a template can never point outside the
  chosen folder. Files that are already in a matching folder (also just in
  the year folder of a nested layout) count as "already sorted". Undo
  removes every folder level the run created, if it is empty.

MOVIES & TV TAB
  1 Source       The folder to analyze (Browse..., drop a folder, a
                 favorite, or "Recent": the last 4 folders; the box starts
                 empty on every launch) and "Include subfolders" (on by
                 default). "Move subtitles next to videos" is also on
                 by default; a Subs folder next to the videos is found
                 even when Include subfolders is off. Scan reads the
                 folder and proposes new names; nothing is changed.
  2 Mode         Rename only (default): the folders are already right;
                 each file is renamed where it is (show, year and season
                 from its Show (Year)\Season NN folders, movie from its
                 Movie (Year) folder). Nothing moves, no folder is made.
                 Doubtful folders are marked amber (use Look up) and
                 start unticked, as do other amber / red rows in both
                 modes; a missing year is only a note (folders are widely
                 named "Show Title (yyyy)" / "Movie Title (yyyy)"). Folder
                 name fixes (Season 2 -> Season 02, Specials -> Season 00,
                 adding the year / {tmdb-ID}) are separate rows, unticked.
                 Full sort: builds the Plex folders and moves the files.
                 Destination (Full sort only): Inside source folder = the
                 Plex folders are built inside the scanned folder.
                 Library folders: movies go to your Movies folder,
                 episodes to your TV shows folder (empty field = the
                 scanned folder). Blacklisted or missing folders block
                 Apply with a message. Changing the mode needs a Rescan.
  Episode titles Checkbox (on by default, saved in Organimizer.ini). On:
                 new names include the episode title, e.g.
                 Show (2015) - s01e03 - Title. A TMDB confirm of one
                 episode fills titles for the rest of that show (one
                 request per season, cached this session). Off: new names
                 have no episode title, even if the file name had one.
  Subtitles      "Move subtitles next to videos" (on by default, also
                 when Rename only is on). Finds .srt / .ass / .ssa /
                 .vtt / .sub+.idx in Subs / Subtitles (any depth,
                 including RARBG-style Subs/<episode name>/2_English.srt)
                 and loose scene-named files, matches them to a video by
                 SxxExx, episode folder or title, and moves them next to
                 the video as VideoName.en.srt or VideoName.en.sdh.srt.
                 The preview shows from -> to; you can untick rows.
                 Unmatched files are listed and left where they are.
                 Existing files are never overwritten (.eng / .en.1, not
                 "en (1).srt"). When a video is renamed, its subtitles
                 follow the new name. Emptied Subs folders stay; an
                 optional "Remove empty" row is offered, unticked. Off:
                 Rename only leaves subtitles in their own folder (the
                 pre-3.1.4 behaviour).
  Rename own     Checkbox (3.1.16, on by default; [Plex]
  folders in     rename_own_folders). A folder that already holds one
  place          movie or one show (e.g. Some.Movie.2010.1080p.BluRay\
                 with the movie, subtitles, .nfo and images) is renamed
                 in place to "Some Movie (2010)" instead of getting a new
                 folder inside it; in Full sort, Season NN folders are
                 created inside a show folder. The rows are listed under
                 "Folder renames", ticked (untick to keep a name). Only
                 folders holding video, subtitles, .nfo, images and theme
                 music qualify; a folder with other files (setup.exe,
                 .txt, ...) is shown in amber and left as it is. Folders
                 with several movies and loose files get a new folder as
                 before. Never overwrites (an existing name is amber and
                 skipped); renamed after the files; Undo puts the old
                 names back. Off: always a new Title (Year) folder.
  TMDB           Shows whether the optional TMDB lookup is on (see TMDB).
  What you have  One line per movie (with its extras and subtitles) or TV
                 season, e.g. "Looks like: Alien (1979) - 1 movie, 3
                 extras", with a "Look up" button (TMDB; greyed out without
                 a key) and "Look up the selected file".
  What is in the  Choice (3.1.17):     Auto / TV shows / Movies. Auto
  folder?        detects movies and episodes from the names. TV shows:
                 every file is a TV episode; the lookup "Look up TV show
                 for these files" searches TV shows (name, year, then
                 season and start episode). Movies: every file is a
                 movie; "Look up movie for these files" searches movies
                 (title, year). Kept until the app is closed.
  Table          One row per video and subtitle: include checkbox, match
                 (colored dot: green = high, amber = medium, red = low
                 confidence, "Edited" once you changed it, "TMDB" once
                 confirmed on TMDB), type, current file, new location and
                 Why (the reasons in plain words; hover for all of them,
                 notes to check come first). Filter by name; "Only files
                 that need a look" hides the sure ones.
  Correct this file  (click a file name) Type (Movie / TV episode / Extra /
                 Skip), title, year, edition (movies), season, episode,
                 last episode (multi-episode files), episode title, extra
                 type and name, and whether an extra belongs to a movie or
                 a show. "Use for all files of this title" copies title and
                 year to every file detected with the same title; "Reset"
                 goes back to the detected values. With TMDB on: "Look up on
                 TMDB" lists matches to choose from (a TV match also fills
                 the episode title).
  3 Apply / Undo Apply moves the included files (asks first); Undo last run
                 moves them back (undo log in the scanned folder).
  Official Plex-style folder and file names (movies, the eight extras
  folders, inline suffixes, TV seasons, specials, multi-episode and
  date-based shows) are in the user guide, Movies & TV chapter. Open it
  with Help > Movies & TV naming..., the "Movies & TV naming (User Guide)"
  button on an empty Movies & TV tab, or Help > User Guide (F1).

  What is recognized:
    Movies     Title.Year.1080p.BluRay.x264-GROUP.mkv, Title (Year) [tags],
               a "Title (Year)" folder with a generic file name, editions
               (Director's Cut, Extended, Final Cut, ...).
               -> Title (Year)\Title (Year) {edition-...}.ext
    Episodes   S01E02, s01e02e03 / S01E02-E03, 1x02, "Season 1 Episode 2",
               "Episode 4" inside a "Season N" folder, Specials = season 0,
               date-based shows (2024-03-05).
               -> Show (Year)\Season 01\Show (Year) - s01e02 - Title.ext
    Extras     Trailers, Featurettes, Behind The Scenes, Deleted Scenes,
               Interviews, Scenes, Shorts, Other - from extras folders or
               names such as "-trailer" -> Title (Year)\Trailers\...
    Subtitles  srt ass ssa sub idx vtt sup smi next to the video or in a
               Subs / Subtitles folder (any depth, including scene-named
               files and RARBG-style packs). Language / forced / sdh / cc
               / hi tags are kept (and SDH / forced detected from the
               text when the name has no flag). By default they are moved
               next to their video as Title (Year).en.srt,
               Title (Year).en.sdh.srt, Title (Year).en.forced.srt.
    Skipped    sample clips, files that could not be identified (until you
               fill in the missing fields), everything that is not a video
               or subtitle.
  Same safety as the Organize tab: preview first, never overwrite (a taken
  name gets " (1)"), never delete (old empty folders are left), undo log
  first, blacklisted folders are skipped.

FILE TYPES  (step 1 "File types"; lists in Tools > Options)
  Images & videos  the editable list in Tools > Options (default; the 2.x
                   behaviour). Only image, camera RAW and video types.
  Images, Videos, Audio, Documents, Archives  built-in lists.
  All files        every file with an extension (files without one are
                   skipped).
  Custom list      the extensions in Tools > Options > Custom file types.
  Always protected, whatever you choose: programs and libraries (exe dll
  sys drv ocx cpl scr com msi msp msix appx ...), scripts (bat cmd ps1 vbs
  js wsf hta sh ...), shortcuts and system files (lnk url inf reg ini cat
  manifest mui efi ...), desktop.ini, thumbs.db, pagefile.sys, NTUSER.DAT,
  Organimizer/PhotoSorter settings and undo logs, hidden or system files,
  and folders such as .git, $Recycle.Bin and System Volume Information.
  They are never renamed or moved. A rename rule may change an extension
  only between image / video types; otherwise the original is kept (note
  in the preview).

FOLDER BLACKLIST  (Tools > Folder Blacklist...)
  Folders that can never be chosen (Browse, drop, typed path, favorite or
  Plex library folder: "Folder not allowed") and that are skipped when
  subfolders are scanned (listed in the results). The default list is
  worked out from this PC's environment (SystemRoot / windir, ProgramFiles,
  ProgramFiles(x86), ProgramW6432, ProgramData, the user profiles' AppData,
  Default, All Users, APPDATA, LOCALAPPDATA) plus Windows.old, Recovery,
  Boot, PerfLogs, $Recycle.Bin, System Volume Information, EFI and other
  system folders, and the drive roots themselves (<drive roots>).
  Matching ignores case, works on whole folder names (C:\Windows does not
  block C:\WindowsStuff) and also catches \\?\ and .. forms. Wildcards:
  * = one folder name (C:\Users\*\AppData), *: = any drive.
  Add / Edit / Remove entries, "Test a folder", "Reset to defaults"; Save
  writes the list to the INI ([Blacklist]). Until you edit it, the default
  list follows the PC (recomputed on each start).

FAVORITES  (Favorites menu; Favorites > Manage Favorites...)
  The star next to the folder field (Organize step 1 and Plex Source) adds
  or removes the folder; filled = favorite. The Favorites menu jumps to a
  favorite in the current tab (missing folders are greyed out). Manage
  Favorites: rename, change the folder, add, remove, Up / Down, Go to
  folder; changes are saved at once ([Favorites] in the INI).

TMDB  (optional, off by default; Tools > Options > TMDB lookup)
  Looks up movie / TV titles on The Movie Database to confirm a match
  ("Look up" in What you have: results with posters, then a match window
  with your files on the left and TMDB's movie / episodes on the right; OK
  writes the names into the preview, Apply moves the files). You
  need your own free TMDB API key: user guide, "Getting a TMDB API key"
  explains every step (free account, Settings > API, request a Developer
  key, copy the API Read Access Token or the v3 API key, paste it in
  Tools > Options). The key is stored only in Organimizer.ini on your PC
  and sent only to api.themoviedb.org (HTTPS) when you click "Look up"
  (poster thumbnails come from image.tmdb.org). "Add {tmdb-ID} to the
  folder name" (Options, on by default) names folders like
  "Alien (1979) {tmdb-348}". Without it everything works offline. Network errors, a wrong key
  (401) or rate limits (429) show a message and change nothing.
  This product uses the TMDB API but is not endorsed or certified by TMDB.
  Game names may be retrieved from Steam's public store listing;
  Organimizer is not affiliated with, endorsed by, or sponsored by Valve
  Corporation. Steam and the Steam logo are trademarks of Valve
  Corporation in the U.S. and/or other countries.

GAME SCREENSHOTS TAB
  1 Source       The folder with Steam screenshots (Browse..., drop a
                 folder, a favorite, or "Recent"; the box starts empty
                 on every launch) and "Include subfolders" (on by
                 default). Scan lists only image files whose name looks
                 like 270880_20261121133319_1.png (Steam app id, date
                 and time, then a number). Other files are left alone.
  2 Mode         Rename only: each screenshot is renamed where it is;
                 no folders are created. Full sort (default): files go
                 into folders from the folder template. Destination
                 (Full sort only): Inside source folder, or a folder
                 you choose. Templates: an editable filename template
                 (default "{game} {YYYY}{MM}{DD} {n}", still
                 "GameName yyyymmdd nnn.ext") and an editable folder
                 template (default "{YYYY}_{MM} {game}", e.g.
                 "2026_11 American Truck Simulator"). Tokens match the
                 Organize tab ({YYYY}, {MMMM}, {MM}, {DD}, {/} or \
                 for a subfolder; {mm} is minutes; {n:4} sets counter
                 padding). Game folder and Date prefix checkboxes edit
                 the folder template; typing by hand overrides them.
                 Each field has a live example and Reset. Existing
                 3.1.0 INI layouts are kept. "Game catalog..." (also
                 under Tools) lists every cached game even with no
                 folder scanned; you can rename, restore the Steam
                 name, or delete a cache entry (never screenshot
                 files).
  Names          Organimizer looks up each new app id on Steam's public
                 store listing (https://store.steampowered.com/api/appdetails,
                 no API key). Requests run in the background, one id at
                 a time, with a short pause. Results are saved in
                 steam-games.json beside Organimizer.ini (objects with
                 name, source and optional steam_name; old plain
                 id -> name maps still load). A cached id is never
                 asked for again. "Edit game names..." lists the ids
                 found in the current folder; "Game catalog..." lists
                 the whole cache.
  Table          Green / High rows have a known name and start ticked.
                 Amber rows have no name yet (lookup failed, or Steam
                 has no listing) and start unticked; type a name in the
                 Game column (it is saved to steam-games.json) to
                 include the file. New names come from the filename
                 template (original extension always appended;
                 Windows-illegal characters replaced). The number {n}
                 counts per game, not per day, in chronological order,
                 001..999 then 1000, 1001, ... A second run continues
                 after the highest existing number for that game and
                 never overwrites a file.
  3 Apply / Undo Same as the other tabs: nothing changes until you
                 click Apply and confirm; an undo log is written first.
                 If every screenshot is already at the name and place
                 this tab would choose, Apply reads "Already organized,
                 nothing to change".
  Game names come from Steam's public store listing, as-is. Organimizer
  is not affiliated with, endorsed by, or sponsored by Valve
  Corporation. Steam and the Steam logo are trademarks of Valve
  Corporation in the U.S. and/or other countries.

MENU BAR
  File     New Project (Ctrl+N)  Clears the folder, the preview and the
                                 results, and resets the rename rules and
                                 the output options (date folders on/off,
                                 folder template, date source, ambiguous
                                 dates, if no date found) to defaults.
                                 Kept: saved presets, file types, Auto
                                 priority, "Include subfolders", theme,
                                 text size and the window layout. Never moves, renames or deletes
                                 a file, and leaves undo logs on disk. Asks
                                 first if the preview has unapplied changes,
                                 the last Apply in the folder was not
                                 undone, or the rules are not saved as a
                                 preset.
           Open Folder... (Ctrl+O)  Same as Browse...
           Undo Last Run...      Same as "Undo last run" (enabled only when
                                 the chosen folder has an undo log).
           Exit                  Closes the app (settings are saved).
  Presets  Load >                Lists the saved presets.
           Save current as preset...  Asks for a name.
           Save changes to "X"   Shown while a preset is being edited.
           Manage Presets...     See PRESETS below.
  Tools    Options...            See OPTIONS below.
           Game catalog...       Lists every game in steam-games.json
                                 (always available; see GAME
                                 SCREENSHOTS TAB).
           Find duplicates...    Scans a folder for exact duplicate
                                 photos and videos (see FIND
                                 DUPLICATES).
           Plex artwork          Saves Plex posters / backgrounds next
           export... (advanced)  to your movies (see PLEX ARTWORK
                                 EXPORT).
           Open Settings Folder  The folder with Organimizer.ini.
           Open Undo Log Folder  The chosen folder, when it has an undo log.
  Help     User Guide (F1)       Opens the offline user guide
                                 (docs\index.html next to Organimizer.exe)
                                 in the default browser. If that copy is
                                 missing, opens the online guide on GitHub.
                                 Older zips that still have HELP.md or only
                                 this README.txt fall back to those files.
           Movies & TV           Opens the Movies & TV chapter of the
           naming...             same user guide.
           Game Screenshots...   Opens the Game Screenshots chapter of
                                 the same user guide.
           Quick rename...       Opens the Quick rename chapter of the
                                 same user guide.
           Find duplicates...    Opens the Find duplicates chapter of
                                 the same user guide.
           Plex artwork          Opens the Plex artwork export chapter
           export...             of the same user guide.
           Check for updates...  Asks GitHub whether a newer Organimizer
                                 is available (see UPDATES below). Always
                                 works; nothing is installed until you
                                 choose Update now.
           About Organimizer...  Icon, version, publisher, license and the
                                 portable / unsigned-build note.

PRESETS  (Presets > Manage Presets..., or "Manage..." in step 2)
  A preset stores the whole rename rule chain AND the folder/output options
  (date folders on/off, folder template, date source, Auto priority,
  ambiguous dates, if no date found) plus "Include subfolders" and the file
  types. "Loads" chooses what loading it changes:
    Rules + folder options   everything above (default; what 2.0/2.0.1
                             presets always did)
    Rename rules only        only the rule chain
    Folder / date options only  only the output/folder options
  Manage Presets lists every preset with a read-only summary, and:
    Edit          loads the preset into the main window; change the rules /
                  options there, then "Save changes" (here, in step 2, or in
                  the Presets menu) writes them back to the same preset.
    Duplicate     copies it as "Name copy" ("Name copy 2", ...).
    Rename        names must be unique (case-insensitive), not empty, at
                  most 64 characters, and may not contain [ ] ; # or line
                  breaks.
    Delete...     asks first.
  Every change is written to Organimizer.ini at once.

OPTIONS  (Tools > Options..., or the "Options..." buttons)
  Appearance       Theme: Dark / Light / Follow system (uses the Windows
                   app color setting), and the text size. These apply at
                   once and are saved automatically (no Save needed). The
                   Light / Dark button in the top-right corner is a
                   quick switch. "Remember window position and layout"
                   (on by default) restores the window and the
                   arrangement of the areas at the next start. Turning
                   it off stops saving and clears the saved layout.
                   "Reset window layout" restores the default window
                   size and position, panel sizes, column widths and
                   open/collapsed sections immediately.
  Updates          "Automatically check for updates" (on by default)
                   asks GitHub for a newer Organimizer at most once a
                   day at startup, in the background. Saved in
                   Organimizer.ini (Tools > Options > Updates). Help >
                   Check for updates... always reports the result.
                   Nothing is downloaded or installed until you click
                   Update now. See UPDATES below.
  File dates       "Keep original dates" (on by default; also on each
                   tab's Apply bar). After a move or rename, restore
                   each file's Created, Modified and Accessed times so
                   they stay as they were. Same-volume renames usually
                   keep them already; this mainly matters when a file
                   is copied across drives. One setting for all tabs,
                   saved in Organimizer.ini. A restore failure is noted
                   in the results and does not fail the move. Off:
                   dates are left as the file system sets them. Folders
                   Organimizer creates are not stamped.
  File names       "Use standard extensions: .jpeg/.jfif/etc. to .jpg,
                   .mpeg/.mpe to .mpg" (on by default). A preference,
                   not a rename rule. Photos named .jpeg, .jfif, .jpe,
                   .jif or .jfi (any case, including .JPG and .JPEG)
                   are planned with the extension .jpg. Videos named
                   .mpeg or .mpe (any case, including .MPG) are planned
                   with .mpg. Other video types such as .mp4, .m2ts,
                   .ts and .m2v are left alone. Only the extension is
                   changed; the file is not re-encoded. The preview
                   shows the change; a " (n)" suffix is used if the
                   name is taken; Undo restores the original name and
                   extension. Applies on Organize (even with no rename
                   rules), Quick rename and Game Screenshots. Turn it
                   off to keep the original extensions.
  File types       The editable extension list, comma-separated, case-
                   insensitive. "Reset to defaults" restores the default
                   list. Only image, camera RAW and video types are
                   accepted; anything else you type is ignored, listed in
                   amber and never touched (see SAFETY).
  Custom file types  Extensions for the "Custom list" file type; protected
                   types are refused and listed in amber.
  TMDB lookup      On/off (off by default), your TMDB key (hidden; "Show"
                   to check it), title language, a link to the user guide
                   section "Getting a TMDB API key" and to TMDB's API page.
  Date detection   The Auto priority order: move sources up/down, untick
                   to skip one (at least one stays on). Used when Date
                   source is "Auto" and by the "Insert date" rule.
  Save applies the changes and writes them to Organimizer.ini at once;
  Close (or Esc) discards unsaved changes. Save is disabled while Apply /
  Undo is running.

UPDATES  (Help > Check for updates..., or Tools > Options > Updates)
  The program looks at the latest GitHub release of
  primecrew/Organimizer (no account needed). A release is offered only
  when its tag is a stable version newer than this build (vMAJOR.MINOR.PATCH),
  it is not a draft or prerelease, and it ships the official
  Organimizer-vX.Y.Z-setup.exe, -win64.zip and SHA256SUMS assets. An
  older tag (for example PhotoSorter v2.0.5) is not treated as an
  update. Automatic checks (on by default) run at most once a day at
  startup and fail silently; the manual menu always shows the result
  ("You're up to date", an error, or what's new).
  Update now downloads the official setup (installed copy) or zip
  (portable copy), checks its SHA-256 against the release SHA256SUMS,
  and only then installs it in the same folder. A mismatch aborts and
  no files are changed. The installer is started silently
  (/S /D=<current dir>, plus /ALLUSERS when this copy is under Program
  Files); it waits for Organimizer to close and then relaunches it.
  The portable path extracts only the shipped files (exe, docs,
  licenses) beside the exe, renaming the running Organimizer.exe to
  Organimizer.exe.old (removed on the next start). Organimizer.ini and
  other user files are never deleted.

RULES  (pos = where text goes: start, end, after N chars, N chars before the
        end, replace the whole name, after "text", before "text")
  Insert              Insert text at pos.
  Delete              From position N or from a delimiter, until N chars,
                      until a delimiter or till the end; optional right-to-
                      left and "keep delimiters".
  Remove              Remove text (all / first / last occurrence), a set of
                      characters, the first or last N chars, chars N..M,
                      all whitespace or all digits.
  Replace             Find and replace text (case option, all/first/last).
  Regular expressions Replace with a regular expression ($1, $2 ... in the
                      replacement).
  Rearrange           Split the name by delimiters (or positions) and
                      rebuild it with a pattern: $1 = first part, $-1 = last
                      part, $0 = whole name. Example: split " - ",
                      pattern "$2 - $1".
  Extension           Set the extension to another IMAGE/VIDEO extension, or
                      "detect" it from the file content (fixes a PNG saved as
                      .jpg). A wrong-looking change is never made silently:
                      it is shown in Notes.
  Strip               Strip English letters, digits, symbols, brackets and/or
                      your own characters (or everything EXCEPT them).
  Case                lower / UPPER / Title / Sentence / iNVERT.
  Serialize           Number files: start, step, repeat, reset every N,
                      zero padding, decimal / abc / ABC / Roman, restart in
                      every folder, at pos with a separator.
  Randomize           Random characters (digits / letters / your set),
                      unique within the run. The seed is stored, so the
                      preview and the real run give the same names.
  Padding             Zero-pad numbers to N digits, or remove zero padding,
                      or pad the whole name to N chars.
  Clean up            Trim, collapse spaces, _ -> space, space -> _,
                      dots -> spaces, remove characters Windows forbids,
                      collapse repeated separators, strip (...) [...] {...}
                      contents, normalise unicode spaces, strip emoji,
                      strip accents, space before capitals.
  Translit            Accented Latin, Cyrillic and Greek letters to plain
                      Latin (e->e, ss, Zh ...).
  Reformat date       Find dates written in one or more formats and rewrite
                      them, e.g. %Y%m%d -> %Y-%m-%d. Invalid dates are kept.
  Insert date         Insert the file's date (the date Organimizer uses for
                      the folder, or a specific source) with a format such as
                      %Y-%m-%d_%H%M%S.
  Insert folder name  Insert the name of the file's folder.
  Extension case      .JPG -> .jpg or the other way round.
  Not available: Pascal Script (Organimizer never runs scripts; the only
  programs it starts are the default browser for the user guide (docs\index.html),
  Explorer, and (on older zips) the default viewer for HELP.md / README.txt,
  from the Help and Tools menus), User Input and Mapping (manual lists of
  new names).

SAFETY RULES
  * Only the file types you pick are touched (default: image, camera RAW
    and video files - png jpg jpeg gif bmp webp tif tiff heic heif cr2 nef
    arw dng mp4 mov m4v avi mkv wmv webm mpg mpeg mts m2ts 3gp, edit in
    Tools > Options). Programs, scripts, shortcuts, system and hidden files
    are never touched (see FILE TYPES). Blacklisted folders are never
    chosen or scanned (see FOLDER BLACKLIST).
  * A rename never moves a file to another folder by itself; only the date
    folder step does. Names are checked for Windows rules: forbidden characters
    become "_", reserved names (CON, PRN, AUX, NUL, COM1, LPT1, ...) get a
    "_", trailing dots/spaces are removed, names are cut to 255 characters,
    paths longer than 259 characters are flagged.
  * Nothing is ever overwritten - not by an existing file, and not by
    another file renamed in the same run. Clashes get " (1)", " (2)", ...
    Case-only renames (photo.JPG -> Photo.jpg) work on Windows.
  * Before the first change an undo log is written to the chosen folder:
        Organimizer-undo-YYYYMMDD-HHMMSS.json
    If it cannot be written, nothing is changed. "Undo last run" restores
    every original name AND location and removes only the empty date
    folders (all levels) that run created; afterwards the log becomes ...undone.json.
    Undo also finds PhotoSorter-undo-*.json logs written by PhotoSorter.
    Undo never overwrites a file that has reappeared at the old location.
  * Moving to another drive or network share: on the same drive a move is
    instant (only the drive's index changes). Across drives or shares the
    data has to be written over, so Organimizer does what Explorer does:
    it copies each file, checks the copy, and only then removes the
    original. This takes longer for big video files. Undo last run still
    works and brings such files back the same safe way.
  * Nothing is deleted. Across drives a file is copied, size-checked and
    only then the original is removed. Symbolic links are not followed.

QUICK RENAME TAB
  A fourth tab, for a mixed folder you only want to rename in place
  (no Organize rules, no date folders). Browse or type a folder.
  "Include subfolders" is off by default. Type checkboxes are
  Everything-style (Everything, Folders, Audio, Video, Images,
  Documents, Custom); Images and Video are on by default. Type a
  prefix (for example "My Crap From_") and a date / counter template
  (default "{YYYY}{MM}{DD} {n:3}"). The preview updates live;
  nothing changes until Apply. Undo last run puts the original names
  back. Existing files are never overwritten (" (n)" on a clash).
  "Check for duplicates" (3.1.9, off by default) sits immediately to
  the right of Include subfolders. When on, exact duplicate photos
  and videos in the selection are flagged. Leave in place (default)
  still renames those files in place and only flags them; Move to
  _Duplicates puts extras in a _Duplicates folder inside the source
  folder, keeping relative subfolders. Nothing is deleted; Undo
  restores names and moves. See the user guide chapter Quick rename.

FIND DUPLICATES  (Tools > Find duplicates...)
  A standalone window (3.1.9). Browse or type a folder; Include
  subfolders is on by default. Scan looks only at photos and videos,
  with progress and a Cancel button. Matches use the same size,
  prefix-hash and SHA-256 grouping as the Organize / Quick rename
  checks, and the same keeper rule (earliest date, then shortest
  path, then alphabetical). The preview lists each group: the keeper,
  then each extra marked "Duplicate of <keeper>". Leave in place
  (default) is report only — Apply does not move those files. Move
  to _Duplicates puts extras in a _Duplicates folder inside the
  folder you scanned, keeping relative subfolders, with " (n)" on a
  name clash. Nothing is deleted or overwritten. Undo last run
  restores those moves. The last folder and Include subfolders
  setting are saved in Organimizer.ini ([FindDuplicates]).

PLEX ARTWORK EXPORT  (Tools > Plex artwork export..., advanced, 3.1.16)
  Copies the posters and backgrounds your Plex Media Server already has
  into your movie folders. Nothing is changed in Plex.
  * Plex server: e.g. http://truenas:32400 (http:// is added if missing).
  * Plex token (X-Plex-Token): in Plex Web, click ... (More) on any movie
    > Get Info > View XML; the address of the page that opens ends in
    X-Plex-Token=...; copy the part after the = (pasting the whole
    address works too). The token is stored only in Organimizer.ini on
    this PC ([PlexArtwork], plain text, like the TMDB key - do not share
    the file), masked in the window (Show / Forget), sent only to your
    server in a request header (never in an address) and never written
    to a log.
  * Path mappings: the folder as Plex sees it => the same folder on this
    PC, e.g. /mnt/pool/movie => \\NAS\movie (up to 12; the longest match
    wins, whole folder names only).
  * Connect lists the libraries (movie libraries only; TV is not
    supported yet). Pick one and click Preview: every movie gets a Poster
    and a Background row - Write, Skip - exists, Skip - folder not found,
    Skip - no path mapping, or Skip - no artwork in Plex.
  * Names: poster.jpg / fanart.jpg when the movie is alone in its folder;
    <video name>.jpg / <video name>-fanart.jpg when several movies share
    the folder or the movie lies directly in the library folder. A PNG
    from Plex is saved as .png.
  * Existing artwork is never overwritten. "Replace existing artwork"
    (off) copies the old file to artwork-backups\<date-time>\ in the
    settings folder first.
  * Each export writes organimizer-artwork-undo-<date-time>.json in the
    settings folder. Undo last export deletes only files that export
    created and that are unchanged since, and puts backups back.
  * Errors: a wrong token gives "Plex did not accept the token (401)";
    a wrong address "Could not reach the Plex server" (5 s connect and
    20 s read timeouts).

SETTINGS: Organimizer.ini
  Where: next to Organimizer.exe (portable copy), or in
  %APPDATA%\PrimeCrew Software\Organimizer when installed with setup
  (setup puts an Organimizer.installed file next to the exe). Rules, in
  order: a file named Organimizer.portable next to the exe forces
  portable mode; a writable Organimizer.ini next to the exe is always
  used; otherwise an installed copy, or a copy in a folder that is not
  writable, uses %APPDATA%. Tools > Open Settings Folder opens the folder
  in use. Undo logs are not settings: they are always written into the
  photo folder you sorted.
  Created on first run and fully commented (open
  it in Notepad: every option, allowed values and defaults are explained).
  Rewritten when the app closes (and when presets / options are saved, and
  a moment after the window layout changes),
  so edit it while the app is closed. Each write goes to
  Organimizer.ini.tmp first and then replaces the file; the previous
  version is kept as Organimizer.ini.bak.
  First start of 3.0: if there is no Organimizer.ini yet, a PhotoSorter.ini
  in the same place (next to the exe, or %APPDATA%\PrimeCrew Software\
  PhotoSorter) is imported - settings, rules and presets - and the old file
  is never changed or deleted. The status bar says so once.
  [General]   last_folder (not restored since 3.0.6), recent1..recent4, include_subfolders, extensions, file_types
              (media / images / videos / audio / documents / archives /
              all / custom), custom_extensions, keep_original_dates
              (true by default; missing key means true).
              standardize_extensions (true by default; missing key
              means true): .jpeg/.jfif/etc. to .jpg, .mpeg/.mpe to
              .mpg (uppercase .JPG/.JPEG/.MPG become lowercase).
              include_subfolders: default false (off) since 2.0.4.
              A missing or invalid value means false.
  [Date]      source, auto_order, ambiguous_order, fallback
  [Output]    folder_template ({/} = subfolder level),
              sort_into_month_folders
  [Rules]     the current rule list, one line per rule:
                rule1 = type | on/off | key=value | key=value ...
              e.g.
                rule1 = regex | on | find=^(IMG%7CVID)_ | with=
                rule2 = serialize | on | start=1 | pad=3 | pos=suffix | sep=_
              Characters | % " ; # [ ] are written as %XX (| = %7C).
              Every rule type and key is listed in the INI comments.
  [Window]    theme (dark / light / system), font_size, remember_layout
              (true by default; missing key means true), width, height,
              x, y, maximized, setup_panel_height, files_columns,
              folders_columns, plex_editor_width, plex_columns,
              games_columns (comma-separated widths), open_source,
              open_rules, open_output, open_output_more, folder_advanced.
              Missing or invalid values use the defaults, so older INIs
              load unchanged; 2.0.2 ignores the new keys.
  [Blacklist] custom (false = the built-in list), block1..blockN
  [Favorites] fav1 = Name | Path, ... (in menu order)
  [Plex]      source, include_subfolders, mode (rename_only / full_sort),
              recent1..recent4, destination (inplace / roots),
              movies_root, tv_root, tmdb_enabled, tmdb_key (your own key;
              keep the INI private), tmdb_language (e.g. en-US),
              rename_own_folders (true by default, 3.1.16)
  [Window]    also mode (organize / plex / games): the last tab.
  [Games]     source, include_subfolders, mode (rename_only / full_sort),
              destination (inplace / dest), dest, game_folder, date_prefix,
              year_folder, month_folder, filename_template,
              folder_template, recent1..recent4. Game names are cached in
              steam-games.json beside this INI (objects with name,
              source and optional steam_name; old plain maps still
              load); a cached id is never looked up on Steam again.
  [QuickRename] source, include_subfolders, prefix, template, counter,
              types, custom_extensions, fallback,
              quick_rename_check_for_duplicates (false by default).
  [FindDuplicates] source, include_subfolders (true by default).
  [PlexArtwork] server_url, token (your own Plex token; keep the INI
              private), section, map1..map12 = Plex path => local path.
  [Preset:Name]  one section per saved preset: the options above plus
              rule1..ruleN, and scope = both / rename / folder (what
              loading it changes; missing = both, so older INIs load as
              before). Copy a section to share a preset.
  Invalid values fall back to defaults; an invalid rule is shown in red and
  blocks Apply until fixed. Delete the file to reset everything.

CHANGES IN 3.1.17
  Pre-release on v3-organimizer.
  * Movies & TV: "Select none" and the tick box in the table header now
    untick every file, including a file you ticked by hand that would
    not change (for example one that is "(already there)"). The header
    tick box now follows the rows: a dash when some files are ticked,
    also when the only ticked files would not change. Clicking a ticked
    or dashed header box unticks every file. If "Select all" finds
    nothing to tick, a short note next to the buttons says so.
  * Movies & TV: files with no usable names, such as a DVD rip
    ("VIDEO TS-1.mp4", "VIDEO TS-2.mp4", ...), can be assigned to TV
    episodes: search TMDB by show name and year, choose the show, pick
    the season and "Start at episode". The files are taken in name order
    (VIDEO TS-2 before VIDEO TS-11) and get the episode numbers and
    titles of that season. A warning appears when the number of files
    does not match the episodes; untick, move Up / Down or pick another
    episode. For movies, search by title and year.
  * Movies & TV: new choice "What is in the folder?" with Auto, TV shows
    and Movies. Auto (the default) detects movies and episodes from the
    names, as before. TV shows treats every file as a TV episode and
    looks up TV shows; Movies treats every file as a movie and looks up
    movies. Counts and lookup controls follow the choice. It lasts until
    you close Organimizer; the next start begins with Auto.
  * Help and guide updated for these changes.

CHANGES IN 3.1.16
  Pre-release on v3-organimizer. Movies & TV specials: a file named with
  the show and an episode title but no SxxEyy (e.g.
  Doctor.Who.The.Time.Of.The.Doctor.2013...) is a special of that show
  when the scan has episodes of the show, not a movie. SxxE00 is a
  special too. Specials without a number go to Season 00 as "needs a
  look"; with a TMDB show pick, the number is suggested from TMDB season
  0 by title. Numbered specials are compared with TMDB season 0 by title
  and a difference is shown in Why (the name is not changed). A show
  named without a year joins the show year used by the other files in
  the scan, unless several years appear (then: please check). Help and
  guide explain moves to another drive or network share.

CHANGES IN 3.1.15
  Pre-release on v3-organimizer. Movies & TV: after you pick a match with
  Look up (TMDB) and click "OK - use these names", the confirmed files are
  now ticked, so you do not have to tick them one by one. Files you
  unticked in the match window, files that are already correct, skipped
  or unidentified files and amber SDH / forced subtitles stay unticked.
  New "Select all" / "Select none" buttons above the file list, and the
  tick box in the table header now ticks or unticks all files (a dash
  means only some are ticked). Select all ticks only files that would be
  renamed or moved. Folder renames keep their own ticks. Nothing is
  renamed until Apply.

CHANGES IN 3.1.14
  Pre-release on v3-organimizer. Movies & TV: "Rename own folders in
  place" (on by default). A folder that already holds one movie or show
  (plus subtitles, .nfo, images) is renamed to Title (Year) instead of
  getting a new folder inside it; in Full sort, Season NN folders are
  made inside a show folder. Folders with other files are flagged in
  amber and left as they are; several movies in one folder and loose
  files work as before. Never overwrites; Undo puts names back. New
  Tools > Plex artwork export... (advanced): save Plex posters and
  backgrounds as poster.jpg / fanart.jpg next to your movies, with path
  mappings, a preview, optional replace with backup and Undo last
  export. The Plex token stays in Organimizer.ini on this PC.

CHANGES IN 3.1.13
  Pre-release on v3-organimizer. Quick rename: a "Source" choice between
  Folder (as before) and Dropped files. Drop photos, videos or folders
  from Explorer onto the Quick rename tab, or use "Add files...", to fill
  a list; dropping anything switches to Dropped files. Only photos and
  videos are added; other files are skipped with a note such as
  "3 skipped (not photo/video)", and duplicates are ignored. The list can
  be sorted (As dropped, Name, Date) or reordered with Up / Down; the
  counter follows the list order, per containing folder. Files from
  different folders are renamed in place in their own folders. Preview,
  clashes, no overwrite, standard extensions, the duplicate check and
  Undo work as before. Files missing or moved at Apply are skipped with
  a note. The list is kept for this session only.

CHANGES IN 3.1.12
  Official Latest release (UI layout polish). The Organize setup
  panel (steps 1-3) grows with the rules list so the Output folder stays
  visible; a height you drag is still remembered. Find duplicates uses
  a shorter wrapping summary and remembers its window size and position
  in [FindDuplicates] when Remember window position and layout is on.
  Quick rename: the New name column starts wider, stays resizable, and
  shows the full name on hover. Options is more compact, with File dates
  beside File names and TMDB beside Date detection when the window is
  wide enough. Clipped-text fixes at the 760x480 minimum size. No
  OpenSubtitles support in this release.

CHANGES IN 3.1.11
  Official Latest release of the 3.1.9 and 3.1.10 features: Check for
  duplicates on Quick rename, Tools > Find duplicates, Use standard
  extensions in Tools > Options > File names, and recognition of
  .jfif / .jfi / .jif / .jpe and .mpe. Help and screenshots are
  updated for those features. Small UI polish: the Find duplicates
  window keeps a usable size with a short hint before you scan; the
  Options window is a little wider so the File names preference fits;
  the Tools > Options tooltip covers every group; the File dates
  caption mentions Quick rename. No OpenSubtitles support in this
  release.

CHANGES IN 3.1.10
  * Tools > Options > File names: "Use standard extensions:
    .jpeg/.jfif/etc. to .jpg, .mpeg/.mpe to .mpg" (on by default, a
    preference, not a rename rule). Photos named .jpeg, .jfif, .jpe,
    .jif or .jfi (any case, including .JPG and .JPEG) are planned
    with the extension .jpg. Videos named .mpeg or .mpe (any case,
    including .MPG) are planned with .mpg. Other video types such as
    .mp4, .m2ts, .ts and .m2v are left alone. Only the extension is
    changed; the preview shows it; clashes use " (n)"; Undo restores
    the original name and extension. Applies on Organize (even with
    no rename rules), Quick rename and Game Screenshots.
  * .jfif, .jfi, .jif, .jpe and .mpe are recognized as image / video
    types everywhere (including the default Images & videos list).
  * This is a pre-release on v3-organimizer. The Latest GitHub
    release remains 3.1.8. No OpenSubtitles support in this release.

CHANGES IN 3.1.9
  * Quick rename: optional "Check for duplicates", immediately to the
    right of Include subfolders (off by default; own ini key
    quick_rename_check_for_duplicates in [QuickRename]). Same
    exact-match and keeper rule as Organize, comparing files in the
    Quick rename selection against each other only (photos and videos).
    Leave in place (default) still applies the planned in-place rename
    and only flags the extra; Move to _Duplicates puts it under a
    _Duplicates folder inside the source folder, keeping relative
    subfolders. Nothing is deleted; Undo restores names and moves.
  * Tools > Find duplicates...: a standalone window. Pick a folder
    (Include subfolders on by default), click Scan, and preview each
    group (keeper plus extras). Same matching and keeper rule; image
    and video files only; progress and cancel. Leave in place is
    report only; Move to _Duplicates uses a _Duplicates folder inside
    the scanned folder. Nothing is deleted or overwritten; Undo
    restores moves.
  * This is a pre-release on v3-organimizer. The Latest GitHub release
    remains 3.1.8. No OpenSubtitles support in this release.

CHANGES IN 3.1.8
  * Official Latest release since 3.0.9 (same behaviour as 3.1.7). Help
    and this README now cover everything added after 3.0.9: Game
    Screenshots (Steam names, templates, Game catalog), remember window
    position and layout (Tools > Options, on by default), Quick rename
    (mixed folders, prefix and date/counter template), Move subtitles
    next to videos on Movies & TV (on by default, including Subs /
    Subtitles folders), and Check for duplicates on Organize (Source
    step, next to Include subfolders, off by default; Leave in place or
    Move to _Duplicates; nothing is deleted; Undo restores moves).
  * No OpenSubtitles support in this release.

CHANGES IN 3.1.7
  * Organize tab: "Check for duplicates" moved to step 1 (Source &
    filter), immediately to the right of "Include subfolders", so it is
    easier to find. Behaviour, tooltip, the ini key and the off-by-default
    setting are unchanged. The collapsed Source summary mentions
    "duplicates check on" when the option is on. Leave in place / Move
    to _Duplicates stays in the preview Action column.

CHANGES IN 3.1.6
  * Organize tab: optional "Check for duplicates" (off by default, saved
    in Organimizer.ini). Finds exact duplicate photos and videos (same
    bytes) among the files being sorted and already in the destination
    Month YYYY folders they would land in, so re-running the same card
    does not create a " (1)" copy. Grouped by size, then a short prefix
    hash, then a full SHA-256 (streamed, with progress; you can stop it).
    The keeper is the earliest date, then the shortest path, then
    alphabetical; a file already at the destination is the keeper.
    Extras are marked "Duplicate of <keeper>". Action: Leave in place
    (default) or Move to _Duplicates (inside the destination root,
    source-relative subfolders kept, " (n)" on a name clash). Per-row
    untick works. Nothing is deleted; Undo restores moves. The preview
    shows how many duplicates were found and the space they take.
  * This is only on the Organize tab (Quick rename, Movies & TV and
    Game Screenshots are unchanged).

CHANGES IN 3.1.4
  * Movies & TV: "Move subtitles next to videos" (on by default) finds
    subtitle files in Subs / Subtitles (any depth, including RARBG-style
    packs) and loose scene-named files, matches them to a video by
    SxxExx, episode folder or title, and moves them next to the video
    as <video>.<lang>[.sdh|.forced].ext (for example Star Trek Prodigy
    S02E01.en.srt). Preview first, untick to skip, unmatched files are
    listed and left, never overwrites (.eng / .en.1). When a video is
    renamed, its subtitles follow the new name. Empty Subs folders are
    left in place; an optional Remove empty row is offered, unticked.
    Turn the option off to keep the pre-3.1.4 Rename-only behaviour
    (subtitles stay in their own folder).

CHANGES IN 3.1.3
  * A fourth tab, Quick rename, renames a mixed folder in place with a
    free-form prefix (for example My Crap From_) and a date / counter
    template (default {YYYY}{MM}{DD} {n:3}). Tokens match Game
    Screenshots, plus {name}, {type} and {ext}. The Organize tab
    (rules, type picker, date folders) is unchanged.
  * Everything-style type checkboxes (Quick rename only): Everything,
    Folders, Audio, Video, Images, Documents (rtf, doc, docx, txt, pdf,
    odt, md) and Custom. Images and Video are on by default; Audio and
    the others are off. Everything means all files with an extension
    (not folders — tick Folders separately). A note appears when a
    non-media type is selected. Hidden/system files, Organimizer.exe,
    its ini, undo logs, the app docs folder, steam-games.json,
    desktop.ini and Thumbs.db are always skipped.
  * Folders are renamed in place (direct children, or deeper when
    Include subfolders is on, deepest first). Date is the folder's
    modified time; {type} is folder and {ext} is empty. Files in a run
    are renamed first and folders last so Undo can restore folders
    first. Same preview, " (n)" collisions, no overwrite, undo log and
    Keep original dates as the other tabs. Settings are saved in
    [QuickRename] in Organimizer.ini.

CHANGES IN 3.1.2
  * "Remember window position and layout" (Tools > Options >
    Appearance, on by default, including for older INI files) saves
    the window's position, size and maximized state, panel sizes,
    preview column widths on every tab, open sections and the last
    tab in [Window] of Organimizer.ini. Saved on exit and about 1.5
    seconds after a change. A window that would open off-screen or
    too small is centred at the default size. Turning the option off
    stops saving and clears the saved layout (theme and text size are
    kept). "Reset window layout" still applies the defaults
    immediately.

CHANGES IN 3.1.1
  * Game Screenshots: user-editable filename and folder templates, with
    the same tokens as Organize ({YYYY}, {MMMM}, {MM}, {DD}, {/}).
    The default filename is still {game} {YYYY}{MM}{DD} {n}
    ("GameName yyyymmdd nnn.ext"). The default folder is
    {YYYY}_{MM} {game} (Game folder and Date prefix on) so folders
    sort by date in Explorer. Existing 3.1.0 INI layouts are kept.
    Live examples, Reset, and validation; both templates are saved in
    Organimizer.ini.
  * Game catalog... (on the tab and under Tools) lists every entry in
    steam-games.json even with no folder scanned. You can search,
    rename, restore the Steam name, or delete a cache entry (never
    screenshot files). The JSON still reads old plain maps; new writes
    use objects with name, source and optional steam_name.
  * "Keep original dates" (on by default, one setting for all tabs,
    also in Tools > Options) restores each file's Created, Modified
    and Accessed times after a move or rename, and again on Undo. A
    restore failure is noted in the results and does not fail the
    move. Folders the app creates are not stamped.

CHANGES IN 3.1.0
  * A third tab, Game Screenshots, finds Steam screenshot names
    (appid_YYYYMMDDHHMMSS_n.ext), looks up the game on Steam's public
    store listing (no key; one request at a time, cached in
    steam-games.json beside Organimizer.ini) and proposes
    "GameName yyyymmdd nnn.ext". The number counts per game and
    continues after the highest existing number on a re-run. Optional
    Game / Year / Month folders, or Rename only to keep files in place.
    Amber rows need a name (type one, or use Edit game names...); they
    start unticked. Same preview, confirm, undo and "Already organized"
    safety as the other tabs. Organimizer is not affiliated with Valve.
  * After Help > Check for updates... reports that you are up to date
    (or that a check failed), the status bar no longer stays on
    "Checking for updates...".
  * The packaged user guide has a Game Screenshots chapter, with
    dark-mode screenshots.

CHANGES IN 3.0.9
  * Help > Check for updates... looks at the latest GitHub release and
    reports "You're up to date", an error, or what's new. "Update now"
    is offered only for a newer stable Organimizer that ships the
    official setup, zip and SHA256SUMS; older releases such as
    PhotoSorter v2.0.5 are ignored.
  * Tools > Options > Updates: "Automatically check for updates" (on
    by default, Organimizer.ini only). When on, a background check runs
    at most once a day at startup and fails silently. Nothing is
    installed until you click Update now.
  * Installed copies run the verified setup silently in the same
    folder (the installer waits for the exe to close and relaunches
    Organimizer). Portable copies swap Organimizer.exe and refresh the
    shipped docs; Organimizer.ini and other user files are kept. A
    SHA-256 mismatch aborts.
  * Packaged user-guide screenshots that still showed "for Plex" /
    "New name (Plex)" were recaptured in Dark theme.

CHANGES IN 3.0.8
  * Help > User Guide (F1) opens an offline HTML guide next to the
    program (docs\index.html), with dark-mode screenshots, the same way
    Encode FFS does. The installer and portable zip ship the docs folder.
    If that copy is missing, the app opens the online guide on GitHub.
    Help > Movies & TV naming... and the TMDB key link open the matching
    pages. The online GitHub user guide is unchanged; the packaged guide
    links to it.
  * The guide covers rename rules and presets (with worked examples),
    the Movies & TV tab (Rename only, Full sort, folder fixes, Episode
    titles, amber and red rows, subtitle flags, undo) and photo/video
    sorting.

CHANGES IN 3.0.7
  * Subtitles without an SDH / forced flag in the name are read (first
    2 MB; UTF-8, UTF-16 or Windows-1252). Enough sound descriptions
    ([...], (...), or a music note) become .en.sdh; a much shorter
    same-language sibling becomes .en.forced. The Why column shows the
    reason (for example "SDH: 59 sound cues").
  * The Plex Media tab is renamed Movies & TV. It works with Plex,
    Jellyfin, Emby and Kodi.
  * Amber and red rows start unticked in Rename only and Full sort;
    subtitles follow their video.
  * HELP.md: the user-guide link no longer says "with screenshots".
    The SmartScreen warning paragraph was removed from README.md.
  * Episode titles checkbox on the Movies & TV tab (on by default). On:
    names are Show (Year) - s01e03 - Title; a TMDB confirm of one
    episode fills titles for the rest of that show. Off: titles are
    left out of new names.

CHANGES IN 3.0.6
  * Plex tab: new Mode choice. Rename only (the default) renames each
    file inside the folder it is already in, using the show / season /
    movie folders around it; nothing moves and no folder is created.
    Doubtful folders are flagged for Look up instead of guessed. Folder
    name fixes are offered as separate, unticked rows; Undo puts old
    folder names back. Full sort is the 3.0.5 behavior; its "In place"
    option is now called "Inside source folder".
  * The Source boxes (Organize and Plex Media) start empty on every
    launch. A "Recent" list next to them holds the last 4 folders.

CHANGES IN 3.0.5
  * HELP.md has a Plex tab chapter covering official Plex Media Server
    naming for movies, extras folders and suffixes, TV shows
    (including specials, multi-episode and date-based files), common
    mistakes (from Organimizer's own tests) and a cheat sheet. Help >
    Plex naming conventions... and a button on an empty Plex tab open
    it. Split / stacked files (pt1, cd1, disc1, disk1, dvd1, part1)
    keep that suffix; numbered extras suffixes (-deleted1) are
    recognized; a date-based episode already in a Season NN folder
    stays in that season.

CHANGES IN 3.0.4
  * Look up on the Plex tab asks you to type the movie or TV show
    name (and an optional 4-digit year, 1870 through next year) when
    the filename confidence is not High (Medium or Low) or when TMDB
    finds nothing. Movie / TV show is pre-filled from what was
    detected. The results window has Search for something else... at
    any time. Enter searches; Esc or Cancel leaves the preview
    unchanged. A typed name is remembered for that folder until you
    close the app. Matching still goes through preview, Apply and
    Undo; nothing is renamed from the prompt.

CHANGES IN 3.0.3
  * LICENSE is the official, unmodified GNU GPL v3 text. A new COPYRIGHT
    file has the program copyright (Copyright (C) 2026 PrimeCrew Software)
    and a short GPL-3.0-or-later notice pointing to LICENSE. Both files
    ship in the zip and the installer.

CHANGES IN 3.0.2
  * Visible name is now Organimizer (publisher stays PrimeCrew Software).
    Start Menu shortcut PrimeCrew Software\Organimizer; leftover
    "PrimeCrew Organimizer" shortcuts from 3.0.0/3.0.1 are removed on
    upgrade. Add/Remove Programs shows "Organimizer" (same key, no
    duplicate). Install folder and settings path are unchanged.
  * Help > About matches the other PrimeCrew apps (icon, name, Version,
    "by PrimeCrew Software", copyright, license, Close). TMDB attribution
    is kept.
  * Setup over an installed 3.0.1 shows "Updating existing installation:
    Organimizer v3.0.1 -> v3.0.2" and keeps the folder.

CHANGES IN 3.0.1
  * Version bump of the 3.0.0 lookup and recognition build (smarter
    per-file Plex naming with a Why column, and TMDB lookup windows).
    Setup over an installed 3.0.0 shows "Updating existing installation:
    PrimeCrew Organimizer v3.0.0 -> v3.0.1" and keeps the folder.

CHANGES IN 3.0.0
  * Renamed: PhotoSorter is now PrimeCrew Organimizer (Organimizer.exe,
    Organimizer.ini, Organimizer-undo-*.json, Start Menu "PrimeCrew
    Organimizer"). PhotoSorter settings and presets are imported on first
    start; the old file is never changed. Undo finds old PhotoSorter logs.
  * Setup upgrades an installed PhotoSorter 2.x: banner "Updating existing
    installation: PhotoSorter v2.0.5 -> PrimeCrew Organimizer v3.0.1", then
    the old program, shortcut and Add/Remove entry are removed.
  * New Plex Media tab: scan, analyze movies / TV episodes / extras /
    subtitles, Plex layout in place or into library folders, confidence per
    file, editable corrections, preview / apply / undo / never overwrite.
  * Optional TMDB lookup (off by default, your own free key, kept only on
    your PC; step-by-step key guide in HELP.md). TMDB attribution and logo
    in Help > About.
  * File types: Images & videos (default), Images, Videos, Audio,
    Documents, Archives, All files or a Custom list; programs, scripts,
    shortcuts, system and hidden files are always protected.
  * Folder blacklist (Tools > Folder Blacklist...) with system-folder
    defaults from the environment; blocked folders cannot be chosen and are
    skipped in subfolder scans.
  * Favorites: star next to the folder, Favorites menu, Manage Favorites.

CHANGES IN 2.0.5
  * Help > About window with the app icon, version, publisher (PrimeCrew
    Software), license and the portable / unsigned note. The main window
    header shows the icon, name and version.
  * New HELP.md next to the exe; Help (F1) opens it (README.txt if it is
    missing).
  * Now licensed under the GNU GPL v3 or later (LICENSE in the zip).
  * Wording and hover-help tidy-ups ("Undo Last Run..." in the File menu,
    "date folders", more tooltips). Renaming, sorting and undo are
    unchanged; "Include subfolders" is still OFF by default.
  * New Windows installer (PhotoSorter-2.0.5-setup.exe) next to the
    portable zip; see INSTALL. Installed copies keep their settings in
    %APPDATA%\PrimeCrew Software\PhotoSorter; the portable zip works
    exactly as before.
  * Larger default window (1280 x 900; a saved size is kept). Choosing a
    folder with Browse... or by dropping it folds step 1 to its one-line
    summary so steps 2 and 3 fit; click it to open it again.
  * The preview shows only the counters that are not 0 (Files always).
  * "Clear all..." rules now asks first.
  * The theme button says Light / Dark (the sun/moon symbols did not
    always display).
  * THIRD-PARTY-NOTICES.txt lists the licenses of the libraries and fonts
    built into PhotoSorter.exe.

CHANGES IN 2.0.4
  * "Include subfolders" is now OFF by default: on a fresh start (no
    PhotoSorter.ini) only the files directly inside the chosen folder are
    previewed and sorted. Tick the box to include subfolders as before.
  * A missing or invalid include_subfolders value (also in a preset) now
    means off.
  * UPGRADING: if you used an older version, your PhotoSorter.ini most
    likely contains "include_subfolders = true" (the old default). That
    saved choice is kept. To use the new default, untick "Include
    subfolders" (saved when the app closes), or close the app and change
    the line to false / delete the line / delete PhotoSorter.ini (deleting
    the INI resets ALL settings and presets). Presets that store a value
    keep it. File > New Project still keeps the current setting.

CHANGES IN 2.0.3
  * The window remembers position, size, maximized state, top-area height,
    preview column widths and open/collapsed sections ([Window] in the
    INI), clamped so it never opens off-screen. "Reset window layout" in
    Tools > Options.
  * Tools > Options > Appearance: Dark / Light / Follow system theme (live,
    saved). The top-bar sun/moon button stays as a quick switch.
  * Step 3 folder name builder: ready-made layouts with a live example,
    "Build your own..." controls, "Advanced" raw template with a token
    legend, inline warnings, and a "More options" section. The default
    "{MMMM} {YYYY}" and existing templates/presets are unchanged.
  * New {/} token for nested folders (e.g. 2024\03 March); undo removes
    every created level.

CHANGES IN 2.0.2
  * Extension list moved to Tools > Options; no functional changes to
    rules/sorting. The main window shows a one-line summary instead of
    the full list. The Auto date priority editor moved there too (one-line
    summary in step 3). New "Reset to defaults" button for the list.
  * New menu bar: File (New Project Ctrl+N, Open Folder Ctrl+O, Undo Last
    Apply, Exit), Presets (Load, Save current, Manage Presets), Tools
    (Options, Open Settings Folder, Open Undo Log Folder), Help (F1 opens
    README.txt, About).
  * Manage Presets window: view, edit + save changes, duplicate, rename,
    delete (with confirmation); presets can load rules + folder options,
    rules only or folder options only. "Delete" in step 2 now asks first.
  * PhotoSorter.ini is written via a temp file and the previous version is
    kept as PhotoSorter.ini.bak. New optional preset key "scope"; older
    INIs load unchanged and 2.0.1 ignores the new key.

CHANGES IN 2.0.1
  * New app icon (orange folder with papers). No functional changes.

NOTES / CAVEATS
  * Tested on Linux and under Wine; not yet on a real Windows PC.
  * Plex names are proposals worked out from file and folder names (and
    TMDB, if you turn it on): check the red and amber rows before Apply.
  * The TMDB lookup needs internet access and your own key; without it the
    Plex tab works fully offline.
  * Game names on the Game Screenshots tab come from Steam's public store
    listing (internet access, no key). Cached names in steam-games.json
    are used offline and are never re-queried. Organimizer is not
    affiliated with Valve.
  * The exe is not code-signed. Windows SmartScreen will probably show
    "Windows protected your PC" on first run (More info > Run anyway); some
    antivirus products occasionally flag unsigned programs. Compare the
    SHA-256 below with the file you received.
  * Requires OpenGL 2.0+ (any normal Windows 10/11 PC); may not start in
    some bare VMs / remote sessions without GPU drivers.
  * "Keep original dates" (on by default) restores Created, Modified
    and Accessed after a move or rename, including a copy across
    drives. Off: "Created" is often reset when files are copied;
    "Modified" usually survives. EXIF is read from JPEG/TIFF/HEIC/PNG/WebP, the
    creation time from MP4/MOV/M4V/3GP videos. NTFS and exFAT store
    all three times; FAT/FAT32 is coarser (Accessed is a date only).
  * Serialize counts every file in the preview, including files that are
    skipped later (e.g. "no date" with fallback = skip).
  * With a nested layout the "New folders" count in the preview and the
    Apply confirmation counts only the innermost folders (e.g. "03 March"),
    not the year folders that are also created.
  * "Follow system" uses the Windows light/dark app setting as reported to
    the program; under Wine it resolved to Light.

LICENSE
  Copyright (C) 2026 PrimeCrew Software. Licensed under the GNU General
  Public License v3.0 or later. See LICENSE and COPYRIGHT (next to
  Organimizer.exe). Third-party licenses: THIRD-PARTY-NOTICES.txt.
  This product uses the TMDB API but is not endorsed or certified by TMDB.
  Game names may be retrieved from Steam's public store listing;
  Organimizer is not affiliated with, endorsed by, or sponsored by Valve
  Corporation. Steam and the Steam logo are trademarks of Valve
  Corporation in the U.S. and/or other countries.

SHA-256 (Organimizer.exe)
  5c9b5a6dd18873ef563d7f39af7024463a47be0eb94cabf45a88a9c395949c78
