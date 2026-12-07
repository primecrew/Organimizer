# Quick rename

The **Quick rename** tab is a simple way to rename a mixed folder in place: random photo names (`KX3D5.jpg`, `image.jpg`), UUID-named videos, voice clips, and so on. You type a free-form **prefix**, pick a **template** for the date and a counter, preview the new names, then Apply.

It does not replace the [Organize](organize.md) tab. Organize still has the full rename-rule editor and optional date folders; Quick rename never moves files into new folders.

![The Quick rename tab in dark mode, with Include subfolders and Check for duplicates (off) on the same row, a prefix, a date template, Everything-style type checkboxes, and a live preview that includes photos, a video, a document and a folder.](images/quick-rename.png)

## A first run

1. Click the **Quick rename** tab.
2. Choose the folder (Browse…, paste a path, or drop the folder on the window). Only that folder is scanned unless you tick **Include subfolders**.
3. Tick the types to include, in the same spirit as Everything (voidtools): **Everything**, **Folders**, **Audio**, **Video**, **Images**, **Documents**, and **Custom**. **Images** and **Video** are on by default; the others are off, so a folder of photos and videos behaves as before. A visible note appears when you tick a non-media type.
4. Type a **Prefix** if you want one, for example `My Crap From_`. Leave it empty for no prefix.
5. Keep or edit the **Template**. The default is `{YYYY}{MM}{DD} {n:3}`. With that prefix, a photo taken on 30 July 2025 becomes `My Crap From_20250730 001.jpg`.
6. Choose a **Counter**: one sequence for the folder (files sorted by date, then name), or restart at 001 each calendar day. The width of `{n:3}` is a minimum and grows past 999 (`1000`, `1001`, …).
7. Check the live preview (current name, new name, date and its source). Nothing is renamed until you click **Apply** and confirm.
8. **Undo last run** puts the original names back. An undo log is written first, same as on the other tabs. **Keep original dates** (on by default) is the same option as everywhere else.

## Dropped files list (3.1.13)

Instead of one folder, you can rename a **list** of photos and videos that you pick yourself, even from different folders.

![The Quick rename tab with Source set to Dropped files. Four photos and videos from two folders (A and B) are listed in drop order, with Add files, Remove selected, Clear, Up, Down and a Sort box above the list. A note says “Added 4 files — 2 skipped (not photo/video)”. The preview below shows new names numbered per folder: A has 001 and 002, B has 001 and 002. The Apply button says 4 files (4 renamed).](images/quick-rename-dropped-files.png)

1. On the Quick rename tab, step 1 starts with **Source: Folder | Dropped files**. **Folder** is the usual behaviour.
2. Drag photos, videos or folders from Explorer onto the window. The source switches to **Dropped files** and the files appear in the list, in the order you dropped them. You can also click **Add files…** and pick several files in the file dialog.
3. A dropped **folder** adds the photos and videos in it (and in its subfolders when **Include subfolders** is on). Other files are skipped, and a short note says so, for example **3 skipped (not photo/video)**. Files that are already in the list are ignored.
4. Arrange the list: **Sort** by **As dropped**, **Name** or **Date**. To move files by hand, tick them and click **▲ Up** or **▼ Down**. **Remove selected** takes ticked files out of the list and **Clear** empties it; neither changes anything on disk.
5. The preview below shows the new names in list order. The counter follows the list order too, counted per containing folder (or per folder and day with the **Per day** counter).
6. Click **Apply** and confirm. Each file is renamed **in its own folder**, so files from different folders stay where they are. Clash suffixes, no overwrite, **Use standard extensions** and **Check for duplicates** work as in Folder mode; **Move to `_Duplicates`** puts an extra in a `_Duplicates` folder beside that file.
7. **Undo last run** restores the original names, also across several folders. After Apply or Undo the list shows the new (or restored) names, so you can keep working with it.

If a listed file is deleted or moved before you click Apply, it is skipped with a note (**Missing or moved**) instead of an error. The list and the source choice are kept for the current session only; they are not saved in Organimizer.ini.

To go back to renaming a whole folder, choose **Folder** at the top of step 1 (or pick a folder with **Browse…**).

## Types

The type row is a set of checkboxes, similar to the type filter in Everything by voidtools. You can tick more than one and run again for another type if you prefer.

| Type | What it includes | Default |
| --- | --- | --- |
| **Everything** | Every file with an extension, except protected names. Does **not** include folders — tick **Folders** for that. | Off |
| **Folders** | The subfolders themselves (direct children of the chosen folder). Turn on **Include subfolders** to also rename deeper folders, deepest first. The date is the folder's modified time; `{type}` is `folder` and `{ext}` is empty. | Off |
| **Audio** | wav, mp3, flac, m4a, aac, ogg, opus, wma, aiff and similar | Off |
| **Video** | mp4, mov, mkv and similar | On |
| **Images** | jpg, png, heic, RAW and similar | On |
| **Documents** | rtf, doc, docx, txt, pdf, odt, md | Off |
| **Custom** | Only the extensions you type in the box (for example `zip, rar`). The Organize tab's custom list is not used here. | Off |

Hidden and system files are always skipped, as are the app's own files: `Organimizer.exe`, `Organimizer.ini`, undo logs (`Organimizer-undo-*.json`), the packaged `docs` folder next to the exe, `steam-games.json`, `desktop.ini` and `Thumbs.db`. Programs and scripts (`.exe`, `.dll`, `.bat`, …) are never touched.

When **Folders** is on together with file types (and **Include subfolders** is on), files are renamed first and folders last, so an undo log can put folder names back first and then the files inside them.

The Organize tab keeps its own type picker; this list applies only to Quick rename.

## Prefix

The prefix is free-form text placed in front of the template. It can include letters, digits, spaces, underscores and almost any other character.

These characters are not allowed in Windows file names and are replaced with `_`:

`\` `/` `:` `*` `?` `"` `<` `>` `|` and control characters (tab, newline, …)

A short note under the prefix box lists them. Trailing dots or spaces in the finished name are handled the same way as elsewhere.

## Template syntax

The template uses the same token style as [Game Screenshots](game-screenshots.md) filenames, plus three tokens that are useful for a mixed folder.

| Token | Meaning | Example |
| --- | --- | --- |
| `{YYYY}` | 4-digit year | `2025` |
| `{YY}` | 2-digit year | `25` |
| `{MM}` | 2-digit month | `07` |
| `{M}` | month without padding | `7` |
| `{MMMM}` | full month name | `July` |
| `{MMM}` | short month name | `Jul` |
| `{DD}` | 2-digit day | `30` |
| `{HH}` | hour (24-hour) | `15` |
| `{mm}` | minutes (`{MM}` is the month) | `30` |
| `{ss}` | seconds | `45` |
| `{n}` | counter, 3 digits by default | `001` |
| `{n:3}` | counter with a minimum width of 3 (grows past 999) | `001`, then `1000` |
| `{n:4}` | same, minimum width 4 | `0001` |
| `{name}` | original file name without the extension | `KX3D5` |
| `{type}` | `photo`, `video`, `audio`, `document`, `folder` or `file` | `photo` |
| `{ext}` | original extension, no dot | `jpg` |

Unknown `{...}` text is kept as written. An empty template uses the default `{YYYY}{MM}{DD} {n:3}`.

The original extension is always kept. If you do not put `{ext}` in the template, Organimizer appends the original extension for you. If you do use `{ext}`, write the dot yourself when you want it, for example `{name}.{ext}`.

## Dates

Dates use the **Auto** order: filename, then EXIF (or the date stored in an MP4 / MOV), then modified, then created. The preview’s Date and Source columns show what was used, and **(fallback)** when Auto found nothing and the fallback (modified date by default; or created, or skip) was applied.

## Examples

Prefix `My Crap From_`, template `{YYYY}{MM}{DD} {n:3}`:

| Current name | New name |
| --- | --- |
| `KX3D5.jpg` (30 July 2025) | `My Crap From_20250730 001.jpg` |
| `image.jpg` (same day) | `My Crap From_20250730 002.jpg` |
| `a1b2c3d4-....mp4` (31 July 2025) | `My Crap From_20250731 003.mp4` |
| `clone_voice_1.wav` (only if Audio is ticked) | `My Crap From_20250730 004.wav` |
| `notes.txt` (only if Documents or Everything is ticked) | `My Crap From_20250730 005.txt` |
| folder `Trip` (only if Folders is ticked) | `My Crap From_20250730 006` |

Prefix empty, template `{name}_{type}_{YYYY}-{MM}-{DD}`:

| Current name | New name |
| --- | --- |
| `KX3D5.jpg` | `KX3D5_photo_2025-07-30.jpg` |

If a planned name already exists in the folder (or two files in the same run would collide), a ` (1)`, ` (2)`, … suffix is added. Existing files are never overwritten.

## Check for duplicates (optional)

**Check for duplicates** sits immediately to the right of **Include subfolders** on the Quick rename tab (off by default, saved in Organimizer.ini as `quick_rename_check_for_duplicates` under `[QuickRename]`). It is a separate setting from the Organize tab’s checkbox.

When it is on, the preview also looks for **exact** duplicate photos and videos (the same bytes) among the files being renamed — not against a separate destination tree. Only image and video types are compared; documents, audio and folders in the same run are left alone. Files are grouped by size, then a short prefix hash, then a full SHA-256. The keeper is the earliest resolved date, then the shortest path, then alphabetical order. This runs on the preview worker, with progress, and you can stop it.

Extras are marked **Duplicate of &lt;keeper&gt;**. The Action column has:

- **Leave in place** (the default) — the extra is **still renamed** in place with the planned new name, and only flagged as a duplicate.
- **Move to `_Duplicates`** — move the file to a `_Duplicates` folder inside the folder you chose to rename, keeping any subfolders relative to that folder, with ` (n)` if the name is taken.

Nothing is deleted or overwritten. The preview summary mentions how many duplicates were found. Undo restores both the original names and any `_Duplicates` moves.

For a standalone scan that does not rename anything, use [Find duplicates](find-duplicates.md) under **Tools**.

## Related

- [Organize](organize.md) — rules and date folders, for when you need more than a prefix and a template
- [Game Screenshots](game-screenshots.md) — the same date / counter token style, for Steam screenshots
- [Options](options.md) — Keep original dates, and the Auto date order used here
