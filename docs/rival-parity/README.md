# HouseCat full rival-parity implementation plan

> **For agentic workers:** Execute frozen packets with independent review checkpoints using the available subagent-driven-development or executing-plans workflow. Do not treat this programme roadmap as an already frozen API design.

**Goal:** Match every relevant capability of all eleven assessed CAT tools, then demonstrate better outcomes across every relevant declared metric family.

**Architecture:** A native desktop product backed by shared Rust services and local storage, with an optional authenticated on-premises collaboration service. User-selected cloud translation providers are permitted; a cloud product backend is not. Translation semantics stay in HouseCat; reusable controls and host functionality go through the shared library.

**Tech stack:** Tauri, React/TypeScript, Rust, SQLite, versioned desktop/CLI/MCP adapters, independent format readers and native-application fixtures.

**Spec:** [ATTACK_PLAN.md](../../ATTACK_PLAN.md) remains the canonical scope and ownership plan. [MATCH_PLAN.md](../../MATCH_PLAN.md) and the [original reports](../competitive/README.md) preserve the assessment baseline. This documentation reorganizes the complete programme for execution; it does not supersede frozen contracts or reduce scope.

## Read in order

1. [Current state and lane recovery](CURRENT_STATE.md): what exists, what was tested, where unfinished work lives.
2. [Execution sequence](EXECUTION.md): dependencies, milestones, single-writer rules and next implementation packets.
3. [Acceptance and superiority](ACCEPTANCE.md): exact proof required before any match/exceed claim.
4. The assigned lane and every linked rival requirement, followed by its detailed frozen packet.

## Complete lane plans

| Lane | Responsibility |
|---|---|
| [L00](lanes/L00.md) | Coordination, contracts, schema allocation and integration |
| [L01](lanes/L01.md) | Complete competitive ledger, corpora and measurements |
| [L02](lanes/L02.md) | No lost work, source reconciliation, exact Undo and versioned edits |
| [L03](lanes/L03.md) | QA correctness and offline language checks |
| [L04](lanes/L04.md) | TM exchange, retrieval, policy and confirmation-to-reuse |
| [L05](lanes/L05.md) | Multilingual terminology lifecycle and recognition |
| [L06](lanes/L06.md) | Bilingual formats and real client-package handback |
| [L07](lanes/L07.md) | Office, publishing and general document target delivery |
| [L08](lanes/L08.md) | Software/game formats, editable plurals and ICU |
| [L09](lanes/L09.md) | Segmentation, alignment and reference reuse |
| [L10](lanes/L10.md) | Review, LQA, assignments and production workflow |
| [L11](lanes/L11.md) | Adversarial native UI, accessibility and productivity |
| [L12](lanes/L12.md) | Voice, narrative/visual context and controlled AI |
| [L13](lanes/L13.md) | On-premises teams, repositories and automation |
| [L14](lanes/L14.md) | Shared-library upstreaming, backup and installation |
| [L15](lanes/L15.md) | Independent acceptance and rival certification |

## Complete rival scope

The Markdown checklists preserve all424 unique source requirement IDs, including55 parent scenarios and their clauses. They are an execution view of the source ledger, not fabricated success observations.

| Rival | Checklist records |
|---|---:|
| [CafeTran](rivals/cafetran.md) |40|
| [Crowdin](rivals/crowdin.md) |51|
| [memoQ](rivals/memoq.md) |35|
| [OmegaT](rivals/omegat.md) |38|
| [Phrase](rivals/phrase.md) |43|
| [Smartcat](rivals/smartcat.md) |44|
| [Swordfish](rivals/swordfish.md) |32|
| [Trados](rivals/trados.md) |33|
| [Transit](rivals/transit.md) |30|
| [Weblate](rivals/weblate.md) |41|
| [Wordfast](rivals/wordfast.md) |37|

These records are distinct from the expanded753 acceptance gates and metric cohorts. Both denominators remain required; the44 unresolved plan records are not exclusions. Edition/deployment caveats travel with the original source ledger and benchmark protocol. Refresh sources when executing comparative measurements, preserving the dated baseline.

## Non-negotiable working rules

- Work in isolated branches from a pinned integration commit; never develop against the old root milestone checkout.
- One owner per shared file/contract. Root serializes Cargo and frontend leases; all processes must be terminal before reusing their output directories.
- Commit reviewable work semantically. Preserve interrupted work explicitly as incomplete before repairing it.
- Every reused cross-app change gets a reviewed shared-library PR, merge, consumer pin/lock update and second-consumer verification where relevant.
- A scoped green test or screenshot cannot certify an entire user job, rival or metric family.
- No permanent exclusion or scope reduction without the user's decision. External access gaps remain visible and cannot become success.

Validate this documentation with `python docs\rival-parity\validate_plan.py` from the repository root. It checks every source ID/wording and local link; it does not certify product behavior.
