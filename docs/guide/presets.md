# Presets

[Back to the guide](README.md)

A **preset** is a named snapshot of your Organize setup: the rename rule chain, and/or the folder and date options. Presets are stored in `Organimizer.ini`. They do not include the folder you have open, and they never move a file by themselves — you still check the preview and click Apply.

The **Movies & TV** tab does not use these presets.

![The Presets menu open, with Load, Save current as preset, and Manage Presets.](images/presets-menu.png)

## Saving a preset

1. Set up the rules in step 2 and the date-folder options in step 3 the way you want them.
2. **Presets › Save current as preset…** (also offered from step 2).
3. Type a name and click **Save**.

![The Save current as preset dialog, with a name field, a note that it saves the rename rules and the options of steps 1 and 3, and Save / Cancel.](images/save-preset.png)

Names must be unique (case does not matter), not empty, at most 64 characters, and may not contain `[` `]` `;` `#` or line breaks. Saving over an existing name replaces that preset; what it **loads** (see below) is kept.

While you are editing a preset, the menu also shows **Save changes to “Name”**, which writes the current window back to that preset.

## Loading a preset

**Presets › Load** lists every saved preset. The tooltip says what loading it will change. Pick one and the main window updates; the preview follows. Nothing is written to disk until you click Apply.

**File › New Project** does *not* delete presets. It only clears the window.

## What “Loads” means (scope)

A new preset starts as **Rules + folder options** (everything). In **Presets › Manage Presets…** you can change **Loads** for each preset:

| Loads | What is applied when you load it |
| --- | --- |
| **Rules + folder options** | The rule chain *and* the date-folder / output options, including “Include subfolders” and the file types (the default; what early PhotoSorter presets always did) |
| **Rename rules only** | Only the rule chain. Date folders, the template and “if no date found” stay as they are in the window. |
| **Folder / date options only** | Only the output / folder options. The rule list in the window is left alone. |

Use **Rename rules only** when you want the same Clean up + Insert chain on a folder that should *not* be sorted into date folders this time, or the other way around. Use **Folder / date options only** for a preset that just turns date folders off, or switches the template to `YYYY-MM`, without touching your rules.

![The Manage Presets window: a list of presets on the left, and on the right the selected preset’s name, a Loads combo box set to Rules + folder options, a summary of the rules and options, and Edit, Duplicate, Rename and Delete.](images/manage-presets.png)

## Manage Presets

**Presets › Manage Presets…** (or **Manage…** in step 2) lists every preset with a read-only summary.

- **Loads** — the combo box described above. The change is saved at once.
- **Edit** — loads the preset into the main window. Change the rules or options there, then **Save changes** (in this window, in step 2, or in the Presets menu) writes them back. **Stop editing** leaves the preset as it was.
- **Duplicate** — copies it as `Name copy` (`Name copy 2`, …).
- **Rename** — same naming rules as when you save.
- **Delete…** — asks first. The previous INI file is kept as `Organimizer.ini.bak`. No photos or videos are touched.

Every change in this window is written to `Organimizer.ini` at once.

## Worked example: “Rome 2024”

1. Add **Clean up**, then **Insert** with prefix `Rome 2024 - `, then **Extension case** (lower).
2. Leave **Sort into date folders** on, template `Month YYYY`.
3. **Save current as preset…** as `Rome 2024`.
4. In **Manage Presets**, leave **Loads** on **Rules + folder options**.

Later, open another holiday folder, **Presets › Load › Rome 2024**, check the preview, and Apply. For a folder you only want to rename (no date folders), either turn **Sort into date folders** off after loading, or keep a second preset whose scope is **Rename rules only**.

## Worked example: a “rename only” companion

1. Set up your usual rule chain and save it as `Cleanup` with **Loads** = **Rename rules only**.
2. Save another preset `No date folders` with date folders turned off and **Loads** = **Folder / date options only**.

You can load `Cleanup` and then `No date folders` (or the other way around). Each preset changes only its part of the window.

Next: [Movies & TV](movies-and-tv.md)
