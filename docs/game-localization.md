# Localizing a LÖVE / LocJAM game kit

HouseCat can translate Lua string tables of the shape used by LÖVE games and the LocJAM
kits, and write the result back into a file the game can load unchanged. This walkthrough
uses [Not Enough Time (LocJAM edition)](https://locjam.itch.io/not-enough-time-locjam-edition),
translating English into Japanese.

## The file format

The kit ships `text_english.lua` (reference) and `text_translated.lua` (the file the game
loads). Both are flat indexed tables where the trailing comment carries the speaker tag and
the source file the line came from:

```lua
local t = {}

t[1] = "I can't do that."           -- {TEXT, input.moon}
t[214] = "You're late again, Lee."  -- {LEE, rooms/present.moon}

t.glyph_duration = 0.1

return t
```

HouseCat's Lua parser imports each `t[<n>] = "..."` line as a segment:

| Segment field | Source |
| --- | --- |
| id | the table index (`214`) |
| source | the Lua string, with escapes decoded |
| context | the comment (`LEE, rooms/present.moon`) |
| line number, tag, origin file | segment properties |

Non-indexed statements (`t.glyph_duration`, `local t = {}`, `return t`) are not segments.
They are preserved verbatim on export, because import keeps the whole original file as a
template and export only rewrites the indexed lines it owns. Comments, blank lines,
alignment and hand-written escapes therefore survive a round trip untouched.

## 1. Create the project and import the game text

1. **File → New Project**, source `en`, target `ja`.
2. **Import file**, pick `text_english.lua`. The Lua string table format is detected from
   the extension.

Import the *English* file, not `text_translated.lua` — the latter starts out as a copy of
the English text, so importing it would give you segments whose source is already the
target.

## 2. Bring in existing translations

If you already have partial translations in a spreadsheet, import them into a translation
memory instead of retyping them:

1. Open the TM panel, select (or create) the TM you want to fill, then **Import**.
2. Pick the `.xlsx` file. Any bilingual file HouseCat can parse works here — TMX, XLIFF,
   PO, spreadsheets.

Spreadsheet columns are matched by header name, case-insensitively:

| Column | Recognized headers |
| --- | --- |
| id | `Original Index`, `ID`, `Key`, `Segment ID`, `Index`, `Line Number` |
| source | `Source`, `Original`, `English`, `EN` |
| target | `Target`, `Translation`, `Japanese`, `JA` |
| context | `Context`, `Info`, `Location`, `File`, `Screen` |
| notes | `Notes`, `Comment`, `Tone`, `Tag`, `Speaker`, `Character` |

Rows with an empty target are skipped, so a partially translated sheet imports cleanly.
With the TM populated, the editor offers each stored translation as a 100% (or context)
match as you move through the segments; untranslated lines stay empty and are yours to
write.

## 3. Export back into the game

**Export** the file and choose *Lua string table* (preselected for `.lua` files). Segments with no translation fall back to
their source text, so the file is always complete and loadable even mid-project.

Copy it over `text_translated.lua` in the game folder (or inside the `.love` archive) and
run the game. Two things worth knowing about this kit specifically:

- Japanese needs manual line breaks — the game does not wrap CJK text. Insert `\n` where a
  line should break; HouseCat writes it as a Lua escape rather than a literal newline.
- `glyph_duration` controls text speed. It is not a translatable segment, but you can edit
  it directly in the exported file if Japanese lines read too fast or too slow.

`text_credits.lua` uses a different, non-indexed table layout and is not handled by this
parser; edit it by hand.
