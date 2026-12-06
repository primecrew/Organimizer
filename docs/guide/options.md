# Options, safety and shortcuts

[Back to the guide](README.md)

## Options

**Tools › Options…** (or an **Options…** button on the Organize tab) opens the Options window. Appearance applies at once. Everything else needs **Save**. **Close** or Esc discards unsaved changes. Save is disabled while Apply or Undo is running.

![The Options window. Appearance (theme and text size) and Updates are at the top. When the window is wide enough, File dates sits beside File names, and TMDB lookup sits beside Date detection, so those groups need less scrolling. File types and Custom file types stay full width. Close and Save are at the bottom.](images/options.png)

### Appearance

Theme: **Dark**, **Light**, or **Follow system** (the Windows app color setting), and the text size. The Light / Dark button in the top-right corner of the main window is a quick switch.

**Remember window position and layout** (on by default) brings back, at the next start, the window's position, size and maximized state, the height of the Organize steps panel, the width of the Movies & TV side editor, the preview column widths on every tab, which sections were open, and the last tab you were on. These are stored in the `[Window]` section of `Organimizer.ini`, next to the program (or in the settings folder for an installed copy) — not in the registry or a hidden AppData file of their own — and are written on exit and about 1.5 seconds after a change. A window that would open off-screen (for example on a monitor that is no longer connected) or too small opens centered at the default size; a window that is partly off the screen, or bigger than it, is moved or shrunk onto a connected monitor.

Turning the option off stops saving and clears the saved layout; theme and text size are still kept. **Reset window layout** puts the window back to the default size, centered on its screen, and the panels, column widths and sections back to their defaults, immediately.

The screenshots in this guide were taken in **Dark** theme.

### Updates

**Automatically check for updates** (on by default) asks GitHub for a newer Organimizer at most once a day when the program starts, in the background, without blocking. Turn it off here and Save if you prefer to check yourself. The setting is stored only in `Organimizer.ini`.

**Help › Check for updates…** always works, even when automatic checks are off. It tells you that you are up to date, shows an error, or shows the new version and its release notes, with **Update now** or **Later**. Nothing is downloaded or installed until you click **Update now**.

An update is offered only when the latest GitHub release is a newer stable Organimizer (for example `v3.1.8`), not a draft or prerelease, and not an older product such as PhotoSorter 2.0.5. The official `setup.exe` or portable zip is then downloaded and checked against the SHA-256 published in that release's SHA256SUMS file. A mismatch aborts; no files are changed.

- **Installed with setup:** the verified setup runs silently in the same folder, waits for Organimizer to close, then relaunches it. Your settings and files stay as they are.
- **Portable zip:** the verified zip replaces `Organimizer.exe` and the shipped docs and licenses beside it. `Organimizer.ini` and other files you added are left in place.

### File dates

**Keep original dates** (on by default) is a single setting for Organize, Movies & TV and Game Screenshots. You can change it here and Save, or with the checkbox on each tab’s Apply bar (that change is saved at once).

When it is on, Organimizer reads each file’s **Created**, **Modified** and **Accessed** times *before* a move or rename and writes them back afterwards, including when you use **Undo last run**. A same-volume rename usually keeps those times already; the restore mainly matters when a file is copied across drives (or when a move has to fall back to copy-then-delete). If the times cannot be restored, the file is still moved or renamed, and a note is listed in the results. Folders Organimizer creates are not stamped.

Off: dates are left as the file system sets them (the previous behaviour).

**NTFS, exFAT and FAT.** On NTFS, Windows stores a true Created, Modified and Accessed time (last-access updates may be delayed or turned off). exFAT also stores all three, but with coarser precision. FAT / FAT32 store creation to about 10 ms, modification to a 2-second step, and accessed as a *date only*. A cross-drive move from NTFS to a FAT volume can therefore lose sub-second (or, for Accessed, time-of-day) precision even when this option is on.

### File names

**Use standard extensions: .jpeg/.jfif/etc. to .jpg, .mpeg/.mpe to .mpg** (on by default) is a global preference, not a rename rule. When it is on, any operation that moves or renames a photo or an MPEG-1 video — Organize, Quick rename and Game Screenshots — plans the destination name with a standard lowercase extension:

- `.jpeg`, `.jfif`, `.jpe`, `.jif` and `.jfi` (any case, including `.JPG` and `.JPEG`) become `.jpg`.
- `.mpeg` and `.mpe` (any case, including `.MPG`) become `.mpg`.
- Other video types such as `.mp4`, `.m2ts`, `.ts` and `.m2v` are left alone.

Only the extension is changed; the file itself is not re-encoded. The preview shows the change like any other rename. Existing files are never overwritten (` (n)` is added if the name is taken). Undo restores the original name and extension. Organize still applies this when there are no rename rules and when files stay in their current folder. Turn the option off to keep the original extensions.

### File types

The editable extension list for images, videos and the other groups, comma-separated, case-insensitive. **Reset to defaults** restores the built-in list. Protected types you type by mistake are ignored, listed in amber, and never touched. JPEG aliases (`.jfif`, `.jfi`, `.jif`, `.jpe`) and `.mpe` are recognized as images and videos.

**Custom file types** are the extensions used when File types is set to *Custom list*.

### TMDB lookup

On or off (off by default), your TMDB key (hidden; **Show** to check it), title language, whether to add `{tmdb-ID}` to the folder name, and a link to [Getting a TMDB API key](lookup.md#getting-a-tmdb-api-key). Details are on that page.

### Date detection

The Auto priority order, used when Date source is **Auto** and by the **Insert date** rule. Move sources up or down; untick one to skip it (at least one stays on). First match wins.

## Folder blacklist

**Tools › Folder Blacklist…** lists system folders that can never be chosen or scanned. You can add your own paths. This is a safety net, not a way to hide files from the preview of a folder you already opened.

## Portable or installed

- **Portable zip:** settings are kept in `Organimizer.ini` next to `Organimizer.exe`.
- **Installed with setup:** settings are kept in `%APPDATA%\PrimeCrew Software\Organimizer\Organimizer.ini`. The Start Menu shortcut is *PrimeCrew Software › Organimizer*.
- Either way, undo logs (`Organimizer-undo-*.json`) are written into the folder you sorted or scanned.

**Tools › Open Settings Folder** and **Open Undo Log Folder** jump to those locations.

## Safety

- Only the file types you choose are touched, and protected files never.
- Nothing is overwritten or deleted. Name clashes get ` (1)`, ` (2)`, …
- The preview always comes first, and every Apply can be undone.
- **Keep original dates** (on by default) restores each file’s Created, Modified and Accessed times after a move, rename or Undo. See [File dates](#file-dates).
- The folder you chose as a Movies & TV source is never renamed (it holds the undo log). Empty folders are left in place.

## Troubleshooting

- **Windows SmartScreen:** the exe is not code-signed, so Windows may show “Windows protected your PC” on first run. Click **More info › Run anyway** after checking the SHA-256 published with the release.
- **“Folder not allowed”:** the folder is on the blacklist (**Tools › Folder Blacklist**).
- **TMDB says the key is not valid (401):** copy the key again from [TMDB’s API settings](https://www.themoviedb.org/settings/api) and paste it into Tools › Options.
- **A movie is detected as something else:** click its name in the Movies & TV table and correct the type and title, or untick it.
- **User guide not found:** put the `docs` folder (with `index.html`) next to `Organimizer.exe`, or use the [online guide](https://github.com/primecrew/Organimizer/blob/v3-organimizer/docs/guide/README.md).

## Keyboard shortcuts

| Key | Action |
| --- | --- |
| Ctrl+N | New Project |
| Ctrl+O | Open Folder… |
| F1 | User Guide (this guide; `docs\index.html` next to the program, or the online guide if that copy is missing) |

## About and license

Copyright (C) 2026 PrimeCrew Software. Licensed under the GNU General Public License v3.0 or later. See `LICENSE` and `COPYRIGHT` next to `Organimizer.exe`. Third-party licenses: `THIRD-PARTY-NOTICES.txt`.

This product uses the TMDB API but is not endorsed or certified by TMDB.

**Help › About Organimizer…** shows the version, publisher and license in the app.

**Help › Check for updates…** asks GitHub whether a newer Organimizer is available, as described under [Updates](#updates) above.
