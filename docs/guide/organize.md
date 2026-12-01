# Organize

[Back to the guide](README.md)

The **Organize** tab renames files with your rule chain and can move them into date folders next to where they already are. It is the same pipeline PhotoSorter used. For a mixed folder you only want to rename in place — without rules or date folders — use the [Quick rename](quick-rename.md) tab instead; this tab is unchanged.

![The Organize tab with a folder chosen, no rename rules yet, Sort into date folders on with the Month YYYY template, and a preview of files ready to move into March 2024 and November 2024 folders.](images/organize-preview.png)

## 1. Choose a folder

- **Browse…**, **File › Open Folder…** (Ctrl+O), drag a folder onto the window, or pick one from **Favorites**.
- **Recent** next to Browse lists folders you used lately.
- **Include subfolders** is off by default. Turn it on to walk into folders below the one you chose.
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

## 5. Check the preview

The table shows the current name, the new name or folder, and why. It updates as you change rules or options.

- A name that would collide gets ` (1)` in the preview, so you see the real result before you apply.
- Rows you do not want can be unticked (if the table offers a tick) — otherwise change the rules until the preview looks right.

## 6. Apply and Undo

**Apply** asks you to confirm, writes an undo log into the chosen folder, then renames and moves the files. Existing files are never overwritten or deleted. **Keep original dates** (on by default, also in Tools › Options) restores each file’s Created, Modified and Accessed times after the move; see [File dates](options.md#file-dates).

**Undo last run** reads that log and puts every file back, including those original dates when the option is on. It is enabled when the chosen folder has an undo log (including logs written by PhotoSorter). **File › Undo Last Run…** and **Tools › Open Undo Log Folder** go to the same place.

**File › New Project** (Ctrl+N) clears the folder, the preview and the results, and resets the rename rules and the output options to defaults. Saved presets, file types, theme and the window layout stay. It never moves, renames or deletes a file. It asks first if the preview has unapplied changes, the last Apply was not undone, or the rules are not saved as a preset.

Next: [Rename rules](rules.md)
