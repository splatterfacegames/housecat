# Wave A3 independent review: complete archive contract freeze

Reviewed at worktree `B:\housecat\.worktrees\attack-integration`, branch
`integration/attack-plan`. The task named HEAD `cbe6463` (L14-03 packet);
the checkout's actual HEAD is `be9db5b` (CI job cap), which touches no file
read here. Schema 10 is integrated (`SCHEMA_VERSION = 10`, schema.rs:653).
Documents under review: `docs/implementation/attack/archive-inventory-and-ownership.md`
("inventory") and `docs/implementation/attack/archive-successor-contract-proposal.md`
("proposal", prepared from `68d36af`, corrected by `f93d60c`). No code, packet
or proposal was edited; no cargo was run. Line numbers below are from the
files as they exist at this commit.

**Overall verdict: NOT-READY.** Four blockers, each with exact replacement
text so the next revision is mechanical where no product decision is needed.
The full reasoning follows; section 5 lists blockers and lesser amendments.

## 1. Independent checklist (written before reading the proposal's justifications)

Derived from EXECUTION.md A3 (line 15), B3 (line 24), and the ATTACK_PLAN
contract table (lines 57-64: mutation receipt, preserved document, resource
policy). A complete archive contract must settle:

| # | Item | Source | Result |
|---|---|---|---|
| C1 | Exact draft-generation source contexts: identity, binding, lifetime, extraction, failure code | A3 | Settled (proposal 391-477). |
| C2 | Historical asset ownership: what proves a retained generation belongs to P after replacement/deletion, including deleted owners | A3, B3 "owner/draft/provenance relations" | Settled for ordinary assets (479-605) and preserved originals (259-389); ownership *transfer* on `delete_project` is unmodelled (finding N3). |
| C3 | Private/shared history policy: what a project may export of a resource it does not own, after share/revoke/regrant | A3 | Not enforceable as written for `character_card_revisions` (residual (a), section 3). |
| C4 | Registered derived FTS effects: which content table regenerates which FTS table, by what mechanism, verified how | A3 | Not registered (residual (b), section 3). |
| C5 | Cross-process admission and exclusive publication through commit, promotion, durability, activation | B3 | Settled (790-849). Requires new installation storage, explicitly deferred to root (802-803). |
| C6 | Cascade-ownership rollback protocol consistent with the in-flight A2/L14-03 fix | B3, A2 | Contradicts L14-03's acceptance table (finding N2). |
| C7 | Genuinely lossless workspace fallback with repair, not an error | B3 | Candidate descriptors only (919-949); version and codec deferred. Acceptable as a separately packeted contract, but the ambiguous-V1 repair path (357-381 inventory) depends on it. |
| C8 | Failure and roundtrip oracles with unambiguous expected outcomes | A3 "accept all examples" | Two oracle rows are wrong at this commit (961, 972); one worked example (738-746) is wrong. Section 2. |
| C9 | Identity decisions: logical asset, immutable version, document epoch; stable project/file/unit identity | contract table row 1-2 | Settled (25-64). |
| C10 | Presence: restore must satisfy schema 10's `target_present` constraints and triggers | schema 10 | Successor codec settled (731-736); format-2 rule wrong (finding N1). |
| C11 | No quiet schema change beyond schema 10 | A3 | All new relations explicitly unallocated. Two behavioural requirements collide with existing product code (N3, N4). |
| C12 | Collision/reconciliation policy including alternate keys | inventory 446-467 | Settled; `(segment_id, version)` unique index omitted (minor M4). |

## 2. Example-by-example verification

Schema facts used throughout: presence is enforced by table CHECKs on fresh
databases (schema.rs:185, 205, 540, 549, 597, 608) and by six `BEFORE
INSERT/UPDATE ... RAISE(ABORT)` triggers installed by migration 10 on every
database (migrations.rs:982-1043, verified at startup 1142-1148). `tu_fts` is
an FTS5 external-content table over `translation_units` kept current by three
`AFTER` triggers (schema.rs:64-83). `project_character_cards` is
`(project_id, character_card_id)` with both FKs `ON DELETE CASCADE`
(schema.rs:268-274). `character_cards.project_id` is `NOT NULL` with `ON
DELETE CASCADE` to projects (263). `edit_drafts` has no foreign keys at all
(590-610). `operation_dispatches.project_id` cascades on project delete (632).
`operation_dispatch_meta.installed_schema` is `CHECK (= 9)` (648).

| Example (proposal lines) | Consistent with schema at this commit | Internally consistent | Outcome unambiguous | Notes |
|---|---|---|---|---|
| Tagged epoch JSON, DOCX v1 `epoch == generation`, restored path `.housecat/preserved/docx/<file-id>/<epoch>.docx` (35-46) | n/a (new relation) | Yes; member path 668-669 is the archive-side namespace of the same identity | Yes | — |
| Manifest `ProjectManifestNext` and row codec (67-131) | Yes. BLOB `{"blob":hex}` matches `sql_to_json` (project_backup.rs:3458). "Invalid UTF-8 fails" is a stated departure from `from_utf8_lossy` (3457) | Yes | Yes | `dispatch_lineage.installed_schema: 9` matches the CHECK at schema.rs:648. |
| 29 project-content tables + 6 logical relations; five installation tables excluded (135-160) | Yes: 34 ordinary tables = 29 + 5 | Yes | Yes | FTS sentence at 157-158 is the residual (b) gap. |
| `preserved_documents`, `asset_versions`, `operation_project_provenance` field lists (164-181) | n/a | Yes | Yes | — |
| `document_context` variants and the `changes_sha256` transcript (267-303) | Yes. Field order equals `operation_changes` columns (schema.rs:574-585); storage classes NULL/INTEGER/TEXT cover `before_revision INTEGER NULL`, `before_json TEXT NULL` | Yes | Yes | — |
| DOCX reference-oracle fixture (349-374): seven UUIDs `…0001`-`…0007`, fixture `tests/fixtures/docx-source-graph/source-graph.docx`, SHA-256 `33802c8e…6cf918` | Fixture exists; hash recomputed and matches exactly | Yes (P, Q, F, O, E1/G1, E2/G2, G3 = 7 values) | Yes | Depends on operation fixture owners supplying canonical receipts (373-374), stated. |
| DOCX mutation table (376-384) | Yes | Yes | Row 384 ("entire pre-terminal or post-terminal state") is unambiguous only under the snapshot boundary defined at 700-703; acceptable | — |
| `draft_source_contexts` and counterexamples (397-477) | Yes: `(client_id, segment_id)` PK, `generation`, `pending_generation`, `pending_operation_id` exist (schema.rs:590-610); drafts have no FK so orphan retention is possible | Yes; two contexts for one draft row (439) is consistent with the PK | Yes | — |
| `asset_owner_events` / `asset_retention_references` / `project_witness` (486-579) | `link:{project_id,character_card_id}` matches the table shape (schema.rs:268-274). `character_cards.avatar_path` nullable, so `remove_asset` is expressible | **No** for the "direct" witness: 520 says it "must equal the captured non-NULL owner row's `project_id`" but an event has two owner rows and they differ on ownership transfer (project_repo.rs:169-178); see N3 | Partly; see section 3(a) | — |
| Ordinary-asset oracle (594-605) | Yes | Yes | Yes for F and K. The "Q's shared card with a witnessed P link" case is unambiguous for avatars only; card revisions are not covered (section 3(a)) | — |
| History classification algorithm (607-655) | Yes: `CanonicalEditRequest` has no project field (services/edit.rs:38-46); dispatch column/JSON agreement mirrors migrations.rs:691-708; ledger completeness mirrors 794-813 | Yes | Yes | — |
| Limits (659-661) | Match `project_backup.rs:26-35` exactly | Yes | Yes | — |
| Member namespaces and restored paths (666-675) | Format 2 uses `assets/files/<path>` and `assets/avatars/<path>` (project_backup.rs:407-429); successor namespaces are new and generation-qualified | Yes | Yes | — |
| Backup algorithm lease order (698-703) vs "universal order" (822-825) | n/a | Both say admission → catalog → DB; the sentence "Update the backup/writer ordering above accordingly" (825) is a stale instruction with nothing left to update | Yes | Minor M5. |
| Presence codec (731-736) | Yes: integer 0/1, text, `0 ⇒ ''` is exactly what the triggers at migrations.rs:985-1041 accept | Yes | Yes | — |
| **Format 2 rule (738-746)**: "contains no presence column … Lift only archived current segment text … Reject a format-2 row carrying presence" | **No.** At schema 10 the format-2 producer dumps `SELECT *` (project_backup.rs:3427) so every `segments.json` row carries `target_present`; the restore requires every live column (1088-1094) and the manifest records no source schema (360-365). The integrated round-trip test at 4216-4226 passes only because presence is in the archive. | Contradicts 960 (exact pairs must survive) for present-empty rows produced today | No | **Blocker B1.** |
| Restore/destination provenance (766-788) | Yes: `installed_schema` 9 under schema 10 (648); IMMEDIATE transaction; collisions | Yes | Yes | — |
| Admission barrier fixture (876-887) | n/a (new gate) | Yes | Yes | — |
| **Rollback fixture (889-898) and protocol (851-874)** | Cascade set matches schema (segments←project_files, units←TMs, entries←glossaries, revisions/links←cards) | Yes internally | Yes, but **contradicts L14-03** (packet lines 58-61, 81-85, acceptance row 94) | **Blocker B2.** |
| Oracle table row 960 (exact pairs) | Yes | Yes | Yes | — |
| Row 961 "Format 2 never accepts presence injection" | **No** (see 738-746) | — | No | B1. |
| Rows 962-963 (V1 bytes; ledger integrity, singleton stays 9) | Yes (migrations.rs:778-813, schema.rs:648) | Yes | Yes | — |
| Rows 964-970 | Yes | Yes | Yes | 970 "forged sharing" is checkable for avatar events only (3(a)). |
| Row 971 (pause after commit; second process blocked) | Requires the new gate; today `restore_project_to` has no such barrier (project_backup.rs:1251-1273 commits then publishes with only file locks) | Yes | Yes | — |
| **Row 972** "Full cascade graph detects conflict before any deletion; rows/assets/journal survive and admission remains blocked" | — | — | Contradicts L14-03 row 94 ("S1 removed; P, F, S2 remain") | B2. |
| Rows 973-979 | Yes | Yes | Yes | 979 relies on the workspace contract still being candidate-level. |
| Column appendix (992-1022) | **Verified column-by-column against schema.rs**: all 29 field sets match, including `target_present` on `segments` (185), `segment_revisions` (540) and `latest_target_present` on `edit_drafts` (597) | Yes | Yes | Header 987 still says "schema 9 plus L02-05B's three presence additions"; it is now schema 10 at HEAD (M6). |

## 3. Verdicts on the two open residuals

### (a) Shared-card private history (proposal 516-535, 554-555) — verdict: **REJECT as written; exact replacement text supplied**

What the design does specify, and enforceably: a per-(project, owner) event
chain with `sequence` 0..n, `previous_event_id`, and a `shared_card` witness
carrying `before_present/after_present`. "A later grant … must follow a
recorded revocation" (534-535) is checkable from events alone: a `share`
event with `false/true` at sequence > 0 must have predecessor `share`
`true/false`. Avatar generations reachable only through Q-era events are
excluded from P because P's chain has no events in the revoked interval.
That part holds.

What it cannot enforce, and the counterexample:

1. The rule governs `asset_owner_events` (avatar bytes and owner-row
   snapshots) only. The card's actual history lives in
   `character_card_revisions` (schema.rs:279-287), whose inclusion rule is
   inventory line 69: "Include **every** revision of selected cards". A
   revision row carries no project witness and no actor; its only
   discriminator is `created_at`, and inventory 31-32 forbids using
   timestamps as an ownership guess. Nothing recorded can say which
   revisions were "intervening Q-only history".
2. Counterexample. Q owns card K at revision 1. P is linked (event e0,
   `false/true`, `after_row.revision = 1`). P is unlinked (e1,
   `true/false`; `unlink_card_from_project`, character_card_repo.rs:223-258,
   deletes the link, P's speaker links and rework requests). Q saves K twice
   (`save_card_for_project`, 173-219) producing revisions 2 and 3. P is
   re-linked (e2, `false/true`, `after_row.revision = 3`). P is archived.
   Inventory 67-69 selects K and revisions 1, 2, 3; proposal 533-534 says
   revisions 2-3 must not be imported. The design gives no rule and no
   witness to exclude them. The same applies while P is *still revoked* if
   any P `segment_revisions.character_card_id` (schema.rs:542) still names K:
   inventory 67 makes K a required member, K's live row and all revisions
   are Q's current private state, and restoring them inserts a live card,
   which 528 forbids.
3. The product itself grants full history to any linked project:
   `list_character_card_revisions` takes only `card_id`
   (src-tauri/src/commands/character.rs:170-179; repo 281-299), so the
   proposal's "no intervening Q-only history" is stricter than what P can
   read live. There is also no grant producer at all: the only code that
   inserts `project_character_cards` is migration 3 (migrations.rs:409-414);
   the product exposes `unlink_character_card` but no link command. A
   `share false/true` event therefore has no writer today, and pre-existing
   links must open P's chain some other way (554 says `share`, 548 says
   `adopt`; the text does not choose).
4. Ownership transfer is unmodelled: `delete_project` rewrites
   `character_cards.project_id` from Q to an arbitrary other linked project
   (`LIMIT 1`, project_repo.rs:169-178) before the cascade. The inventory's
   "never update their owner" (132) is already false in the product, and no
   `action` in 504 expresses it; the `direct` witness rule (520) does not say
   whether `before_row` or `after_row` is compared.

**Replacement text for lines 530-535** (product-aligned; derivable from
recorded rows alone):

> Membership booleans record the actual before/after link state, with at
> least one true. A new share is false/true, revocation true/false, and
> continuing access true/true. A `share` event with `after_present = true`
> at `sequence > 0` must have as its immediate predecessor a `share` event
> with `after_present = false`; this is the only allowed discontinuity of
> that project's owner-row chain. A link that already exists when this
> relation is introduced opens P's chain with `adopt` carrying a
> `shared_card` witness `true/true`.
>
> Card revisions are not scoped by this chain. For a foreign-owned card,
> `character_cards` and every `character_card_revisions` row are P members
> exactly when a live `project_character_cards (P, card)` row exists in the
> snapshot transaction (this is the product's own visibility rule:
> `list_character_card_revisions` is unscoped). Avatar generations follow
> the event chain: only generations anchored to events whose witness is P
> are P members. If P history (`segment_revisions.character_card_id`,
> `rework_requests.card_id`, `speaker_card_links.card_id`, or a retained P
> event) names a foreign-owned card with no live P link, the complete
> project archive fails `archive_dependency_unavailable`; no owner-row
> snapshot is inserted as a live card and no Q row is imported to satisfy
> the FK.

**Additional text for line 504** (transfer): add `transfer` to the action
list, defined as: `before_row.project_id <> after_row.project_id`, asset
identity unchanged, witness `direct` on `after_row.project_id`, recorded by
the deleting service before `DELETE FROM projects`; the previous owner's
chain ends with this same event referenced as its terminal successor. And
for line 520: "A direct witness must equal `after_row.project_id` when
`after_row` is non-NULL, otherwise `before_row.project_id`."

If root prefers the stricter policy (exclude revisions outside P-witnessed
intervals), it is also derivable from recorded events — bound inclusion by
the `revision` value captured in each P share/revocation event's
`after_row`/`before_row`, since `revision` is monotonic (`current + 1`,
repo 142, 194) — but that changes what a linked project may read versus the
live product and is a root product decision, not a review amendment.

### (b) Registered FTS derived effects (proposal 157-158; inventory 89-90) — verdict: **AMEND, exact text supplied**

The proposal says FTS tables "are derived on project restore" and nothing
else. At this commit the mechanism is fixed by the schema: `tu_fts` is
`content='translation_units', content_rowid='rowid'` and the three triggers
`tu_fts_insert`, `tu_fts_delete`, `tu_fts_update` (schema.rs:72-83) write
into it on every row change. `SCHEMA_SQL` is replayed at every open
(connection.rs:148), so the triggers exist on every admitted database.
Consequences the proposal does not state:

- Restore's `INSERT INTO translation_units` populates `tu_fts` through
  `tu_fts_insert` with the new rowid; no explicit rebuild is needed and an
  additional `'rebuild'` would be workspace-wide and redundant. Rollback's
  `DELETE` fires `tu_fts_delete` with `OLD.source/OLD.target`, which is
  correct only because rollback deletes fingerprint-identical rows.
- The rollback protocol at 854-857 requires enumeration of "trigger writes"
  and that "every affected row must be journal-owned". The FTS shadow rows
  written by `tu_fts_delete` are never journal-owned. Read literally, every
  rollback touching a translation unit returns `restore_rollback_conflict`;
  read loosely, "unknown triggers" (862) becomes a no-op. The six presence
  triggers (migrations.rs:982-1043) are `BEFORE … RAISE(ABORT)` and write
  nothing, but an enumerator must know that too.
- Verification is unspecified. The bundled SQLite (libsqlite3-sys 0.30.1 ⇒
  3.46) supports `INSERT INTO tu_fts(tu_fts) VALUES('integrity-check')`,
  which for an external-content table compares the index against the
  content table; a plain `SELECT count(*) FROM tu_fts` reads the content
  table and proves nothing.

**Replacement text for lines 157-158:**

> FTS state is derived, never a member. The registered derived effects at
> the supported schema are exactly: `translation_units` INSERT/DELETE/UPDATE
> → `tu_fts` (FTS5, `content='translation_units'`, `content_rowid='rowid'`)
> through the triggers `tu_fts_insert`, `tu_fts_delete`, `tu_fts_update`,
> whose definitions must match `SCHEMA_SQL` exactly on the destination
> before the insertion transaction opens (fail closed otherwise). Restore
> inserts content rows only and relies on these triggers; it issues no
> `'rebuild'` and never writes `tu_fts` or its four shadow tables directly.
> The rollback cascade enumerator treats writes by these three triggers as
> registered derived effects that are neither journal-owned nor conflicts,
> and the six `validate_*_target_presence_*` triggers as registered
> non-writing constraints. Any other trigger on a registered table is
> unknown and yields `restore_rollback_conflict`. After publication and
> after every rollback, run `INSERT INTO tu_fts(tu_fts) VALUES
> ('integrity-check')` under the exclusive lease; failure is a restore
> failure, not a warning. Workspace snapshots retain the shadow tables
> byte-for-byte and skip this step.

Corresponding edit to oracle row 972 and fixture 896 ("registered trigger
effect"): name `tu_fts_delete` as the registered effect exercised.

## 4. New findings (not in the prior review)

**N1 — Format-2 presence rule is false at this commit (Blocker B1).** See
table row for 738-746. Two archive populations now share manifest format 2
with no distinguishing field: schema ≤ 9 producers (no `target_present`)
and schema-10 producers (`target_present` present, and present-empty rows
are real user state, cf. STATUS 55-58 backfill rule). "Reject a format-2
row carrying presence" refuses what the integrated product writes;
"lift empty to absent" would silently collapse a schema-10 present-empty
segment. Replacement for lines 740-742:

> Format 2 `segments` rows either all carry `target_present` or none do; a
> mixed table rejects. Without the column, lift current text: empty ⇒
> `("",0)`, nonempty ⇒ `(text,1)`. With the column, validate the exact
> successor pair codec (integer 0/1; `0` requires empty text) and insert it
> unchanged; a format-2 producer at schema 10 emits it because it dumps
> every live column. Format 2 never carries `segment_revisions` or
> `edit_drafts`, so no other presence column is admitted.

And oracle row 961 becomes: "Missing presence in a successor row;
true/"1"/1.0/null; absent/nonempty pair; mixed presence within a format-2
table | Strict successor rejects, zero published result. Format 2 accepts
the column only as an exact pair on every row."

**N2 — Cascade-ownership protocol contradicts L14-03 (Blocker B2).** The
proposal (851-865, 972) requires: any surviving/changed dependent ⇒
`restore_rollback_conflict`, retain *all* rows, admission stays blocked.
L14-03 (frozen at `45d0240`, packet lines 58-61, 81-85) requires: skip the
parent with survivors, keep its journal entry, *continue* removing
everything else; acceptance row 94 expects "S1 removed; P, F, S2 remain".
Both satisfy EXECUTION A2's wording; they cannot both be the rule for the
same journal. The proposal's own sentence "it covers prior interrupted
implementations" (872-873) claims the successor rule for format-2
journals, which L14-03 is about to implement differently. Required text
(insert after line 865):

> Scope: this retain-all rule governs journals written under the admission
> record. A `restore_journal` row with no admission record (format-2
> restores, including those interrupted before this gate existed) is
> recovered under L14-03's survivor-preserving semantics: parents with
> surviving dependents and their journal entries are retained and reported,
> all other restore-owned rows and files are removed in one transaction,
> and successor recovery never re-runs cleanup over the retained survivors.

Oracle row 972 must say "successor journal". Root must confirm this
precedence with the L14-03 owner; it is an explicit cross-packet decision.

**N3 — Ownership transfer and operation deletion in `delete_project`.**
project_repo.rs:169-178 transfers shared cards to an arbitrary linked
project; 182-187 deletes `operations` (and by cascade `operation_changes`,
schema.rs:584) for the project's dispatches. The inventory's "never update
their owner" (132) and "a project deletion must not cascade away … immutable
operation bytes" (424-425) describe a product that does not exist. The
proposal's provenance relation "must survive entity/project deletion"
(646-647) is only coherent if it has no FK to `operations` and records
`request_sha256` without bytes, which is what 175-180 shows — but then
"workspace snapshot retains all original bytes" (964, 979) is untrue for
any project already deleted. The freeze must either (i) state that
`delete_project` changes to retain operation bytes (an L02 service change,
no schema change) or (ii) state that pre-freeze deletions lost those bytes
and provenance for them is `verified_legacy_evidence` at best. Transfer
needs the `transfer` action from 3(a).

**N4 — `share` has no producer; `adopt` vs `share` for existing links.**
Covered in 3(a) item 3; resolved by the replacement text.

**N5 — Presence triggers are `BEFORE` triggers with `RAISE`, so the
proposal's insertion order matters for a subtle reason.** Successor restore
inserts `segments` rows with both columns bound (735). On a v9-migrated
database the table-level CHECK at schema.rs:205 does not exist (migration
adds only `CHECK (IN (0,1))`, migrations.rs:1160-1161); the trigger is the
only guard. The proposal's requirement that trigger definitions be exact
(my (b) text) closes this; without it a destination with a dropped trigger
would accept `("x",0)` from a forged archive.

**N6 — "Validate … at both predecessor and current supported DB schema"
(903-904, inventory 475-476) is not executable as written.** A schema-10
database cannot be validated "at schema 9". Intended meaning is presumably
`validate_dispatch_ledger_data`-equivalent checks (migrations.rs:662-816)
plus presence checks; say so.

## 5. Verdict and required changes

**NOT-READY.** The proposal cannot be frozen at `cbe6463`/`be9db5b`
because its format-2 example and two oracle rows are false against the
integrated schema-10 product, its rollback protocol contradicts a packet
root has already frozen, and its shared-card rule is not enforceable from
recorded events. Each blocker below has exact text; B2 and B3 also need a
recorded root decision.

Blockers:

- **B1** Replace lines 740-742 and oracle row 961 with the format-2
  presence text in N1.
- **B2** Insert the scoping paragraph from N2 after line 865; amend row 972
  to "successor journal"; record the precedence decision with L14-03.
- **B3** Replace lines 530-535 with the shared-card text in 3(a); add
  `transfer` to line 504 and the `direct` witness row rule to line 520.
  Root to confirm product-aligned revision visibility or choose the stricter
  interval rule.
- **B4** Replace lines 157-158 with the FTS registration text in 3(b); name
  `tu_fts_delete` in fixture 896 and row 972.

Lesser amendments (apply in the same revision):

- **M1** N3: state the `delete_project` operation-bytes decision (retain, or
  accept historical loss) and reference the `transfer` action.
- **M2** Line 548 vs 554: pre-existing links open P's chain with `adopt`
  `true/true` (in B3 text).
- **M3** Line 903-904: reword per N6.
- **M4** Line 456-458: add `segment_revisions (segment_id, version)`
  (`idx_sr_segment_version_unique`, migrations.rs:2721-2722) to the
  alternate-key list.
- **M5** Delete the stale sentence at line 825 ("Update the backup/writer
  ordering above accordingly").
- **M6** Lines 3-4 and 987: re-baseline the status header to the integrated
  schema-10 commit; the appendix already matches it.

Accepted without change: identity decisions (25-64), manifest and row codec
(65-131), `document_context` and transcript (267-347), DOCX fixture and
mutation table (349-384, hash verified), draft contexts (391-477),
ordinary-asset event codec apart from B3/M2 (479-605), history
classification (607-655), limits and paths (657-696), backup algorithm
(698-727), successor presence codec (731-736), restore provenance
(766-788), admission barrier (790-849), and the column appendix
(984-1022, verified column-by-column).
