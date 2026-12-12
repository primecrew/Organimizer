# Getting started

[Back to the guide](README.md)

Organimizer 3.1.15 runs on Windows 10 and 11. It is not code-signed, so Windows may show “Windows protected your PC” the first time. Click **More info › Run anyway** after checking the SHA-256 published with the release.

## Install or unzip

- **Installer:** run `Organimizer-v3.1.15-setup.exe`. The default is a per-user install (no administrator rights) in `%LOCALAPPDATA%\Programs\Organimizer`. You can also install for everyone in Program Files. The Start Menu shortcut is **PrimeCrew Software › Organimizer**.
- **Portable zip:** unzip `Organimizer-v3.1.15-win64.zip` anywhere you like and run `Organimizer.exe`. Nothing is written to the registry.

Either way, this user guide sits in the `docs` folder next to `Organimizer.exe`. **Help › User Guide** (F1) opens `docs\index.html` in your browser.

**Help › Check for updates…** (and, unless you turn it off in Tools › Options, an automatic check at most once a day) looks for a newer Organimizer on GitHub. Nothing is installed until you click **Update now**. Details are under [Options › Updates](options.md#updates).

## Where settings live

- **Portable zip:** `Organimizer.ini` is created next to the exe on first start.
- **Installed with setup:** settings go to `%APPDATA%\PrimeCrew Software\Organimizer\Organimizer.ini` (Program Files is not writable).

Presets, the window layout, file types and your TMDB key (if you add one) are stored in that INI file. A previous copy is kept as `Organimizer.ini.bak` when it is rewritten.

Undo logs (`Organimizer-undo-*.json`) are always written into the folder you sorted or scanned, never into the settings folder.

## Coming from PhotoSorter

On the first start, Organimizer imports your PhotoSorter settings and presets (`PhotoSorter.ini` next to the exe, or `%APPDATA%\PrimeCrew Software\PhotoSorter\PhotoSorter.ini`) into the new `Organimizer.ini`. The old file is left exactly as it is. **Undo last run** also finds undo logs written by PhotoSorter.

The installer recognizes an installed PhotoSorter, installs Organimizer next to it, then removes only the old PhotoSorter program, its shortcuts and its Add/Remove entry. Your files, settings and undo logs are kept.

## The main window

The header under the menu bar shows the app icon, **Organimizer** and the version. Dark mode follows **Tools › Options › Appearance**, or the Light / Dark button in the top-right corner. **Remember window position and layout** (on by default in Tools › Options) brings back the window’s place, size and panel arrangement at the next start.

Four tabs sit under the header:

- **Organize** — the PhotoSorter pipeline: rename rules, then optional date folders. See [Organize](organize.md).
- **Movies & TV** — scan a folder of movies or episodes, check proposals, then rename in place or build the media-server folders. See [Movies & TV](movies-and-tv.md).
- **Game Screenshots** — scan a folder of Steam screenshots, check the game names and new file names, then rename in place or sort into date-prefixed game folders (default `2026_11 GameName`). **Game catalog…** lists every cached game even when no folder is scanned. See [Game Screenshots](game-screenshots.md).
- **Quick rename** — rename a mixed folder of photos, videos, documents and (optionally) other types in place, with a prefix such as `My Crap From_` and a date / counter template. Optional **Check for duplicates** (next to Include subfolders, off by default) flags exact duplicate photos and videos; Leave in place still renames them. See [Quick rename](quick-rename.md).
- **Find duplicates** — **Tools › Find duplicates…** scans a folder for exact duplicate photos and videos. Leave in place is report only; or move extras to `_Duplicates`. See [Find duplicates](find-duplicates.md).
- **Plex artwork export (advanced)** — **Tools › Plex artwork export…** saves the posters and backgrounds from your Plex server as `poster.jpg` / `fanart.jpg` next to your movie files. See [Plex artwork export](plex-artwork.md).

![The Organize tab after choosing a folder. Browse, Recent and Favorites are at the top, the rule list in the middle, date-folder options under step 3, and a live preview of current and new names at the bottom.](images/organize-tab.png)

## A first run (Organize)

1. Click **Browse…** (or **File › Open Folder…**, Ctrl+O) and pick a folder of photos or videos. You can also drag a folder onto the window.
2. Leave **File types** on *Images & videos* unless you want something else. **Check for duplicates** sits immediately to the right of **Include subfolders** (off by default). Tick it if you want exact duplicate photos and videos left in place or moved to `_Duplicates` instead of a ` (1)` copy. Nothing is deleted; Undo puts those moves back. See [Organize](organize.md#check-for-duplicates-optional).
3. Optionally add a rename rule (see [Rename rules](rules.md)). You can also skip rules and only sort into date folders.
4. Leave **Sort into date folders** on for folders such as `March 2024`, or turn it off to only rename.
5. Check the preview. Then click **Apply** and confirm. An undo log is written first; **Undo last run** puts everything back. **Keep original dates** (on by default) keeps each file’s Created, Modified and Accessed times; details are under [Options › File dates](options.md#file-dates). **Use standard extensions** (on by default under [Options › File names](options.md#file-names)) plans `.jpeg` / `.jfif` / etc. as `.jpg` and `.mpeg` / `.mpe` as `.mpg`.

Nothing is overwritten or deleted. If a new name is already taken, Organimizer adds ` (1)`, ` (2)`, and so on.

## A first run (Movies & TV)

1. Click the **Movies & TV** tab.
2. Choose the folder with your movies or episodes and click **Scan**. Nothing is changed.
3. Leave the mode on **Rename only** if the folders are already right (`Show (Year)\Season 02`, `Movie (Year)`). Use **Full sort** for a mixed downloads folder.
4. Leave **Move subtitles next to videos** on (the default) so files in a `Subs` / `Subtitles` folder, and loose scene-named subtitle files, are moved next to their video. Unmatched files are listed and left. See [Movies & TV](movies-and-tv.md).
5. Check the proposals. Green rows start ticked; amber and red rows start unticked until you review them.
6. Click **Apply** and confirm. **Undo last run** moves everything back. Empty folders are left in place (nothing is ever deleted).

## A first run (Game Screenshots)

1. Click the **Game Screenshots** tab.
2. Choose the folder with your Steam screenshots and click **Scan**. Only image files named like `270880_20261121133319_1.png` are listed.
3. Wait for game names to come back from Steam (or type a name on an amber row). Names are saved in `steam-games.json` beside Organimizer.ini.
4. Leave **Full sort** on to use a Game folder (and optional Year / Month), or choose **Rename only** to rename files where they are.
5. Check the preview. Click **Apply** and confirm. **Undo last run** puts everything back.

## A first run (Quick rename)

1. Click the **Quick rename** tab.
2. Choose a folder of mixed files (random photo names, UUID-named videos, voice clips, …).
3. Leave **Images** and **Video** on. Tick **Audio**, **Documents**, **Folders**, **Everything** or **Custom** if you need those types.
4. Type a prefix if you want one (`My Crap From_`) and keep or edit the template (default `{YYYY}{MM}{DD} {n:3}`).
5. Optionally tick **Check for duplicates** (next to Include subfolders, off by default) if you want exact duplicate photos and videos flagged. Leave in place still renames them; or choose Move to `_Duplicates`.
6. Check the live preview. Click **Apply** and confirm. Files are renamed in place; **Undo last run** puts the original names back.

To only look for duplicates, without renaming, use **Tools › Find duplicates…**. Pick a folder (Include subfolders is on by default), click **Scan**, then Leave in place (report only) or Move to `_Duplicates`. See [Find duplicates](find-duplicates.md).

Next: [Organize](organize.md)
