# Native editor density baseline

Product `4668613`, executable SHA-256
`18DEB80071FD3DEC2A1E74CC9D668FBE46C4416AAABF948A65B3CA096B4ACAE7`.
Artifact directory: `B:\housecat\artifacts\attack\native-editor-density-01`.
Synthetic source database SHA-256: `3ba6a05d685c3afcc82ac7cf5b84d070aa20145fc7bacaac5726118cf7a14d0c`.

This copies the core completed-applied recovery fixture and adds40 synthetic
segment rows, producing42 total with mixed short/long source and target text.
The original two segment rows and all operation/history/dispatch records are
preserved. It is a layout fixture, not parser/export or competitive parity
proof. The initial generator queried the wire name segment_number instead of
SQL idx and stopped before inserting rows; the corrected setup verified two
original rows before adding40 and passed SQLite integrity_check.

Root opened the project through native mouse input, let recovery converge,
and dismissed the recovery summary. The remaining historical Undo notice is
still visible under the current dismissal behavior. Root resized the actual
native client to1024x768 and1400x900 at150% Windows DPI and measured the rendered
rows against all clipping ancestors, not just against the window bounds.

| CSS client | Fully visible rows | Partly visible rows | Target editor | Confirm |
| --- | ---: | ---: | --- | --- |
|1024x768|0|1|fully visible|fully visible and enabled|
|1400x900|2|1|fully visible|fully visible and enabled|

`before-1024.json/png` and `before-1400.json/png` retain exact geometry and native
screenshots. At1024 the first65.5px row has only62.84px visible. The fixed344px
active editor leaves too little room for the primary grid after its toolbar.
This contradicts a claim that the current layout is adequately dense.

The measurements also expose stale virtual row allocation after resize. At1024,
the third row renders133.75px tall while the next row starts only88px later.
The current row measurement effect depends on segment data, not resized width;
its parent also clears the height cache after child measurement. The density
lane must correct measurement/cache lifecycle as well as parent allocation,
then repeat the same fixture/viewport observations and verify long-text scroll,
source/target/Confirm access and selection behavior. No after-result exists yet.
