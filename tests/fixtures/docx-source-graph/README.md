# DOCX source graph fixture

`source-graph.docx` is a deterministic OPC package covering mixed runs,
hyperlinks, empty text, fields, revisions, supported opaque markers, headers,
footers, and footnotes. `unsupported-visible.docx` contains a retained VML
picture that source graph version 1 must reject instead of omitting.

The Python oracle contains literal namespace-aware paths, decoded text, and raw
opaque XML ranges. It computes stable identities, annotated source, and the
binary digest transcript independently of the Rust implementation:

```console
python tests/fixtures/docx-source-graph/source_graph_oracle.py
```

Regenerate the deterministic packages with `generate_fixtures.py`. If the
intentional fixture bytes change, review the literal oracle definitions before
updating `expected-source-graph.json` with `source_graph_oracle.py --write`.
The manifest is source only; it does not define valid translated item order.
