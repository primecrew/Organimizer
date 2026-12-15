# Movies & TV

[Back to the guide](README.md)

The **Movies & TV** tab organizes movies, TV episodes, extras and subtitles into the folder layout **Plex**, **Jellyfin**, **Emby** and **Kodi** expect (Plex-style names). Organimizer does not invent extra folder names or suffixes.

You check every proposal. Nothing is moved or renamed until you click **Apply** and confirm. **Undo last run** puts everything back. Old, now-empty folders are left in place (nothing is deleted unless you tick an optional **Remove empty** row, which is off by default).

![The Movies & TV tab in Rename only mode after a scan of a TV show folder. Episode titles is ticked. The list shows season episodes with green confidence marks, current names and proposed Plex-style names.](images/movies-tv-rename-only.png)

## The steps

1. Click the **Movies & TV** tab.
2. **Source:** choose the folder with your movies or episodes (downloads, rips, or a library that needs a tidy-up) and click **Scan**. Nothing is changed. The Source box starts empty each time; **Recent** lists the last 4 folders you used.
3. Pick the **mode** (see below) and, in Full sort, the **destination**. **Episode titles**, **Move subtitles next to videos** and **Rename own folders in place** are on by default.
4. Check the preview. Correct anything that is wrong. Tick or untick rows.
5. Optionally **Look up** a title on TMDB if you have a key (see [Looking up titles on TMDB](lookup.md)).
6. Click **Apply** and confirm.

**Help › Movies & TV naming…** (or the **Movies & TV naming (User Guide)** button on an empty tab) opens this page.

## Rename only or Full sort

If you change the mode after a scan, click **Rescan**.

### Rename only (the default)

Use this when the folders are already right and only the **file names** need fixing. Most libraries are like this.

- Nothing moves to another folder and no folder is created. Each file is renamed inside the folder it is in now. A folder that holds just one movie or show can itself be renamed to `Title (Year)` (see [Own folders renamed in place](#own-folders-renamed-in-place-3114)).
- The show name, year and `{tmdb-ID}` come from the show folder, and the season from the `Season NN` folder the file is in:

      Breaking Bad (2008)\Season 02\breaking.bad.s02e05.720p.mkv
      → Breaking Bad (2008)\Season 02\Breaking Bad (2008) - s02e05.mkv

- Movies take their title and year from their own movie folder:

      Heat (1995)\Heat.1995.1080p.BluRay.mkv
      → Heat (1995)\Heat (1995).mkv

  Edition tags and `- pt1` / `- pt2` parts are kept.
- You can scan a Season folder, a show or movie folder, or a whole library folder. Organimizer walks into the folders below. When you choose a Season folder itself, the show folder above it is still used for the show name.
- Extras already in an extras folder (`Featurettes`, `Trailers`, `Deleted Scenes`, …) are left as they are, including the file name. Extras next to the movie keep the inline suffix (`Teaser-trailer.mkv`). With **Move subtitles next to videos** on (the default), subtitles in a `Subs` / `Subtitles` folder or loose scene-named files are moved next to their video and named after it. Turn the option off and subtitles stay in their own folder, taking only the video’s new name (the pre-3.1.4 behaviour).

### Full sort

Use this for a mixed folder of downloads or rips that still needs the whole layout. Organimizer builds `Show (Year)\Season NN\` and `Movie (Year)\` (with the extras folders) and **moves** the files into them.

If you start in a folder that is already the show or movie root (`Show Title (Year)` or `Movie Title (Year)`), Full sort notices that and does **not** create another `Show (Year)` folder inside it. Season folders (or the movie file) go directly inside the folder you scanned. If the folder is clearly the right title but the name is a little off (no year, wrong case, dots), an **unticked folder-fix** row offers to rename it to the usual `Title (Year)` form.

![The Movies & TV tab in Full sort, Destination set to Inside source folder, after scanning a downloads folder. Proposed paths include movie folders and Show\Season 01 paths.](images/movies-tv-full-sort.png)

**Destination:**

- **Inside source folder** — build those folders inside the folder you scanned.
- **Library folders** — move movies into your Movies library folder and episodes into your TV shows folder. Plex, Jellyfin and Emby all work best when movies and TV shows are in **separate library folders**.

![Full sort with Destination set to Library folders. The Movies and TV shows library paths are visible, and proposed destinations point into those libraries.](images/movies-tv-full-sort-library-folders.png)

If a scan has nothing to move or rename, Apply is disabled and the button says **Already organized, nothing to change**.

Both modes use the same preview, Apply, Undo last run, and never-overwrite rules.

## What is in the folder: Auto, TV shows, Movies (3.1.17)

Under **Source**, the row **What is in the folder?** chooses how the files are treated:

- **Auto** (the default) detects movies and TV episodes from the file and folder names, as before. A folder can hold both.
- **TV shows** treats **every** file as a TV episode. Movie detection is off. The TMDB lookup is a TV show search by show name and year, with a season and a first episode (see [Files with no usable names](#files-with-no-usable-names-dvd-rips-3117)).
- **Movies** treats **every** file as a movie. TV detection is off, and the **Episode titles** checkbox is hidden. The TMDB lookup is a movie search by title and year.

Use **TV shows** or **Movies** when the names say nothing, for example a DVD rip with files like `VIDEO TS-1.mp4`, `VIDEO TS-2.mp4`, … `VIDEO TS-11.mp4`, which Auto can only guess at.

![Movies & TV in Auto after scanning a folder of DVD-rip files named VIDEO TS-1.mp4 to VIDEO TS-15.mp4. The What is in the folder? row shows Auto selected. Every file is a red Low movie, not moved - Not included.](images/movies-tv-auto.png)

![The same scan in TV shows mode. Every row is a TV episode with medium confidence. The lookup line shows Look up TV show for these files, and the counts read TV shows mode · Episodes 15.](images/movies-tv-tv-mode.png)

![The same scan in Movies mode. Every row is a Movie. The lookup line shows Look up movie for these files, the counts read Movies mode · Movies 15, and the Episode titles checkbox is hidden.](images/movies-tv-movies-mode.png)

What changes with the mode:

- **Counts:** Auto shows `Movies N · Episodes N`. TV shows mode shows `TV shows mode · Episodes N`, and Movies mode shows `Movies mode · Movies N`. Extras, subtitles and skipped files are counted in every mode.
- **Lookup:** in Auto, the **What you have** list with one **Look up** per movie or season stays. In TV shows or Movies mode it is replaced by one button, **Look up TV show for these files** or **Look up movie for these files**. If some files are ticked, only those are used; otherwise all files in the scan are used.
- **Searching:** in TV shows or Movies mode, the search windows search only TV shows or only movies, so there is no Movie / TV show choice.

Extras found by name stay extras. Skipped files (sample clips) stay skipped. Subtitles follow their video.

Changing the mode starts again from the scan result: manual corrections and TMDB matches made in the previous mode are dropped, like a rescan. Nothing on disk changes. The choice lasts until you close Organimizer; the next start begins with **Auto**.

## Files with no usable names (DVD rips) (3.1.17)

DVD rips often come as `VIDEO TS-1.mp4`, `VIDEO TS-2.mp4`, …, with no show or episode in the name. Choose **TV shows** or **Movies** as above, then:

**TV shows**

1. Click **Look up TV show for these files**.
2. Type the **show name** and, if you know it, the **year**, then click **Search TMDB**. Click **Choose** on the right show.
3. Pick the **Season** and **Start at episode** (1 by default).
4. The window lists your files in **name order**, so `VIDEO TS-2` comes before `VIDEO TS-11`, each next to the episode it becomes, for example `s01e02 - The End of the World`. Where the file’s length can be read (MP4, MKV), it is shown next to the file name.
5. If the number of files does not match the number of episodes left in the season, a warning says so. DVD rips often include a play-all title or extras. Untick those files, move a file **Up** or **Down**, or pick another episode in its drop-down.
6. Click **OK - use these names**. The names go into the preview, marked **TMDB**, and the files that get a new name are ticked. Check the preview, then **Apply**.

![The Assign files to TV episodes window. Doctor Who (2005), Season 1, start at episode 1 is chosen. The warning says 15 files but only 13 episodes from episode 1. The files are listed in name order, VIDEO TS-1 to VIDEO TS-9 before VIDEO TS-10, each with its episode; VIDEO TS-14 and VIDEO TS-15 show (no episode).](images/movies-tv-assign-episodes.png)

**Movies**

1. Click **Look up movie for these files**.
2. Type the **movie title** and, if you know it, the **year**, then click **Search TMDB**. Click **Choose** on the right movie.
3. The window shows each file with the movie name it gets. Untick a file to leave it alone.
4. Click **OK - use these names**, check the preview, then **Apply**.

If several files get the same movie name, the second and later ones get ` (1)`, ` (2)`, … so nothing is overwritten. Untick the ones you do not want, for example extras from the same disc.

![Movies mode after OK in the movie assignment. All 15 files are named Alien (1979).mp4, Alien (1979) (1).mp4 and so on, marked TMDB and ticked. Apply is ready.](images/movies-tv-movies-mode-preview.png)

Nothing is moved or renamed until you click **Apply**, and **Undo last run** works as usual. The lookup needs your TMDB key; see [Looking up titles on TMDB](lookup.md).

## Own folders renamed in place (3.1.14)

Downloads often arrive as one folder per movie, named like the release:

    Some.Movie.2010.1080p.BluRay.x264-GROUP\
        Some.Movie.2010.1080p.BluRay.x264-GROUP.mkv
        Some.Movie.2010.1080p.BluRay.x264-GROUP.eng.srt
        movie.nfo

That folder **already is** the movie's folder. With **Rename own folders in place** on (the default), Organimizer renames **that folder** instead of creating a new folder inside it:

    Some Movie (2010)\
        Some Movie (2010).mkv
        Some Movie (2010).en.srt
        movie.nfo

The same works for a show: `The.Expanse.S01.1080p.WEB\` becomes `The Expanse (2015)\`. In Full sort the `Season NN` folders are created inside it; in Rename only the files stay where they are.

![Movies & TV in Full sort after scanning D:\Movies. Under Folder renames, Heat.1995.REMASTERED.720p.WEB-DL becomes Heat (1995) and Inception.2010.1080p.BluRay.x264-SPARKS becomes Inception (2010), both ticked. The Matrix folder is amber: it also holds Setup_Player.exe, so its name is left as it is. The list below shows the movies renamed inside their own folders, and loose movies going into new Title (Year) folders.](images/movies-tv-own-folders.png)

How it decides:

- The folder must hold **one** movie (plus its extras) or **one** show. Folders that hold several movies, and loose files in the scanned folder, get a new `Title (Year)` folder each, as before.
- The folder may only contain video, subtitles, `.nfo` files, images (posters, fanart) and theme music. If it also holds anything else (for example `setup.exe`, a `.txt` or a `.zip`), the row is **amber** and lists those files. The folder name is left as it is, and the video is handled as before.
- The new name is the one Full sort would use: `Title (Year)`, plus ` {tmdb-ID}` when TMDB confirmed the title and the tag option is on.
- The rows appear under **Folder renames** above the file list, **ticked**. Untick a row to keep that folder's name. In Full sort the files still stay in that folder.
- The folder you scanned is never renamed automatically. When it is the movie's own folder, it is offered as an **unticked** row, as before.
- **Never overwrites:** when a folder with the new name already exists, the row is amber and the folder is not renamed. Its files are still renamed inside it.
- Folders are renamed after the files, deepest first. **Undo last run** puts the old names back.
- Full sort into separate **Library folders** is unchanged: the files move into your libraries.

Turn **Rename own folders in place** off (next to Episode titles) to always create a new `Title (Year)` folder, the behaviour before 3.1.14. The setting is saved as `rename_own_folders` in the `[Plex]` section of the ini.

## Folder names and folder-fix rows

Plex-style show folders are widely named `Show Title (yyyy)` (for example `Breaking Bad (2008)`), and movie folders `Movie Title (yyyy)` (for example `Heat (1995)`). A folder without the year still works and is not treated as a failure: the Why column mentions this format, and when the year is known (from the file name or a lookup) an **unticked folder fix** offers to add it.

**When a folder looks wrong**, Organimizer does not guess. The row is marked amber with a note, for example a `Season 1` folder that is not inside a show folder, a movie that is not in its own folder, or a file name that names a different show than its folder. Use the side panel or **Look up** to set the right name.

**Folder name fixes** appear as separate rows **above** the file list (under **Folder renames**), **unticked** by default. The exception is the own-folder rename above, which is ticked:

- `Season 2` → `Season 02`
- `Specials` → `Season 00`
- adding the year or `{tmdb-ID}` to a show or movie folder
- official extras folder names (`Featurette` → `Featurettes`)

Tick only the ones you want. They are renamed after the files, and Undo puts the old folder names back. A fix whose new name already exists is shown in amber and never applied.

If the folder you chose as the source is clearly the show or movie but named a little off, a folder-fix row for **that starting folder** is also offered, unticked. If you tick it, the undo log is written **beside** the folder (in its parent), files are moved first, and the folder is renamed last, so Undo still works. The Source box is then updated to the new name.

## Episode titles

The **Episode titles** checkbox (on by default, saved in `Organimizer.ini`) adds the episode name to new names:

    The Expanse (2015) - s01e03 - Remember the Cant

Once a show is confirmed on TMDB, titles are filled for every episode of that show from the season list (one request per season, remembered until you close the app). If a season cannot be read, those files keep their current names and Why notes the failure.

Turn **Episode titles** off to leave episode titles out of new names, even if they were already in the file name.

![The Episode titles checkbox ticked on the Movies & TV tab, with proposed names that include the episode title after the season and episode number.](images/movies-tv-episode-titles.png)

## Specials (3.1.16)

Specials belong in `Season 00`. Organimizer also recognises:

- **A file named with the show and an episode title but no SxxEyy**, for example `Doctor.Who.The.Time.Of.The.Doctor.2013...`, when other files in the same scan are episodes of that show (or you picked the show on TMDB). It becomes a special of that show instead of a movie. A film such as `Doctor Who The Movie (1996)` stays a movie.
- **Episode 00 of a season** (`S13E00`), which means a special.

Without a special number, the row is amber and says **needs a look**; no number is invented. If you pick the show on TMDB, Organimizer looks the title up in TMDB's season 0 and suggests that number, still as a suggestion to check. Numbered specials (`S00E148`) are also compared with TMDB season 0 by title, because TMDB counts minisodes and featurettes there; a difference is shown in the **Why** column and the proposed name is not changed.

A file that names the show without a year (`Doctor Who S09E01 ...`) joins the show folder with the year when the other files in the scan give exactly one year (`Doctor Who (2005)`). If they give several years, the row is amber and asks you to check.

## Confidence: green, amber and red

The colored mark is how sure Organimizer is:

- **Green** — high confidence. The row starts **ticked**.
- **Amber** — medium. Please check. The row starts **unticked**.
- **Red** — low. Please check. The row starts **unticked**.

Unticked rows are left alone until you tick them or type the title. **Only files that need a look** hides the sure (green) ones so you can work through the rest.

**Select all / Select none** (3.1.15), on the filter line above the file list, and the tick box in the table header do the same thing. **Select all** (or ticking the header box) ticks every file that would be renamed or moved; files that are already correct, skipped or not identified stay unticked. **Select none** unticks every file, including a file you ticked by hand that would not change (for example one that is already named correctly).

From 3.1.17 the header tick box follows the rows: it is ticked when every file that would change is ticked, empty when no file is ticked, and shows a dash otherwise, also when the only ticked files would not change. Clicking a ticked or dashed header box unticks every file; clicking an empty one ticks every file that would change. If **Select all** finds nothing to tick, a short note appears next to the buttons: *Nothing to tick: no file here has a new name yet. Look up or correct a file first.* These controls change only the file list; the rows under **Folder renames** keep their own ticks.

![A scan where some rows are amber or red and start unticked. The Why column explains the doubt, and Only files that need a look can hide the green rows.](images/movies-tv-doubtful-row.png)

![Select all clicked on a scan of DVD-rip files where no file has a new name yet. No row is ticked, and the note next to the buttons says: Nothing to tick: no file here has a new name yet. Look up or correct a file first.](images/movies-tv-select-all-note.png)

Click a file name to open the panel on the right. There you can change the type (Movie, TV episode, Extra, Skip), title, year, edition, season, episode, episode title, extra type, and whether an extra belongs to a movie or a show. **Use for all files of this title** copies title and year to a whole season. **Reset** goes back to the detected values. Untick a row to leave that file alone.

If the name is too messy to search, Organimizer can ask you to **type the title** (and an optional year) before a TMDB lookup. That still only updates the preview.

![The prompt asking you to type the movie or TV show name and an optional year, with Movie / TV show already chosen from what was detected.](images/movies-tv-type-the-title.png)

## Movies, extras, TV shows

**Movies** — one folder per movie, with the same title and year on the folder and the file:

    Movies\
      Avatar (2009)\
        Avatar (2009).mkv
        Avatar (2009).en.srt

Editions use `{edition-Name}` on the file, for example `Blade Runner (1982) {edition-Director's Cut}.mp4`. After a confirmed TMDB lookup, Organimizer can add `{tmdb-ID}` to the folder (`Alien (1979) {tmdb-348}`), so the media server uses exactly that title. Split parts keep a recognized suffix (`- pt1`, `- cd1`, …).

**Movie extras** go in the official extras folders next to the movie (or an inline suffix when the extra sits beside the video):

Trailers, Featurettes, Behind The Scenes, Deleted Scenes, Interviews, Scenes, Shorts, Other.

**Show-level extras** (a `Deleted Scenes`, `Featurettes`, `Trailers`, `Behind The Scenes`, `Interviews`, `Scenes`, `Shorts`, `Other` or `Extras` folder next to the `Season` folders) are left where they are. Files in those folders are not treated as episodes, even if the name looks like `S01E01`. Plex, Jellyfin and Emby pick extras up from the official folder name. `Specials` is not an extras folder: it is season 0 and is organized as `Season 00`.

**TV shows:**

    TV Shows\
      Show (2008)\
        Season 01\
          Show (2008) - s01e02 - Title.mkv
          Show (2008) - s01e02 - Title.en.srt

Specials are season 0 (`Season 00`). Multi-episode files (`s01e02e03`) and date-based shows (`2024-03-05`) are recognized. Sample clips are skipped.

## Subtitles (SDH and forced)

Plex, Jellyfin, Emby and Kodi do **not** treat a `Subs` or `Subtitles` folder as a standard place to look. They want a sidecar file next to the video, named after it:

    Star Trek Prodigy S02E01.en.srt
    Star Trek Prodigy S02E01.en.sdh.srt
    Title (Year).en.forced.srt

**Move subtitles next to videos** (on by default, also when Rename only is on) finds those files and proposes the move. Organimizer scans the folder you chose and its child folders (any depth), including `Subs` / `Subtitles` and RARBG-style packs such as `Subs/Star.Trek.Prodigy.S02E01/2_English.srt`, plus loose scene-named files sitting beside the videos. Extensions: `.srt`, `.ass`, `.ssa`, `.vtt`, and a `.sub` / `.idx` pair. **Include subfolders** off still finds a `Subs` tree next to the videos you scanned.

Each subtitle is matched to a video by `SxxExx` in the name, by an episode-named folder, or — when only one movie or episode fits — by the title. Language is read from the name (`eng` / `English` / `en` → `en`, and so on). `SDH`, `HI` / `CC`, and `forced` flags become `.sdh` or `.forced`. A `.sub` and its `.idx` stay together.

The preview lists a clear from → to row for each file; you can untick rows. Unmatched subtitles are listed and left where they are. When a video is being renamed, its subtitles follow the new name. Existing files are never overwritten: a second English track is named `.eng` or `.en.1`, not `en (1).srt` (a ` (1)` before `.srt` can make some servers show the language as Unknown).

![The Movies & TV tab in Rename only after a scan of a Star Trek Prodigy season folder. Move subtitles next to videos is ticked. Scene-named files from Subs are proposed as Star Trek Prodigy (2021) - s02e01.en.srt and .en.sdh.srt next to the video; an unmatched commentary file is listed and left; Remove empty Subs is offered, unticked.](images/movies-tv-subtitle-pickup.png)

Emptied `Subs` folders are left in place. If a folder would be empty after the move, an optional **Remove empty** row is offered, **unticked**. Apply removes it only if it is actually empty; Undo puts the empty folder back.

Turn **Move subtitles next to videos** off to keep Rename-only subtitles in their own folder (only the file name changes).

Language tags already on a sidecar next to the video (`.en` or `.eng`) are kept.

`forced` is for foreign-language lines only. `sdh` or `cc` is for subtitles for the deaf and hard of hearing.

If the file name has no such flag, Organimizer reads the subtitle text (first 2 MB of `.srt`, `.vtt` or `.ass`). Enough sound descriptions (`[laughter]`, `(sighs)`, ♪ — at least 10 cues and 3% of all cues) become `.en.sdh`. A much shorter same-language sibling (under 25% of the longest track’s cue count) becomes `.en.forced`. The Why column shows the reason, for example `SDH: 59 sound cues`.

If two files of the same language still cannot be told apart, the second uses the other official language code (`.en.srt` and `.eng.srt`) so the media server still sees English. That fallback row is amber, starts unticked, and Why explains it. A ` (1)` inserted before `.srt` would make some servers show the language as Unknown, so Organimizer avoids that.

## Apply and Undo

![The Apply confirmation for a Movies & TV run, summarising how many files will be renamed or moved, with a clear confirm action.](images/movies-tv-apply-confirm.png)

**Apply** asks you to confirm, writes an undo log into the scanned folder (or into its parent, if you ticked a rename of the starting folder itself), then applies the ticked rows. Existing files are never overwritten; a taken name gets ` (1)`. **Keep original dates** (on by default, also in Tools › Options) restores each file’s Created, Modified and Accessed times after the move; see [File dates](options.md#file-dates). Folders that are created or only renamed are not stamped.

**Undo last run** moves everything back, including folder-name fixes, and restores those file dates when the option is on. It asks you to confirm first, the same way Apply does.

**Moving to another drive or network share.** On the same drive, a move is instant: it only updates the drive's index. When the destination is on another drive or a network share (`\\NAS\...`), the data itself has to be written over. Organimizer then does what Explorer does: it copies each file, checks that the copy has the same size as the original, and only then removes the original. For big video files this takes longer than a move on the same drive. If the sizes differ, the copy is removed, the original stays where it is, and the error is reported. **Undo last run** still works and brings such files back the same safe way.

Next: [Looking up titles on TMDB](lookup.md)
