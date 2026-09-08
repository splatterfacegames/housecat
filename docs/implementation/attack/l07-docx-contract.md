# DOCX Preservation Contract Proposal

This proposal closes the current gap between DOCX text extraction and DOCX
delivery. It defines a preserving import, no-op export, and one-addressed-span
write-back. It does not claim Word, LibreOffice, or a rival application accepts
HouseCat output. Those applications have not been observed in this slice.

The contract must be approved by L00 with L06 before a schema, model, parser
dispatch, or writer change. It is intentionally narrower than general document
editing: it starts from the original DOCX package and changes an addressed text
node while retaining everything else. It must never replace a document with a
new DOCX that merely contains extracted paragraphs.

## Evidence and fixture

The fixture is [synthetic-rich-preservation.docx](../../../tests/acceptance/competitive/office/synthetic-rich-preservation.docx).
It is a redistributable hand-authored OOXML archive with a transparent one-pixel
PNG. Its provenance is explicitly `synthetic`; it has not been created, opened,
or accepted by Word, LibreOffice, or a competing product. The fixture provides
body runs split into normal, bold, italic, and relationship-backed hyperlink
text; a table; a header; a footer; a footnote; and the embedded image as a
nontranslatable object.

[fixture-manifest.json](../../../tests/acceptance/competitive/office/fixture-manifest.json)
enumerates every member with a SHA-256 hash, each exposed text address, and the
one expected edit. The Python standard-library oracle is
[docx_oracle.py](../../../tests/acceptance/competitive/office/docx_oracle.py).
It never invokes HouseCat and says so in its output. The following completed
with exit code 0 on this worktree:

```powershell
python tests/acceptance/competitive/office/generate_docx_fixture.py
python tests/acceptance/competitive/office/docx_oracle.py inspect tests/acceptance/competitive/office/synthetic-rich-preservation.docx
Copy-Item tests/acceptance/competitive/office/synthetic-rich-preservation.docx $env:TEMP\l07-noop.docx
python tests/acceptance/competitive/office/docx_oracle.py no-op tests/acceptance/competitive/office/synthetic-rich-preservation.docx $env:TEMP\l07-noop.docx
```

The expected single target is the italic `w:t` at
`docx:word/document.xml:p0:r3`: `italic source` becomes `italic target`.
Only `word/document.xml` may change. Its italic run properties must remain
equivalent, and all other package members, including the hyperlink
relationship, header, footer, footnotes, and image payload, must be byte
identical. The later writer slice validates its output with:

```powershell
python tests/acceptance/competitive/office/docx_oracle.py single-edit tests/acceptance/competitive/office/synthetic-rich-preservation.docx PATH_TO_WRITER_OUTPUT.docx
```

The bundled DOCX-to-PNG renderer was also attempted. It exited 1 before
conversion because the available Python runtime lacks `pdf2image`
(`ModuleNotFoundError`), and neither `soffice` nor `libreoffice` is installed
on this worker. Therefore this slice has archive/XML validation only; it makes
no visual-layout or native-open claim.

The fixture directly covers the document case proposed in the historical
Trados report, which calls for headers, footnotes, tables, hyperlinks,
bold/italic runs, and embedded nontranslatable objects. The same requirement
appears in the OmegaT and Transit scenarios. Those reports describe proposed
acceptance, not an observed run in this slice.

## Current source behavior

At the pinned dispatch commit `e661f82e9ada9f43cbd478e4f362dfc41131b91d`,
the packet blob is `519901c3a6027a4a06d4346020a43290b00c43cb` and this
worktree began on `attack/l07-01` at that exact commit.

`DocxParser::parse_bytes` in
`crates/housecat-core/src/parser/docx.rs` opens the ZIP and reads
`word/document.xml`. `extract_text_from_xml` appends all `w:t` text within a
paragraph, dropping run boundaries, run properties, hyperlink relationships,
and object anchors. It also scans `word/header*.xml` and `word/footer*.xml`,
but does not scan `word/footnotes.xml`, document relationships, comments,
fields, media, or any other package member. The resulting `ParsedSegment`
values use one-based positional IDs. `FileMetadata` receives only a simple
creator extraction; it has no original DOCX bytes, member digests, source
addresses, inline-code graph, or package identity.

The core dispatch in `crates/housecat-core/src/parser/mod.rs` can parse
`FileFormat::Docx`, but `write_file_by_format` has no `Docx` arm and returns
`Writing Docx files is not supported`. `DocxParser::write_file`, if called
directly, independently returns `DOCX writing requires original file. Use
export to XLIFF instead.`

The desktop path is distinct and fails earlier:

```text
commands::file::export_file
  -> parsed_file_from_database
  -> write_parsed_file
  -> Err("Unsupported export format: docx")
```

`src-tauri/src/commands/file.rs::write_parsed_file` has an `xlsx` arm but no
`docx` arm, so it does not reach `DocxParser::write_file`. Its template
recovery list also omits DOCX. The headless CLI's `FileCommand::Export` has no
`docx` match arm and returns the same `Unsupported export format` error. The
MCP `file_export` route calls core `write_file_by_format` and therefore returns
the core generic unsupported-writing error. `FileCommand::SaveAll` silently
counts only successful writes, so DOCX currently contributes no saved file and
no specific failure result.

This is source inspection, not a product-binary execution: the packet forbids
a heavy Cargo build in this lane and the shared build lease belongs elsewhere.
The quoted branch behavior is mechanically reproducible from the cited match
arms, but runtime error delivery remains a required later adapter test.

`XlsxParser` illustrates why a preserving DOCX writer must not borrow the
current reconstruction strategy. It reads selected cells from one sheet and
`write_file` creates a new four-part workbook with ID, Source, Target, and
Context columns. That is a useful bilingual-sheet exchange, but it cannot
preserve a client workbook's other sheets, styles, formulas, comments, or
objects.

## Proposed preserved document representation

L00 should own the shared storage/type registration. The following shape is a
proposal for the L06/L07 common contract, not a local schema addition.

```text
PreservedDocument {
  artifact_id: stable UUID
  format: "docx"
  original_sha256: SHA-256 of original package bytes
  original_package: immutable opaque bytes or content-addressed local blob
  members: ordered [{ uri, uncompressed_sha256, byte_length, write_policy }]
  units: ordered [DocumentUnit]
  package_identity: original filename plus format/version observations
}

DocumentUnit {
  unit_id: stable UUID retained through edits and receipts
  part_uri: e.g. "word/document.xml"
  paragraph_address: imported XML path/ordinal plus source digest
  source_tokens: ordered [TextSpan | InlineCode]
  target_tokens: ordered [TextSpan | InlineCode]
  source_text: derived display projection only
}

TextSpan {
  span_id: stable UUID
  address: part URI + imported element path + text-node ordinal
  source_text: exact decoded w:t content
  run_properties: opaque XML fragment/digest for preservation comparison
}

InlineCode {
  code_id: stable UUID
  kind: start | end | standalone
  source_anchor: opaque XML fragment and relationship context
  paired_code_id: optional stable UUID
  translatable: false
}
```

`original_package` is captured at import time and remains local to the project
store. A later export reads that immutable stored artifact, never the mutable
source path. This is necessary when the imported source was outside the
project, has changed, or has disappeared. A project-file metadata map of
strings is not sufficient for bytes, a per-member digest, or lossless XML
anchors.

The member manifest classifies every input member. For the initial single-edit
writer, all members except the one containing the addressed `w:t` are
`must-be-byte-identical`. No-op output copies the entire original package bytes
unchanged. A multi-member edit needs an explicitly expanded manifest and a
separate acceptance fixture; it must not quietly modify headers, footnotes, or
relationships while translating body text.

### Run and inline mapping

An editable DOCX unit is a targetable `w:p`, including paragraphs in table
cells, headers, footers, and footnotes when that part is enabled by declared
scope. Every `w:t` underneath it is a `TextSpan`; its parent run maps back to
the same `DocumentUnit`. The first fixture paragraph therefore has one
paragraph unit and five text spans: normal `Translate `, bold `bold source`,
normal ` and `, italic `italic source`, and hyperlink `linked source`.
`word/document.xml:p1`, the table cell paragraph, the header, footer, and
footnote are distinct units. A text-only display string may be derived for
search and legacy UI, but it is never the write-back authority.

Formatting runs and relationship-backed content become inline-code boundaries
in the editor payload. The bold and italic run property fragments are paired
formatting codes; the hyperlink is a paired code whose relationship ID and
target are preserved from `word/_rels/document.xml.rels`. `w:tab`, `w:br`,
field delimiters, footnote references, drawings, and other non-text children
are standalone nontranslatable codes. Images and object payloads are package
members, not editable text. The writer rejects an unbalanced, missing, or
unknown code graph with `InlineCodeMismatch`; it does not escape markup into a
`w:t` or synthesize a generic document.

The first writable target must be deliberately narrow: one `TextSpan` from one
existing `w:t`, with its enclosing run properties retained exactly. A target
that crosses formatting/hyperlink boundaries, requires a new relationship,
or changes field/object structure is rejected explicitly until a later writer
implements that transformation and has its own fixture. This makes the L07
single-target requirement faithful without pretending that a `String` target
can safely represent a rich paragraph.

## Import export and transaction contract

Import validates ZIP member paths, duplicate entries, sizes, and relationship
targets before persisting anything. It stores original bytes and the
preservation manifest with the project file, then derives units/spans and
persists their stable identities. The import must fail as a whole with no new
file or segments when it cannot retain a discovered member or anchor.

An edit uses the existing L02 mutation contract: expected revision, canonical
request identity, durable receipt, and before/after history apply to the
stable `unit_id` and `span_id`. Re-import reconciliation compares preserved
artifact identity and source-span evidence; it must not replace units solely
because a paragraph's positional index moved. Draft text remains separate from
the committed target tokens on a conflict or export failure.

Export takes the immutable package as its base, applies only accepted spans,
checks the preservation manifest, writes to a sibling temporary artifact,
reopens it with the independent structural validator, and atomically publishes
the output. An output error, manifest mismatch, archive-safety failure, or
atomic rename failure creates no success receipt and leaves the original
artifact untouched. The desktop, CLI, MCP, save-all, and Git checkpoint paths
must call the same core service and receive a structured result. In particular,
save-all may no longer treat a DOCX error as a zero-count silent skip.

Proposed errors are `UnsupportedDocumentFeature` (with part and feature),
`UnsafeArchive`, `PreservationManifestMismatch`, `UnknownDocumentUnit`,
`StaleRevision`, `InlineCodeMismatch`, `UnsupportedSpanRewrite`, and
`AtomicWriteFailed`. A native-open result is not inferred by these errors;
`NativeAcceptanceUnverified` remains the status until an observed application
gate completes.

## Staged implementation and gates

1. L00, L06, L07, L02, and L09 approve the common preserved-document type,
   identity/revision ownership, storage location, archive safety limits, and
   inline-code payload. No lane copies it into an incompatible local model.
2. A DOCX no-op slice captures original bytes, manifest, and addresses at
   import, then returns exactly the stored bytes through every adapter. The
   no-op oracle must pass with zero changed members.
3. A DOCX single-target slice implements only the addressed `w:t` change from
   the fixture. It preserves `w:rPr`, all other member hashes, the external
   hyperlink relationship, the footnote/header/footer parts, and the embedded
   PNG. The single-edit oracle must pass.
4. Follow with explicitly scoped slices for multi-run inline targets, headers
   and footnotes, fields/comments/tracked changes, and other Office formats.
   Each needs a fixture that states source, target, unchanged members, and an
   independent oracle.
5. For each supported write slice, run the declared Word and LibreOffice
   versions on both no-op and one-edit artifacts. Record repair prompts,
   visual defects, and reopen behavior. The absent local installations here
   are an external acceptance blocker, not a passing result.

Success cases are byte-identical no-op; the fixture's one italic target change
with all declared unchanged members; stable unit identity after a restart; and
consistent explicit rejection through desktop, CLI, MCP, save-all, and Git
checkpoint paths. Failure cases are a changed image/header/footer/rels member;
an edit to a stale unit revision; unbalanced inline codes; a missing immutable
source artifact; unsafe ZIP structure; a destination failure; and a native
repair prompt. None of the fixture/oracle results certify native acceptance.

## Decisions requested from L00 and L06

| Decision | Needed guarantee |
|---|---|
| Original artifact storage | Local opaque bytes/content-addressed blob survive source deletion and are available to all adapters. |
| Identity granularity | `DocumentUnit` and `TextSpan` UUIDs, not positional `ParsedSegment.id`, are the reconciliation and mutation identities. |
| Inline payload | Ordered text/code tokens retain code pairing, run properties, relationship context, and nontranslatable placeholders. |
| Scope policy | Header/footer/footnote text is either explicitly editable with anchors or explicitly excluded with a visible reason; it is never silently dropped. |
| Export policy | No-op copies original bytes; single edit changes only manifest-authorized members; broader rewrites require a new contract and fixture. |
| Adapter result | Desktop, CLI, MCP, save-all, and Git paths expose the same success/error result and cannot silently skip a DOCX. |

Unresolved external semantics remain unknown: behavior of tracked changes,
comments, fields, SmartArt/OLE objects, and every native application's repair
rules have not been observed. They must remain unsupported or preserved
unchanged until an independently validated slice defines them.
