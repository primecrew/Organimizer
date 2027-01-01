# Private Library

The **Private Library** tab turns a pile of your own videos—game captures, phone clips, sports rounds, or family events—into a clean, TV-style show that Plex and Jellyfin recognize automatically:

```text
<Show>\Season YYYY\<Show> - SYYYYEnn - YYYY-MM-DD Title.ext
```

For example:

```text
Weekend Golf\
  poster.jpg
  Season 2022\
    Weekend Golf - S2022E01 - 2022-08-10 Tee2Greens.mp4
  Season 2023\
    Weekend Golf - S2023E01 - 2023-04-16 Golf With Alex.mp4
  Season 2025\
    Weekend Golf - S2025E01 - 2025-04-21 NT Golf With Alex Carter.mp4
```

Only video files are touched; photos, notes, and other files are left alone. Existing files are never overwritten, nothing is ever deleted, and **Undo last run** puts everything back.

![The Private Library tab showing Step 1 (Source & Show), the collapsed Advanced section, and Step 2 (Review & edit episodes) with editable dates, locked episode prefixes, editable titles, and live final-path previews.](images/private-library.png)

## Step 1 — Source & Show

1. Click **Browse…** (or drop a folder onto the window) to pick the folder holding your videos.
2. Optional: click **+ Add folder…** if you want to merge videos from additional folders into the same show.
3. **Show name** defaults to the main folder's name. Edit it if you want a different show name; Season folders (`Season YYYY`) are created inside the main folder.
4. Click **Scan videos** (picking a folder via Browse, Recent, or drag-and-drop scans automatically).

Drag the divider between **1. Source & Show** and **2. Review & edit episodes** to give either area more room. Organimizer remembers the divider position when **Remember window position and layout** is on. Scroll inside the setup area to reach options that do not fit, for example when **Advanced** is expanded.

## How dates and titles are suggested

- **Dates** are found in this order, and the **Date from** column shows which source was used for each row:
  1. **Filename** — recognizes `YYYYMMDD`, `YYYY-MM-DD`, `YYYY-M-D`, `YYYY_MM_DD`, and `YYYY.MM.DD` at the start, middle, or end of the filename.
  2. **Video tag** — reads the MP4/MOV container `mvhd` creation time when present.
  3. **Modified** — falls back to the file's modified date.
- **Titles** are cleaned automatically: the show name, date, underscores, extra separators, and trailing junk punctuation (`Great putt..mp4` → `Great Putt`) are stripped, double spaces are collapsed, and capitalization is tidied while keeping acronyms and CamelCase (`Tee2Greens`, `NT`). If nothing is left, the configurable fallback word is used (default: `Episode`).

## Step 2 — Review & edit episodes

Every row in the review grid shows:

- **Original file** — the current filename (hover for full path; shows an amber **DUP** badge if duplicate flagging is on and an exact copy was found).
- **Date from** — `Filename`, `Video tag`, `Modified`, or `Edited`.
- **Date** (editable) — type a `YYYY-MM-DD` date. Editing a date immediately re-sorts and renumbers episodes within each year (ties keep a stable order by original filename).
- **🔒 Locked prefix** (read-only) — `<Show> - SYYYYEnn - YYYY-MM-DD `. You cannot accidentally break the Plex/Jellyfin naming pattern; change the Show name or Date to update it.
- **Title** (editable) — type any clean title; the **Final path preview** updates live.
- **Final path preview** — shows the exact target path in green, or a red warning if the row has an illegal Windows character, an invalid date, a duplicate final name, or a collision with an existing file. **Rows with problems are skipped on Apply.**
- **Reset** — restores that single row to its suggested date and title.

## Advanced (collapsed by default)

Open **Advanced** when you want extra tools:

- **Empty-title fallback** — change the default word (`Episode`) to `Gameplay`, `Clip`, `Family`, etc. Saved in `Organimizer.ini`.
- **Name aliases** — whole-word, case-insensitive replacements applied to suggested titles (for example `AB` → `Alex Carter`). Saved in `Organimizer.ini` under `[PrivateLibrary]`.
- **Show poster** — pick an image to copy as `poster.jpg` into the show folder on Apply. Existing `poster.jpg` files are never overwritten unless you tick **Replace existing poster.jpg**.
- **Flag exact duplicates** — hashes videos that share the same file size (SHA-256) and marks exact copies as **Possible duplicate**. Flag only; never deletes anything.

## Preview, Apply & Undo

Click **Apply** and confirm to move and rename all ready videos into their `Season YYYY` folders. An undo log is written first, so **Undo last run** (or **File › Undo Last Run**) restores every moved video back to its original name and folder.

## Plex & Jellyfin setup tip

- **Plex:** create a **TV Shows** library pointing at the parent folder that contains your `<Show>` folder. Under **Advanced**, set **Scanner** to **Plex Series Scanner** and **Agent** to **Personal Media Shows**. Plex will group your videos by year (`Season 2022`, `Season 2023`, …), display your dates and titles, and automatically pick up `poster.jpg` in the show folder.
- **Jellyfin:** add a **Shows** library pointing at the same parent folder—Jellyfin reads `Season YYYY`, `SYYYYEnn`, and `poster.jpg` out of the box.

---

Back to [Contents](README.md)
