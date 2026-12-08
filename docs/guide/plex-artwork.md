# Plex artwork export (advanced)

[Back to the guide](README.md)

**Tools › Plex artwork export… (advanced)** (3.1.14) copies the posters and backgrounds your **Plex Media Server** already has into your movie folders, as `poster.jpg` and `fanart.jpg` next to each movie file. Then the artwork travels with the files: Jellyfin, Kodi and Emby read these names, and Plex can use them too (local media assets).

This is an advanced tool. It needs your Plex server address and your **Plex token**, a kind of password that you copy from Plex once (see below). Nothing is changed in Plex itself; Organimizer only reads from it.

![The Plex artwork export window. The Plex server is http://127.0.0.1:32400, the token is masked, and one path mapping turns /mnt/pool/movie into D:\Movies. Library is Movies. The preview list shows for each movie a Poster and a Background row with the action Write, Skip - exists, Skip - no artwork in Plex or Skip - no path mapping, and the file it would be saved as, for example D:\Movies\Inception.2010.1080p.BluRay.x264-SPARKS\poster.jpg.](images/plex-artwork-export.png)

## What you need

- **Plex server address**, for example `http://truenas:32400` or `http://192.168.1.20:32400`. Port 32400 is Plex's usual port. If you leave out `http://`, it is added.
- **Plex token** (`X-Plex-Token`). To find it:
  1. Open Plex Web (app.plex.tv, or `http://your-server:32400/web`) and sign in.
  2. On any movie, click **…** (More) › **Get Info** › **View XML**.
  3. A new browser tab opens. Its address ends in `X-Plex-Token=…`. Copy the part after the `=` and paste it into the **Plex token** box. Pasting the whole address works too: Organimizer keeps only the token.
- The movie folders must be reachable from this PC, for example as a network share (`\\NAS\movie`) or a mapped drive (`M:\`).

## Your token stays on this PC

- The token is saved only in `Organimizer.ini` on this PC (section `[PlexArtwork]`), in plain text, like the TMDB key. Do not share that file while the token is in it.
- In the window it is masked (`•••`). **Show** displays it while you check it, and **Forget** removes it from the ini.
- It is sent only to the Plex server you entered, in a request header (never in a web address), and is never written to an undo log or a status line.
- If someone gets your token, sign out of all devices in your Plex account settings. That issues new tokens.

## Path mappings

Plex reports the paths **it** sees on the server, for example `/mnt/pool/movie/Heat (1995)/Heat (1995).mkv` on a TrueNAS box. Your PC sees the same folder under another name, for example `\\NAS\movie`. A **path mapping** connects the two:

| Folder as Plex sees it | The same folder on this PC |
|---|---|
| `/mnt/pool/movie` | `\\NAS\movie` |
| `/mnt/pool/movie2` | `\\NAS\movie2` |

- Click **+ Add mapping** for each library folder (up to 12).
- The longest matching Plex path wins, and only whole folder names match (`/mnt/pool/movie` does not catch `/mnt/pool/movie2`).
- To find the Plex path, hover over a movie in the preview: rows without a mapping show **Skip - no path mapping** and the Plex path.

## Steps

1. Enter the server address and token, then click **Connect**. Organimizer lists your libraries. Only **movie** libraries can be chosen (TV libraries are not supported yet).
2. Pick the **Library** and check the path mappings.
3. Click **Preview**. Nothing is saved yet. The list shows, for every movie, a **Poster** and a **Background** row:
   - **Write**: a new file will be saved.
   - **Skip - exists**: the folder already has this artwork (also `.png` or `.jpeg`); it is not touched.
   - **Replace (backup)**: only with **Replace existing artwork** ticked (see below).
   - **Skip - folder not found**, **Skip - no path mapping**, **Skip - no artwork in Plex**.
4. Untick any row you do not want, then click **Export N images** and confirm.
5. **Undo last export** deletes the files that export created and puts back any replaced files.

If you change the mappings, the library or the Replace option after a preview, click **Preview** again.

## File names

- A movie alone in its folder gets `poster.jpg` and `fanart.jpg`.
- When several movies share a folder, or the movie lies directly in the library folder, the files are named after the video: `Heat (1995).mkv` gets `Heat (1995).jpg` and `Heat (1995)-fanart.jpg`.
- If Plex sends a PNG, it is saved as `poster.png` / `fanart.png`.

## Never overwritten, and undo

- By default, artwork that is already there is skipped.
- **Replace existing artwork** (off by default) replaces `poster.jpg` / `fanart.jpg` with Plex's version. The old file is copied first to `artwork-backups\<date-time>\` in the settings folder (**Tools › Open Settings Folder**).
- Every export writes an undo log, `organimizer-artwork-undo-<date-time>.json`, in the settings folder. **Undo last export** deletes only files that export created, and only if they are unchanged since. A file you edited afterwards is left alone and listed. Backups are put back. Your movie files are never touched.

## When something goes wrong

- **“Plex did not accept the token (401)”**: the token is wrong or expired. Copy it again as described above.
- **“Could not reach the Plex server”**: check the address and port, and that this PC can open `http://your-server:32400/web` in a browser. Organimizer waits at most 5 seconds for the connection and 20 seconds for an answer.
- **Many rows say “Skip - folder not found”**: the mapping points to a folder this PC cannot open. Check the share name and that you are signed in to the NAS.

[Back to the guide](README.md)
