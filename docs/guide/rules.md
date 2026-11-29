# Rename rules

[Back to the guide](README.md)

Rules live in step 2 of the **Organize** tab. They also belong to [presets](presets.md). The Movies & TV tab does not use this rule list; it has its own naming.

![The Add rule menu open, listing the eighteen rule types in order: Insert, Delete, Remove, Replace, Rearrange, Extension, Strip, Case, Serialize, Randomize, Padding, Clean up, Translit, Reformat date, Regular expressions, Insert date, Insert folder name, Extension case.](images/add-rule-menu.png)

## How the list works

- Click **Add rule** and pick a type. A new rule is added and its editor opens.
- Rules run **top to bottom**. The output of one rule is the input of the next.
- Most rules work on the **name without the extension**. `Holiday.JPG` is seen as `Holiday` until an Extension or Extension case rule says otherwise.
- Use the up / down arrows to change the order. That order is what you will save in a preset.
- Untick a rule to skip it without deleting it.
- Click the rule (or the pencil) to edit it. The summary line in the list is a short description of the current settings.

![A rule list with two rules: Clean up, then Insert “Rome 2024 ” as a prefix. The Add rule button, the preset box and Manage sit above the list.](images/rules-list.png)

A typical chain is: **Clean up** first (trim junk from the camera or a download), then **Replace** or **Insert**, then **Serialize** or **Insert date** if you want a sequence or a date at the front.

## The eighteen rule types

These are the types in the **Add rule** menu, in that order.

### 1. Insert

Adds text at a position: the start (prefix), the end (suffix), after or before a number of characters, in place of the whole name, or after / before a piece of text you type.

**Example:** `IMG_1234.jpg` with prefix `Vacation - ` becomes `Vacation - IMG_1234.jpg`.

### 2. Delete

Deletes a range: from a character position or from a delimiter, until a count of characters, until another delimiter, or until the end. You can run it right-to-left and optionally keep the delimiters.

**Example:** from position 1 until 4 characters, on `IMG_1234.jpg`, leaves `1234.jpg`.

### 3. Remove

Removes a piece of text (all / first / last, optionally case-sensitive), a set of characters, the first or last *N* characters, a character range, all whitespace, or all digits.

**Example:** remove `IMG_` from `IMG_1234.jpg` → `1234.jpg`.

### 4. Replace

Replaces text with other text (all / first / last, optionally case-sensitive). This is ordinary text, not a regular expression — use **Regular expressions** for that.

**Example:** replace `IMG` with `Photo` in `IMG_1234.jpg` → `Photo_1234.jpg`.

### 5. Rearrange

Splits the name and puts the pieces back in a new order. The default split is ` - `, and the default pattern is `$2 - $1` (swap the two sides). You can also split by character positions.

**Example:** `Smith - Wedding.jpg` with split ` - ` and pattern `$2 - $1` becomes `Wedding - Smith.jpg`.

### 6. Extension

Sets or detects the file extension (for example when a file is named `.jpeg` but should be `.jpg`, or when you want to fix a wrong extension from the file’s contents).

### 7. Strip

Strips classes of characters: digits, symbols, brackets, and optionally a list you type. You can invert the list (keep only those characters) and choose case-sensitivity. The English-articles option can drop a leading “The ”, “A ” or “An ”.

**Example:** strip digits on `Holiday 2024.jpg` → `Holiday .jpg`, which you would usually follow with **Clean up**.

### 8. Case

Changes letter case: lower, UPPER, Title Case, Sentence case, and similar options in the editor.

**Example:** Title Case on `sun set in rome.jpg` → `Sun Set In Rome.jpg`.

### 9. Serialize

Adds a running number. You choose the start, step, zero-padding, position (prefix or suffix), separator, and whether numbering restarts in each folder.

**Example:** suffix with start 1, padding 3 and separator `_` turns `Vacation.jpg`, `Beach.jpg` into `Vacation_001.jpg`, `Beach_002.jpg`.

### 10. Randomize

Adds a random string (digits and/or letters, a length you choose), as a prefix or suffix. **Unique** keeps the values different in this run.

### 11. Padding

Pads numbers in the name with leading zeros (or removes extra zeros). You can also pad the whole name with a character to a given length.

**Example:** zero-pad to 3 on `Holiday 7.jpg` → `Holiday 007.jpg`.

### 12. Clean up

Tidies the name: collapses repeated spaces or underscores, trims junk around punctuation, and removes leftover separators. A good first rule on camera or download names.

**Example:** `Rome__2024  -  fountain.jpg` → `Rome_2024 - fountain.jpg`.

### 13. Translit

Replaces accented and non-Latin letters with ASCII look-alikes (`é` → `e`, `ü` → `ue`, and so on), so names stay readable on older systems.

### 14. Reformat date

Finds a date already in the file name and rewrites it. The default finds `31.12.2024` or `31-12-2024` and writes `2024-12-31`. You can type other `strftime` patterns, separated by `|`.

**Example:** `Holiday 15.03.2024.jpg` → `Holiday 2024-03-15.jpg`.

### 15. Regular expressions

A Replace rule with regular expressions switched on. The **find** box is a regex; **with** can use capture groups (`$1`, `$2`, …).

**Example:** find `IMG_(\d+)` and replace with `Photo_$1` turns `IMG_1234.jpg` into `Photo_1234.jpg`.

### 16. Insert date

Inserts a date taken from the same sources as Organize’s date folders (or a source you pick), formatted as you like (default `%Y-%m-%d`), as a prefix or suffix.

**Example:** prefix with a space separator on a photo taken 15 March 2024: `2024-03-15 Sunset.jpg`.

The Auto priority order is set in **Tools › Options › Date detection**.

### 17. Insert folder name

Inserts the parent folder’s name as a prefix or suffix, with a separator you choose (default ` - `).

**Example:** a file `DSC_1001.jpg` in `Rome 2024` becomes `Rome 2024 - DSC_1001.jpg`.

### 18. Extension case

Changes only the extension to lower or UPPER case: `Holiday.JPG` → `Holiday.jpg`.

## Worked example: a holiday folder

You have `IMG_1234.jpg`, `IMG_1235.jpg`, and `DSC_0099.JPG` in `D:\Photos\Rome 2024`.

1. **Clean up** — trims odd spacing if any of the names need it.
2. **Remove** the text `IMG_` and, in a second Remove (or a Replace), `DSC_`.
3. **Insert folder name** as a prefix with ` - `.
4. **Serialize** as a suffix, padding 3, separator `_`.
5. **Extension case** to lower case.

The preview should show names such as `Rome 2024 - 1234_001.jpg`. Check it, then save the chain as a preset (see [Presets](presets.md)) named “Rome style” before you click Apply.

## Worked example: swap two parts

`Smith - Wedding-001.jpg` and `Smith - Wedding-002.jpg`:

1. **Rearrange** with split ` - ` and pattern `$2 - $1` → `Wedding-001 - Smith.jpg`.
2. **Clean up** if you want a space around the remaining hyphen, or **Replace** `-` in the first part if you prefer `Wedding 001 - Smith.jpg`.

Change the rule order and watch the preview. The preview is the right way to learn a chain; you can always clear the rules (saved presets stay) and start again.

Next: [Presets](presets.md)
