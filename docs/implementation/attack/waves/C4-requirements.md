# Wave C4 requirement digest — Review

Quoted from the requirements ledger. The CSV remains the authority and a
routing proposal is not coordinator acceptance.

## L10 — Review, LQA, assignments and production workflow (32 requirements)

### cafetran-scenario-4-4 — cafetran
- **User job:** Acceptance scenario 4
- **Source wording:** Add explicitly configured word-part/regex matching with understandable previews and malformed-pattern errors.
- **Match criterion:** Add explicitly configured word-part/regex matching with understandable previews and malformed-pattern errors.

### crowdin-cap-8 — crowdin
- **User job:** Review, assignments and approval authority
- **Source wording:** Review, assignments and approval authority | Standard Crowdin separates translators from proofreaders: translators cannot approve, proofreaders can. **Enterprise** adds configurable workflows with step-specific assignees, permissions and target languages. [Roles](https://support.crowdin.com/roles/), [Enterprise workflows](https://support.crowdin.com/enterprise/workflows/) | **Partial.** Reviewed/approved statuses exist (`crates/housecat-core/src/models/segment.rs:173`; editor controls at `src/components/editor/StatusIndicator.tsx:49`). The write command accepts a status and directly updates the repository (`src-tauri/src/commands/segment.rs:44`). An authenticated role/assignment/approval transition service was not found. Status labels do not establish independent review authority or an Enterprise-style workflow.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### crowdin-scenario-1-3 — crowdin
- **User job:** Acceptance scenario 1
- **Source wording:** A must retain its translation, review state, identity and note
- **Match criterion:** A must retain its translation, review state, identity and note

### crowdin-scenario-1-4 — crowdin
- **User job:** Acceptance scenario 1
- **Source wording:** B must retain a visible previous translation with an explicit review decision
- **Match criterion:** B must retain a visible previous translation with an explicit review decision

### crowdin-scenario-4-2 — crowdin
- **User job:** Acceptance scenario 4
- **Source wording:** Commit an added key, run the local/headless pipeline, translate/review, export, and create the configured delivery branch or review artifact.
- **Match criterion:** Commit an added key, run the local/headless pipeline, translate/review, export, and create the configured delivery branch or review artifact.

### crowdin-scenario-5-2 — crowdin
- **User job:** Acceptance scenario 5
- **Source wording:** Submit a target missing `%s` through desktop and headless interfaces: identical diagnostics must prevent approval/delivery until repaired.
- **Match criterion:** Submit a target missing `%s` through desktop and headless interfaces: identical diagnostics must prevent approval/delivery until repaired.

### crowdin-scenario-5-3 — crowdin
- **User job:** Acceptance scenario 5
- **Source wording:** The translator must not self-approve when separation is configured.
- **Match criterion:** The translator must not self-approve when separation is configured.

### memoq-scenario-3-2 — memoq
- **User job:** Acceptance scenario 3
- **Source wording:** Its preview uses `&t[..30]` (`:124`), which can panic inside a UTF-8 character.
- **Match criterion:** Its preview uses `&t[..30]` (`:124`), which can panic inside a UTF-8 character.

### memoq-scenario-4-3 — memoq
- **User job:** Acceptance scenario 4
- **Source wording:** Preserve this across restart and an offline handoff.
- **Match criterion:** Preserve this across restart and an offline handoff.

### phrase-cap-8 — phrase
- **User job:** In-context document preview
- **Source wording:** In-context document preview | Source/target preview with navigation in both directions; supported formats include HTML, Markdown and Word. Phrase explicitly says rendering is approximate and unsupported formats receive no preview. [Preview](https://support.phrase.com/hc/en-us/articles/5709664002076-In-Context-Preview-TMS) | **Missing rendered document preview in inspected implementation.** Neighbor text is returned at `src-tauri/src/commands/segment.rs:91`; preview settings exist at `src-tauri/src/commands/settings.rs:14`, but searches of editor/components and commands found no mapped document renderer. `src/components/editor/SegmentHistoryPanel.tsx:155` previews revision text, not document layout.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### phrase-cap-9 — phrase
- **User job:** Review stages and change comparison
- **Source wording:** Review stages and change comparison | Ordered workflow stages with assigned linguists, stage-specific TMs and defined propagation; changes pane and export of workflow changes. Edited/confirmed later stages stop lower-stage propagation. [Workflow](https://support.phrase.com/hc/en-us/articles/5709717879324-Workflow-TMS), [tracking changes](https://support.phrase.com/hc/en-us/articles/5709684292764-Tracking-Changes-TMS) | **Partial.** Reviewed/Approved statuses at `crates/housecat-core/src/models/segment.rs:176`; revisions stored and listed at `crates/housecat-core/src/db/revision_repo.rs:130` and `:184`; history panel at `src/components/editor/SegmentHistoryPanel.tsx:7`. No separate stage versions, reviewer assignment, or review-stage propagation policy was found. Revision history is not a structured handoff workflow.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### phrase-scenario-1-4 — phrase
- **User job:** Acceptance scenario 1
- **Source wording:** Acceptance: neither path marks Reviewed or promotes bad content to TM; each issue identifies its rule; correction enables confirmation; an explicit permitted ignore records its reason.
- **Match criterion:** Acceptance: neither path marks Reviewed or promotes bad content to TM; each issue identifies its rule; correction enables confirmation; an explicit permitted ignore records its reason.

### phrase-scenario-4-3 — phrase
- **User job:** Acceptance scenario 4
- **Source wording:** Acceptance: target preview updates, mappings distinguish the duplicate labels, source/target views work, and the preview works disconnected with local assets.
- **Match criterion:** Acceptance: target preview updates, mappings distinguish the duplicate labels, source/target views work, and the preview works disconnected with local assets.

### phrase-scenario-4-5 — phrase
- **User job:** Acceptance scenario 4
- **Source wording:** The existing preview settings and neighbor text do not meet this scenario.
- **Match criterion:** The existing preview settings and neighbor text do not meet this scenario.

### smartcat-cap-7 — smartcat
- **User job:** AI-assisted review
- **Source wording:** AI-assisted review | A Reviewer Coworker can be assigned a Review task, suggest corrections, confirm segments, and expose changes in Revisions. This is documented workflow, not independent proof of accuracy or labor savings. [AI Reviewer](https://help.smartcat.com/ai-reviewer-agents/) | **Partial building blocks, dedicated reviewer unverified:** translation revisions store prompt/source metadata (`crates/housecat-core/src/db/revision_repo.rs:94`, `:130`); batch code generates translations (`src/lib/batchTranslationApi.ts:267`). No assigned reviewer stage, reviewer acceptance workflow, or quality measurement was established. Translation/chat access alone does not establish reviewer parity.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### smartcat-cap-8 — smartcat
- **User job:** Human handoff and permissions
- **Source wording:** Human handoff and permissions | Managers configure stages/deadlines and assign document segment ranges; split assignments prevent editing other assignees' ranges. [Manager workflow](https://help.smartcat.com/manager-basic-workflow-in-smartcat/) | **Partial:** status enums (`crates/housecat-core/src/models/segment.rs:173`), locking (`src-tauri/src/commands/segment.rs:77`) and Git checkpoints (`src-tauri/src/commands/git.rs:75`) exist. The inspected project/segment schema (`crates/housecat-core/src/db/schema.rs:141`, `:179`) and commands do not establish stage owners, identity-based range permissions, or concurrent reviewer handoff.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### smartcat-cap-9 — smartcat
- **User job:** Comments and revision evidence
- **Source wording:** Comments and revision evidence | Segment/document comments support communication; the editor exposes who changed text and when. [Comments](https://help.smartcat.com/interact-with-comments/), [Editor guide](https://help.smartcat.com/editor-functionalities-overview/) | **Partial:** notes persist through `src-tauri/src/commands/segment.rs:114`; revision creation occurs on changed target text (`crates/housecat-core/src/db/segment_repo.rs:193`). `SegmentNote` has optional author (`models/segment.rs:275`), but the add-note command supplies no user identity. Authenticated discussion, notifications and reviewer accountability are not established by these fields.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### smartcat-scenario-4-3 — smartcat
- **User job:** Acceptance scenario 4
- **Source wording:** Run an explicit review action that records suggested edits separately, identifies model/prompt provenance, and lets the human accept or reject each change before final approval.
- **Match criterion:** Run an explicit review action that records suggested edits separately, identifies model/prompt provenance, and lets the human accept or reject each change before final approval.

### smartcat-scenario-4-6 — smartcat
- **User job:** Acceptance scenario 4
- **Source wording:** Smartcat documents configurable engine routing and assigned AI review, but its quality and efficiency claims remain unevaluated. [AI profiles](https://help.smartcat.com/ai-translation-profiles-configuring-linguistic-assets-and-translation-engines/), [AI Reviewer](https://help.smartcat.com/ai-reviewer-agents/).
- **Match criterion:** Smartcat documents configurable engine routing and assigned AI review, but its quality and efficiency claims remain unevaluated. [AI profiles](https://help.smartcat.com/ai-translation-profiles-configuring-linguistic-assets-and-translation-engines/), [AI Reviewer](https://help.smartcat.com/ai-reviewer-agents/).

### smartcat-scenario-5-3 — smartcat
- **User job:** Acceptance scenario 5
- **Source wording:** Specify and test an explicit policy for comments, tracked changes, fields and unsupported objects.
- **Match criterion:** Specify and test an explicit policy for comments, tracked changes, fields and unsupported objects.

### swordfish-scenario-5-4 — swordfish
- **User job:** Acceptance scenario 5
- **Source wording:** Apply any intended master/client export policy at every interface; this review does not establish comprehensive enforcement.
- **Match criterion:** Apply any intended master/client export policy at every interface; this review does not establish comprehensive enforcement.

### trados-cap-10 — trados
- **User job:** Professional review delivery
- **Source wording:** Professional review delivery | Studio training explicitly covers review with tracked changes and comments inside and outside Studio. [Official review training](https://www.trados.com/training/elearning/). | `crates/housecat-core/src/models/segment.rs:273` models notes and `:176` onward has review statuses; `src/components/editor/SegmentHistoryPanel.tsx:517` restores revisions. Shared file projection drops notes/state (`parser/mod.rs:143`). Searches found no bilingual external-review export/import implementation. | **Partial.** Internal history is useful but is not reviewer-visible tracked changes or a reconciled external-review deliverable.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### trados-cap-9 — trados
- **User job:** Editor ergonomics and preview
- **Source wording:** Editor ergonomics and preview | Desktop has QuickPlace tag insertion, confirm-to-TM and translation preview/native view. [Official workflow](https://www.trados.com/media/de/images/translate-file-in-10-easy-steps-2022-rws-en-1_tcm235-213936.pdf). | `src/components/editor/TargetEditor.tsx:81` inserts missing tags and `:214` handles F8; `SegmentHistoryPanel.tsx:489` provides history/restoration. | **Partial; preview unverified.** Useful editing controls exist. The inspected editor evidence does not establish rendered document preview, accessibility, IME correctness or large-file smoothness.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### transit-cap-6 — transit
- **User job:** Layout context and preview
- **Source wording:** Layout context and preview | STAR explicitly documents in-context preview and variant comparison. This is a feature claim, not proof every document renders perfectly. [STAR Deutschland, July 2025](https://www.star-deutschland.net/transit-nxt-das-unterschaetzte-cat-tool-das-profis-ueberzeugt/) | **Partial / unverified.** Virtual bilingual segment grid exists (`src/components/editor/SegmentGrid.tsx:632`), but the inspected DOCX path flattens text (`crates/housecat-core/src/parser/docx.rs:35`). No evidence here establishes synchronized native-layout preview.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### transit-scenario-4-3 — transit
- **User job:** Acceptance scenario 4
- **Source wording:** Have a reviewer edit, annotate, approve and return it; require attributed history and explicit acceptance state.
- **Match criterion:** Have a reviewer edit, annotate, approve and return it; require attributed history and explicit acceptance state.

### weblate-cap-8 — weblate
- **User job:** Review states and reviewer authority
- **Source wording:** Review states and reviewer authority | Dedicated reviewer workflow distinguishes translators from reviewers, restricts approval, and accepts suggestions for approved strings. Peer-review voting is separately configurable. [Workflows](https://docs.weblate.org/en/latest/workflows.html#dedicated-reviewers) | **Partial.** `crates/housecat-core/src/models/segment.rs:173` includes reviewed/approved states; `src/components/editor/StatusIndicator.tsx:49` exposes them. `crates/housecat-core/src/db/segment_repo.rs:291` updates status directly. These are useful personal workflow labels; no inspected identity/role authorization enforces an independent reviewer.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity

### weblate-scenario-3-4 — weblate
- **User job:** Acceptance scenario 3
- **Source wording:** Pass if keys reconcile, changed sources receive review treatment, obsolete handling is explicit, and the pending edit survives.
- **Match criterion:** Pass if keys reconcile, changed sources receive review treatment, obsolete handling is explicit, and the pending edit survives.

### weblate-scenario-5-1 — weblate
- **User job:** Acceptance scenario 5
- **Source wording:** **Enforced review on an optional on-premise team service.** Create translator, Japanese reviewer, and administrator identities.
- **Match criterion:** **Enforced review on an optional on-premise team service.** Create translator, Japanese reviewer, and administrator identities.

### weblate-scenario-5-2 — weblate
- **User job:** Acceptance scenario 5
- **Source wording:** Translator proposes a change; attempts direct approval through both UI and API; reviewer approves.
- **Match criterion:** Translator proposes a change; attempts direct approval through both UI and API; reviewer approves.

### weblate-scenario-5-3 — weblate
- **User job:** Acceptance scenario 5
- **Source wording:** Pass if unauthorized approval is rejected, approved-string edits follow an explicit review policy, attribution is recorded, and stale simultaneous updates are rejected or reconciled.
- **Match criterion:** Pass if unauthorized approval is rejected, approved-string edits follow an explicit review policy, attribution is recorded, and stale simultaneous updates are rejected or reconciled.

### weblate-scenario-5-5 — weblate
- **User job:** Acceptance scenario 5
- **Source wording:** Personal reviewed/approved labels can remain valid desktop behavior without claiming this stronger gate.
- **Match criterion:** Personal reviewed/approved labels can remain valid desktop behavior without claiming this stronger gate.

### wordfast-cap-11 — wordfast
- **User job:** Review, preview and handoff
- **Source wording:** Review, preview and handoff | Pro documents bilingual export/import, document previews and chained files. [Help](https://www.wordfast.com/WFP/8.10/Wordfast_Help_Content.htm) | **Missing compared workflow.** `src-tauri/src/commands/file.rs:492` has no bilingual reviewer-document export; no corresponding reviewed-document import or Office/live document preview was found. A source/target grid and notes (`commands/segment.rs:114`) do not establish external review roundtripping.
- **Match criterion:** Equivalent user job and semantics with preserved fidelity
