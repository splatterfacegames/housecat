# A1.  Restore the development and release verification baseline

**Files:** modify `package.json`, `package-lock.json`, `vite.config.ts`, `.gitlab-ci.yml`, `RELEASING.md`; reconcile `src/components/views/WelcomeView.test.tsx`, `src/lib/segmentStatus.test.ts`, `src/stores/editorStore.test.ts`, `src/stores/gitStore.test.ts`, `src/stores/projectStore.test.ts`. Create `tests/e2e/core-workflow.spec.ts`.

- [ ] Reproduce and classify each typecheck failure; inspect missing helper/store responsibilities before choosing correct modules or creating implementations. Do not delete tests merely to turn the gate green.
- [ ] Configure Vitest/Testing Library and real test scripts, repair stale contracts, and add a native-compatible workflow harness with a dedicated fixture database.
- [ ] Update CI to test the whole Rust workspace from its root, run frontend tests, and collect failing logs/artifacts. Reconcile outdated release commands/test counts.
- [ ] Gate: clean install, typecheck, lint, tests, build and create→import→edit→restart→export smoke all pass locally; CI execution is verified when a runner is available. M16; no claim of CI success from YAML alone.


## Global constraints


- HouseCat itself runs entirely on-device or on-premises. No required vendor account, hosted backend, cloud storage, online license check, telemetry or cloud build step to use the installed product.
- Optional user-selected cloud MT/LLM services are allowed. Preserve DeepL, OpenAI, Ollama and compatible-server integrations. Clearly distinguish project custody from data intentionally sent to a selected provider.
- The complete solo CAT workflow works offline. Team collaboration and repository automation can use an administrator-controlled LAN/on-premises server. Cloud infrastructure is never the solution to a missing product workflow.
- Never lose acknowledged edits, silently overwrite conflicting work, truncate an export, discard unrecognized document metadata, or silently convert unsupported constructs. An actionable refusal protects interim users; it does not count as final feature parity.
- Master TM is read-only within project operations; client assets remain distinguishable. Export/merge/retrieval permissions are enforced in shared services and every package route. Owner-authorized local backup/restore is separate from client-facing export.
- Phase boundaries remain explicit human/agent decisions with attribution and rationale. No text-derived heuristic boundary detection. Scoped few-shot retrieval never silently falls back to neutral examples.
- Existing voice-disabled behavior remains compatible unless a documented correctness issue requires change. Review the current context-match bypass explicitly; do not casually alter its locked semantics while fixing another task.
- Use isolated fixture databases, never the default personal database, for tests and benchmarks. Keep client material and credentials out of public fixtures, logs and commits.
- Source existence, a UI label and a passing unit test are separate from end-to-end delivery evidence. No claim of rival absence solely from a failed search.
- All supported desktop platforms need native installer, input-method, accessibility and recovery validation. Pin an explicit supported OS/architecture matrix in A2 rather than treating Tauri configuration as proof.
- This plan supersedes historical cloud-sync plans and historical exclusions of reviewer/team workflows wherever they conflict with the requested competitive scope. It does not authorize unsolicited external messages, purchases, publishing or deployment.
