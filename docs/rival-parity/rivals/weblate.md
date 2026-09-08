# weblate: complete requirement checklist

> **For agentic workers:** Execute the linked frozen packets with independent review checkpoints. Use `superpowers:subagent-driven-development` or `superpowers:executing-plans` when available. Checkbox items remain open until their stated evidence exists.

Original assessment: [September 6 report](../../competitive/weblate.md). This page preserves all **41** requirement IDs and exact source wording from the source ledger. These are scope records, not new competitive observations. Dates, edition caveats and baseline evidence remain in the original report and CSV. Routing below remains explicitly proposed unless accepted in a frozen packet.

Read [acceptance rules](../ACCEPTANCE.md) and [execution dependencies](../EXECUTION.md) before dispatch. Parent scenarios retain every child clause; completing one child cannot certify its parent.

## weblate-cap-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Local version history and branching

**Accountable rival lead:** L13. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Local version history and branching | Git is a supported translation-storage backend, with additional code-host review backends. [VCS integration](https://docs.weblate.org/en/latest/vcs.html) | **Implemented, local scope.** `crates/housecat-core/src/git/commit.rs:24` creates checkpoints; `:47` commits selected files; `:126` rolls back; `crates/housecat-core/src/git/branch.rs:10` creates branches and `:23` switches them. `crates/housecat-headless/src/cli/git.rs:15` exposes local history, branch, checkpoint, and diff commands. These are real capabilities, but do not establish continuous localization.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-cap-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Upstream synchronization and PR/MR delivery

**Accountable rival lead:** L13. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Upstream synchronization and PR/MR delivery | Pull upstream changes through repository maintenance or the client; repository webhooks automate refresh. GitHub/GitLab and other backends can submit review requests. [Developer integration](https://docs.weblate.org/en/latest/devel/integration.html), [VCS integration](https://docs.weblate.org/en/latest/vcs.html) | **Missing in inspected product surface.** `crates/housecat-headless/src/cli/git.rs:15` has no clone/fetch/push/remote/PR commands. `crates/housecat-core/src/git/repo.rs:86` initializes repositories and `:389` opens them; the inspected Git module provides local operations, without remote authentication or synchronization orchestration. External Git can compensate manually, but is not integrated parity.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-cap-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Merge conflict handling

**Accountable rival lead:** L13. **Proposed primary:** L02. **Support:** L03,L10.

**Dependencies:** mutation and operation receipt

**Exact source wording:**

Merge conflict handling | Weblate documents conflict recovery, repository locking during review, and reset/reapply recovery. Squash-merging its commits can disrupt synchronization; external conflict resolution may still be needed. [Continuous localization](https://docs.weblate.org/en/latest/admin/continuous.html) | **Partial.** `crates/housecat-core/src/git/branch.rs:62` performs a merge, but `:91` returns `MergeResult::Conflict` when the index has conflicts. No corresponding semantic conflict-resolution workflow was found. The existing `:153` merge test exercises the happy path, not divergent translation resolution.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-cap-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** GNU gettext plural editing

**Accountable rival lead:** L13. **Proposed primary:** L08. **Support:** L02,L03,L13.

**Dependencies:** preserved document and variants

**Exact source wording:**

GNU gettext plural editing | Separate target-language plural fields are shown according to the configured plural formula. [Translator guide](https://docs.weblate.org/en/latest/user/translating.html#plurals) | **Partial, serious correctness risk.** `crates/housecat-core/src/parser/po.rs:187` preserves `msgid_plural`; `:191` stores each `msgstr_N` as a property, while `:217` sets the sole target from singular `msgstr`. `:463` exports stored plural properties ahead of the scalar target. `crates/housecat-core/src/models/segment.rs:24` offers one target string. `po.rs:555` tests singular/context parsing but does not establish editable plural round trips. A normal target edit can leave preserved plural translations unchanged on export; runtime reproduction remains unverified.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-cap-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Format breadth and developer schemas

**Accountable rival lead:** L13. **Proposed primary:** L08. **Support:** L02,L03,L13.

**Dependencies:** preserved document and variants

**Exact source wording:**

Format breadth and developer schemas | Dedicated formats include PO, Android, RESX, i18next variants, ARB, Format.JS, and others; plural support and metadata preservation depend on the particular format. [Format documentation](https://docs.weblate.org/en/latest/formats.html) | **Partial.** `crates/housecat-core/src/parser/mod.rs:54` dispatches PO, JSON, YAML, Android XML, RESX, Properties, XLIFF, and other formats. This is substantial breadth. However, `crates/housecat-core/src/parser/json_i18n.rs:43` flattens JSON, `:61` extracts Chrome `message` values, and `:127` rebuilds a generic nested object. The writer does not restore the Chrome wrapper; `:75` turns non-string values into strings. The enum at `:20` is not evidence of complete i18next semantics. No dedicated ARB/Format.JS/Fluent dispatch was found.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-cap-6

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Source-language baseline and key lifecycle

**Accountable rival lead:** L13. **Proposed primary:** L09. **Support:** L03,L07.

**Dependencies:** preserved document and variants

**Exact source wording:**

Source-language baseline and key lifecycle | Monolingual localization uses a complete base-language file; developer changes can be imported through VCS or API. [Formats](https://docs.weblate.org/en/latest/formats.html#bilingual-and-monolingual-formats), [Integration](https://docs.weblate.org/en/latest/devel/integration.html) | **Partial / lifecycle unverified.** `crates/housecat-core/src/parser/json_i18n.rs:104` treats each imported value as source with an empty target. `crates/housecat-core/src/parser/mod.rs:140` preserves original IDs and metadata on conversion. No inspected source/locale-pair reconciliation pipeline establishes automatic new-key, changed-source, and obsolete-key handling across a repository. Importing a resource file alone does not establish that workflow.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-cap-7

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Software-specific QA

**Accountable rival lead:** L13. **Proposed primary:** L03. **Support:** L05,L10.

**Dependencies:** QA and review transition

**Exact source wording:**

Software-specific QA | ICU MessageFormat validation checks syntax and placeholder compatibility; it is flag-driven and automatically enabled for ARB/Format.JS. [Checks](https://docs.weblate.org/en/latest/user/checks.html#icu-messageformat) | **Partial.** `crates/housecat-core/src/core/qa_engine.rs:173` dispatches generic, printf, and MessageFormat checks; `:475` handles printf tokens. The MessageFormat matcher at `:534` is a numeric-placeholder regular expression, not an ICU parser for nested plural/select expressions. Generic matching at `:25` cannot establish valid ICU grammar. Existing placeholder test `:1135` is useful but does not establish ICU support.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-cap-8

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Review states and reviewer authority

**Accountable rival lead:** L13. **Proposed primary:** L10. **Support:** L02,L03,L13.

**Dependencies:** QA and review transition

**Exact source wording:**

Review states and reviewer authority | Dedicated reviewer workflow distinguishes translators from reviewers, restricts approval, and accepts suggestions for approved strings. Peer-review voting is separately configurable. [Workflows](https://docs.weblate.org/en/latest/workflows.html#dedicated-reviewers) | **Partial.** `crates/housecat-core/src/models/segment.rs:173` includes reviewed/approved states; `src/components/editor/StatusIndicator.tsx:49` exposes them. `crates/housecat-core/src/db/segment_repo.rs:291` updates status directly. These are useful personal workflow labels; no inspected identity/role authorization enforces an independent reviewer.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-cap-9

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** On-premise team access and concurrent editing

**Accountable rival lead:** L13. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

On-premise team access and concurrent editing | Self-hosted Weblate provides teams, roles, and scoped access control. This is a shared-server capability. [Access control](https://docs.weblate.org/en/latest/admin/access.html) | **Missing as a team service.** `crates/housecat-headless/src/main.rs:17` opens a local SQLite database and `:25` defines CLI/MCP operations, not an authenticated team API. `crates/housecat-core/src/db/segment_repo.rs:159` updates by ID without an expected revision predicate at `:188`. Local revision history is not proof of safe concurrent multiuser writes. Do not advertise a shared SQLite file as a collaboration server.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-cap-10

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Translation history and discussion

**Accountable rival lead:** L13. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Translation history and discussion | The translation UI provides history, suggestions, and comments to coordinate translators. [Translator guide](https://docs.weblate.org/en/latest/user/translating.html) | **Partial.** `crates/housecat-core/src/db/segment_repo.rs:154` records target revisions and `:193` creates a revision on changed nonempty targets; `crates/housecat-core/src/models/segment.rs:275` models notes with optional authors. `src/components/editor/SegmentHistoryPanel.tsx:155` displays revision text. This supports local inspection, but does not establish authenticated team attribution, notifications, or review discussion.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-cap-11

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Developer automation

**Accountable rival lead:** L13. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Developer automation | Weblate exposes a REST API in addition to VCS integration. [REST API](https://docs.weblate.org/en/latest/api.html) | **Implemented local automation; remote parity missing.** `crates/housecat-headless/src/main.rs:25` exposes project/file/segment/TM/glossary/QA/Git commands and MCP. `:17` allows an explicit database path. This is useful for local and on-premise jobs; it is not a multiuser REST endpoint or a turnkey repository webhook service.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-cap-12

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Deployment independence

**Accountable rival lead:** L13. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Deployment independence | Weblate can be self-hosted with Docker; its documentation includes PostgreSQL configuration, upgrades, and backup procedures. [Docker installation](https://docs.weblate.org/en/latest/admin/install/docker.html) | **Implemented desktop architecture; operational claims unverified.** `crates/housecat-core/src/init.rs:37` initializes a local database; `crates/housecat-headless/src/main.rs:17` supports local database selection. HouseCat avoids requiring a shared Weblate server for one translator. Neither zero-network operation for every feature nor installer reliability/performance was tested here.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-scenario-1-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L13. **Proposed primary:** L08. **Support:** L02,L03,L13.

**Dependencies:** preserved document and variants

**Exact source wording:**

**Editable, durable plurals (desktop core).** Import a PO with English singular/plural sources and an Arabic `Plural-Forms` header plus six distinct `msgstr[N]` values.

**Parent scenario:** weblate-scenario-1

**Full parent wording:** **Editable, durable plurals (desktop core).** Import a PO with English singular/plural sources and an Arabic `Plural-Forms` header plus six distinct `msgstr[N]` values. Edit all six forms through the product, close and reopen the project, export, and parse with GNU gettext tooling. Pass only if every edited form survives, the formula/header remains valid, progress counts the translated unit correctly, and no form falls back silently to a scalar target. Repeat with initially empty forms. This directly probes `po.rs:191`, `:217`, and `:463`.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-scenario-1-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L13. **Proposed primary:** L08. **Support:** L02,L03,L13.

**Dependencies:** preserved document and variants

**Exact source wording:**

Edit all six forms through the product, close and reopen the project, export, and parse with GNU gettext tooling.

**Parent scenario:** weblate-scenario-1

**Full parent wording:** **Editable, durable plurals (desktop core).** Import a PO with English singular/plural sources and an Arabic `Plural-Forms` header plus six distinct `msgstr[N]` values. Edit all six forms through the product, close and reopen the project, export, and parse with GNU gettext tooling. Pass only if every edited form survives, the formula/header remains valid, progress counts the translated unit correctly, and no form falls back silently to a scalar target. Repeat with initially empty forms. This directly probes `po.rs:191`, `:217`, and `:463`.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-scenario-1-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L13. **Proposed primary:** L12. **Support:** L03,L04.

**Dependencies:** resource policy and matching

**Exact source wording:**

Pass only if every edited form survives, the formula/header remains valid, progress counts the translated unit correctly, and no form falls back silently to a scalar target.

**Parent scenario:** weblate-scenario-1

**Full parent wording:** **Editable, durable plurals (desktop core).** Import a PO with English singular/plural sources and an Arabic `Plural-Forms` header plus six distinct `msgstr[N]` values. Edit all six forms through the product, close and reopen the project, export, and parse with GNU gettext tooling. Pass only if every edited form survives, the formula/header remains valid, progress counts the translated unit correctly, and no form falls back silently to a scalar target. Repeat with initially empty forms. This directly probes `po.rs:191`, `:217`, and `:463`.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-scenario-1-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L13. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Repeat with initially empty forms.

**Parent scenario:** weblate-scenario-1

**Full parent wording:** **Editable, durable plurals (desktop core).** Import a PO with English singular/plural sources and an Arabic `Plural-Forms` header plus six distinct `msgstr[N]` values. Edit all six forms through the product, close and reopen the project, export, and parse with GNU gettext tooling. Pass only if every edited form survives, the formula/header remains valid, progress counts the translated unit correctly, and no form falls back silently to a scalar target. Repeat with initially empty forms. This directly probes `po.rs:191`, `:217`, and `:463`.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-scenario-1-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 1

**Accountable rival lead:** L13. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

This directly probes `po.rs:191`, `:217`, and `:463`.

**Parent scenario:** weblate-scenario-1

**Full parent wording:** **Editable, durable plurals (desktop core).** Import a PO with English singular/plural sources and an Arabic `Plural-Forms` header plus six distinct `msgstr[N]` values. Edit all six forms through the product, close and reopen the project, export, and parse with GNU gettext tooling. Pass only if every edited form survives, the formula/header remains valid, progress counts the translated unit correctly, and no form falls back silently to a scalar target. Repeat with initially empty forms. This directly probes `po.rs:191`, `:217`, and `:463`.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-scenario-2-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L13. **Proposed primary:** L03. **Support:** L05,L10.

**Dependencies:** QA and review transition

**Exact source wording:**

**Schema-preserving software round trips (desktop core).** Import a Chrome messages JSON containing `message`, `description`, and placeholder metadata, plus a separate nested resource with a literal dotted key, number, boolean, and array.

**Parent scenario:** weblate-scenario-2

**Full parent wording:** **Schema-preserving software round trips (desktop core).** Import a Chrome messages JSON containing `message`, `description`, and placeholder metadata, plus a separate nested resource with a literal dotted key, number, boolean, and array. Change exactly one translatable string; export. Pass if the application schema and untouched values/types remain intact and the diff contains only the intended translation. Then add explicit fixtures for any advertised i18next/ARB/Format.JS variants. Current flatten/rebuild code predicts failures; parser enum names cannot substitute for these fixtures.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-scenario-2-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L13. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Change exactly one translatable string; export.

**Parent scenario:** weblate-scenario-2

**Full parent wording:** **Schema-preserving software round trips (desktop core).** Import a Chrome messages JSON containing `message`, `description`, and placeholder metadata, plus a separate nested resource with a literal dotted key, number, boolean, and array. Change exactly one translatable string; export. Pass if the application schema and untouched values/types remain intact and the diff contains only the intended translation. Then add explicit fixtures for any advertised i18next/ARB/Format.JS variants. Current flatten/rebuild code predicts failures; parser enum names cannot substitute for these fixtures.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-scenario-2-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L13. **Proposed primary:** L08. **Support:** L02,L03,L13.

**Dependencies:** preserved document and variants

**Exact source wording:**

Pass if the application schema and untouched values/types remain intact and the diff contains only the intended translation.

**Parent scenario:** weblate-scenario-2

**Full parent wording:** **Schema-preserving software round trips (desktop core).** Import a Chrome messages JSON containing `message`, `description`, and placeholder metadata, plus a separate nested resource with a literal dotted key, number, boolean, and array. Change exactly one translatable string; export. Pass if the application schema and untouched values/types remain intact and the diff contains only the intended translation. Then add explicit fixtures for any advertised i18next/ARB/Format.JS variants. Current flatten/rebuild code predicts failures; parser enum names cannot substitute for these fixtures.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-scenario-2-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L13. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Then add explicit fixtures for any advertised i18next/ARB/Format.JS variants.

**Parent scenario:** weblate-scenario-2

**Full parent wording:** **Schema-preserving software round trips (desktop core).** Import a Chrome messages JSON containing `message`, `description`, and placeholder metadata, plus a separate nested resource with a literal dotted key, number, boolean, and array. Change exactly one translatable string; export. Pass if the application schema and untouched values/types remain intact and the diff contains only the intended translation. Then add explicit fixtures for any advertised i18next/ARB/Format.JS variants. Current flatten/rebuild code predicts failures; parser enum names cannot substitute for these fixtures.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-scenario-2-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 2

**Accountable rival lead:** L13. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

Current flatten/rebuild code predicts failures; parser enum names cannot substitute for these fixtures.

**Parent scenario:** weblate-scenario-2

**Full parent wording:** **Schema-preserving software round trips (desktop core).** Import a Chrome messages JSON containing `message`, `description`, and placeholder metadata, plus a separate nested resource with a literal dotted key, number, boolean, and array. Change exactly one translatable string; export. Pass if the application schema and untouched values/types remain intact and the diff contains only the intended translation. Then add explicit fixtures for any advertised i18next/ARB/Format.JS variants. Current flatten/rebuild code predicts failures; parser enum names cannot substitute for these fixtures.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-scenario-3-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L13. **Proposed primary:** L13. **Support:** L02,L08,L10.

**Dependencies:** team and automation boundary

**Exact source wording:**

**Reliable upstream localization loop (local Git integration; optional on-premise automation).** Use a local bare repository as origin and two clones.

**Parent scenario:** weblate-scenario-3

**Full parent wording:** **Reliable upstream localization loop (local Git integration; optional on-premise automation).** Use a local bare repository as origin and two clones. Import baseline `en.json`/`ja.json`; upstream adds one key, edits one source, and removes one key while HouseCat has one pending target edit. Refresh through the product. Pass if keys reconcile, changed sources receive review treatment, obsolete handling is explicit, and the pending edit survives. Publish to a translation branch; validate its diff. A separately configured on-premise GitLab instance should receive a merge request if that integration is claimed. No public cloud is necessary.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-scenario-3-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L13. **Proposed primary:** L08. **Support:** L02,L03,L13.

**Dependencies:** preserved document and variants

**Exact source wording:**

Import baseline `en.json`/`ja.json`; upstream adds one key, edits one source, and removes one key while HouseCat has one pending target edit.

**Parent scenario:** weblate-scenario-3

**Full parent wording:** **Reliable upstream localization loop (local Git integration; optional on-premise automation).** Use a local bare repository as origin and two clones. Import baseline `en.json`/`ja.json`; upstream adds one key, edits one source, and removes one key while HouseCat has one pending target edit. Refresh through the product. Pass if keys reconcile, changed sources receive review treatment, obsolete handling is explicit, and the pending edit survives. Publish to a translation branch; validate its diff. A separately configured on-premise GitLab instance should receive a merge request if that integration is claimed. No public cloud is necessary.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-scenario-3-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L13. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

Refresh through the product.

**Parent scenario:** weblate-scenario-3

**Full parent wording:** **Reliable upstream localization loop (local Git integration; optional on-premise automation).** Use a local bare repository as origin and two clones. Import baseline `en.json`/`ja.json`; upstream adds one key, edits one source, and removes one key while HouseCat has one pending target edit. Refresh through the product. Pass if keys reconcile, changed sources receive review treatment, obsolete handling is explicit, and the pending edit survives. Publish to a translation branch; validate its diff. A separately configured on-premise GitLab instance should receive a merge request if that integration is claimed. No public cloud is necessary.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-scenario-3-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L13. **Proposed primary:** L10. **Support:** L02,L03,L13.

**Dependencies:** QA and review transition

**Exact source wording:**

Pass if keys reconcile, changed sources receive review treatment, obsolete handling is explicit, and the pending edit survives.

**Parent scenario:** weblate-scenario-3

**Full parent wording:** **Reliable upstream localization loop (local Git integration; optional on-premise automation).** Use a local bare repository as origin and two clones. Import baseline `en.json`/`ja.json`; upstream adds one key, edits one source, and removes one key while HouseCat has one pending target edit. Refresh through the product. Pass if keys reconcile, changed sources receive review treatment, obsolete handling is explicit, and the pending edit survives. Publish to a translation branch; validate its diff. A separately configured on-premise GitLab instance should receive a merge request if that integration is claimed. No public cloud is necessary.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-scenario-3-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L13. **Proposed primary:** L13. **Support:** L02,L08,L10.

**Dependencies:** team and automation boundary

**Exact source wording:**

Publish to a translation branch; validate its diff.

**Parent scenario:** weblate-scenario-3

**Full parent wording:** **Reliable upstream localization loop (local Git integration; optional on-premise automation).** Use a local bare repository as origin and two clones. Import baseline `en.json`/`ja.json`; upstream adds one key, edits one source, and removes one key while HouseCat has one pending target edit. Refresh through the product. Pass if keys reconcile, changed sources receive review treatment, obsolete handling is explicit, and the pending edit survives. Publish to a translation branch; validate its diff. A separately configured on-premise GitLab instance should receive a merge request if that integration is claimed. No public cloud is necessary.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-scenario-3-6

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L13. **Proposed primary:** L11. **Support:** L02,L09,L12.

**Dependencies:** UI and session commands

**Exact source wording:**

A separately configured on-premise GitLab instance should receive a merge request if that integration is claimed.

**Parent scenario:** weblate-scenario-3

**Full parent wording:** **Reliable upstream localization loop (local Git integration; optional on-premise automation).** Use a local bare repository as origin and two clones. Import baseline `en.json`/`ja.json`; upstream adds one key, edits one source, and removes one key while HouseCat has one pending target edit. Refresh through the product. Pass if keys reconcile, changed sources receive review treatment, obsolete handling is explicit, and the pending edit survives. Publish to a translation branch; validate its diff. A separately configured on-premise GitLab instance should receive a merge request if that integration is claimed. No public cloud is necessary.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-scenario-3-7

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 3

**Accountable rival lead:** L13. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

No public cloud is necessary.

**Parent scenario:** weblate-scenario-3

**Full parent wording:** **Reliable upstream localization loop (local Git integration; optional on-premise automation).** Use a local bare repository as origin and two clones. Import baseline `en.json`/`ja.json`; upstream adds one key, edits one source, and removes one key while HouseCat has one pending target edit. Refresh through the product. Pass if keys reconcile, changed sources receive review treatment, obsolete handling is explicit, and the pending edit survives. Publish to a translation branch; validate its diff. A separately configured on-premise GitLab instance should receive a merge request if that integration is claimed. No public cloud is necessary.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-scenario-4-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L13. **Proposed primary:** L02. **Support:** L03,L10.

**Dependencies:** mutation and operation receipt

**Exact source wording:**

**Conflict recovery without silent loss (desktop core).** Starting from the same base, make different translations to one key in two branches and different nonconflicting changes to another key.

**Parent scenario:** weblate-scenario-4

**Full parent wording:** **Conflict recovery without silent loss (desktop core).** Starting from the same base, make different translations to one key in two branches and different nonconflicting changes to another key. Merge in HouseCat. Pass if the product displays base/local/incoming values, preserves nonconflicting edits, lets the translator choose or combine the conflict, supports abort, and creates a resolved commit with no conflict markers. A CLI merge returning `Conflict` alone fails this gate. Add a stale-save case with two clients reading the same revision; the second save must detect the stale version rather than silently replace the first.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-scenario-4-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L13. **Proposed primary:** L13. **Support:** L02,L08,L10.

**Dependencies:** team and automation boundary

**Exact source wording:**

Merge in HouseCat.

**Parent scenario:** weblate-scenario-4

**Full parent wording:** **Conflict recovery without silent loss (desktop core).** Starting from the same base, make different translations to one key in two branches and different nonconflicting changes to another key. Merge in HouseCat. Pass if the product displays base/local/incoming values, preserves nonconflicting edits, lets the translator choose or combine the conflict, supports abort, and creates a resolved commit with no conflict markers. A CLI merge returning `Conflict` alone fails this gate. Add a stale-save case with two clients reading the same revision; the second save must detect the stale version rather than silently replace the first.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-scenario-4-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L13. **Proposed primary:** L02. **Support:** L03,L10.

**Dependencies:** mutation and operation receipt

**Exact source wording:**

Pass if the product displays base/local/incoming values, preserves nonconflicting edits, lets the translator choose or combine the conflict, supports abort, and creates a resolved commit with no conflict markers.

**Parent scenario:** weblate-scenario-4

**Full parent wording:** **Conflict recovery without silent loss (desktop core).** Starting from the same base, make different translations to one key in two branches and different nonconflicting changes to another key. Merge in HouseCat. Pass if the product displays base/local/incoming values, preserves nonconflicting edits, lets the translator choose or combine the conflict, supports abort, and creates a resolved commit with no conflict markers. A CLI merge returning `Conflict` alone fails this gate. Add a stale-save case with two clients reading the same revision; the second save must detect the stale version rather than silently replace the first.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-scenario-4-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L13. **Proposed primary:** L02. **Support:** L03,L10.

**Dependencies:** mutation and operation receipt

**Exact source wording:**

A CLI merge returning `Conflict` alone fails this gate.

**Parent scenario:** weblate-scenario-4

**Full parent wording:** **Conflict recovery without silent loss (desktop core).** Starting from the same base, make different translations to one key in two branches and different nonconflicting changes to another key. Merge in HouseCat. Pass if the product displays base/local/incoming values, preserves nonconflicting edits, lets the translator choose or combine the conflict, supports abort, and creates a resolved commit with no conflict markers. A CLI merge returning `Conflict` alone fails this gate. Add a stale-save case with two clients reading the same revision; the second save must detect the stale version rather than silently replace the first.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-scenario-4-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 4

**Accountable rival lead:** L13. **Proposed primary:** L02. **Support:** L03,L10.

**Dependencies:** mutation and operation receipt

**Exact source wording:**

Add a stale-save case with two clients reading the same revision; the second save must detect the stale version rather than silently replace the first.

**Parent scenario:** weblate-scenario-4

**Full parent wording:** **Conflict recovery without silent loss (desktop core).** Starting from the same base, make different translations to one key in two branches and different nonconflicting changes to another key. Merge in HouseCat. Pass if the product displays base/local/incoming values, preserves nonconflicting edits, lets the translator choose or combine the conflict, supports abort, and creates a resolved commit with no conflict markers. A CLI merge returning `Conflict` alone fails this gate. Add a stale-save case with two clients reading the same revision; the second save must detect the stale version rather than silently replace the first.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-scenario-5-1

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L13. **Proposed primary:** L10. **Support:** L02,L03,L13.

**Dependencies:** QA and review transition

**Exact source wording:**

**Enforced review on an optional on-premise team service.** Create translator, Japanese reviewer, and administrator identities.

**Parent scenario:** weblate-scenario-5

**Full parent wording:** **Enforced review on an optional on-premise team service.** Create translator, Japanese reviewer, and administrator identities. Translator proposes a change; attempts direct approval through both UI and API; reviewer approves. Pass if unauthorized approval is rejected, approved-string edits follow an explicit review policy, attribution is recorded, and stale simultaneous updates are rejected or reconciled. Keep independent local projects usable without this service. Personal reviewed/approved labels can remain valid desktop behavior without claiming this stronger gate. ICU syntax validation is the next core correctness gate: use nested plural/select messages, deliberately remove `other`, change an argument type, and unbalance braces; require actionable diagnostics while accepting valid target-language selector differences. It should accompany any advertised ARB/Format.JS support.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-scenario-5-2

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L13. **Proposed primary:** L10. **Support:** L02,L03,L13.

**Dependencies:** QA and review transition

**Exact source wording:**

Translator proposes a change; attempts direct approval through both UI and API; reviewer approves.

**Parent scenario:** weblate-scenario-5

**Full parent wording:** **Enforced review on an optional on-premise team service.** Create translator, Japanese reviewer, and administrator identities. Translator proposes a change; attempts direct approval through both UI and API; reviewer approves. Pass if unauthorized approval is rejected, approved-string edits follow an explicit review policy, attribution is recorded, and stale simultaneous updates are rejected or reconciled. Keep independent local projects usable without this service. Personal reviewed/approved labels can remain valid desktop behavior without claiming this stronger gate. ICU syntax validation is the next core correctness gate: use nested plural/select messages, deliberately remove `other`, change an argument type, and unbalance braces; require actionable diagnostics while accepting valid target-language selector differences. It should accompany any advertised ARB/Format.JS support.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-scenario-5-3

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L13. **Proposed primary:** L10. **Support:** L02,L03,L13.

**Dependencies:** QA and review transition

**Exact source wording:**

Pass if unauthorized approval is rejected, approved-string edits follow an explicit review policy, attribution is recorded, and stale simultaneous updates are rejected or reconciled.

**Parent scenario:** weblate-scenario-5

**Full parent wording:** **Enforced review on an optional on-premise team service.** Create translator, Japanese reviewer, and administrator identities. Translator proposes a change; attempts direct approval through both UI and API; reviewer approves. Pass if unauthorized approval is rejected, approved-string edits follow an explicit review policy, attribution is recorded, and stale simultaneous updates are rejected or reconciled. Keep independent local projects usable without this service. Personal reviewed/approved labels can remain valid desktop behavior without claiming this stronger gate. ICU syntax validation is the next core correctness gate: use nested plural/select messages, deliberately remove `other`, change an argument type, and unbalance braces; require actionable diagnostics while accepting valid target-language selector differences. It should accompany any advertised ARB/Format.JS support.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-scenario-5-4

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L13. **Proposed primary:** L14. **Support:** L13.

**Dependencies:** team and automation boundary

**Exact source wording:**

Keep independent local projects usable without this service.

**Parent scenario:** weblate-scenario-5

**Full parent wording:** **Enforced review on an optional on-premise team service.** Create translator, Japanese reviewer, and administrator identities. Translator proposes a change; attempts direct approval through both UI and API; reviewer approves. Pass if unauthorized approval is rejected, approved-string edits follow an explicit review policy, attribution is recorded, and stale simultaneous updates are rejected or reconciled. Keep independent local projects usable without this service. Personal reviewed/approved labels can remain valid desktop behavior without claiming this stronger gate. ICU syntax validation is the next core correctness gate: use nested plural/select messages, deliberately remove `other`, change an argument type, and unbalance braces; require actionable diagnostics while accepting valid target-language selector differences. It should accompany any advertised ARB/Format.JS support.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-scenario-5-5

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L13. **Proposed primary:** L10. **Support:** L02,L03,L13.

**Dependencies:** QA and review transition

**Exact source wording:**

Personal reviewed/approved labels can remain valid desktop behavior without claiming this stronger gate.

**Parent scenario:** weblate-scenario-5

**Full parent wording:** **Enforced review on an optional on-premise team service.** Create translator, Japanese reviewer, and administrator identities. Translator proposes a change; attempts direct approval through both UI and API; reviewer approves. Pass if unauthorized approval is rejected, approved-string edits follow an explicit review policy, attribution is recorded, and stale simultaneous updates are rejected or reconciled. Keep independent local projects usable without this service. Personal reviewed/approved labels can remain valid desktop behavior without claiming this stronger gate. ICU syntax validation is the next core correctness gate: use nested plural/select messages, deliberately remove `other`, change an argument type, and unbalance braces; require actionable diagnostics while accepting valid target-language selector differences. It should accompany any advertised ARB/Format.JS support.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-scenario-5-6

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L13. **Proposed primary:** L03. **Support:** L05,L10.

**Dependencies:** QA and review transition

**Exact source wording:**

ICU syntax validation is the next core correctness gate: use nested plural/select messages, deliberately remove `other`, change an argument type, and unbalance braces; require actionable diagnostics while accepting valid target-language selector differences.

**Parent scenario:** weblate-scenario-5

**Full parent wording:** **Enforced review on an optional on-premise team service.** Create translator, Japanese reviewer, and administrator identities. Translator proposes a change; attempts direct approval through both UI and API; reviewer approves. Pass if unauthorized approval is rejected, approved-string edits follow an explicit review policy, attribution is recorded, and stale simultaneous updates are rejected or reconciled. Keep independent local projects usable without this service. Personal reviewed/approved labels can remain valid desktop behavior without claiming this stronger gate. ICU syntax validation is the next core correctness gate: use nested plural/select messages, deliberately remove `other`, change an argument type, and unbalance braces; require actionable diagnostics while accepting valid target-language selector differences. It should accompany any advertised ARB/Format.JS support.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

## weblate-scenario-5-7

- [ ] Independently match the full source requirement.
- [ ] Complete its applicable predeclared metric comparisons; record parity at ceilings and separately measured advantages.

**User job:** Acceptance scenario 5

**Accountable rival lead:** L13. **Proposed primary:** needs-L00-decision. **Support:** .

**Dependencies:** Coordinator must resolve against the versioned contracts before dispatch.

**Exact source wording:**

It should accompany any advertised ARB/Format.JS support.

**Parent scenario:** weblate-scenario-5

**Full parent wording:** **Enforced review on an optional on-premise team service.** Create translator, Japanese reviewer, and administrator identities. Translator proposes a change; attempts direct approval through both UI and API; reviewer approves. Pass if unauthorized approval is rejected, approved-string edits follow an explicit review policy, attribution is recorded, and stale simultaneous updates are rejected or reconciled. Keep independent local projects usable without this service. Personal reviewed/approved labels can remain valid desktop behavior without claiming this stronger gate. ICU syntax validation is the next core correctness gate: use nested plural/select messages, deliberately remove `other`, change an argument type, and unbalance braces; require actionable diagnostics while accepting valid target-language selector differences. It should accompany any advertised ARB/Format.JS support.

**Evidence required:** Original-application/public-adapter outcome, exact tested commit, fixture provenance, negative/failure controls and independent reviewer; metric protocol and observations from the benchmark registry. No success state is inferred from this checklist.

