# Organimizer user guide

Organimizer is a Windows app from PrimeCrew Software (formerly PhotoSorter). It has five tabs.

- **Organize** renames files with an ordered list of rules and can sort them into date folders such as `March 2024`. Optional **Check for duplicates** (next to Include subfolders, off by default) finds exact duplicate photos and videos.
- **Movies & TV** organizes movies and TV episodes into the folder layout Plex, Jellyfin, Emby and Kodi expect. **Move subtitles next to videos** (on by default) picks up files from a `Subs` / `Subtitles` folder.
- **Private Library** (3.2.0) turns a pile of your own videos (game captures, phone clips, family events) into a Plex/Jellyfin-friendly TV show (`<Show>\Season YYYY\<Show> - SYYYYEnn - YYYY-MM-DD Title.ext`) with editable dates and titles, a locked episode prefix, and optional Advanced tools (aliases, `poster.jpg`, duplicate flagging).
- **Game Screenshots** renames Steam screenshots with the game name, date and a per-game number, using editable filename and folder templates (default folder `{YYYY}_{MM} {game}`; Game folder / Date prefix, or your own). **Game catalog…** browses every cached game even when no folder is scanned.
- **Quick rename** renames a mixed folder in place with a free-form prefix and a date / counter template, without using the Organize rule editor. Optional **Check for duplicates** (next to Include subfolders, off by default) flags exact duplicate photos and videos; Leave in place still renames them.

You always check a preview first. Nothing changes on disk until you click **Apply** and confirm. **Undo last run** puts everything back.

### What’s new since 3.0.9

- **Game Screenshots** — Steam screenshot names, templates and Game catalog. See [Game Screenshots](game-screenshots.md).
- **Remember window position and layout** (Tools › Options, on by default). See [Options](options.md).
- **Quick rename** — mixed folders, a prefix and a date / counter template. See [Quick rename](quick-rename.md).
- **Move subtitles next to videos** on Movies & TV (on by default), including `Subs` / `Subtitles` folders. See [Movies & TV](movies-and-tv.md).
- **Check for duplicates** on Organize, in the Source step next to Include subfolders (off by default). Leave extras in place or move them to `_Duplicates`. Nothing is deleted; Undo restores moves. See [Organize](organize.md#check-for-duplicates-optional).
- **Check for duplicates** on Quick rename (3.1.9, same place, its own off-by-default setting). Leave in place still applies the planned new name and only flags the extra; or move it to `_Duplicates` in the source folder. See [Quick rename](quick-rename.md#check-for-duplicates-optional).
- **Find duplicates…** under Tools (3.1.9): scan a folder for exact duplicate photos and videos. Leave in place is report only; or move extras to `_Duplicates`. See [Find duplicates](find-duplicates.md).
- **Use standard extensions** (3.1.10, Tools › Options › File names, on by default): `.jpeg` / `.jfif` / etc. become `.jpg`, and `.mpeg` / `.mpe` become `.mpg` (uppercase `.JPG` / `.JPEG` / `.MPG` become lowercase). Not a rename rule. See [Options](options.md#file-names).
- **3.1.11** is the official Latest release of the 3.1.9 and 3.1.10 features. Help and screenshots are updated to match.
- **3.1.12** is the official Latest release (UI layout polish: the Organize setup panel grows with the rules list, Find duplicates remembers its window and uses a shorter summary, Quick rename shows long new names, and Options is more compact).
- **3.1.13** is a pre-release on `v3-organimizer`: Quick rename can rename a list of files you drop from Explorer, even from different folders. See [Quick rename](quick-rename.md#dropped-files-list-3113).
- **3.2.1** is a pre-release on `v3-organimizer`: Private Library has a draggable divider between the setup area and the review grid, the setup area scrolls, and the height is remembered. See [Private Library](private-library.md).
- **3.2.0** is a pre-release on `v3-organimizer`: adds the **Private Library** wizard tab for personal videos (editable dates & titles, locked `Show - SYYYYEnn - YYYY-MM-DD ` prefix, auto-numbering by year, collapsed Advanced section with aliases, `poster.jpg` copy, and exact-duplicate flagging, plus Plex/Jellyfin setup tips). See [Private Library](private-library.md).
- **3.1.17** is a pre-release on `v3-organimizer`. On Movies & TV, **Select none** and the header tick box now untick every file, and **Select all** says so when there is nothing to tick. Files with no usable names (DVD rips) can be assigned to TV episodes by show, year, season and first episode, or to a movie. A new choice, **What is in the folder?**, with **Auto**, **TV shows** and **Movies**, treats every file as an episode or as a movie. See [Movies & TV](movies-and-tv.md#what-is-in-the-folder-auto-tv-shows-movies-3117).
- **3.1.16** is a pre-release on `v3-organimizer`. Movies & TV recognises Doctor Who-style specials without SxxEyy and `SxxE00` as specials, and a show named without a year joins the show year of the other files. See [Movies & TV](movies-and-tv.md#specials-3116).
- **3.1.15** is a pre-release on `v3-organimizer`. On Movies & TV, picking a match in a manual TMDB lookup now ticks the files it names, and the file list has **Select all** / **Select none** and a tick box in the header. See [Movies & TV](movies-and-tv.md#confidence-green-amber-and-red).
- **3.1.14** is a pre-release on `v3-organimizer`. On Movies & TV, a folder that already holds one movie or show is renamed in place to `Title (Year)` instead of getting a new folder inside it (on by default). See [Movies & TV](movies-and-tv.md#own-folders-renamed-in-place-3114). Also new: **Tools › Plex artwork export… (advanced)** saves your Plex posters and backgrounds as `poster.jpg` / `fanart.jpg` next to the movies. See [Plex artwork export](plex-artwork.md).

![The Organimizer main window on the Organize tab. The header shows the app icon, name and version. Step 1 has a folder path, Browse and Recent. Step 2 lists rename rules with Add rule and a preset box. Step 3 has Sort into date folders switched on. The preview table is empty below.](images/main-window.png)

## Contents

1. [Getting started](getting-started.md): install or unzip, the five tabs, your first run
2. [Organize](organize.md): choose a folder, file types, date folders, preview, Apply and Undo
3. [Rename rules](rules.md): the rule list, every rule type, order, and worked examples
4. [Presets](presets.md): save and load rule chains and folder options, and what “Loads” means
5. [Movies & TV](movies-and-tv.md): Rename only or Full sort, naming, own folders renamed in place, folder fixes, Episode titles, subtitle pickup, amber and red rows, Apply and Undo
6. [Private Library](private-library.md): personal videos to Plex/Jellyfin TV shows, editable review grid, locked prefix, Advanced (aliases, poster.jpg, duplicate flagging), Plex/Jellyfin setup tip
8. [Looking up titles on TMDB](lookup.md): the optional online lookup, and how to get a free API key
7. [Game Screenshots](game-screenshots.md): Steam screenshot names, game-name cache, templates, numbering, folders, Apply and Undo
9. [Quick rename](quick-rename.md): prefix, template syntax, type selector, counters, optional Check for duplicates, preview, Apply and Undo
10. [Find duplicates](find-duplicates.md): Tools › Find duplicates…, scan a folder, Leave in place (report only) or Move to `_Duplicates`
11. [Plex artwork export (advanced)](plex-artwork.md): Tools › Plex artwork export…, Plex token, path mappings, poster.jpg / fanart.jpg, never overwritten, Undo
12. [Options, safety and shortcuts](options.md): appearance, updates, Keep original dates, File names (standard extensions), file types, portable or installed, what is never overwritten, keyboard shortcuts

## Opening this guide from the app

**Help › User Guide** (or **F1**) opens this guide. The installer and the portable zip include a copy in the `docs` folder next to the program, so it works offline. Without that copy, the app opens the [online guide on GitHub](https://github.com/primecrew/Organimizer/blob/v3-organimizer/docs/guide/README.md).

**Help › Movies & TV naming…** opens the [Movies & TV](movies-and-tv.md) chapter. **Help › Private Library…** opens the [Private Library](private-library.md) chapter. **Help › Game Screenshots…** opens the [Game Screenshots](game-screenshots.md) chapter. **Help › Quick rename…** and **Help › Find duplicates…** open those chapters. The TMDB link in Options opens [Getting a TMDB API key](lookup.md#getting-a-tmdb-api-key).

![The Help menu open, with User Guide (F1) at the top, then Movies & TV naming, Game Screenshots, Quick rename, Find duplicates, Check for updates, and About Organimizer.](images/help-menu.png)

An [online copy of this user guide](https://github.com/primecrew/Organimizer/blob/v3-organimizer/docs/guide/README.md) is also on GitHub, if you want to read it in a browser without the app.

Next: [Getting started](getting-started.md)
