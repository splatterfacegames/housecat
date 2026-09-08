# JSON delivery-fidelity audit fixtures

These fixtures describe the JSON fidelity boundary for L08. They deliberately
exercise the public parser/writer route, but do not import production code so
they remain an independent acceptance oracle while the storage identity
contract is pending.

Run the fixture self-check with:

```powershell
python tests/acceptance/competitive/json-fidelity/validate_json_fidelity.py
python tests/acceptance/competitive/json-fidelity/test_oracle.py
```

The checker validates each source fixture, its byte digest, the exact no-op
expectation, JSON types, and each single-edit expectation. It also offers
`compare-json`, `compare-bytes`, and `expect-error` modes for a product harness
to hand its output to the independent oracle. `*.base64` fixtures are raw input
bytes encoded as base64, so a UTF-8 BOM, CRLF, and invalid UTF-8 cannot be
changed by a checkout's text conversion.

The independent decoder rejects non-JSON NaN/Infinity constants and retains
fractional numbers as decimal values, so precision loss cannot disappear in
binary floating-point comparison. Oracle self-tests cover these cases,
decoded duplicate keys and nested boolean/number changes. They validate the
oracle, not the product's export behavior.

`manifest.json` is the authoritative case list. JSON Pointer selectors in it
are RFC 6901 selectors: `/a.b` identifies a literal dotted key, `/a~1b` a slash
key, and `/x~0y` a tilde key. Array entries and non-string JSON values are
asserted as opaque structure: the one permitted edit in those cases changes a
separate string leaf only.

The expected-error cases require rejection before any output is emitted. In
particular, a duplicate decoded key is rejected even when one spelling uses a
JSON Unicode escape.

`public_probe.rs` is a reconstructed, auditable public parser/writer diagnostic;
the original temporary probe used for the historical baseline was not retained.
Run `run_public_probe.ps1 -OutputDirectory <fresh-absolute-path>` from PowerShell
after acquiring the Cargo target lease and configuring the pinned offline
dictionary cache. The script temporarily installs the probe as a core integration
test, waits for Cargo, removes only its own temporary source, and records its
source hash and integration commit beside the emitted artifacts. A passing test
means evidence was emitted, not that fidelity passed. Edit selection uses the
fixture's unique source string and explicitly does not prove stable product
JSON Pointer identity. Apply the independent Python oracle to the outputs.

`engine_probe.rs` and `run_engine_probe.ps1 -OutputDirectory <fresh-absolute-path>`
provide a separate **internal engine** probe for `JsonPreservedDocument`. Run it
only with the Cargo lease, on committed tracked sources. The runner creates its
temporary core test with create-new semantics, removes only that file, and
records the tested commit, probe/engine hashes, Cargo result and source stability
in `engine-provenance.json`. Prior output directories are never reused.

`engine-probe-observed.json` records every manifest case under `cases`, including
input digests, engine parse outcomes, typed parse errors, string-unit pointers,
and emitted no-op/edit artifact hashes. Edits select exactly the manifest JSON
Pointer and send the engine's digest/source preconditions. The expected fixture
is decoded only to extract that pointer's replacement string; Rust floating-point
tree equality is never used as an oracle. Apply unchanged `compare-bytes` and
`compare-json` modes to the five valid object cases, and `expect-error` to the
actual duplicate-key/invalid-UTF-8 error codes and absent output paths.

Root-array and root-scalar entries retain their public manifest expectations in
the observation, alongside the engine's separate actual admission and no-op
output. Their public `unsupported_root_json_shape` expectation must not be scored
as an engine assertion or silently rewritten. This probe invokes no public
parser/writer route and proves no native, target-presence or rival fidelity gate.
Passing Cargo means evidence emission completed; fidelity results require the
independent Python Decimal/byte oracle.
