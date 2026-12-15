# Looking up titles on TMDB

[Back to the guide](README.md)

Online lookup on the Movies & TV tab is **optional** and **off by default**. Without it, everything is worked out offline from file and folder names. With it, Organimizer can confirm a title on [The Movie Database (TMDB)](https://www.themoviedb.org/) and fill in official names (and episode titles, if that option is on).

You still choose the match, and nothing is moved until you click **Apply**.

This product uses the TMDB API but is not endorsed or certified by TMDB.

## Getting a TMDB API key

The key is **free** for personal, non-commercial use and takes a few minutes. Use a desktop browser: TMDB says the API pages are not made for phones.

1. **Create a free account** at [themoviedb.org/signup](https://www.themoviedb.org/signup) and confirm your e-mail address.
2. **Log in** and open your account **Settings** (click your profile picture at the top right, then *Settings*).
3. In the menu on the left click **API** ([themoviedb.org/settings/api](https://www.themoviedb.org/settings/api)).
4. **Request an API key:** choose the **Developer** (personal use) option and **accept TMDB’s terms of use**.
5. **Fill in the form:** what you use it for (for example “Personal use: organizing my own movie files with PrimeCrew Organimizer”), an application name and URL (you can enter `https://www.themoviedb.org` if you have none), and your contact details. Submit it; the key is normally shown right away.
6. **Copy the key.** The API page shows two values. Copy the long **API Read Access Token** (it starts with `eyJ…`). The shorter **API Key** (32 letters and digits, “v3 auth”) works too.
7. In Organimizer open **Tools › Options**, find **TMDB lookup**, tick **Look up movie and TV titles on TMDB**, **paste the key** into **Your TMDB key**, optionally set the language (for example `en-US` or `de-DE`), and click **Save**. The line under the field says whether the key looks right.

![Tools › Options open on the TMDB lookup group: the lookup tick, the key field, language, the option to add {tmdb-ID} to the folder name, and a link to this page.](images/options-tmdb.png)

Good to know:

- The key is stored **only on your PC**, in `Organimizer.ini` (see [Portable or installed](options.md#portable-or-installed)), and it is sent only to TMDB (`api.themoviedb.org`) when you click **Look up**. Poster thumbnails come from `image.tmdb.org` without the key. Organimizer has no server of its own and sends nothing else. Do not share the INI file if you want to keep the key private.
- Lookups only suggest titles. You confirm the match, and nothing is moved until Apply.
- No internet, a wrong key (HTTP 401) or too many requests (HTTP 429) just show a message; the offline analysis keeps working. To stop using TMDB, untick the option or clear the key.

The same “How to get a TMDB API key” link in Options opens this section.

## Looking up a title

Needs your own key and the TMDB option switched on; otherwise the **Look up** buttons are greyed out and their tooltip says what to do.

1. **Scan** as usual. Above the list, **What you have** shows what Organimizer found, one line per movie or per TV season, for example `Looks like: Alien (1979) - 1 movie, 3 extras, 1 subtitle` or `Looks like: The Expanse - Season 2, 4 episodes`.
2. Click **Look up** on a line (or select a file and click **Look up the selected file**). The results show matches with poster, title, year, original title, a short description and the TMDB number.
3. If the file name is messy (confidence is not High) or TMDB finds nothing, a prompt asks you to type the name first (see [If it can’t find your show](#if-it-cant-find-your-show)).
4. Click **This one** on the right match. The **match window** shows your files on the left and what TMDB has on the right:
   - a TV season: every file is matched to the TMDB episode with the same season and episode number (with its title and runtime);
   - a movie: the main file is matched to the movie; extras keep their own name unless TMDB lists a video with a very similar name (those are only name suggestions).
   Change a match with the drop-down or the **Up** / **Down** buttons (two files never get the same episode: they swap), or untick a file to leave it as it is.
5. Click **OK — use these names**. The names go into the preview, marked **TMDB** in the Match column, with “Confirmed on TMDB” in the Why column. From 3.1.15, the files you confirmed are **ticked**, so they are applied without ticking them one by one (a file you unticked in the match window is left unticked, and so is a file whose name is already correct). Their high-confidence subtitles are ticked with them; amber SDH / forced subtitles stay unticked. A folder rename that the match brings in follows the normal rules: ticked, except the folder you scanned, which stays unticked.

If **Episode titles** is on, Organimizer also fills episode titles for the other episodes of that show (every season in the scan, and the same show folder) from the TMDB season list. Each season is fetched once and remembered until you close the app.

Nothing is moved yet. Check the list and click **Apply** as usual.

From 3.1.17, Movies & TV has **What is in the folder?** with **Auto**, **TV shows** and **Movies**. In **Auto**, Look up works as above. In **TV shows** or **Movies** mode, the **What you have** list is replaced by **Look up TV show for these files** (show name, year, then season and first episode, with the files matched to episodes in name order) or **Look up movie for these files** (title and year), and searches only look for TV shows or only for movies. See [Files with no usable names](movies-and-tv.md#files-with-no-usable-names-dvd-rips-3117).

## If it can’t find your show

Organimizer asks you to type the movie or TV show name when the filename confidence is not High, or when TMDB returns no matches. You can also click **Search for something else…** at any time in the results window.

The box is pre-filled with the best guess from the filename or folder, and Movie / TV show is pre-filled from what was detected. Type the real name, optionally a 4-digit year (1870 through next year; leave the year empty if you are not sure), and press Enter or click **Search**. Esc or **Cancel** closes the prompt and leaves the current preview unchanged.

![The type-the-title prompt, with a name field, an optional year, Movie or TV show, and Search / Cancel.](images/movies-tv-type-the-title.png)

A name you type is remembered for that folder until you close the app, so Look up again uses it without asking first (you can still search for something else).

## Options that affect names

- **Tools › Options › TMDB › Add {tmdb-ID} to the folder name** (on by default) names the folder like `Alien (1979) {tmdb-348}`, so Plex, Jellyfin or Emby can use exactly that title instead of guessing.
- Titles and episode names come in the language set in Options (for example `en-US`, `de-DE`).
- Each search is asked only once while the app is open. Organimizer waits a little between requests and tries once more if TMDB says “too many requests”. Posters are small thumbnails and are simply left out if they cannot be loaded.

Next: [Options, safety and shortcuts](options.md)
