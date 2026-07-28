# Design: Voice-Aware MT for HouseCat

**Status:** Design direction (agreed in conversation, 2026-07-18). Implementation begins with
Milestone A (headless core), which is planned at `.omo/plans/milestone-a-headless-core.md`.

**Goal:** Make HouseCat driveable by an LLM without the desktop shell, and make character voice a
first-class, portable asset in machine translation — so a translator can define "bratty," "stuck-up,"
or "humble" as a voice, apply it to the right segments, and get MT that preserves register instead of
flattening it toward a neutral middle.

---

## 1. Why this is worth building

Voice is a genuine gap in MT. DeepL, Google, and general LLMs all flatten register toward a neutral,
polite middle. "Bratty vs. humble vs. stuck-up" is exactly what gets lost. A CAT tool that treats
character voice as a first-class, portable asset is a real differentiator, and it is a surprisingly
natural fit for HouseCat specifically:

- **The MT plumbing already exists.** HouseCat already has an `MtProvider` trait with Ollama and
  LM Studio / OpenAI-compatible implementations. TranslateGemma or Gemma 4 running locally via Ollama
  slots into that abstraction with a new prompt-template layer, not a new subsystem. Local inference
  also matches the translator-sovereignty philosophy — voice cards and TMs never leave the machine.
- **SillyTavern cards are a smart format choice.** The V2 card spec is a de-facto standard with a
  huge existing library of authored characters; adoption friction is near zero. Parsing is just JSON.
- **The real moat is the TM synergy.** The best few-shot examples for "translate this line in this
  character's voice" are that character's *previous approved translations* — which HouseCat already
  stores. TM-as-voice-memory is something generic chat-with-an-LLM workflows cannot replicate.

---

## 2. The core insight: voice is a function of (character, narrative position)

A naive model assigns one voice card per character. That model breaks on the first real test case:
**Tokimeki Memorial 4's Miyako**, who goes through three separate personality shifts across the story.

The right abstraction is that **voice is a function of (character, narrative position), not of
character alone.** Concretely:

- A *character* entity owns N *phases*, each phase with its own voice spec.
- Notably, the SillyTavern ecosystem already handles exactly this by shipping variant cards —
  "Miyako (normal)", "Miyako (yandere)" — so phases can literally be separate cards imported and
  bound to the same character entity. No new authoring format is needed.
- Phase assignment is a boundary-marking problem: the translator (or the driving LLM, headlessly)
  marks phase transition points at chapter/scene/segment ranges. For game scripts, the parser can
  auto-populate *speaker* from script metadata, but *phase* boundaries are a narrative judgment —
  that must stay an explicit human/agent decision, not heuristic detection. Heuristic phase-detection
  will drift and silently poison translations.

### The payoff: voice-scoped TM matching

This is the genuinely novel CAT feature hiding in the Miyako example. A 100% match from phase-1
Miyako must not auto-apply to phase-3 Miyako — same words, completely wrong voice. So the match
hierarchy gains a voice dimension:

- Exact matches win only within the same `(character, phase)` scope.
- Few-shot examples for the voice pass are pulled from the TM filtered by the same scope.
- The TM stops being a flat corpus and becomes a per-character-per-arc voice memory.

No existing CAT tool does this, because none of them model voice at all.

### Caveat

Discrete phases model Tokimeki Memorial 4 fine. Some writing has gradual voice slides rather than
clean breaks. Don't engineer for that now — discrete phases with explicit boundaries cover the real
cases, and a gradual slide can be approximated with an extra "transition" phase if a translator
actually needs it.

---

## 3. Translation pipeline: single-stage vs. two-stage

Two architectural shapes, both worth supporting:

### Two-stage (translate-then-transcreate)
1. **Stage 1 — base translation.** A literal/semantic translation (TranslateGemma or Gemma 4).
2. **Stage 2 — voice pass.** A persona-conditioned rewrite using the phase-specific voice spec +
   same-phase TM few-shot pairs.

Benefits:
- The stage-1 output is a **semantic anchor** that constrains the voice pass — the main defense
  against persona-model drift and hallucinated flair (the classic failure mode of persona-prompted
  translation). Translate-then-transcreate is how game localization pipelines already handle this
  with humans.
- **Cacheability.** Re-run the voice pass (different card, tweaked voice spec, regenerated samples)
  without paying for re-translation; QA each stage independently.
- **Model swap per stage.** When Gemma 5 lands, upgrade one stage without revalidating the other.

### Single-stage (one model does both)
If Gemma 4 is genuinely better at translation than TranslateGemma (per the Gemma team), a single
Gemma-4 call with a distilled voice spec + few-shot pairs may win on simplicity and latency.

### Architectural decision
Treat both as **config, not as a fork in the road.** Build a "voice pipeline" abstraction with
pluggable stages. Default to whatever empirically wins on a held-out voice-eval set; don't bake the
choice into the data model.

---

## 4. On TranslateGemma vs. persona-following (honest tension)

TranslateGemma is tuned for translation quality, not for following big persona prompts — dumping a
raw character card into it may dilute its specialization. Expected pattern that should be validated
empirically before committing:

- **Distill** the card into a compact voice spec (register, formality, quirks, 2–3 sample lines)
  rather than injecting the raw card.
- **Use TM-derived few-shot pairs** as the primary voice signal, with the distilled spec as
  conditioning.
- Measure with an LLM-as-judge voice-eval harness, not just BLEU.

---

## 5. TM consistency policy

Voice fights TM consistency. Explicit policy:

1. **102%/101% context matches** still win as-is (they are by construction in-voice).
2. **100% exact matches** win only within the same `(character, phase)` scope; cross-scope exact
   matches downgrade to fuzzy and trigger a voice-aware re-translation.
3. **Fuzzy / no-match** segments go through the voice pipeline.
4. **Voice-consistency QA pass** (LLM-as-judge) flags drift on confirmed segments.

---

## 6. Three-milestone structure

### Milestone A — Headless core (planned, in progress)
Extract a tauri-free `housecat-core` library crate from the existing backend, keep the Tauri app as
a thin shell over it, and add a `housecat-headless` binary exposing the same functionality via CLI
(JSON in/out) and an MCP server over stdio. This makes HouseCat driveable by Claude and other LLM
agents with zero custom client work.

- **Plan:** `.omo/plans/milestone-a-headless-core.md`
- **Survey verdict:** small-to-medium refactor. 9 of 11 modules are already tauri-free; state is one
  `Arc<Database>`; exactly three runtime touchpoints need decoupling (watcher `AppHandle` emission,
  `import_tmx` progress events, two `tauri::async_runtime` calls in secrets.rs).
- **Non-goal here:** no voice work, no schema changes, no frontend changes.

### Milestone B — Voice model + speaker attribution
- `characters` and `character_phases` tables (per project); phase = SillyTavern card + distilled
  voice spec; segments gain `speaker_id` + `phase_id`.
- Parser support for extracting speaker tags from game script / VN formats.
- Phase boundary marking as an explicit translator/agent decision (UI + headless tool).
- Voice-scoped TM matching: exact matches win only within `(character, phase)` scope; few-shot
  pulls filtered by scope.
- Groundwork already exists: `src-tauri/src/character/` module with file-based cards in
  `.housecat/characters/`, `CharacterVoiceProfile` (formality, speech_patterns, pronouns,
  sentence_endings, notes), `example_segment_ids` on each card (the TM-few-shot linkage is already
  anticipated), plus `analyze_character_voice`, `get_voice_analysis_prompt`, a versioned prompt
  system with `render_prompt`, and `project_context.rs`.

### Milestone C — Voice-aware MT pipeline
- `MtProvider` extension or a new `VoicePipeline` abstraction with pluggable stages (single-stage
  Gemma 4, two-stage TranslateGemma → Gemma-IT, etc.).
- Distilled voice spec injection + TM-derived few-shot retrieval (voice-scoped).
- Multi-stage caching (stage-1 base translation cached, voice pass re-runnable).
- Voice-consistency QA pass (LLM-as-judge).
- Empirical comparison: TranslateGemma single-stage vs. two-stage vs. Gemma-4 single-stage on a
  held-out voice-eval set.

---

## 7. Hard problems, honestly stated

1. **Speaker attribution is the real product problem.** A voice card is useless unless the system
   knows *which character speaks a given segment*. That means a segment→speaker concept in the data
   model and parser support for extracting speaker tags. The MT call is easy; this mapping is where
   the work lives.
2. **Phase boundary detection must stay explicit.** Heuristic phase-detection will drift and silently
   poison translations. Boundaries are a narrative judgment — human or agent, never auto-detected.
3. **Persona-following vs. translation-tuning is a real tension.** TranslateGemma may not follow big
   persona prompts well; Gemma-IT may be weaker at pure translation. Validate empirically; build the
   pipeline so the choice is config, not architecture.
4. **Voice evaluation is subjective.** Need at least a human eval harness or LLM-as-judge loop; BLEU
   won't measure "bratty enough."
5. **Headless ≠ "run Tauri without a window."** The clean path is the workspace split in Milestone A
   (`housecat-core` lib + `housecat` Tauri shell + `housecat-headless` binary). Tauri itself wants a
   webview; do not try to make the Tauri app headless.

---

## 8. What's already built (don't redo)

From the codebase survey (2026-07-18):

- `src-tauri/src/character/mod.rs` — file-based character card storage in
  `.housecat/characters/{group-slug}/{name-shortid}.json`, with `CharacterVoiceProfile`
  (formality, speech_patterns, pronouns, sentence_endings, notes), `vocabulary_notes`, and
  `example_segment_ids` (the TM-few-shot linkage).
- `src-tauri/src/project_context.rs` — project-level metadata/guidelines.
- Text analysis commands: `analyze_character_voice`, `get_voice_analysis_prompt`,
  `suggest_tm_entries`, `analyze_translation_consistency`.
- Versioned prompt system: `create_prompt`, `update_prompt`, `render_prompt`, `get_prompt_versions`.
- `mt/provider.rs` — tauri-free `MtProvider` trait with DeepL, OpenAI, Ollama, OpenAI-compatible
  implementations; providers constructed per-call from plain args.
- Dual-TM system (Master/Project/Client) with 102%/101%/100%/fuzzy match hierarchy and FTS5
  concordance — the substrate for voice-scoped matching.

Milestones B and C build on these; they do not start from zero.
