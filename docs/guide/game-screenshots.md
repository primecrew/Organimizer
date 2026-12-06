# Game Screenshots

[Back to the guide](README.md)

The **Game Screenshots** tab (3.1.1) renames Steam screenshots and, if you want, sorts them into folders. File and folder names come from templates you can edit, using the same token style as [Organize](organize.md) folder names. It uses the same preview, Apply confirmation and undo log as [Movies & TV](movies-and-tv.md).

![The Game Screenshots tab before a scan. The header shows Organimizer 3.1.11. Three tabs sit under the header: Organize, Movies & TV, and Game Screenshots (selected). Step 1 is an empty Source row with Browse, Recent and Include subfolders. Step 2 is Full sort, destination Inside source folder, folder options Game folder and Date prefix (both on), plus filename and folder template fields. The folder template default is {YYYY}_{MM} {game}, with a live example 2026_11 American Truck Simulator. The empty table area invites you to choose a folder and click Scan.](images/game-screenshots-tab.png)

## What it picks up

Steam saves screenshots with a name like this:

`270880_20261121133319_1.png`

That is the Steam **app id**, the date and time the shot was taken (`YYYYMMDDHHMMSS`), then a number, and the original extension. Only **image** files with that exact name pattern are listed. Other files in the folder — including screenshots you have already renamed — are left alone. Already-renamed files that match the current filename template still count when Organimizer works out the next number for that game, so a second run never collides with them.

## Game names (Steam)

Organimizer looks up the app id on Steam's public store listing:

`https://store.steampowered.com/api/appdetails?appids=<id>`

No Steam API key is used. Requests run in the background, one id at a time, with a short pause and a User-Agent that names Organimizer. Results are saved in `steam-games.json` next to `Organimizer.ini`. You can browse the whole file in **Game catalog…**, and you can still edit the JSON in any text editor. Older files that are a plain map of id to name are still read; when Organimizer writes the file, each entry is an object with `name`, `source`, and, when known, `steam_name`. A previous copy is kept as `steam-games.json.bak`.

- If an id is already in that file, Organimizer **never asks Steam again** — the cached name wins, even if you leave it blank. A name you marked as user-edited is never overwritten by a later Steam lookup.
- A successful lookup fills the game name, turns the row green and ticks it.
- If Steam has no listing, or the request fails, the row stays **amber and unticked**. Type a name in the Game column, use **Edit game names…**, or rename the entry in **Game catalog…**; that name is saved to `steam-games.json` and the row can be included.

**Edit game names…** lists the Steam app ids found in the current folder, with an editable name for each. Save writes the JSON, marks those names user-edited, and rebuilds the preview. For the whole cache — including when no folder is scanned — use **Game catalog…**.

Game names come from Steam's public store listing, as-is. Organimizer is not affiliated with, endorsed by, or sponsored by Valve Corporation. Steam and the Steam logo are trademarks of Valve Corporation in the U.S. and/or other countries.

## Game catalog

**Game catalog…** (on the Game Screenshots tab, and under **Tools**) is always available, even when no folder is picked or scanned. It lists every entry in `steam-games.json`: App ID, Name, and Source (Steam lookup, User-edited, or Cached — for names loaded from an older plain-string file).

- A search box filters the list; click a column heading to sort. The count shows how many games are in the file, or “Showing 3 of 12” when a filter is on.
- The list is view-only until you click **Rename** on a row. Save uses the same character rules as the rest of this tab (illegal characters become `_`; nothing is blocked). A renamed entry is marked **User-edited**, so a later Steam lookup will not overwrite it. If the previous name came from Steam, **Restore Steam name** puts that title back.
- **Delete** asks for confirmation and removes the cache entry only — screenshot files are never deleted. After a delete, scanning that game again can look the name up on Steam.
- **Open file location** shows `steam-games.json` in Explorer (or its folder, if the file is not there yet).
- If the file is missing or empty, the window says **No games cached yet**. Invalid JSON is reported instead of silently ignored.

![The Game catalog window in dark mode, listing cached Steam games with App ID, Name and Source columns, a search box, a game count, and Open file location. One row is marked User-edited and shows Rename, Restore Steam name and Delete.](images/game-screenshots-catalog.png)

## Filename and folder templates

Each field has a live example under it and a **Reset** button that restores the default. Both templates are saved in `Organimizer.ini`. A template warning never blocks **Apply**: the preview already shows the repaired name, and existing files are still never overwritten.

### How a template is built

A template is ordinary text mixed with **tokens** in curly braces, the same case-sensitive `{…}` style as [Organize](organize.md) folder names.

- **Literal text** is copied as-is (then sanitised — see below). Spaces, hyphens and punctuation you type are literals.
- **Tokens** are replaced with a value from that screenshot: the game name, the Steam app id, the date or time it was taken, or the per-game counter. Tokens are case-sensitive: `{YYYY}` is a year, `{yyyy}` is not a token and is kept as the letters `{yyyy}`.
- A `{` without a matching `}` is kept as text, and a warning is shown.
- An unknown token such as `{foo}` is also kept as text, with a warning.

**Filename template.** This becomes the file's *stem* only. The original extension is always appended (lower-cased) after the stem is finished. There is no `{ext}` token, and you do not need to type `.png`. So `{game} {n}` plus a `.png` file becomes `Dota 2 001.png`.

The default filename is `{game} {YYYY}{MM}{DD} {n}`, which is the same `GameName yyyymmdd nnn.ext` as 3.1.0:

`American Truck Simulator 20261121 001.png`

**Folder template.** This becomes the subfolders under the destination (Full sort only). Levels are separated by `{/}` or by a typed `\`. Those two are equivalent: `{game}{/}{YYYY}` and `{game}\{YYYY}` both make `American Truck Simulator\2026`. A typed `/` is **not** a separator — it is an illegal character and is replaced with `_` (with a warning to use `{/}` or `\`).

The default folder template is `{YYYY}_{MM} {game}` (Game folder and Date prefix on). That is a single folder that sorts by date in Explorer, for example `2026_11 American Truck Simulator`. An empty folder template means no extra folders; files go in the destination itself. **Rename only** hides the folder template and leaves each file where it is.

The **Game folder** and **Date prefix** checkboxes edit the folder template:

- Both on (the default): `{YYYY}_{MM} {game}` → `2026_11 American Truck Simulator`
- Game folder only: `{game}` → `American Truck Simulator`
- Date prefix only: `{YYYY}_{MM}` → `2026_11`
- Both off: no extra folders

You can still type a nested layout by hand, for example `{game}{/}{YYYY}{/}{MMMM} {YYYY}` → `American Truck Simulator\2026\November 2026`. Month folders use `Month YYYY`, the same wording as the Organize tab. The checkboxes follow the template when it is one of the four layouts above; otherwise the text you typed wins. **Reset** restores `{YYYY}_{MM} {game}` and turns Game folder and Date prefix on.

The destination is **Inside source folder** (default) or a folder you choose, the same choice as Movies & TV (one destination path, not two library roots).

### Token reference

| Token | Meaning | Example |
| --- | --- | --- |
| `{game}` | Game name (then sanitised like any other text) | `American Truck Simulator` |
| `{appid}` | Steam app id | `270880` |
| `{YYYY}` | Four-digit year | `2026` |
| `{YY}` | Two-digit year | `26` |
| `{MMMM}` | Full English month name | `November` |
| `{MMM}` | Short English month name | `Nov` |
| `{MM}` | Two-digit **month** | `11` |
| `{M}` | Month without padding | `9` |
| `{DD}` | Two-digit day | `21` |
| `{HH}` | Two-digit hour (24-hour) | `13` |
| `{mm}` | Two-digit **minutes** (`{MM}` is the month) | `33` |
| `{ss}` | Two-digit seconds (`{SS}` also works) | `19` |
| `{n}` | Per-game counter, padded to 3, then growing (`001` … `999`, `1000`) | `001` |
| `{n:4}` | Counter with a custom pad width (1–18). It still grows past that width | `0001`, `10000` |
| `{/}` or `\` | Subfolder separator (folder template only) | `Dota 2\2026` |

### Characters and names

Nothing here **blocks** a run. Illegal characters are replaced, reserved names are repaired, and a warning is shown under the template when the text you typed would need a repair. The live example and the preview table already show the repaired result.

**In a file name** (and in each folder *component* after `\` / `{/}` have been turned into levels), these characters are **replaced with `_`**:

`<` `>` `:` `"` `/` `\` `|` `?` `*` and control characters (tab, newline, and other Unicode control characters).

In a folder template a typed `\` is the separator described above, so it is not replaced. A typed `/` or `:` in a folder name is not a separator; both are replaced with `_`. The filename field has no separator: a typed `\` or `/` there becomes `_`.

**Trailing dots and spaces** (and leading spaces) are **removed** from each file stem and each folder name. Windows does not allow them. The file extension is added after the stem has been cleaned, so `Game {n}...` becomes `Game 001.png`, not `Game 001....png`.

**Reserved device names** — `CON`, `PRN`, `AUX`, `NUL`, `COM0`–`COM9`, `LPT0`–`LPT9`, and `CONIN$` / `CONOUT$` — get an underscore added so Windows will accept them. This is case-insensitive (`con`, `COM1`, `COM1.txt` as a folder name are all treated this way). A folder named `CON` becomes `CON_`. If a file *stem* (the name before the extension) is itself a reserved name, it becomes `CON_.png` and similar; a typical `{n}` or time suffix already avoids that.

**Length.** A single file name or folder name (one path component, including the file's extension) is **shortened** if it is longer than 255 UTF-16 units, which is the Windows limit per component. The extension is kept; the stem is trimmed. If the **full destination path** is longer than 259 UTF-16 units (classic `MAX_PATH` of 260 including the terminating NUL), the row's Notes show: “Full path is longer than 260 characters; some Windows programs cannot open it”. Organimizer still does not overwrite or delete, and it does not refuse Apply for a long path.

A game name from Steam (or one you type) is sanitised with the same file-name rules before it is substituted for `{game}`.

### Validation messages

Warnings appear in amber under the field. Wording you may see:

**Filename**

- `Empty — the default {game} {YYYY}{MM}{DD} {n} is used.`
- `{FOO} is not a token and is kept as text.`
- `“{” without a closing “}” is kept as text.`
- `No {n} or time token ({HH}, {mm}, {ss}) — {n} is appended so names stay unique.`
- `More than one {n} token — only one counter is supported.`
- `More than one {game} token — kept, but existing files may not parse.`
- `“:” not allowed in Windows file names — replaced with “_”.` (lists each illegal character, or “control character”)
- `Leading/trailing spaces and trailing dots are removed (Windows rule).`
- `A Windows device name (CON, NUL, COM1 …) gets a “_” appended.`
- `A file name longer than 255 characters is shortened.`
- `This template produces an empty name.`

**Folder**

- `{FOO} is not a token and is kept as text.` / `“{” without a closing “}” is kept as text.`
- `{n} in a folder name would put each file in a different folder.`
- `“:” not allowed in Windows folder names — replaced with “_”.` If the illegal character is `/`, the message adds `Use {/} or \ for a subfolder.`
- `Leading/trailing spaces and trailing dots are removed (Windows rule).`
- `A Windows device name (CON, NUL, COM1 …) gets a “_” appended.`
- `A folder name longer than 255 characters is shortened.`
- `More than 4 folder levels — is that intended?`

An empty folder template is valid and produces no warning (no extra folders).

### Uniqueness and numbering

The counter `{n}` (or `{n:4}`, and so on) counts **per game**, not per day, in chronological order: the Steam timestamp, then the number in the original Steam name. It is written with the requested padding (`001` for `{n}`, `0001` for `{n:4}`) and then grows past that width (`1000`, `10000`, …).

If the folder (or the destination) already has files whose names **match the current filename template**, Organimizer starts after the highest number already used for that game. A custom template is parsed the same way: `{game} {n:4}` will see `Dota 2 0003.png` and continue at `0004`. Files that do not match the template are left alone and do not contribute to the counter; they are still never overwritten.

If the filename template has no `{n}` and no time token (`{HH}`, `{mm}` or `{ss}`), Organimizer warns and appends ` {n}` so names stay unique. A time token is enough to skip that auto-append; if two shots would still land on the same name (for example the same second), the counter is appended to the later file only, and `{n}` is bumped until the destination is free. Organimizer never uses a ` (1)` suffix on this tab and never overwrites a file that is already there.

### Worked examples

Default filename and folder, American Truck Simulator, 21 November 2026 13:33:19, first shot:

- Filename `{game} {YYYY}{MM}{DD} {n}` → `American Truck Simulator 20261121 001.png`
- Folder `{YYYY}_{MM} {game}` (the default) → `2026_11 American Truck Simulator\American Truck Simulator 20261121 001.png`

Game folder only (Date prefix off):

- Folder `{game}` → `American Truck Simulator\American Truck Simulator 20261121 001.png`

A nested layout you type yourself:

- Folder `{game}{/}{YYYY}{/}{MMMM} {YYYY}` → `American Truck Simulator\2026\November 2026\American Truck Simulator 20261121 001.png`

Custom padding, with `Dota 2 0003.png` already in the folder:

- Filename `{game} {n:4}` → the next Dota 2 shot is `Dota 2 0004.png` (not `0001`)

App id, date and time in the name, no game folder:

- Filename `{appid}_{YYYY}-{MM}-{DD}_{HH}{mm}{ss}_{n}`
- Folder (empty, or all folder checkboxes off)
- A Dota 2 shot taken at 12:00:00 on 5 October 2026 → `570_2026-10-05_120000_001.png` in the destination folder

A game name with a colon, and a folder with a colon and a typed slash:

- `{game}` for `Quest: The Hero` → file/folder text `Quest_ The Hero`
- Folder `{game}/DLC:1` warns about `/` and `:`, and becomes `Quest_ The Hero_DLC_1`

A filename with no counter or time:

- `{game} {YYYY}` warns `No {n} or time token …` and is treated as `{game} {YYYY} {n}` → `Dota 2 2026 001.png`

A reserved folder name:

- Folder `CON` warns about the device name and becomes `CON_`

![The Game Screenshots tab with the filename and folder templates visible. Filename is the default {game} {YYYY}{MM}{DD} {n}, with a live example American Truck Simulator 20261121 001.png. Game folder and Date prefix are on, so the folder template is the default {YYYY}_{MM} {game} and the example reads 2026_11 American Truck Simulator. Reset buttons sit next to both fields.](images/game-screenshots-templates.png)

## Preview, Apply and Undo

Click **Scan**. Check the table. Green rows start ticked; amber rows start unticked until you give them a name or tick them yourself. Nothing changes on disk until you click **Apply** and confirm. An undo log is written first; **Undo last run** puts the files back. Existing files are never overwritten or deleted. **Keep original dates** (on by default, also in Tools › Options) restores each file’s Created, Modified and Accessed times after a rename or move, and again on Undo; see [File dates](options.md#file-dates).

If every screenshot is already at the name and place this tab would choose, Apply reads **Already organized, nothing to change**.

![The Game Screenshots tab after scanning a folder of dummy Steam screenshots. American Truck Simulator and Dota 2 rows are green, ticked, and show new names such as American Truck Simulator 20261121 001.png inside a game folder. One row with an unknown app id is amber and unticked, with an empty Game field to type a name. Apply is enabled for the ticked files.](images/game-screenshots-preview.png)

Next: [Options, safety and shortcuts](options.md)
