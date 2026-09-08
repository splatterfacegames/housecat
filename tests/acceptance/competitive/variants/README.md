# L08 plural and typed-JSON fixture set

These are synthetic, hand-authored fixtures created for L08-01 on 2026-09-08. They contain no rival-generated, licensed, or customer material. They specify a future product oracle; a validation pass here is only a check that the oracle files agree with each other, not a HouseCat, native desktop, or rival-product run.

| Case | Input | Expected result | Product assertion |
| --- | --- | --- | --- |
| PO no-op | `po-all-forms.input.po` | `po-all-forms.noop.expected.po` | Header, language, context, references, fuzzy flag, source plural forms and both `msgstr[N]` values remain byte-identical. |
| PO variant 1 edit | `po-all-forms.input.po` | `po-all-forms.edit-variant-1.expected.po` | The variant selected by `po-index:1` changes to `Supprimer {count} fichiers sélectionnés`; `po-index:0` and all non-target PO fields remain unchanged. |
| PO sparse and empty no-op | `po-sparse-empty.input.po` | `po-sparse-empty.noop.expected.po` | Present forms 1 and 3 remain present, explicit empty form 3 remains empty, and absent form 0 is never synthesized. |
| PO whitespace separator no-op | `po-whitespace-separator.input.template.po` | `po-whitespace-separator.noop.expected.template.po` | `@@SPACE_ONLY_SEPARATOR@@` materializes to one ASCII space before newline. It avoids committing trailing whitespace while asserting that this separator preserves two distinct plural entries without positional retargeting. |
| PO leading-newline no-op | `po-leading-newline.input.po` | `po-leading-newline.noop.expected.po` | Escaped leading newline in form zero remains part of the target. |
| Typed JSON no-op | `json-typed.input.json` | `json-typed.noop.expected.json` | JSON semantic tree and types are unchanged, including number, boolean, null, the complete array, literal-dot key, and Chrome-style object sibling. |
| Typed JSON string edit | `json-typed.input.json` | `json-typed.edit-title.expected.json` | Only JSON Pointer `/title` changes. Non-string nodes and the complete `items` array are preserved, and no dotted-key split may occur. |
| ICU raw-message edit | `icu-message.input.json` | `icu-message.edit.expected.json` | The one supported string leaf changes as a whole. This fixture does not claim ICU parsing or rival validation; L03 must separately own syntax diagnostics. |

Independent validation uses only Python's standard library:

```powershell
python tests/acceptance/competitive/variants/validate_variants.py
python tests/acceptance/competitive/variants/validate_variants.py po-noop <HouseCat-output.po>
python tests/acceptance/competitive/variants/validate_variants.py po-edit-variant-1 <HouseCat-output.po>
python tests/acceptance/competitive/variants/validate_variants.py po-noop-sparse <HouseCat-output.po>
python tests/acceptance/competitive/variants/validate_variants.py po-noop-whitespace-separator <HouseCat-output.po>
python tests/acceptance/competitive/variants/validate_variants.py po-noop-leading-newline <HouseCat-output.po>
python tests/acceptance/competitive/variants/validate_variants.py json-noop <HouseCat-output.json>
python tests/acceptance/competitive/variants/validate_variants.py json-edit-title <HouseCat-output.json>
python tests/acceptance/competitive/variants/validate_variants.py json-icu-message <HouseCat-output.json>
```

The case-specific commands compare a separately generated output against the expected fixture. They intentionally do not invoke HouseCat, so they can serve as an independent export oracle.
