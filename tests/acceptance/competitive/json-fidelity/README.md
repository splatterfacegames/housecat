# JSON delivery-fidelity audit fixtures

These fixtures describe the JSON fidelity boundary for L08. They deliberately
exercise the public parser/writer route, but do not import production code so
they remain an independent acceptance oracle while the storage identity
contract is pending.

Run the fixture self-check with:

```powershell
python tests/acceptance/competitive/json-fidelity/validate_json_fidelity.py
```

The checker validates each source fixture, its byte digest, the exact no-op
expectation, JSON types, and each single-edit expectation. It also offers
`compare-json`, `compare-bytes`, and `expect-error` modes for a product harness
to hand its output to the independent oracle. `*.base64` fixtures are raw input
bytes encoded as base64, so a UTF-8 BOM, CRLF, and invalid UTF-8 cannot be
changed by a checkout's text conversion.

`manifest.json` is the authoritative case list. JSON Pointer selectors in it
are RFC 6901 selectors: `/a.b` identifies a literal dotted key, `/a~1b` a slash
key, and `/x~0y` a tilde key. Array entries and non-string JSON values are
asserted as opaque structure: the one permitted edit in those cases changes a
separate string leaf only.

The expected-error cases require rejection before any output is emitted. In
particular, a duplicate decoded key is rejected even when one spelling uses a
JSON Unicode escape.
