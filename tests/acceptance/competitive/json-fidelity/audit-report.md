# JSON delivery-fidelity audit

This is a fixture and source audit at baseline `10c3f34`. It makes no
production, schema, shared-parser, metadata, desktop, or headless change.
The fixture table defines desired acceptance behavior. The separate baseline
probe results below describe observed failures, never desired behavior.

Reconstructed reproducibility check at `bb1a535592d03231120b84edc12fcac7c3efa926`:
root Cargo session12010 completed successfully and emitted all nine cases into
`B:\housecat\artifacts\attack\json-reconstructed-bb1a535`. Retained probe SHA-256:
`0245f985a7decda395b183a0d51f9202562330b8e2a11b9cee8547bd0edc3c6b`.
The independent Python oracle confirmed all five no-op requirements unmet
(including the rejected BOM input), three of four emitted single edits wrong,
and all four required malformed/unsupported-input rejections absent. Only the
escaped-key edit passed semantic comparison. The original temporary probe source
was not retained; this rerun deliberately records a reconstructed harness,
including its fixture-unique source selection limitation.

## Acceptance corpus

| Case | One allowed edit | No-op / failure oracle | Current adapter risk established by source review |
|---|---|---|---|
| `literal-dot-key` | `/a.b` | Exact input bytes; preserve independent `/a/b` | Dot joining and `split('.')` give both leaves the same legacy key. |
| `pointer-escaped-keys` | `/a~1b` | Exact input bytes; preserve `/x~0y`, `/0`, `/nested/01` | A delimiter-based identity has no unambiguous representation for all object keys. |
| `typed-arrays-opaque` | `/title` | Exact input bytes; array, number, boolean and null retain types | Arrays and scalars become editable strings, then writer emits strings. |
| `chrome-message-metadata` | `/open/message` | Exact input bytes; description and placeholders unchanged | Parser projects `message` but does not retain siblings; writer emits a plain string. |
| `bom-crlf-unicode-escapes` | `/welcome` | Byte-identical BOM/CRLF/escape no-op; edit changes one JSON string while retaining input representation elsewhere | Parser is lossy UTF-8 text and writer pretty-prints a new string. |
| `root-array`, `root-scalar` | none | `unsupported_root_json_shape`, no output | Arrays/scalars do not have an object-key unit model; root string is assigned an empty key. |
| `duplicate-decoded-key` | none | `duplicate_decoded_key`, no output | Parsing through a map cannot retain both decoded spellings. |
| `invalid-utf8` | none | `invalid_utf8`, no output | `from_utf8_lossy` can substitute data before JSON parsing. |

The BOM and invalid-UTF-8 inputs are base64 fixture bytes so Git text handling
cannot normalize them. The fixture runner prints a SHA-256 for every input and
can compare a product no-op byte output or single-edit JSON semantic tree:

```powershell
python tests/acceptance/competitive/json-fidelity/validate_json_fidelity.py
python tests/acceptance/competitive/json-fidelity/validate_json_fidelity.py compare-bytes literal-dot-key OUTPUT.json
python tests/acceptance/competitive/json-fidelity/validate_json_fidelity.py compare-json chrome-message-metadata EDITED.json
python tests/acceptance/competitive/json-fidelity/validate_json_fidelity.py expect-error duplicate-decoded-key duplicate_decoded_key -
```

## Current path and loss points

`crates/housecat-core/src/parser/mod.rs` dispatches `FileFormat::Json` to
`JsonI18nParser` for both parse and write. `json_i18n.rs` then has these
concrete loss points:

1. `parse_bytes` calls `String::from_utf8_lossy` (line 99). It neither records
   raw input bytes nor rejects malformed UTF-8 before replacement.
2. `flatten_json` concatenates nested keys with `.` (lines 43-71). A literal
   `a.b` key and nested `a` / `b` share the same projected key. It emits arrays,
   numbers, booleans, and null by `to_string()`.
3. For an object containing a string `message`, the Chrome branch emits only
   that message (lines 59-66). `description`, `placeholders`, and any other
   sibling are absent from the parsed representation.
4. `write_file` starts from `Value::Object(Map::new())` and calls
   `insert_nested` on `key.split('.')` (lines 128-144). It always inserts
   `Value::String` (lines 163-176) and serializes a fresh pretty-printed JSON
   document. Thus no-op bytes, root shape, original escaping, UTF-8 BOM, and
   CRLF are not delivery state.

The desktop import path is `src-tauri/src/commands/file.rs:204` -> core parser;
its export path rebuilds a `ParsedFile` at line 262 and calls the JSON writer at
lines 383-385. `format_needs_source_template` at lines 347-352 excludes JSON,
so desktop does not recover or persist an import template for it. The headless
MCP import uses core parsing at `crates/housecat-headless/src/mcp/server.rs:1384`;
headless export reconstructs through `segments_to_parsed_file` and calls the
same shared writer at lines 1497-1499. It passes stored `ProjectFile.metadata`,
but the JSON parser currently returns `FileMetadata::default()`.

`parser/common.rs:93-105` already defines string-only source-template/newline
metadata for formats that retain a text template. That is useful precedent but
is insufficient by itself for JSON delivery: it cannot distinguish lossless raw
bytes from decoded text and the desktop route currently never enables it for
JSON.

## Observed public parser/writer baseline

The temporary `json_fidelity_probe` integration test invoked only public core
`parse_file_by_format` and `write_file_by_format` with `FileFormat::Json`.
It completed after a clean, locked, offline `housecat-core` test build and left
the exact input/output artifacts under the ignored `artifacts/observed/`
directory. The temporary Rust test was then removed. The following input and
output SHA-256 values are copied from that probe report.

| Case | Input SHA-256 | Observed result | Output SHA-256 |
|---|---|---|---|
| literal dotted key | `b9444a3d01b9135c23e30334a35d5a8aaec5ba58978f1bffd720722dc705ecc1` | Parses two `a.b` segments (`nested source`, `literal source`); no-op and edit both emit only nested `a.b: literal source`. No-op byte and edit semantic oracle fail. | `7f81c97a6310b1ec5a447d7c0e56ce14840ba504699d9b710ee9a7a5496ff211` |
| escaped pointer keys | `5c1b11634c1c5a7c5f28cff73353ad81ffe57cc6a9ddee90e8d5265617611fc4` | No-op bytes fail because writer reformats. The `/a~1b` desired single edit is semantically correct by coincidence; this does not establish stable pointer identity. | no-op `95c0d5e1d1b66f39a6cbb153771d0dbd3858dfa423286cc47887ff000f03d999`; edit `94dafb87e02e990590b6ec7415e2cea8a83b8ec2dc5477fedd575b9a054fb7d3` |
| typed arrays | `0ac153fcce2946beb19a2510144e2d3384bc18f50424f8a7ab791c0987816b20` | No-op and edit turn `count`, `enabled`, `items`, and `nothing` into strings. Both independent oracles fail. | no-op `21ac1b6e522683aab8dfc517c494ac2a044ac80bb1ae26c5f5a9272035862b09`; edit `6d98503ac917b50557ad3ab34ae36c132145808522cfb98b66cdf3fe94da4a47` |
| Chrome message | `f42aae40159b4aebf6e67e3e9f999073e63ef2e3456a2052f92393507744a413` | No-op and edit discard `description` and `placeholders`; both independent oracles fail. | no-op `9144a595ceb0a9e01d5c519e0868f1de644f99ad5bf193a31c31c88554ad76b8`; edit `d2062ae3e7b68dc41f83053f5935bd67188b1d27192381028d03605261d38b7a` |
| BOM / CRLF / escapes | `7f12d88cde0169f159e55808ffa686105fefe1651fee3b31c1f7b94b5ae4ba89` | Parse rejects the UTF-8 BOM with `JSON error: expected value at line 1 column 1`; no output is produced. | none |
| root array | `05531be142caa9672ac47ab48ec666c2474bc6507e841e46059a16e92236bd6e` | Incorrectly accepts then writes `{}` instead of rejecting without output. | `44136fa355b3678a1146ad16f7e8649e94fb4fc21fe77e8310c060f61caaff8a` |
| root scalar | `6a3f0a2b999a6c67f97ebe9c03ad4d1e7f0f9b589f01c80e3481a497d260c741` | Incorrectly accepts then writes `{ "": "root string" }` instead of rejecting without output. | `e0d1398c569dad0e5f42edb1107de2eafb294e7dcf3b13f7f03880d55a537c7d` |
| duplicate decoded key | `4e3457e300e1cb895c1ba3f44524934b289d557618f328c003f3d156fa4d281c` | Incorrectly accepts, retains only `last`, and emits output rather than `duplicate_decoded_key`. | `635cd1b511b5d4bea226efa7864223a3dc65ea7e54ac4aca6050bf85389f0a21` |
| invalid UTF-8 | `682d82e5468b7378eb29dbc7ad9ba9814f4ec3d55590d078804007ae8962778e` | Incorrectly accepts after replacement and emits the replacement character instead of `invalid_utf8`. | `a8f5f946b5a1495b492871710e0d7408cb6210b71d38a41038f5d297be0c3aa2` |

The independent runner reported no-op byte mismatches for every generated
output. For single edits it reported failures for literal dotted key, typed
arrays, and Chrome metadata; only the slash-key edit happened to match its
semantic expected tree. The BOM case generated no output because parse failed.

## Contract request for L00/L06

These are proposed requirements for the stable document contract, not an
implementation decision in this commit.

1. Persist the original JSON delivery representation as opaque bytes with an
   explicit encoding/BOM and newline convention. A no-op writes those bytes
   directly. Invalid UTF-8 fails before creating a document record or output.
2. Define `format_identity` for an editable JSON leaf as a typed JSON Pointer
   (RFC 6901 tokens, with the empty string as root and `/` addressing an empty object key) plus an explicit JSON profile. It is
   structured external identity, not a database mutation ID. The persistent
   HouseCat `unit_id` remains a UUID and is reconciled against that identity.
3. Preserve an immutable parsed JSON tree/skeleton with every non-editable
   value and Chrome sibling intact. A write replaces only the selected string
   binding in that tree. Arrays are opaque until a profile explicitly grants
   string-element editing; numeric-looking object keys remain object-key
   tokens, never array indexes.
4. The Chrome profile binds only `/key/message` when it is a string. Its
   `description` and `placeholders` remain preserved delivery metadata, not
   hidden editable variants. The generic profile binds ordinary string leaves.
5. Explicitly reject duplicate decoded object keys and unsupported root arrays
   and scalars before an output path is written. A future profile can add root
   support only with an independently typed root identity and fixture update.
   These root/array limits are proposed intermediate boundaries, not exclusions
   from the overall format-delivery programme.
6. Stage this beside existing `Segment.target`: for a singular JSON binding,
   `Segment.target` is the one canonical target authority. The preserved tree
   is file-level delivery state and an optional derived binding view must not
   become a second target authority. JSON has no plural variants in this slice.

This is required to meet the L08 plan's stated preservation of nested schemas,
arrays, non-string values, encoding, escaping, newline conventions and
untranslated values, and its independent-parser/no-op match gate.

## Implementation boundary after approval

After L00 freezes the identity and legacy compatibility shape, the follow-up
should first add a product harness that imports these exact fixtures through
the desktop and headless public routes, checks byte-identical no-op output, and
runs the independent oracle against each single edit. Only then should it
change `json_i18n.rs`, metadata persistence, or the desktop/headless projection.
The JSON fixture directory is intentionally self-contained so it can be
cherry-picked without touching those shared ownership files.
