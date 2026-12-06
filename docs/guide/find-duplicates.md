# Find duplicates

**Tools › Find duplicates…** opens a window that scans a folder you choose for **exact** duplicate photos and videos (the same bytes). It uses the same matching and keeper rules as **Check for duplicates** on the Organize and Quick rename tabs, but it is a standalone scan: it does not rename or sort anything unless you choose to move extras into a `_Duplicates` folder.

![The Find duplicates window after a scan. The folder path and Include subfolders (on) are at the top, with Browse, Scan, and a preview of a keeper plus one extra. The extra is set to Leave in place, marked Duplicate of the keeper. Apply, Undo last run and Close sit at the bottom.](images/find-duplicates.png)

Nothing is deleted or overwritten. **Leave in place** is report only. **Undo last run** puts a `_Duplicates` move back.

## Opening the window

1. Choose **Tools › Find duplicates…**.
2. Click **Browse…** and pick a folder, or type the path.
3. **Include subfolders** is **on by default**, so every folder below the one you chose is also scanned. Untick it to look only in that folder.
4. Click **Scan**. Only image and video files are compared (the same types Organize uses). Hidden and system files, and the app’s protected names, are skipped as usual.

The last folder and the Include subfolders setting are saved in Organimizer.ini (`[FindDuplicates]`).

## Progress and cancel

A hash is computed during the scan, with a progress bar. Click **Cancel** to stop. A cancelled scan does not change any files.

## How matches are chosen

Files are grouped by size, then a short prefix hash, then a full SHA-256 of the contents. The **keeper** (the file that stays) is the one with the earliest resolved date, then the shortest path, then alphabetical order. This is the same rule used on Organize and Quick rename. The Find duplicates window only compares files in the folder you scanned; it does not look at a separate destination tree.

Documents, audio and other non-media files in that folder are ignored.

## Preview

The table lists each group: the **Keeper**, then each extra marked **Duplicate of &lt;keeper&gt;**. For every extra, the Action column has:

- **Leave in place** (the default) — report only. The file stays where it is. Apply does not move it.
- **Move to `_Duplicates`** — move the file to a `_Duplicates` folder inside the folder you scanned, keeping any subfolders relative to that folder, with ` (n)` if the name is already taken.

The preview says how many duplicates were found and how much space they take. You can change the action on each extra before you apply.

## Apply and Undo

**Apply** is enabled when at least one extra is set to Move to `_Duplicates`. A confirmation lists how many files will be moved. Files set to Leave in place are not moved. An undo log is written first.

**Undo last run** uses the undo log in the scanned folder and restores every move from that run, including the original names and places. Empty `_Duplicates` folders that the run created are removed the usual way. Leave-in-place (report only) rows need no undo.

**Help** in the window opens this page.

## Related

- [Organize](organize.md#check-for-duplicates-optional) — the same check while sorting into date folders (Leave in place means the extra is not moved or renamed)
- [Quick rename](quick-rename.md#check-for-duplicates-optional) — the same check while renaming in place (Leave in place still applies the planned new name and only flags the extra)
- [Options](options.md) — Keep original dates, which also applies to a `_Duplicates` move
