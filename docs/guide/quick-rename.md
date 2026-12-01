# Quick rename

The **Quick rename** tab is a simple way to rename a mixed folder in place: random photo names (`KX3D5.jpg`, `image.jpg`), UUID-named videos, voice clips, and so on. You type a free-form **prefix**, pick a **template** for the date and a counter, preview the new names, then Apply.

It does not replace the [Organize](organize.md) tab. Organize still has the full rename-rule editor and optional date folders; Quick rename never moves files into new folders.

![The Quick rename tab in dark mode, with a prefix, date template and a live preview of mixed photos, videos and audio.](images/quick-rename.png)

## A first run

1. Click the **Quick rename** tab.
2. Choose the folder (Browse…, paste a path, or drop the folder on the window). Only that folder is scanned unless you tick **Include subfolders**.
3. Tick the media types to include: **Images** and **Videos** are on by default; **Audio** (wav, mp3, flac, m4a, aac, ogg, opus, wma, aiff and similar) is off until you tick it. Documents, archives and other non-media files are never touched. The Organize tab keeps its own type picker and custom extension list; those are not used here.
4. Type a **Prefix** if you want one, for example `My Crap From_`. Leave it empty for no prefix.
5. Keep or edit the **Template**. The default is `{YYYY}{MM}{DD} {n:3}`. With that prefix, a photo taken on 30 July 2025 becomes `My Crap From_20250730 001.jpg`.
6. Choose a **Counter**: one sequence for the folder (files sorted by date, then name), or restart at 001 each calendar day. The width of `{n:3}` is a minimum and grows past 999 (`1000`, `1001`, …).
7. Check the live preview (current name, new name, date and its source). Nothing is renamed until you click **Apply** and confirm.
8. **Undo last run** puts the original names back. An undo log is written first, same as on the other tabs. **Keep original dates** (on by default) is the same option as everywhere else.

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
| `{type}` | `photo`, `video` or `audio` | `photo` |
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

Prefix empty, template `{name}_{type}_{YYYY}-{MM}-{DD}`:

| Current name | New name |
| --- | --- |
| `KX3D5.jpg` | `KX3D5_photo_2025-07-30.jpg` |

If a planned name already exists in the folder (or two files in the same run would collide), a ` (1)`, ` (2)`, … suffix is added. Existing files are never overwritten.

## Related

- [Organize](organize.md) — rules and date folders, for when you need more than a prefix and a template
- [Game Screenshots](game-screenshots.md) — the same date / counter token style, for Steam screenshots
- [Options](options.md) — Keep original dates, and the Auto date order used here
