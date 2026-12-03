# Finding missing subtitles on OpenSubtitles

This is an **experimental** feature in the 3.1.5-test build (branch `feature/opensubtitles`). It is **off** until you turn it on and paste **your own** OpenSubtitles API key. Organimizer never ships a shared key.

It uses the official [OpenSubtitles REST API](https://www.opensubtitles.com/) (`https://api.opensubtitles.com/api/v1`) over HTTPS only.

## Getting an API key

1. Create a free account at [OpenSubtitles sign-up](https://www.opensubtitles.com/en/users/sign_up) if you do not have one.
2. Open the [consumers / API key page](https://www.opensubtitles.com/en/consumers) while signed in.
3. Register an application (a name such as “Organimizer on this PC” is enough) and copy the **API key**.

An optional username and password (the same account) can be saved as well. Search works with the API key alone; logging in is used when OpenSubtitles requires a download token and usually gives a higher daily download allowance.

## Where to paste the key

1. In Organimizer, open **Tools › Options**.
2. Scroll to the group **OpenSubtitles (Movies & TV tab, experimental, optional)**.
3. Tick **Find missing subtitles on OpenSubtitles (needs internet and your own API key)**.
4. Paste the key into the field labelled **Your OpenSubtitles API key**. (Use **Show** if you want to check you pasted it correctly.)
5. Optionally fill **Username** and **Password** for a download token / higher allowance.
6. Set **Preferred language(s)** if you want something other than `en` (comma-separated, for example `en,de`). Tick **Include SDH / HI** if you want hearing-impaired tracks included when a match is chosen.
7. Click **Save**.

The key, username and password are stored only in `Organimizer.ini` in the same folder as `Organimizer.exe` (the portable settings file), in plain text. They are never written into a project file, never committed, and never printed in the log. Do not share that ini file if it contains your key or password.

## How it works

On the **Movies & TV** tab, scan a folder as usual (including **Move subtitles next to videos** if you use it). Organimizer only searches for videos that still have **no sidecar subtitle** in your preferred language(s) after that pickup plan.

Click **Find missing subtitles**. For each missing video it computes the standard OpenSubtitles *moviehash* (file size plus 64-bit sums of the first and last 64 KB) and searches by that hash, with the title and, when known, a TMDB id and `SxxExx` as fallbacks. The preview lists:

- the video
- the chosen subtitle (release name and the file it would become)
- language (and SDH if it is a hearing-impaired track)
- whether it was a **hash match** (yes / no)
- the OpenSubtitles download count

Untick any row you do not want, then click **Download**. Each file is saved next to the video as `<video>.<lang>.srt`, or `<video>.<lang>.sdh.srt` when it is an SDH track. Existing files are never overwritten (the same collision rules as subtitle pickup: `.eng` or `.en.1`, not `en (1).srt`).

After a download, Organimizer shows the remaining daily download quota when the API reports it. **Undo last run** deletes **only** the subtitle files this download created; it will not delete a file you already had.

## Safety

- Network stays off until you enable the option, save your key, and click **Find missing subtitles**.
- Requests go only to HTTPS hosts on `opensubtitles.com` (including `api.opensubtitles.com`, `vip-api.opensubtitles.com`, and official download hosts).
- Downloads are capped at 2 MB and must look like a text subtitle (SRT, VTT or ASS). The text is saved as UTF-8. Nothing is executed.

OpenSubtitles is a third-party service with its own terms and daily limits. This product uses the OpenSubtitles.com API but is not endorsed or certified by OpenSubtitles.

Next: [Options](options.md)
