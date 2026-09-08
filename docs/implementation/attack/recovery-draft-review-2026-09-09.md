# F2 draft integration review — 2026-09-09

Root reviewed uncommitted F2S/F2N source in their isolated worktrees against
the frozen packets. These are correction requests, not final acceptance of an
immutable candidate. Authors must return semantic commits and test evidence;
root will review the final combined implementation.

1. **Valid missing identities must remain recoverable.** The store's scoped
   latest-propagation check rejects every null file ID. Core discovery resolves
   legacy direct donor/target file identity from current live rows, so deletion
   legitimately yields null. A deleted donor may leave Undo Ready; deleted
   targets yield Conflicted or previously Undone history. Keep mismatching
   nonnull scope invalid and Ready targets nonnull, while accepting documented
   missing legacy identities. Core fixture extension is assigned to L12.
2. **Retained undo must preserve exact restoration proof.** The generic recovered
   undo validator checks receipt shape and revision progression. A retained
   local undo has the original propagation receipt and must additionally prove
   its exact ordered changed subset and restoration before clear/ack. Reuse
   the existing exact undo validation; cover wrong target, wrong restoration
   and empty receipt regressions. Generic historical shape validation cannot
   replace stronger evidence that is already available locally.
3. **Stale completion must not open editing.** Store recovery currently returns
   fulfilled void when selection guards invalidate an attempt. Native recovery
   treats fulfilled void plus its host-only current guard as convergence. The
   store selection token/file may change without changing the native host.
   Require a positive exact-context ready result or distinguish stale completion
   through the shared contract. Add the cross-lane regression; a fulfilled
   promise alone must never turn a stale store attempt into writable ownership.

All three requests were sent to the responsible authors. F2 remains outside
root integration, and restart recovery remains unverified in the native app.
