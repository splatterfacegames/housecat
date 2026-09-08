# L07 synthetic DOCX preservation fixture

`synthetic-rich-preservation.docx` is a tiny redistributable fixture made from
hand-authored OOXML and a transparent one-pixel PNG. It is synthetic evidence,
not a DOCX saved by Word, LibreOffice, or a competitor. Passing these commands
does not establish that a native application opens an output without repair.

It contains body text split across normal, bold, italic, and hyperlink runs; a
table; a header; a footer; a footnote; and an embedded image that is explicitly
nontranslatable. `fixture-manifest.json` records every package member hash,
the exposed spans, and the one permitted single-target edit.

Regenerate and validate it with only the Python standard library:

```powershell
python tests/acceptance/competitive/office/generate_docx_fixture.py
python tests/acceptance/competitive/office/docx_oracle.py inspect tests/acceptance/competitive/office/synthetic-rich-preservation.docx
Copy-Item tests/acceptance/competitive/office/synthetic-rich-preservation.docx $env:TEMP\l07-noop.docx
python tests/acceptance/competitive/office/docx_oracle.py no-op tests/acceptance/competitive/office/synthetic-rich-preservation.docx $env:TEMP\l07-noop.docx
```

For the later DOCX single-target writer slice, the output must replace only
`italic source` at `docx:word/document.xml:p0:r3` with `italic target`, leave
every other package member byte-identical, preserve the italic run properties,
and retain the hyperlink relationship. Validate it with:

```powershell
python tests/acceptance/competitive/office/docx_oracle.py single-edit tests/acceptance/competitive/office/synthetic-rich-preservation.docx PATH_TO_WRITER_OUTPUT.docx
```

Native acceptance remains a separate manual gate: open both a no-op and the
single-edit output in a declared Word/LibreOffice version, record whether it
requests repair, and visually inspect the listed document features.
