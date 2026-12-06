# Organize

[Back to the guide](README.md)

The **Organize** tab renames files with your rule chain and can move them into date folders next to where they already are. It is the same pipeline PhotoSorter used. For a mixed folder you only want to rename in place — without rules or date folders — use the [Quick rename](quick-rename.md) tab instead; this tab is unchanged.

![The Organize tab with D:/Photos/March-trip chosen, no rename rules yet, Sort into date folders on with the Month YYYY template, and a preview of files ready to move into March 2024 and November 2024. holiday.jpeg is planned as holiday.jpg with the note that the extension changes from .jpeg to .jpg.](images/organize-preview.png)

## 1. Choose a folder

- **Browse…**, **File › Open Folder…** (Ctrl+O), drag a folder onto the window, or pick one from **Favorites**.
- **Recent** next to Browse lists folders you used lately.
- **Include subfolders** is off by default. Turn it on to walk into folders below the one you chose.
- **Check for duplicates** sits immediately to the right of Include subfolders (off by default, saved in Organimizer.ini). See [Check for duplicates](#check-for-duplicates-optional) below.
- System folders and anything on **Tools › Folder Blacklist…** cannot be chosen. If you see “Folder not allowed”, that is why.

**Favorites:** click the star next to the path (or use the Favorites menu) to pin a folder. Click again to remove it. **Tools › Manage Favorites…** edits the list.

## 2. File types

Next to **File types** pick *Images & videos* (the default), *Images*, *Videos*, *Audio*, *Documents*, *Archives*, *All files*, or *Custom list*.

Only the types you choose are scanned. Protected files (`.exe`, `.dll`, `.ini`, `.sys` and similar) are never touched, even under *All files*. You can edit the lists in **Tools › Options**.

## 3. Rename rules (optional)

In step 2, click **Add rule**. Rules run **top to bottom** on the file name without its extension (unless a rule is about the extension itself).

Use the arrows to change the order, the tick to turn a rule off without deleting it, and the pencil to edit it. **Clear all** removes the chain from the window (saved presets are not changed).

The full list of types, the order that matters, and worked examples are in [Rename rules](rules.md). To reuse a chain, save a [preset](presets.md).

## 4. Date folders (optional)

Leave **Sort into date folders** on to move each file into a folder such as `March 2024`, created **inside that file’s own folder**. Turn it off to only rename in place.

- **Folder template** chooses the layout: `Month YYYY` (default), `YYYY-MM`, `YYYY\MM Month`, and the other options in the list.
- **Date source** is usually **Auto**. Auto tries sources in the order set in **Tools › Options › Date detection** (file name, EXIF / media metadata, then the file’s timestamp). The first match wins.
- **If no date is found**, you choose whether to leave the file where it is, put it in an “Unknown date” folder, or skip it.

Files already in a correctly named date folder are left there when the name would not change.

## Check for duplicates (optional)

**Check for duplicates** is on the Organize tab, in step 1, immediately to the right of **Include subfolders** (off by default, saved in Organimizer.ini). When you tick it, the preview also looks for **exact** duplicate photos and videos (the same bytes), among the files being sorted and already in the date folders they would land in. That way, running the same memory card again does not create a ` (1)` copy of a file you already filed.

Organimizer groups files by size, then a short prefix hash, then a full SHA-256 of the contents. This runs on the preview worker, with progress, and you can stop it. Protected files are ignored, the same way as the rest of Organize; only image and video types are compared.

For each group, the **keeper** is the file with the earliest date (the same date Organimizer already resolved). If two dates match, the shorter path wins, then alphabetical order. If an identical file already exists in the destination folder, that existing file is the keeper.

Extras are marked **Duplicate of &lt;keeper&gt;**. The Action column has a dropdown: **Leave in place** (the default — the file is not moved or renamed) or **Move to _Duplicates**. **Move to _Duplicates** puts the file in a `_Duplicates` folder inside that file’s destination root (next to the Month YYYY folder), keeping any subfolders relative to that root, with ` (n)` if the name is taken. You can untick a row so Apply skips it. Nothing is deleted. The preview shows how many duplicates were found and how much space they take. Undo puts a _Duplicates move back.

The same matching is also available on [Quick rename](quick-rename.md#check-for-duplicates-optional) (Leave in place still renames the extra) and under [Tools › Find duplicates…](find-duplicates.md) (Leave in place is report only).

![The Organize tab with Check for duplicates immediately to the right of Include subfolders, turned on. The Source header reads “duplicates check on”. The preview chips show Files 2, Moved 1, Duplicates 1. A summary says one duplicate was found. card-copy.jpg is marked Leave in place with the note Duplicate of card.jpg; the keeper, card.jpg, is set to move into July 2019.](images/organize-duplicates.png)

## 5. Check the preview

The table shows the current name, the new name or folder, and why. It updates as you change rules or options.

- A name that would collide gets ` (1)` in the preview, so you see the real result before you apply.
- Duplicate rows (when **Check for duplicates** is on) can be unticked, or switched from Leave in place to Move to _Duplicates, before you apply.

## 6. Apply and Undo

**Apply** asks you to confirm, writes an undo log into the chosen folder, then renames and moves the files. Existing files are never overwritten or deleted. **Keep original dates** (on by default, also in Tools › Options) restores each file’s Created, Modified and Accessed times after the move; see [File dates](options.md#file-dates).

**Undo last run** reads that log and puts every file back, including those original dates when the option is on. It is enabled when the chosen folder has an undo log (including logs written by PhotoSorter). **File › Undo Last Run…** and **Tools › Open Undo Log Folder** go to the same place.

**File › New Project** (Ctrl+N) clears the folder, the preview and the results, and resets the rename rules and the output options to defaults. Saved presets, file types, theme and the window layout stay. It never moves, renames or deletes a file. It asks first if the preview has unapplied changes, the last Apply was not undone, or the rules are not saved as a preset.

Next: [Rename rules](rules.md)
