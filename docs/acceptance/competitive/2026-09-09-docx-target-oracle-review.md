# DOCX target oracle review

Reviewed fixture commit27d6408 in the isolated DOCX target engine worktree.
Root ran its two standalone Python checks: original target graph digest vector
matches53a486f7106c3181c8fe5ec926a7c9b7f45c060c8cf2829c23c8602d46067c83;
original hand-authored XML observations pass. These are fixture checks, not
observations of Rust-generated DOCX output or full namespace correctness.

A concrete negative mutation changes the second regular Run from the OOXML
namespace to `urn:wrong-run` while preserving its nested OOXML text element.
The claimed expanded-name oracle incorrectly exits0 because its top-level
sequence compares stripped local names. Evidence and the mutated fixture are
in `B:\housecat\artifacts\attack\docx-oracle-review-01`, particularly
`false-acceptance.json`. No original fixture was modified. The oracle must
compare exact expanded names and reject this case before adoption.

The digest verifier also contains an implicit expected-value write path when
its expected field is TO_BE_GENERATED. The committed vector has a real digest,
so the actual root run did not take that branch, but verification should fail
closed without rewriting expectations. Both corrections are assigned, along
with exact footnote ID/carrier-style checks and counterexamples.

The pure engine remains in implementation. Shell-domain/range transcript and
projection context corrections are separate binding-contract work; neither
passing this vector nor accepting the contract proves target export fidelity.
