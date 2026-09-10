# What "complete the attack plan" actually requires

Written 2026-09-10 at integration `ad17190`, so that progress is never mistaken
for completion and so the one genuinely blocked part is visible rather than
discovered late.

## The plan's own completion condition

`docs/rival-parity/ACCEPTANCE.md` closes with a Final release audit, and its
last line is unambiguous: *"Only this full audit can close the goal. Current
test counts and native repair evidence are progress, not rival certification."*

The audit's first item is that **every source requirement and expanded gate has
an independently reviewable outcome on the final integrated tree.**

## Where that stands

Tallied from `docs/competitive/requirements.csv`:

| Recorded outcome | Count |
|---|---:|
| `unassessed` | **424** |
| anything else | 0 |

Every one of the 424 source requirements is `unassessed`. The expanded registry
adds 753 gates and 44 unresolved obligations; `scripts/match_metrics.py`
reports `successful_observations: 0`, `dispatch_ready: false`,
`certification_available: false`.

So: the engineering waves can be finished, and this programme is finishing
them. The *audit* cannot be finished by engineering alone.

## The part that is blocked, and why

Wave E requires comparative measurement against eleven rivals — CafeTran,
Crowdin, memoQ, OmegaT, Phrase, Smartcat, Swordfish, Trados, Transit, Weblate,
Wordfast — with, in the plan's own words, *"lawful rival access, named editions
and equal preparation"*, and evidence recording *"exact rival edition/version/
deployment"* and *"hardware/OS"*.

ACCEPTANCE.md states the consequence directly: *"A unavailable rival license or
machine remains blocked-external for that case and prevents its
certification."*

Most of these are commercial products requiring paid licences, and several
scenarios name a specific application reopening a file — a Trados round trip, a
memoQ return package, opening a DOCX in Word and an ODT in LibreOffice. No
amount of code closes that. It needs licences, machines, and a person to run
them, or an explicit decision from the user to record those cases as
`blocked-external` and certify only what remains.

### Decided 2026-09-11 by Jetha: there are no rival licences

Asked directly which of the eleven rivals were available, the answer was
**none**.

That is the decision this file was waiting for, and it is final unless the
owner revisits it. Every requirement whose match predicate needs observed
behaviour from a rival product, and every scenario needing a rival application
to open a file, is **`blocked-external`** — not unassessed, not failed, and
not closeable by any amount of engineering.

Wave E is therefore closed as far as it can be closed. What remains reachable
without a licence, and what a later agent may legitimately do, is:

- assess requirements whose predicate is about **HouseCat's own** behaviour
  (a job succeeds, a file round-trips, a policy holds), and record those
  outcomes honestly;
- run the independent oracles the programme already has — the SDLXLIFF and
  XLIFF Python oracles, the PO variant validator, the DOCX oracles — because
  those check the artifact, not the rival;
- record everything else as `blocked-external` with the reason, which
  ACCEPTANCE.md explicitly permits and which is an honest terminal state.

What must **not** happen is relabelling a blocked case as matched, or
substituting HouseCat's own test counts for a comparison that was never run.
The plan says so in its own words: *"do not substitute feature counts or
narrative wins."*

This is a fact about the goal, not a reason to stop: everything that is not
blocked continues.

## What is not blocked, and is being worked

| Wave | State |
|---|---|
| A | complete |
| B | complete — B0-B6, joint gate passing |
| C1 | opening slices integrated; substantial lane debt recorded in STATUS.md |
| C2 | started (L06-05 in flight); L07 and L08 not started |
| C3-C6 | not started — 186 requirements across L02, L09, L10, L11, L12 |
| D1-D5 | not started — D2 is a greenfield on-premises team service |
| E | **blocked-external** on rival access, per above |

The 54 requirements the routing proposal could not assign to a lane
(`waves/unrouted-requirements.md`) need a coordinator decision and remain in
the denominator; ACCEPTANCE.md is explicit that unresolved applicability is not
an exclusion.

## The honest summary

The attack plan can be driven to the point where every buildable thing is
built, tested and integrated, and every requirement that can be assessed
without a rival licence has an outcome. It cannot be driven to
"matched/exceeded" certification from this seat, because the plan defines that
state as requiring observed evidence against software this programme does not
have access to.

Anything claiming otherwise would be exactly the substitution the plan warns
against: *"do not substitute feature counts or narrative wins."*
