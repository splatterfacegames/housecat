---
name: testing-housecat-desktop
description: How to launch, drive and validate the HouseCat Tauri desktop app end-to-end on a headless Linux box (LocJAM game-localization walkthrough), including window-sizing workarounds for tall modals and validating exported Lua string tables in the real LÖVE game.
---

# Testing the HouseCat desktop app (Tauri 2) end-to-end

## Launching the real app (not browser mode)

- `npm run dev` only serves the React UI with dev-only mock fallbacks — it does **not** exercise the Rust
  backend. Always test through the native binary.
- `src-tauri/tauri.conf.json` may have an empty `beforeDevCommand`. If so, Tauri will **not** start Vite:
  run `npm run dev` first in one shell, then `npm run tauri:dev` in another.
- App data lives in `~/.local/share/housecat/housecat.db`. For an honest "clean first launch" test, delete
  the main DB **and** its sidecars: `housecat.db`, `housecat.db-shm`, `housecat.db-wal`. A healthy fresh
  launch logs `Running migrations ...` then `Database initialized`.

## Driving the GUI on a headless/VNC display

- Maximize with `wmctrl -r :ACTIVE: -b add,maximized_vert,maximized_horz` (never `xdotool key super+Up`).
- Serving a **stale `dist/`** makes the UI render with giant black icons and oversized controls (Tailwind
  utilities missing). If the app looks like that, kill it and restart `npm run tauri:dev` so the current
  Vite frontend is loaded — do not report it as a CSS bug before checking.
- **Tall modals** (e.g. `ExportFileModal`, which lists every export format) may be taller than a
  1600x1200 screen, putting the save-location row and the Export button off-screen with no scrollbar.
  (Fixed as of 9f82ed8 — the modal is now `maxHeight: calc(100vh - 48px)` with an internal scroll — but if
  a footer button is unreachable again, the workaround is to add a taller X mode and re-maximize:)
  ```bash
  xrandr --newmode "1600x1600_60" 220 1600 1712 1880 2160 1600 1603 1613 1700 -hsync +vsync
  xrandr --addmode VNC-0 "1600x1600_60"; xrandr --output VNC-0 --mode "1600x1600_60"
  wmctrl -r HouseCat -b remove,maximized_vert,maximized_horz
  wmctrl -r HouseCat -b add,maximized_vert,maximized_horz
  ```
  Attempts to make the *window* larger than the screen with `xdotool windowsize` get reverted by the WM.
- **Important caveat:** after changing the screen resolution mid-session, the computer-use tool's click
  coordinate scaling can go stale (screenshots rescale correctly, clicks do not). Convert screenshot
  coordinates to real pixels yourself and click with
  `xdotool mousemove <x*screenW/1024> <y*screenH/768> click 1`.
- Native GTK file dialogs: click the Name field, `ctrl+a`, then `xdotool type '/abs/path/file.ext'`, then
  click Save. Orphaned GTK dialogs sometimes stay alive but hidden — check `wmctrl -l` and close them with
  `wmctrl -i -c <id>` before retrying, otherwise the next export silently does nothing.
- Typing the path then pressing **Return** in the GTK Name field is more reliable than clicking Save.
  The export write can take ~10-30 s after the dialog closes: poll `ls -la <dir>` a few times before
  concluding the export silently no-opped.
- **Folder chooser (New Project → Browse)**: `Ctrl+L` + typing the path + Enter only navigates INTO the
  folder; the Open button can stay unresponsive. Reliable path: click a sidebar shortcut (Home), click the
  target folder row once to select it, then click Open — or Enter/Alt+O.
- `housecat --version` / `--help` launches the full GUI — there is no CLI flag handling; check
  `wmctrl -l` after any CLI-looking invocation and kill the window if it was unintended.

## Useful in-app shortcuts

- Shortcuts are handled by a global `keydown` listener, but most (including `Ctrl+Alt+T` and `Ctrl+J`) are
  **ignored while focus is inside a text input/textarea** (e.g. the Target editor, which auto-focuses when
  you click a grid row). If a shortcut appears dead, click a non-input area (grid header/toolbar label)
  first, then press it — do not report it as broken immediately.
- `Ctrl+Enter` on the target editor confirms the segment AND advances to the **next untranslated**
  segment — on a mostly-translated import (e.g. a fully-translated `.po` file) the grid can jump far ahead
  (confirming seg 1 landed on seg 14). The grid scroll position is NOT proof the edit landed; always
  verify with `sqlite3`: `select idx,target,status from segments where target like '%MARKER%'`.
- `Ctrl+J` jump to segment, `Ctrl+Alt+T` **Pre-translate project** (applies the attached TM to every
  segment — the fastest way to produce a fully translated export), `Ctrl+Alt+S` statistics,
  `Ctrl+Shift+V` batch QA.
- TM matches only appear if the TM is attached in **Project settings → translation memories**.
- Several panes cache data: after pre-translation / TM import the grid and counters may stay stale until
  you switch views (e.g. Editor → Translation Memory → Editor). Do that before concluding data is missing.
  As of ae36684 pre-translation and XLSX import refresh in place; as of 487d419 `editorStore` also fires a
  400 ms debounced `refreshStats()` after `saveSegment`/`confirmSegment`, so the sidebar footer and the
  `n/637` status bar should move within ~1 s of a manual Confirm with no view switch. If a counter looks
  stuck, wait ~2 s and re-screenshot before reporting, and cross-check SQLite
  (`select count(*) from segments where target != ''`).

## LocJAM fixtures and expected baselines

- `/home/ubuntu/locjam/text_english.lua`: 637 numeric-key entries, `#t` = 647 (holes),
  `t[1] = "I can't do that."`, `t[214] = "...I see."`, `t[65] = "?"`.
- `/home/ubuntu/locjam/wip_sheet.xlsx`: 476 rows with both English and Japanese filled.
- Validate an export with:
  `lua5.1 -e 'local t=loadfile("/path/x.lua")() ... '` (count numeric keys — expect 637) and
  `diff <(sed 's/= ".*//' source.lua) <(sed 's/= ".*//' export.lua)` — should be empty, proving comments,
  `local t = {}` and `return t` survived.

## Running the game with the export (ultimate check)

- Extract `game.zip` (e.g. to `/home/ubuntu/gamex`) and copy the export over `text_translated.lua`.
- The kit ships a **web (love.js) build** of `text_credits.lua` which crashes native LÖVE with
  `module 'love.js' not found`. Replace it for testing only: `printf 'return {}\n' > text_credits.lua`.
- Launch: `cd /home/ubuntu/gamex && DISPLAY=:0 XDG_RUNTIME_DIR=/tmp/xdg love .`
- The title-screen buttons respond to **mouse clicks**, not Enter/Z; click スタート to reach dialogue and
  confirm translated strings render in-game.

## Import behaviour worth checking

- Since 3d4f768 an import of a file outside the project directory is **copied** into the project folder and
  `project_files.relative_path` stores just the filename. Verify with
  `sqlite3`/python on `project_files` plus `md5sum` of the copy vs the original.
- Known flake (seen at 3d4f768, fixed in ae36684): the **first import into a freshly created project fired
  twice**, producing two `project_files` rows and 2x the segments (1274 for LocJAM), with the editor stuck
  on "No segments found" until reopen. The cause was the `NewFilesNotification` poller re-importing the
  copy that the import itself placed in the project folder. Always confirm row/segment counts in SQLite
  after an import instead of trusting the UI, and **wait ~60 s** (one poller cycle) before asserting that
  no duplicate appeared.
- Re-importing the same filename should *replace* the existing `project_files` row + segments (a new row id
  with the same `relative_path`, segment count unchanged), not add a second one.
- Typing CJK text with `xdotool type` may silently fail to reach the webview even when ASCII typing works
  (no `xclip`/`xsel` on the box). For Japanese targets prefer applying a TM match / running pre-translate,
  and use an ASCII suffix (e.g. appending ` [MANUAL]`) to prove a hand edit persisted.
- Clicking a grid row's target then typing goes to the Target editor; the toolbar Search box needs an
  explicit click and can steal/lose focus — verify where text landed before asserting a search bug.

## Version Control / checkpoint testing (danger)

- Legacy projects can hold an **absolute** `project_files.relative_path`. Pre-3d4f768 this rewrote the
  **original source asset in place** and then failed to stage; since 3d4f768 `resolve_project_file()`
  rejects it with "… lives outside the project directory". You can simulate a legacy project with
  `UPDATE project_files SET relative_path='/abs/path/file.lua'` + app restart.
- Before testing VC commit, still back up any source fixture:
  `cp /home/ubuntu/locjam/text_english.lua /home/ubuntu/fixture_backup/`, and compare md5 **and** mtime
  afterwards.
- After a successful commit the Changes panel may show a red "No staged changes to commit" (seen at
  3d4f768; fixed in ae36684 — errors are cleared on commit). Check `git -C <project> log --oneline` before
  believing any banner. Also verify the stored commit message is the **full** multi-word string (it was
  truncated to the first word at 3d4f768).
- **Commit modal could wedge on "Committing..."** (seen in the 0.1.0 release bundle; fixed by
  `devin/issue-5-release-bundle`, which resets the dialog before `notifyGitChanged()`): the commit landed
  in git but `handleCommit`'s ownership check returned early — `notifyGitChanged()` fired the onGitChanged
  subscriber, whose `loadChanges()` bumped `requestTokenRef`, so the commit's own requestToken looked stale
  and `isCommitting` never reset. On builds predating the fix, Escape/backdrop/Cancel are all dead and only
  kill+relaunch recovers (data survives). Alternative commit path: **File → Create checkpoint...**
  (`CheckpointDialog`) — stages all and commits, shows the short hash, closes cleanly. Verify `git log`
  either way.
- The file row's Export icon only appears on hover at the row's **right edge** (≈x 150 in a 160px-wide
  sidebar) — clicking the filename/row body just selects the file.
- Typing into the Target editor then immediately clicking Confirm can race: trailing characters
  (e.g. `]`) may land in the NEXT segment's editor after auto-advance. Wait ~1-2 s after typing (the
  debounced save flushes — watch the "unsaved" label clear) before Confirming, and verify with SQLite
  (`select idx,target,status from segments`) rather than trusting the grid.
- Since 487d419 the commit button is enabled whenever changes exist and reads **`Commit All`** at 0 selected
  (it stages every listed change). At 487d419 the confirm modal wrongly read "0 segments will be committed"
  in that state; since 3a8692c it reports the real count (`491 segments will be committed`), so zoom the
  modal subtitle rather than trusting the button alone.
- **Monolingual change detection is escaping-sensitive** — this is the highest-value thing to re-check on
  any change to `git.rs`/parsers. `git.rs` compares `effective_text(target, source)` on both sides, and
  Lua/JSON/YAML writers *escape* the target when writing (a target holding the literal two-character `\n`
  is written as `\n` and parsed back as a real newline). At 487d419 raw comparison left those segments
  dirty forever (commit went 491 → **35** changes, unclearable); since 3a8692c `effective_text` decodes
  via `LuaTableParser::unescape` on both sides and the list clears to 0.
  Test recipe that actually distinguishes fixed from broken:
  1. before committing, count the escaped targets:
     `select count(*) from segments where target like '%\n%'` (LocJAM = **35**);
  2. commit and assert the panel shows "No uncommitted changes" — **not** a count equal to that number;
  3. then edit one of those `\n` segments (append an ASCII marker), commit again, and assert it clears —
     a fix that only special-cases the bulk path will still leave this one stuck;
  4. confirm the escaping path is genuinely exercised, not flattened, with
     `lua5.1 ... t[14]:find("\n") ~= nil` → true on the committed file.
- A post-commit edit does correctly reappear at the top of the Changes list (count +1).
- In the Changes panel a row is labelled `#N  K`: `#N` is the **1-based row position** and `K` is the file
  key (e.g. idx 14 → `#15  14`, Lua `t[14]`). Do not read `#N` as the Lua key when grepping the export —
  look the value up by key or grep for the text instead.
- After a Confirm the editor grid can jump back to segment 1, so a screenshot of the grid is not proof the
  edit landed on the intended segment; verify with
  `select idx,target,status from segments where target like '%MARKER%'`.
- The LocJAM English reference file can be restored from `game.zip` (`unzip game.zip text_english.lua`);
  the zip copy lacks the 3-line `DO NOT edit this file` header, so prepend the first 4 lines of a good copy.

## Startup log checks

- Capture the dev log (`npm run tauri:dev > /tmp/tauridev.log 2>&1 &`) and grep it: a healthy clean launch
  shows `Database schema version: current=... target=...`, `Running migrations`, `Database initialized`.
- Tauri prints `Found version mismatched Tauri packages` when npm packages and Rust crates drift. As of
  ae36684 the `tauri` / `@tauri-apps/api` pair is aligned (2.11.x) but the **plugins** still mismatch
  (`tauri-plugin-dialog` vs `@tauri-apps/plugin-dialog`, `tauri-plugin-fs` vs `@tauri-apps/plugin-fs`);
  grep the whole warning block (it spans several lines) before reporting it as fixed or unfixed.

## Export flow

- Since ae36684 a **single** `Export` click opens the GTK save dialog and performs the export once a
  destination is chosen (previously the first click only opened the dialog and wrote nothing). Expect the
  file within ~10-30 s of Save; poll `ls -l --time-style=full-iso <dir>` rather than clicking Export twice,
  and check for an inline red error inside the modal if nothing appears.
- The file-row hover download icon is small and easy to miss-click (the click just selects the row).
  **Right-click the file row → `Export`** is the reliable path to the same ExportFileModal.
- Byte-faithful export checks for text formats: `diff` the export against the source fixture expecting
  only the edited value line(s) to differ; confirm encoding details with `xxd` (SRT keeps BOM `efbbbf` +
  CRLF; VTT may legitimately lack a trailing newline; UTF-8 `.properties` keeps literal accents, not
  `\uXXXX` escapes).

## Segment metadata surfaces (for parser verification)

- `original_id`/`resname` surface as the grid **ID** column and the `ID:` badge in the bottom SourcePanel:
  `.properties` keys, PO `msgctxt`, and VTT numeric cue ids all land there.
- PO `#.` translator comments → `segments.notes` (JSON array); a sticky-note icon appears in the row's
  status cell. The right dock's "Segment notes" tab may fail to switch panels on click (the content stayed
  on "Matches (0)" even after accurate clicks — check the row icon + sqlite `notes` column instead of
  fighting the tab strip).
- In `.properties` parsing, a blank line **clears accumulated comments**, so a license header separated
  from the first entry by a blank line attaches no notes — verify header survival via the export diff
  instead of expecting it in the UI.

## Devin Secrets Needed

- none (fully local app, no credentials).
