Organimizer 3.2.0 (pre-release, branch v3-organimizer)
By PrimeCrew Software — Licensed under GPL v3

What's new in 3.2.0:
- New "Private Library" wizard tab: organize personal videos (game captures,
  phone clips, family events) into Plex / Jellyfin TV-style shows:
  <Show>\Season YYYY\<Show> - SYYYYEnn - YYYY-MM-DD Title.ext
- Smart date detection (filename -> MP4/MOV container creation time -> file
  modified time) and automatic title cleanup with configurable empty-title
  fallback (default: Episode).
- Interactive review grid with editable dates (auto re-sorts & renumbers),
  read-only locked episode prefix, editable titles, live final-path preview,
  collision/illegal-character warnings, and per-row Reset. Rows with warnings
  are skipped on Apply.
- Collapsed Advanced section: saved name aliases (whole-word, case-insensitive),
  optional poster.jpg copy (never overwrites unless Replace is ticked), and
  exact-duplicate flagging (flag only, never deletes).
- Standard Apply & Undo log (never overwrites, never deletes; video files only).
- Updated in-app Help (Help > Private Library...) with Plex & Jellyfin setup tips.

Note: The exe is not code-signed, so Windows SmartScreen may warn on first run
(More info > Run anyway). Verify the SHA-256 against SHA256SUMS.

SHA-256 (Organimizer.exe)
  f736665977ad1f78fff38d1450f9e6d58747668341150aace2005c736f5212c2
