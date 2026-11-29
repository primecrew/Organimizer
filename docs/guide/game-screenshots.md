# Game Screenshots

[Back to the guide](README.md)

The **Game Screenshots** tab (3.1.0) renames Steam screenshots and, if you want, sorts them into folders named after the game (and optionally the year or month). It uses the same preview, Apply confirmation and undo log as [Movies & TV](movies-and-tv.md).

![The Game Screenshots tab before a scan. The header shows Organimizer 3.1.0. Three tabs sit under the header: Organize, Movies & TV, and Game Screenshots (selected). Step 1 is an empty Source row with Browse, Recent and Include subfolders. Step 2 is Full sort, destination Inside source folder, and folder options Game folder (on), Year and Month. The empty table area invites you to choose a folder and click Scan.](images/game-screenshots-tab.png)

## What it picks up

Steam saves screenshots with a name like this:

`270880_20261121133319_1.png`

That is the Steam **app id**, the date and time the shot was taken (`YYYYMMDDHHMMSS`), then a number, and the original extension. Only **image** files with that exact name pattern are listed. Other files in the folder — including screenshots you have already renamed — are left alone. Already-renamed files still count when Organimizer works out the next number for that game, so a second run never collides with them.

## Game names (Steam)

Organimizer looks up the app id on Steam's public store listing:

`https://store.steampowered.com/api/appdetails?appids=<id>`

No Steam API key is used. Requests run in the background, one id at a time, with a short pause and a User-Agent that names Organimizer. Results are saved in `steam-games.json` next to `Organimizer.ini`, as a plain map of id to name that you can edit in any text editor.

- If an id is already in that file, Organimizer **never asks Steam again** — the cached name wins, even if you leave it blank.
- A successful lookup fills the game name, turns the row green and ticks it.
- If Steam has no listing, or the request fails, the row stays **amber and unticked**. Type a name in the Game column (or use **Edit game names…**); that name is saved to `steam-games.json` and the row can be included.

**Edit game names…** lists the Steam app ids found in the current folder, with an editable name for each. Save writes the JSON and rebuilds the preview.

Game names come from Steam's public store listing, as-is. Organimizer is not affiliated with, endorsed by, or sponsored by Valve Corporation. Steam and the Steam logo are trademarks of Valve Corporation in the U.S. and/or other countries.

## New names and numbering

Each file is renamed to:

`GameName yyyymmdd nnn.ext`

The original extension is kept (lower-cased is fine). Characters that Windows does not allow in a file name (`\ / : * ? " < > |`) are replaced. The number `nnn` counts **per game**, not per day, in chronological order (the Steam timestamp, then the number in the original name). It is written with three digits (`001` … `999`) and then four or more (`1000`, `1001`, …).

If the folder (or the destination) already has files named this way, Organimizer starts after the highest number already used for that game. It will not reuse a number and will not overwrite a file that is already there.

## Folders

**Rename only** changes the file name and leaves the file where it is. No folders are created.

**Full sort** (the default) can add folders under the destination:

- **Game folder** (on by default) — a folder named after the game
- **Year** (optional) — `2026`
- **Month** (optional) — `November 2026`, the same wording as the Organize tab

The destination is **Inside source folder** (default) or a folder you choose, the same choice as Movies & TV (one destination path, not two library roots).

## Preview, Apply and Undo

Click **Scan**. Check the table. Green rows start ticked; amber rows start unticked until you give them a name or tick them yourself. Nothing changes on disk until you click **Apply** and confirm. An undo log is written first; **Undo last run** puts the files back. Existing files are never overwritten or deleted.

If every screenshot is already at the name and place this tab would choose, Apply reads **Already organized, nothing to change**.

![The Game Screenshots tab after scanning a folder of dummy Steam screenshots. American Truck Simulator and Dota 2 rows are green, ticked, and show new names such as American Truck Simulator 20261121 001.png inside a game folder. One row with an unknown app id is amber and unticked, with an empty Game field to type a name. Apply is enabled for the ticked files.](images/game-screenshots-preview.png)

Next: [Options, safety and shortcuts](options.md)
