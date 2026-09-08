# Preserved DOCX target graph fixtures

`reordered-document.xml` is a hand-authored expanded-name/style/relationship
oracle for a legal reordered target with a source-styled point-code carrier.
The JSON beside it records observations that an independent OOXML reader must
make; XML well-formedness alone is insufficient.
Run `python expanded_name_oracle.py` to verify those observations.

`target-graph-digest-v1.json` freezes a target-state transcript independent of
the Rust implementation. Run `python digest_oracle.py` to verify it.
