/**
 * MT Panel Component
 *
 * Machine Translation panel with provider selection, translation button,
 * and MT result display with insert action.
 *
 * Google Blue styled to match the theme.
 * Supports both light and dark modes.
 */

import { useState, useCallback, useEffect, useLayoutEffect, useMemo, useRef } from 'react';
import { useEditorStore } from '../../stores/editorStore';
import { useProjectStore } from '../../stores/projectStore';
import { useGlossaryStore } from '../../stores/glossaryStore';
import { hasOwnedMtResult, opaqueMtRequestIdentity, useMtStore, type MtResultOwner } from '../../stores/mtStore';
import {
  setMtApiConfiguration,
  useMtApiConfiguration,
} from '../../stores/mtConfigStore';
import { mtApi, glossaryApi, characterApi } from '../../lib/api';
import type {
  TranslationResponse,
  GlossaryHint,
  MtProvider,
  VoiceContext,
  VoiceConsistencyResult,
  Segment,
  Project,
} from '../../types';

// MUI Icons
import TranslateOutlinedIcon from '@mui/icons-material/TranslateOutlined';
import SmartToyOutlinedIcon from '@mui/icons-material/SmartToyOutlined';
import ContentPasteOutlinedIcon from '@mui/icons-material/ContentPasteOutlined';
import SettingsOutlinedIcon from '@mui/icons-material/SettingsOutlined';
import RefreshOutlinedIcon from '@mui/icons-material/RefreshOutlined';
import CheckCircleOutlinedIcon from '@mui/icons-material/CheckCircleOutlined';
import ErrorOutlineIcon from '@mui/icons-material/ErrorOutline';
import TheaterComedyOutlinedIcon from '@mui/icons-material/TheaterComedyOutlined';
import { errorMessage } from '../../lib/errorMessage';

// Provider configurations
const PROVIDERS: { id: MtProvider; name: string; icon: string; description: string }[] = [
  { id: 'deepl', name: 'DeepL', icon: '', description: 'High-quality neural MT' },
  { id: 'openai', name: 'OpenAI', icon: '', description: 'GPT-powered translation' },
  { id: 'ollama', name: 'Ollama', icon: '', description: 'Local or self-hosted LLM (configured endpoint)' },
];

// Keep the model that the backend supplies when the UI has no model selector
// in the request identity. A later selector can replace this with its chosen
// model without changing the identity contract.
const DEFAULT_OPENAI_MODEL = 'gpt-4o-mini';

type MtRequestSettings = {
  deepl: string;
  openai: string;
  ollamaEndpoint: string;
  ollamaModel: string;
  configurationRevision: number;
};

type MtRequestIdentityPayload = {
  version: 'mt-request-v3';
  segment: unknown[];
  project: [string, string, string];
  configuration: {
    provider: MtProvider;
    openAiModel: string;
    ollamaEndpoint: string;
    ollamaModel: string;
    revision: number;
  };
  glossaryIds: string[];
  glossaryRevision: number;
  includeVoice: boolean;
  context: unknown[] | null;
  glossaryHints: unknown[][];
};

function segmentIdentity(segment: Segment): unknown[] {
  const properties = Object.entries(segment.metadata?.properties ?? {})
    .sort(([left], [right]) => (left < right ? -1 : left > right ? 1 : 0))
    .map(([key, value]) => [key, value]);
  const notes = (segment.notes ?? []).map((note) => [
    note.id,
    note.content,
    note.author,
    note.note_type,
  ]);

  return [
    segment.id,
    segment.project_id,
    segment.file_id,
    segment.segment_number,
    segment.source,
    segment.target,
    segment.metadata?.context_group ?? null,
    segment.metadata?.resname ?? null,
    properties,
    notes,
  ];
}

function contextIdentity(context: VoiceContext | null): unknown[] | null {
  return context
    ? [context.card_id, context.card_revision, context.character_name, context.brief]
    : null;
}

function segmentContextIdentity(segment: Segment): unknown[] {
  const properties = Object.entries(segment.metadata?.properties ?? {})
    .sort(([left], [right]) => (left < right ? -1 : left > right ? 1 : 0))
    .map(([key, value]) => [key, value]);
  const notes = (segment.notes ?? []).map((note) => [
    note.id,
    note.content,
    note.author,
    note.note_type,
  ]);

  return [
    segment.id,
    segment.project_id,
    segment.file_id,
    segment.segment_number,
    segment.source,
    segment.metadata?.context_group ?? null,
    segment.metadata?.resname ?? null,
    properties,
    notes,
  ];
}

function compareGlossaryHintText(left: string, right: string): number {
  return left < right ? -1 : left > right ? 1 : 0;
}

/**
 * Match responses are not required to preserve backend row order. Keep one
 * canonical order at the MT boundary so provider payloads, refresh checks,
 * and result identities all describe the same snapshot. Notes presence is
 * ordered before its value so an omitted note and an explicitly empty note
 * cannot be confused. The original index is the final tie-breaker, preserving
 * duplicate multiplicity and making the sort deterministic even on runtimes
 * without a stable Array#sort.
 */
function canonicalizeGlossaryHints(glossaryHints: GlossaryHint[]): GlossaryHint[] {
  return glossaryHints
    .map((hint, index) => ({ hint, index }))
    .sort((left, right) => {
      const sourceOrder = compareGlossaryHintText(left.hint.source, right.hint.source);
      if (sourceOrder !== 0) return sourceOrder;
      const targetOrder = compareGlossaryHintText(left.hint.target, right.hint.target);
      if (targetOrder !== 0) return targetOrder;
      const leftHasNotes = left.hint.notes !== undefined;
      const rightHasNotes = right.hint.notes !== undefined;
      if (leftHasNotes !== rightHasNotes) return leftHasNotes ? 1 : -1;
      const leftNotes = left.hint.notes ?? '';
      const rightNotes = right.hint.notes ?? '';
      const notesOrder = compareGlossaryHintText(leftNotes, rightNotes);
      if (notesOrder !== 0) return notesOrder;
      return left.index - right.index;
    })
    .map(({ hint }) => ({ ...hint }));
}

function glossaryHintIdentity(glossaryHints: GlossaryHint[]): unknown[][] {
  return canonicalizeGlossaryHints(glossaryHints).map((hint) => [
    hint.source,
    hint.target,
    hint.notes === undefined ? null : hint.notes,
  ]);
}

function glossaryHintsFromEntries(entries: Array<{
  source_term: string;
  target_term: string;
  notes?: string;
}>): GlossaryHint[] {
  return canonicalizeGlossaryHints(entries.map((entry) => ({
    source: entry.source_term,
    target: entry.target_term,
    ...(entry.notes === undefined ? {} : { notes: entry.notes }),
  })));
}

function sameGlossaryHints(left: GlossaryHint[], right: GlossaryHint[]): boolean {
  return JSON.stringify(glossaryHintIdentity(left)) === JSON.stringify(glossaryHintIdentity(right));
}

function mtRequestIdentity(
  segment: Segment,
  project: Project,
  selectedProvider: MtProvider,
  settings: MtRequestSettings,
  context: VoiceContext | null,
  includeVoice: boolean,
  glossaryIds: string[],
  glossaryRevision: number,
  glossaryHints: GlossaryHint[] = []
): string {
  const payload: MtRequestIdentityPayload = {
    version: 'mt-request-v3',
    segment: segmentIdentity(segment),
    project: [project.id, project.source_lang, project.target_lang],
    configuration: {
      provider: selectedProvider,
      openAiModel: DEFAULT_OPENAI_MODEL,
      ollamaEndpoint: settings.ollamaEndpoint,
      ollamaModel: settings.ollamaModel,
      revision: settings.configurationRevision,
    },
    glossaryIds: [...glossaryIds],
    glossaryRevision,
    includeVoice,
    context: includeVoice ? contextIdentity(context) : null,
    glossaryHints: glossaryHintIdentity(glossaryHints),
  };

  // Keep the serialized object explicit and deterministic. Credentials are
  // intentionally represented only by the monotonic revision above.
  return JSON.stringify(payload);
}

function mtRequestBaseIdentity(
  segment: Segment,
  project: Project,
  selectedProvider: MtProvider,
  settings: MtRequestSettings,
  context: VoiceContext | null,
  includeVoice: boolean,
  glossaryIds: string[],
  glossaryRevision: number
): string {
  return mtRequestIdentity(
    segment,
    project,
    selectedProvider,
    settings,
    context,
    includeVoice,
    glossaryIds,
    glossaryRevision,
    []
  );
}

function voiceRequestIdentity(
  segment: Segment,
  project: Project,
  context: VoiceContext | null,
  endpoint: string,
  model: string
): string {
  return JSON.stringify({
    version: 'voice-request-v3',
    segment: segmentIdentity(segment),
    project: [project.id, project.source_lang, project.target_lang],
    configuration: { endpoint, model },
    context: contextIdentity(context),
  });
}

function voiceContextLookupIdentity(segment: Segment, project: Project): string {
  return JSON.stringify({
    version: 'voice-context-v3',
    project: project.id,
    segment: segmentContextIdentity(segment),
  });
}

function parseAcceptedMtIdentity(identity: string): {
  baseIdentity: string;
  glossaryHints: GlossaryHint[];
} | null {
  try {
    const parsed = JSON.parse(identity) as Partial<MtRequestIdentityPayload>;
    if (
      parsed.version !== 'mt-request-v3' ||
      !Array.isArray(parsed.glossaryHints) ||
      !Array.isArray(parsed.segment) ||
      !Array.isArray(parsed.project) ||
      !parsed.configuration ||
      typeof parsed.configuration !== 'object'
    ) {
      return null;
    }

    const glossaryHints: GlossaryHint[] = [];
    for (const hint of parsed.glossaryHints) {
      if (!Array.isArray(hint) || typeof hint[0] !== 'string' || typeof hint[1] !== 'string') {
        return null;
      }
      glossaryHints.push(
        hint[2] === null || hint[2] === undefined
          ? { source: hint[0], target: hint[1] }
          : { source: hint[0], target: hint[1], notes: String(hint[2]) }
      );
    }

    return {
      baseIdentity: JSON.stringify({ ...parsed, glossaryHints: [] }),
      glossaryHints: canonicalizeGlossaryHints(glossaryHints),
    };
  } catch {
    return null;
  }
}

// Request ownership lives at module scope so an async callback from an
// unmounted panel cannot become current merely because a new panel instance
// has its own local token counters.
let nextPanelOwnerId = 0;
let translationRequestGeneration = 0;
let translationRequestOwner: string | null = null;
let voiceRequestGeneration = 0;
let voiceRequestOwner: string | null = null;

function beginTranslationRequest(ownerToken: string): number {
  translationRequestGeneration += 1;
  translationRequestOwner = ownerToken;
  return translationRequestGeneration;
}

function invalidateTranslationRequest(ownerToken: string): boolean {
  if (translationRequestOwner === ownerToken) {
    translationRequestGeneration += 1;
    translationRequestOwner = null;
    return true;
  }
  return false;
}

function ownsTranslationRequest(ownerToken: string): boolean {
  return translationRequestOwner === ownerToken;
}

function isCurrentTranslationRequest(generation: number, ownerToken: string): boolean {
  return translationRequestGeneration === generation && translationRequestOwner === ownerToken;
}

function beginVoiceRequest(ownerToken: string): number {
  voiceRequestGeneration += 1;
  voiceRequestOwner = ownerToken;
  return voiceRequestGeneration;
}

function invalidateVoiceRequest(ownerToken: string): boolean {
  if (voiceRequestOwner === ownerToken) {
    voiceRequestGeneration += 1;
    voiceRequestOwner = null;
    return true;
  }
  return false;
}

function ownsVoiceRequest(ownerToken: string): boolean {
  return voiceRequestOwner === ownerToken;
}

function isCurrentVoiceRequest(generation: number, ownerToken: string): boolean {
  return voiceRequestGeneration === generation && voiceRequestOwner === ownerToken;
}

export function MTPanel() {
  const {
    currentResult,
    resultIdentity,
    resultOwned,
    isTranslating,
    error: mtError,
    provider,
    setResult,
    setTranslating,
    setError,
    setProvider,
    configurationRevision,
    bumpConfigurationRevision,
    setResultOwnership,
  } = useMtStore();

  const [showSettings, setShowSettings] = useState(false);

  // API configuration is process-local and shared across panel mounts. It is
  // intentionally kept outside Zustand/devtools persistence so credentials
  // never leave memory, while the MT store's revision remains aligned with it.
  const apiKeys = useMtApiConfiguration();
  const updateApiSetting = useCallback(
    (key: keyof typeof apiKeys, value: string) => {
      if (setMtApiConfiguration(key, value)) {
        bumpConfigurationRevision();
      }
    },
    [bumpConfigurationRevision]
  );

  const { currentSegment, editingTarget, insertMatch, selectionGeneration, selectionToken } = useEditorStore();
  const { currentProject, currentFile } = useProjectStore();
  const glossaryContentRevision = useGlossaryStore((state) => state.contentRevision);

  // Character voice context: opt-in, and only offered when the line's speaker
  // is mapped to a card that actually describes a voice.
  const [voiceContext, setVoiceContext] = useState<VoiceContext | null>(null);
  const [useVoiceContext, setUseVoiceContext] = useState(false);
  const [voiceResult, setVoiceResult] = useState<VoiceConsistencyResult | null>(null);
  const [voiceResultIdentity, setVoiceResultIdentity] = useState<string | null>(null);
  const [voiceError, setVoiceError] = useState<string | null>(null);
  const [voiceErrorIdentity, setVoiceErrorIdentity] = useState<string | null>(null);
  const [isCheckingVoice, setIsCheckingVoice] = useState(false);

  const segmentId = currentSegment?.id;
  const panelOwnerTokenRef = useRef<string | null>(null);
  if (!panelOwnerTokenRef.current) {
    nextPanelOwnerId += 1;
    panelOwnerTokenRef.current = `mt-panel-${nextPanelOwnerId}`;
  }
  const panelOwnerToken = panelOwnerTokenRef.current as string;
  const liveTarget = currentSegment ? (editingTarget ?? currentSegment.target) : '';
  const liveSegment = useMemo(
    () => currentSegment ? { ...currentSegment, target: liveTarget } : null,
    [currentSegment, liveTarget]
  );
  const requestSettings: MtRequestSettings = {
    ...apiKeys,
    configurationRevision,
  };
  const translationToken = useRef(0);
  const voiceToken = useRef(0);
  const voiceContextToken = useRef(0);
  const translationGenerationRef = useRef(0);
  const voiceGenerationRef = useRef(0);
  const previousTranslationIdentityRef = useRef<string | null>(null);
  const previousVoiceIdentityRef = useRef<string | null>(null);
  const activeTranslationIdentityRef = useRef<string | null>(null);
  const activeVoiceIdentityRef = useRef<string | null>(null);
  const latestVoiceContextIdentityRef = useRef('');
  const latestVoiceIdentityRef = useRef('');
  const latestTranslationBaseIdentityRef = useRef('');
  const acceptedTranslationIdentityRef = useRef<string | null>(null);
  const acceptedTranslationBaseIdentityRef = useRef<string | null>(null);
  const acceptedTranslationGenerationRef = useRef<number | null>(null);
  const acceptedGlossaryHintsRef = useRef<GlossaryHint[]>([]);
  const acceptedGlossaryRevisionRef = useRef<number | null>(null);
  const acceptedGlossarySnapshotVerifiedRef = useRef(false);
  const glossaryVerificationKeyRef = useRef<string | null>(null);
  const glossaryVerificationInFlightRef = useRef<string | null>(null);
  const [, setGlossaryVerificationVersion] = useState(0);
  const translationErrorIdentityRef = useRef<string | null>(null);
  const translationErrorGenerationRef = useRef<number | null>(null);
  const voiceResultGenerationRef = useRef<number | null>(null);
  const voiceErrorGenerationRef = useRef<number | null>(null);
  const allowPersistedResultHydrationRef = useRef(true);
  const latestResultIdentityRef = useRef<string | null>(resultIdentity);
  latestResultIdentityRef.current = resultIdentity;

  const latestVoiceContextIdentity = currentSegment && currentProject
    ? voiceContextLookupIdentity(currentSegment, currentProject)
    : '';
  const latestVoiceIdentity = liveSegment && currentProject
    ? voiceRequestIdentity(
        liveSegment,
        currentProject,
        voiceContext,
        apiKeys.ollamaEndpoint,
        apiKeys.ollamaModel
      )
    : '';
  const latestTranslationBaseIdentity = liveSegment && currentProject
    ? mtRequestBaseIdentity(
        liveSegment,
        currentProject,
        provider,
        requestSettings,
        voiceContext,
        useVoiceContext,
        currentProject.settings.glossary_ids ?? [],
        glossaryContentRevision
      )
    : '';

  // Identity changes invalidate an in-flight operation during render.  The
  // token bump prevents a deferred callback from winning before effects run.
  const translationIdentityIsInitiallyUnavailable =
    previousTranslationIdentityRef.current === null && latestTranslationBaseIdentity === '';
  if (
    !translationIdentityIsInitiallyUnavailable &&
    previousTranslationIdentityRef.current !== latestTranslationBaseIdentity
  ) {
    if (
      previousTranslationIdentityRef.current !== null &&
      previousTranslationIdentityRef.current !== latestTranslationBaseIdentity
    ) {
      allowPersistedResultHydrationRef.current = false;
    }
    previousTranslationIdentityRef.current = latestTranslationBaseIdentity;
    translationGenerationRef.current += 1;
    if (activeTranslationIdentityRef.current) {
      translationToken.current += 1;
    }
    acceptedTranslationIdentityRef.current = null;
    acceptedTranslationBaseIdentityRef.current = null;
    acceptedTranslationGenerationRef.current = null;
    acceptedGlossaryHintsRef.current = [];
    acceptedGlossaryRevisionRef.current = null;
    acceptedGlossarySnapshotVerifiedRef.current = false;
    glossaryVerificationKeyRef.current = null;
    translationErrorIdentityRef.current = null;
    translationErrorGenerationRef.current = null;
  }

  // The accepted identity is persisted in the MT store, so an equivalent
  // panel remount can validate the immutable result without trusting a stale
  // component ref. Hydration is limited to the instance's first identity.
  if (
    allowPersistedResultHydrationRef.current &&
    translationGenerationRef.current === 1 &&
    currentResult &&
    resultIdentity &&
    acceptedTranslationIdentityRef.current === null
  ) {
    const persistedIdentity = parseAcceptedMtIdentity(resultIdentity);
    if (persistedIdentity && persistedIdentity.baseIdentity === latestTranslationBaseIdentity) {
      acceptedTranslationIdentityRef.current = resultIdentity;
      acceptedTranslationBaseIdentityRef.current = persistedIdentity.baseIdentity;
      acceptedTranslationGenerationRef.current = translationGenerationRef.current;
      acceptedGlossaryHintsRef.current = canonicalizeGlossaryHints(persistedIdentity.glossaryHints);
      acceptedGlossaryRevisionRef.current = glossaryContentRevision;
      const persistedGlossaryIds = currentProject?.settings.glossary_ids ?? [];
      acceptedGlossarySnapshotVerifiedRef.current = persistedGlossaryIds.length === 0;
      glossaryVerificationKeyRef.current = persistedGlossaryIds.length ? resultIdentity : null;
    }
  }

  if (previousVoiceIdentityRef.current !== latestVoiceIdentity) {
    previousVoiceIdentityRef.current = latestVoiceIdentity;
    voiceGenerationRef.current += 1;
    if (activeVoiceIdentityRef.current) {
      voiceToken.current += 1;
    }
    voiceResultGenerationRef.current = null;
    voiceErrorGenerationRef.current = null;
  }

  latestVoiceContextIdentityRef.current = latestVoiceContextIdentity;
  latestVoiceIdentityRef.current = latestVoiceIdentity;
  latestTranslationBaseIdentityRef.current = latestTranslationBaseIdentity;

  const currentResultIsOwned = Boolean(
    currentResult &&
      resultIdentity &&
      acceptedTranslationIdentityRef.current === resultIdentity &&
      acceptedTranslationBaseIdentityRef.current === latestTranslationBaseIdentity &&
      acceptedTranslationGenerationRef.current === translationGenerationRef.current &&
      acceptedGlossaryRevisionRef.current === glossaryContentRevision &&
      (acceptedGlossarySnapshotVerifiedRef.current ||
        (currentProject?.settings.glossary_ids ?? []).length === 0) &&
      liveSegment &&
      currentProject &&
      resultIdentity === mtRequestIdentity(
        liveSegment,
        currentProject,
        provider,
        requestSettings,
        voiceContext,
        useVoiceContext,
        currentProject.settings.glossary_ids ?? [],
        glossaryContentRevision,
        acceptedGlossaryHintsRef.current
      )
  );
  const currentResultOwner: MtResultOwner | null = useMemo(() => {
    if (!liveSegment || !currentProject || !currentFile ||
      currentFile.project_id !== currentProject.id || currentFile.id !== liveSegment.file_id) return null;
    return {
      requestIdentity: resultIdentity ? opaqueMtRequestIdentity(resultIdentity) : '',
      projectId: currentProject.id,
      projectSourceLang: currentProject.source_lang,
      projectTargetLang: currentProject.target_lang,
      fileId: liveSegment.file_id,
      segmentId: liveSegment.id,
      segmentSource: liveSegment.source,
      segmentTarget: liveSegment.target,
      selectionGeneration: selectionGeneration ?? 0,
      selectionToken: selectionToken ?? '',
      provider,
      configurationRevision,
      glossaryIds: [...(currentProject.settings.glossary_ids ?? [])],
      glossaryRevision: glossaryContentRevision,
    };
  }, [liveSegment, currentProject, currentFile, resultIdentity, selectionGeneration, selectionToken, provider, configurationRevision, glossaryContentRevision]);
  const resultCanBeInserted = currentResultIsOwned &&
    hasOwnedMtResult(currentResult, resultIdentity, resultOwned);
  const currentTranslationLoading =
    isTranslating && activeTranslationIdentityRef.current === latestTranslationBaseIdentity;
  const currentMtError =
    mtError &&
    translationErrorIdentityRef.current === latestTranslationBaseIdentity &&
    translationErrorGenerationRef.current === translationGenerationRef.current
      ? mtError
      : null;
  const currentVoiceResult = voiceResult &&
    voiceResultIdentity === latestVoiceIdentity &&
    voiceResultGenerationRef.current === voiceGenerationRef.current
    ? voiceResult
    : null;
  const currentVoiceError = voiceError &&
    voiceErrorIdentity === latestVoiceIdentity &&
    voiceErrorGenerationRef.current === voiceGenerationRef.current
    ? voiceError
    : null;
  const currentVoiceLoading =
    isCheckingVoice && activeVoiceIdentityRef.current === latestVoiceIdentity;

  // Publish the same ownership decision used by the panel's insert buttons so
  // global shortcuts cannot bypass identity validation. Layout timing keeps a
  // segment/configuration edit from exposing a stale result between renders.
  useLayoutEffect(() => {
    if (currentResult && resultIdentity) {
      setResultOwnership(resultIdentity, currentResultIsOwned, panelOwnerToken, currentResultOwner ?? undefined);
    }
  }, [
    currentResult,
    resultIdentity,
    currentResultIsOwned,
    currentResultOwner,
    panelOwnerToken,
    setResultOwnership,
  ]);

  // A persisted glossary-bearing result is safe to display only after the
  // replacement panel has checked the live matches. Hydration supplies the
  // expected identity; this effect performs the current lookup and then
  // causes one bounded render to reclaim ownership when the snapshot agrees.
  // Clearing the key before that render prevents a verification/refetch loop.
  useEffect(() => {
    const verificationKey = glossaryVerificationKeyRef.current;
    const glossaryIds = currentProject?.settings.glossary_ids ?? [];
    const requestedSource = liveSegment?.source;
    if (
      !verificationKey ||
      !currentResult ||
      !resultIdentity ||
      !requestedSource ||
      glossaryIds.length === 0
    ) {
      return;
    }
    if (glossaryVerificationInFlightRef.current === verificationKey) {
      return;
    }

    const requestedResultIdentity = resultIdentity;
    const requestedBaseIdentity = latestTranslationBaseIdentity;
    const requestedGlossaryRevision = glossaryContentRevision;
    const expectedHints = canonicalizeGlossaryHints(acceptedGlossaryHintsRef.current);
    glossaryVerificationInFlightRef.current = verificationKey;
    let cancelled = false;

    glossaryApi
      .findMatchingTerms(requestedSource, [...glossaryIds])
      .then((entries) => {
        if (cancelled) return;
        const currentHints = glossaryHintsFromEntries(entries);
        const stillCurrent =
          latestResultIdentityRef.current === requestedResultIdentity &&
          latestTranslationBaseIdentityRef.current === requestedBaseIdentity &&
          acceptedTranslationIdentityRef.current === requestedResultIdentity &&
          acceptedGlossaryRevisionRef.current === requestedGlossaryRevision &&
          glossaryVerificationKeyRef.current === verificationKey;
        if (stillCurrent && sameGlossaryHints(expectedHints, currentHints)) {
          acceptedGlossarySnapshotVerifiedRef.current = true;
          setResultOwnership(requestedResultIdentity, true, panelOwnerToken, currentResultOwner ?? undefined);
        }
        if (glossaryVerificationKeyRef.current === verificationKey) {
          glossaryVerificationKeyRef.current = null;
        }
        if (glossaryVerificationInFlightRef.current === verificationKey) {
          glossaryVerificationInFlightRef.current = null;
        }
        setGlossaryVerificationVersion((version) => version + 1);
      })
      .catch(() => {
        if (cancelled) return;
        if (glossaryVerificationKeyRef.current === verificationKey) {
          glossaryVerificationKeyRef.current = null;
        }
        if (glossaryVerificationInFlightRef.current === verificationKey) {
          glossaryVerificationInFlightRef.current = null;
        }
        setGlossaryVerificationVersion((version) => version + 1);
      });

    return () => {
      cancelled = true;
      if (glossaryVerificationInFlightRef.current === verificationKey) {
        glossaryVerificationInFlightRef.current = null;
      }
    };
  }, [
    currentProject,
    currentResult,
    glossaryContentRevision,
    selectionGeneration,
    selectionToken,
    latestTranslationBaseIdentity,
    liveSegment,
    panelOwnerToken,
    currentResultOwner,
    resultIdentity,
    setResultOwnership,
  ]);

  const releasePanelLifecycle = useCallback(() => {
    const ownedTranslationRequest = invalidateTranslationRequest(panelOwnerToken);
    const ownedVoiceRequest = invalidateVoiceRequest(panelOwnerToken);
    if (ownedTranslationRequest) {
      setTranslating(false);
    }
    if (ownedVoiceRequest) {
      setIsCheckingVoice(false);
    }
    if (latestResultIdentityRef.current) {
      setResultOwnership(latestResultIdentityRef.current, false, panelOwnerToken);
    }
  }, [
    panelOwnerToken,
    setResultOwnership,
    setTranslating,
    setIsCheckingVoice,
  ]);

  // Layout cleanup runs before the replacement tree's layout effects. This
  // closes the handoff window in which an old panel could still own a result
  // while a global shortcut observes the new panel.
  useLayoutEffect(() => () => {
    releasePanelLifecycle();
  }, [releasePanelLifecycle]);

  useEffect(() => {
    return () => {
      // Keep passive cleanup as a backstop for non-layout teardown paths. The
      // layout cleanup above performs the ownership transition synchronously.
      releasePanelLifecycle();
    };
  }, [releasePanelLifecycle]);

  // A selection/configuration change invalidates an in-flight operation and
  // releases only that operation's loading indicator.  A newer operation owns
  // its own identity, so an older finally block cannot clear it.
  useEffect(() => {
    if (
      activeTranslationIdentityRef.current &&
      activeTranslationIdentityRef.current !== latestTranslationBaseIdentityRef.current
    ) {
      activeTranslationIdentityRef.current = null;
      if (ownsTranslationRequest(panelOwnerToken)) {
        invalidateTranslationRequest(panelOwnerToken);
        setTranslating(false);
      }
    }
  }, [latestTranslationBaseIdentity, panelOwnerToken, setTranslating]);

  useEffect(() => {
    if (
      activeVoiceIdentityRef.current &&
      activeVoiceIdentityRef.current !== latestVoiceIdentityRef.current
    ) {
      activeVoiceIdentityRef.current = null;
      if (ownsVoiceRequest(panelOwnerToken)) {
        invalidateVoiceRequest(panelOwnerToken);
        setIsCheckingVoice(false);
      }
    }
  }, [latestVoiceIdentity, panelOwnerToken]);

  useEffect(() => {
    const requestToken = ++voiceContextToken.current;
    const requestedIdentity = latestVoiceContextIdentity;
    setVoiceResult(null);
    setVoiceResultIdentity(null);
    setVoiceError(null);
    setVoiceErrorIdentity(null);
    setVoiceContext(null);
    if (!segmentId || !latestVoiceContextIdentity) {
      return;
    }
    characterApi
      .getVoiceContext(segmentId, {
        notification: 'silent',
        operation: 'voice-context-lookup',
        context: { segmentId },
      })
      .then((context) => {
        if (
          requestToken === voiceContextToken.current &&
          requestedIdentity === latestVoiceContextIdentityRef.current
        ) {
          setVoiceContext(context);
        }
      })
      .catch(() => {
        if (
          requestToken === voiceContextToken.current &&
          requestedIdentity === latestVoiceContextIdentityRef.current
        ) {
          setVoiceContext(null);
        }
      });
    return () => {
      // Incrementing the token in cleanup makes the invalidation synchronous
      // with selection changes, before a deferred promise can settle.
      voiceContextToken.current += 1;
    };
  }, [latestVoiceContextIdentity, segmentId]);

  const checkVoice = useCallback(async () => {
    if (!liveSegment || !currentProject || !voiceContext) return;
    const requestToken = ++voiceToken.current;
    const requestedGeneration = voiceGenerationRef.current;
    const requestedSegmentId = liveSegment.id;
    const requestedSource = liveSegment.source;
    const requestedTarget = liveSegment.target;
    const requestedEndpoint = apiKeys.ollamaEndpoint;
    const requestedModel = apiKeys.ollamaModel;
    const requestedVoiceContext = { ...voiceContext };
    const requestedIdentity = voiceRequestIdentity(
      liveSegment,
      currentProject,
      requestedVoiceContext,
      requestedEndpoint,
      requestedModel
    );
    const lifecycleGeneration = beginVoiceRequest(panelOwnerToken);
    activeVoiceIdentityRef.current = requestedIdentity;
    setIsCheckingVoice(true);
    setVoiceResult(null);
    setVoiceResultIdentity(null);
    setVoiceError(null);
    setVoiceErrorIdentity(null);
    voiceResultGenerationRef.current = null;
    voiceErrorGenerationRef.current = null;
    const isCurrentRequest = () =>
      requestToken === voiceToken.current &&
      requestedGeneration === voiceGenerationRef.current &&
      requestedIdentity === latestVoiceIdentityRef.current &&
      isCurrentVoiceRequest(lifecycleGeneration, panelOwnerToken);
    try {
      const result = await characterApi.checkVoiceConsistency(
        requestedSegmentId,
        requestedSource,
        requestedTarget,
        requestedEndpoint,
        requestedModel
      );
      if (isCurrentRequest()) {
        voiceResultGenerationRef.current = requestedGeneration;
        setVoiceResult(result);
        setVoiceResultIdentity(requestedIdentity);
      }
    } catch (error) {
      if (isCurrentRequest()) {
        voiceErrorGenerationRef.current = requestedGeneration;
        setVoiceError(errorMessage(error, 'Voice check failed'));
        setVoiceErrorIdentity(requestedIdentity);
      }
    } finally {
      if (isCurrentRequest()) {
        setIsCheckingVoice(false);
        activeVoiceIdentityRef.current = null;
      }
    }
  }, [
    liveSegment,
    currentProject,
    voiceContext,
    apiKeys.ollamaEndpoint,
    apiKeys.ollamaModel,
    panelOwnerToken,
  ]);

  const translate = useCallback(async () => {
    if (!liveSegment || !currentProject) return;

    const requestToken = ++translationToken.current;
    const requestedGeneration = translationGenerationRef.current;
    const requestedSelection = useEditorStore.getState();
    const requestedSelectionToken = requestedSelection.selectionToken;
    const requestedSegment = {
      ...liveSegment,
      metadata: liveSegment.metadata
        ? {
            ...liveSegment.metadata,
            properties: { ...liveSegment.metadata.properties },
          }
        : liveSegment.metadata,
      notes: liveSegment.notes?.map((note) => ({ ...note })),
    };
    const requestedProject = {
      ...currentProject,
      settings: {
        ...currentProject.settings,
        glossary_ids: [...(currentProject.settings.glossary_ids ?? [])],
      },
    };
    const requestedProvider = provider;
    const requestedApiKeys = { ...apiKeys };
    const requestedSettings = { ...requestedApiKeys, configurationRevision };
    const requestedVoiceContext = voiceContext ? { ...voiceContext } : null;
    const requestedUseVoiceContext = useVoiceContext;
    const requestedGlossaryIds = [...(currentProject.settings.glossary_ids ?? [])];
    const requestedGlossaryRevision = glossaryContentRevision;
    const requestedBaseIdentity = mtRequestBaseIdentity(
      requestedSegment,
      requestedProject,
      requestedProvider,
      requestedSettings,
      requestedVoiceContext,
      requestedUseVoiceContext,
      requestedGlossaryIds,
      requestedGlossaryRevision
    );
    // Starting a new translation invalidates the previous completed result
    // until this request has passed the live glossary snapshot check. This is
    // especially important when a refresh fails or observes a changed match:
    // the old result must not remain insertable while the new request settles.
    const previousResultIdentity = latestResultIdentityRef.current;
    acceptedTranslationIdentityRef.current = null;
    acceptedTranslationBaseIdentityRef.current = null;
    acceptedTranslationGenerationRef.current = null;
    acceptedGlossaryHintsRef.current = [];
    acceptedGlossaryRevisionRef.current = null;
    acceptedGlossarySnapshotVerifiedRef.current = false;
    glossaryVerificationKeyRef.current = null;
    if (previousResultIdentity) {
      setResultOwnership(previousResultIdentity, false, panelOwnerToken);
    }
    const lifecycleGeneration = beginTranslationRequest(panelOwnerToken);
    activeTranslationIdentityRef.current = requestedBaseIdentity;
    const isCurrentRequest = () =>
      requestToken === translationToken.current &&
      requestedGeneration === translationGenerationRef.current &&
      requestedBaseIdentity === latestTranslationBaseIdentityRef.current &&
      isCurrentTranslationRequest(lifecycleGeneration, panelOwnerToken);

    setTranslating(true);
    setError(null);
    translationErrorIdentityRef.current = null;
    translationErrorGenerationRef.current = null;

    try {
      // Get glossary hints for better translation
      let glossaryHints: GlossaryHint[] = [];
      const glossaryIds = requestedGlossaryIds;

      if (glossaryIds?.length) {
        try {
          const entries = await glossaryApi.findMatchingTerms(
            requestedSegment.source,
            glossaryIds
          );
          glossaryHints = glossaryHintsFromEntries(entries);
        } catch {
          // Glossary hints are optional, continue without them
        }
      }

      if (!isCurrentRequest()) return;

      const characterContext =
        requestedUseVoiceContext && requestedVoiceContext
          ? `${requestedVoiceContext.character_name} is speaking.\n${requestedVoiceContext.brief}`
          : undefined;

      let response: TranslationResponse;

      switch (requestedProvider) {
        case 'deepl':
          if (!requestedApiKeys.deepl) {
            throw new Error('DeepL API key not configured');
          }
          response = await mtApi.translateWithDeepL(
            requestedApiKeys.deepl,
            requestedSegment.source,
            requestedProject.source_lang,
            requestedProject.target_lang,
            undefined,
            characterContext
          );
          break;

        case 'openai':
          if (!requestedApiKeys.openai) {
            throw new Error('OpenAI API key not configured');
          }
          response = await mtApi.translateWithOpenAI(
            requestedApiKeys.openai,
            requestedSegment.source,
            requestedProject.source_lang,
            requestedProject.target_lang,
            undefined, // default model
            glossaryHints,
            characterContext
          );
          break;

        case 'ollama':
          response = await mtApi.translateWithOllama(
            requestedSegment.source,
            requestedProject.source_lang,
            requestedProject.target_lang,
            requestedApiKeys.ollamaEndpoint,
            requestedApiKeys.ollamaModel,
            glossaryHints,
            characterContext
          );
          break;

        default:
          throw new Error(`Unknown provider: ${requestedProvider}`);
      }

      // A provider response is only eligible for insertion after a second,
      // current glossary lookup. This closes the window where a glossary can
      // change while the provider is running and prevents request-time hints
      // from authorizing a stale result. Lookup failures remain silent and
      // leave the result unowned.
      if (requestedGlossaryIds.length) {
        let currentGlossaryHints: GlossaryHint[];
        try {
          const currentEntries = await glossaryApi.findMatchingTerms(
            requestedSegment.source,
            requestedGlossaryIds
          );
          currentGlossaryHints = glossaryHintsFromEntries(currentEntries);
        } catch {
          return;
        }
        if (!sameGlossaryHints(glossaryHints, currentGlossaryHints)) {
          return;
        }
        glossaryHints = currentGlossaryHints;
      }

      if (isCurrentRequest()) {
        const requestedResultIdentity = mtRequestIdentity(
          requestedSegment,
          requestedProject,
          requestedProvider,
          requestedSettings,
          requestedVoiceContext,
          requestedUseVoiceContext,
          requestedGlossaryIds,
          requestedGlossaryRevision,
          glossaryHints
        );
        acceptedTranslationIdentityRef.current = requestedResultIdentity;
        acceptedTranslationBaseIdentityRef.current = requestedBaseIdentity;
        acceptedTranslationGenerationRef.current = requestedGeneration;
        acceptedGlossaryHintsRef.current = glossaryHints.map((hint) => ({ ...hint }));
        acceptedGlossaryRevisionRef.current = requestedGlossaryRevision;
        acceptedGlossarySnapshotVerifiedRef.current = true;
        setResult(response, requestedSegment.source, requestedResultIdentity, {
          requestIdentity: opaqueMtRequestIdentity(requestedResultIdentity),
          projectId: requestedProject.id,
          projectSourceLang: requestedProject.source_lang,
          projectTargetLang: requestedProject.target_lang,
          fileId: requestedSegment.file_id,
          segmentId: requestedSegment.id,
          segmentSource: requestedSegment.source,
          segmentTarget: requestedSegment.target,
          selectionGeneration: requestedSelection.selectionGeneration,
          selectionToken: requestedSelectionToken,
          provider: requestedProvider,
          configurationRevision: requestedSettings.configurationRevision,
          glossaryIds: [...requestedGlossaryIds],
          glossaryRevision: requestedGlossaryRevision,
        });
      }
    } catch (error) {
      if (isCurrentRequest()) {
        translationErrorIdentityRef.current = requestedBaseIdentity;
        translationErrorGenerationRef.current = requestedGeneration;
        setError(errorMessage(error, 'Translation failed'));
      }
    } finally {
      if (isCurrentRequest()) {
        setTranslating(false);
        activeTranslationIdentityRef.current = null;
      }
    }
  }, [
    liveSegment,
    currentProject,
    provider,
    apiKeys,
    configurationRevision,
    glossaryContentRevision,
    voiceContext,
    useVoiceContext,
    panelOwnerToken,
    setResult,
    setTranslating,
    setError,
    setResultOwnership,
  ]);

  const handleInsert = useCallback(() => {
    if (hasOwnedMtResult(currentResult, resultIdentity, resultOwned) && currentResultIsOwned) {
      insertMatch(currentResult.translated_text);
    }
  }, [currentResult, resultIdentity, resultOwned, currentResultIsOwned, insertMatch]);

  const isStale = Boolean(currentResult) && !resultCanBeInserted;
  const [resultHovered, setResultHovered] = useState(false);

  return (
    <div style={{
      height: '100%',
      display: 'flex',
      flexDirection: 'column',
      backgroundColor: 'var(--hc-bg-card)',
      color: 'var(--hc-text)',
    }}>
      {/* Header */}
      <div style={{
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
        padding: '14px 16px',
        backgroundColor: 'var(--hc-bg-subtle)',
        borderBottom: '1px solid var(--hc-border)',
      }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
          <SmartToyOutlinedIcon sx={{ fontSize: 20 }} style={{ color: 'var(--hc-primary)' }} />
          <span style={{
            fontSize: '12px',
            fontWeight: 600,
            textTransform: 'uppercase',
            letterSpacing: '0.05em',
            color: 'var(--hc-text-subtle)',
          }}>
            Machine Translation
          </span>
        </div>
        <button
          onClick={() => setShowSettings(!showSettings)}
          style={{
            padding: '6px',
            borderRadius: '50%',
            transition: 'all 0.15s ease',
            backgroundColor: showSettings ? 'var(--hc-primary-100)' : 'transparent',
            color: showSettings ? 'var(--hc-primary)' : 'var(--hc-text-subtle)',
            border: 'none',
            cursor: 'pointer',
          }}
          title="MT Settings"
        >
          <SettingsOutlinedIcon sx={{ fontSize: 18 }} />
        </button>
      </div>

      {/* Settings panel (collapsible) */}
      {showSettings && (
        <div style={{
          padding: '16px',
          backgroundColor: 'var(--hc-bg-subtle)',
          borderBottom: '1px solid var(--hc-border)',
          display: 'flex',
          flexDirection: 'column',
          gap: '12px',
        }}>
          <div style={{
            fontSize: '12px',
            fontWeight: 500,
            color: 'var(--hc-text-subtle)',
            textTransform: 'uppercase',
            letterSpacing: '0.05em',
            marginBottom: '8px',
          }}>
            API Configuration
          </div>

          {/* DeepL API Key */}
          <div>
            <label style={{ fontSize: '12px', color: 'var(--hc-text-subtle)', marginBottom: '4px', display: 'block' }}>
              DeepL API Key
            </label>
            <input
              type="password"
              value={apiKeys.deepl}
              onChange={(e) => updateApiSetting('deepl', e.target.value)}
              placeholder="Enter DeepL API key..."
              style={{
                width: '100%',
                padding: '8px 12px',
                fontSize: '14px',
                backgroundColor: 'var(--hc-bg-card)',
                border: '1px solid var(--hc-border)',
                borderRadius: '8px',
                color: 'var(--hc-text)',
                outline: 'none',
              }}
            />
          </div>

          {/* OpenAI API Key */}
          <div>
            <label style={{ fontSize: '12px', color: 'var(--hc-text-subtle)', marginBottom: '4px', display: 'block' }}>
              OpenAI API Key
            </label>
            <input
              type="password"
              value={apiKeys.openai}
              onChange={(e) => updateApiSetting('openai', e.target.value)}
              placeholder="Enter OpenAI API key..."
              style={{
                width: '100%',
                padding: '8px 12px',
                fontSize: '14px',
                backgroundColor: 'var(--hc-bg-card)',
                border: '1px solid var(--hc-border)',
                borderRadius: '8px',
                color: 'var(--hc-text)',
                outline: 'none',
              }}
            />
          </div>

          {/* Ollama Settings */}
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: '8px' }}>
            <div>
              <label style={{ fontSize: '12px', color: 'var(--hc-text-subtle)', marginBottom: '4px', display: 'block' }}>
                Ollama Endpoint
              </label>
              <input
                type="text"
                value={apiKeys.ollamaEndpoint}
                onChange={(e) => updateApiSetting('ollamaEndpoint', e.target.value)}
                placeholder="http://localhost:11434"
                style={{
                  width: '100%',
                  padding: '8px 12px',
                  fontSize: '14px',
                  backgroundColor: 'var(--hc-bg-card)',
                  border: '1px solid var(--hc-border)',
                  borderRadius: '8px',
                  color: 'var(--hc-text)',
                  outline: 'none',
                }}
              />
            </div>
            <div>
              <label style={{ fontSize: '12px', color: 'var(--hc-text-subtle)', marginBottom: '4px', display: 'block' }}>
                Ollama Model
              </label>
              <input
                type="text"
                value={apiKeys.ollamaModel}
                onChange={(e) => updateApiSetting('ollamaModel', e.target.value)}
                placeholder="translategemma:12b"
                style={{
                  width: '100%',
                  padding: '8px 12px',
                  fontSize: '14px',
                  backgroundColor: 'var(--hc-bg-card)',
                  border: '1px solid var(--hc-border)',
                  borderRadius: '8px',
                  color: 'var(--hc-text)',
                  outline: 'none',
                }}
              />
            </div>
          </div>
        </div>
      )}

      {/* Provider Selection */}
      <div style={{
        padding: '12px',
        borderBottom: '1px solid var(--hc-border)',
      }}>
        <div style={{ display: 'flex', gap: '8px' }}>
          {PROVIDERS.map((p) => (
            <button
              key={p.id}
              onClick={() => setProvider(p.id)}
              style={{
                flex: 1,
                padding: '10px 12px',
                borderRadius: '12px',
                fontSize: '12px',
                fontWeight: 500,
                transition: 'all 0.15s ease',
                backgroundColor: provider === p.id ? 'var(--hc-primary-100)' : 'var(--hc-bg-subtle)',
                color: provider === p.id ? 'var(--hc-primary)' : 'var(--hc-text-subtle)',
                border: provider === p.id ? '1px solid var(--hc-primary)' : '1px solid transparent',
                cursor: 'pointer',
              }}
              title={p.description}
            >
              {p.icon && <span style={{ marginRight: '4px' }}>{p.icon}</span>}
              {p.name}
            </button>
          ))}
        </div>
      </div>

      {/* Character voice: only when this line's speaker has a usable card */}
      {voiceContext && (
        <div style={{
          padding: '12px 16px',
          borderBottom: '1px solid var(--hc-border)',
          display: 'flex',
          flexDirection: 'column',
          gap: '8px',
        }}>
          <label style={{
            display: 'flex',
            alignItems: 'center',
            gap: '8px',
            fontSize: '12px',
            color: 'var(--hc-text)',
            cursor: 'pointer',
          }}>
            <input
              type="checkbox"
              checked={useVoiceContext}
              onChange={(e) => setUseVoiceContext(e.target.checked)}
            />
            <TheaterComedyOutlinedIcon sx={{ fontSize: 16 }} style={{ color: 'var(--hc-primary)' }} />
            <span>
              {`Use ${voiceContext.character_name}'s card (rev ${voiceContext.card_revision}) as context`}
            </span>
          </label>

          <button
            onClick={checkVoice}
            disabled={currentVoiceLoading || !liveTarget.trim()}
            title={
              liveTarget.trim()
                ? `Ask ${apiKeys.ollamaModel} whether this line sounds like ${voiceContext.character_name}`
                : 'Translate the line first'
            }
            style={{
              alignSelf: 'flex-start',
              padding: '6px 12px',
              fontSize: '12px',
              fontWeight: 500,
              borderRadius: '9999px',
              border: '1px solid var(--hc-border)',
              backgroundColor: 'var(--hc-bg-subtle)',
              color: 'var(--hc-text-subtle)',
              cursor: currentVoiceLoading || !liveTarget.trim() ? 'not-allowed' : 'pointer',
            }}
          >
            {currentVoiceLoading ? 'Checking voice…' : 'Check voice consistency'}
          </button>

          {currentVoiceError && (
            <div style={{ fontSize: '12px', color: 'var(--hc-error)' }}>{currentVoiceError}</div>
          )}

          {currentVoiceResult && (
            <div style={{
              padding: '10px 12px',
              borderRadius: '12px',
              border: '1px solid var(--hc-border)',
              backgroundColor: 'var(--hc-bg-subtle)',
              fontSize: '12px',
              color: 'var(--hc-text)',
            }}>
              <div style={{
                fontWeight: 600,
                color:
                  currentVoiceResult.verdict === 'in_voice'
                    ? 'var(--hc-success)'
                    : currentVoiceResult.verdict === 'off_voice'
                      ? 'var(--hc-error)'
                      : 'var(--hc-text-subtle)',
              }}>
                {currentVoiceResult.verdict === 'in_voice'
                  ? `Sounds like ${currentVoiceResult.character_name}`
                  : currentVoiceResult.verdict === 'off_voice'
                    ? `Does not sound like ${currentVoiceResult.character_name}`
                    : 'No clear verdict'}
              </div>
              <div style={{
                marginTop: '4px',
                whiteSpace: 'pre-wrap',
                overflowWrap: 'anywhere',
                color: 'var(--hc-text-subtle)',
              }}>
                {currentVoiceResult.rationale}
              </div>
              <div style={{ marginTop: '6px', fontSize: '10px', color: 'var(--hc-text-subtle)' }}>
                {currentVoiceResult.checked_by} · card rev {currentVoiceResult.card_revision} · advisory only, nothing was changed
              </div>
            </div>
          )}
        </div>
      )}

      {/* Translate Button */}
      <div style={{ padding: '16px' }}>
        <button
          onClick={translate}
          disabled={!currentSegment || currentTranslationLoading}
          style={{
            width: '100%',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            gap: '8px',
            padding: '12px 16px',
            borderRadius: '9999px',
            fontWeight: 500,
            fontSize: '14px',
            transition: 'all 0.15s ease',
            backgroundColor: (!currentSegment || currentTranslationLoading) ? 'var(--hc-bg-subtle)' : 'var(--hc-primary)',
            color: (!currentSegment || currentTranslationLoading) ? 'var(--hc-text-subtle)' : 'white',
            border: 'none',
            cursor: (!currentSegment || currentTranslationLoading) ? 'not-allowed' : 'pointer',
            boxShadow: (!currentSegment || currentTranslationLoading) ? 'none' : '0 2px 8px rgba(0,0,0,0.15)',
          }}
        >
          {currentTranslationLoading ? (
            <>
              <RefreshOutlinedIcon sx={{ fontSize: 18 }} style={{ animation: 'spin 1s linear infinite' }} />
              Translating...
            </>
          ) : (
            <>
              <TranslateOutlinedIcon sx={{ fontSize: 18 }} />
              Translate with {PROVIDERS.find(p => p.id === provider)?.name}
            </>
          )}
        </button>
      </div>

      {/* Result / Error Display */}
      <div style={{ flex: 1, overflowY: 'auto', padding: '0 16px 16px' }}>
        {currentMtError && (
          <div style={{
            display: 'flex',
            alignItems: 'flex-start',
            gap: '8px',
            padding: '16px',
            borderRadius: '16px',
            backgroundColor: 'var(--hc-error-container)',
            border: '1px solid var(--hc-error)',
            color: 'var(--hc-error)',
          }}>
            <ErrorOutlineIcon sx={{ fontSize: 18 }} style={{ marginTop: '2px', flexShrink: 0 }} />
            <div style={{ flex: 1 }}>
              <div style={{ fontWeight: 500, fontSize: '14px' }}>Translation failed</div>
              <div style={{ fontSize: '12px', marginTop: '4px', opacity: 0.8 }}>{currentMtError}</div>
              <button
                onClick={translate}
                disabled={currentTranslationLoading}
                style={{
                  marginTop: '8px',
                  display: 'flex',
                  alignItems: 'center',
                  gap: '4px',
                  padding: '6px 12px',
                  fontSize: '12px',
                  fontWeight: 500,
                  backgroundColor: 'rgba(255,255,255,0.2)',
                  border: 'none',
                  borderRadius: '9999px',
                  cursor: currentTranslationLoading ? 'not-allowed' : 'pointer',
                  color: 'inherit',
                  transition: 'background-color 0.15s ease',
                }}
              >
                <RefreshOutlinedIcon sx={{ fontSize: 14 }} style={{ animation: currentTranslationLoading ? 'spin 1s linear infinite' : 'none' }} />
                Retry
              </button>
            </div>
          </div>
        )}

        {currentResult && (
          <div
            style={{
              borderRadius: '16px',
              border: `1px solid ${resultHovered && !isStale ? 'var(--hc-primary)' : 'var(--hc-border)'}`,
              overflow: 'hidden',
              transition: 'all 0.15s ease',
              cursor: 'pointer',
              backgroundColor: isStale ? 'var(--hc-bg-subtle)' : 'var(--hc-bg-card)',
              opacity: isStale ? 0.6 : 1,
              boxShadow: resultHovered && !isStale ? '0 4px 12px rgba(0,0,0,0.1)' : 'none',
            }}
            onClick={handleInsert}
            onMouseEnter={() => setResultHovered(true)}
            onMouseLeave={() => setResultHovered(false)}
          >
            {/* Result header */}
            <div style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              padding: '10px 16px',
              backgroundColor: 'var(--hc-bg-subtle)',
              borderBottom: '1px solid var(--hc-border)',
            }}>
              <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
                <CheckCircleOutlinedIcon sx={{ fontSize: 16 }} style={{ color: 'var(--hc-success)' }} />
                <span style={{
                  fontSize: '10px',
                  fontWeight: 700,
                  color: 'white',
                  backgroundColor: 'var(--hc-primary)',
                  padding: '2px 8px',
                  borderRadius: '9999px',
                }}>
                  MT
                </span>
                <span style={{
                  fontSize: '10px',
                  color: 'var(--hc-text-subtle)',
                  textTransform: 'uppercase',
                }}>
                  {currentResult.provider}
                </span>
                {isStale && (
                  <span style={{
                    fontSize: '10px',
                    color: 'var(--hc-error)',
                    fontWeight: 500,
                  }}>
                    (outdated)
                  </span>
                )}
              </div>
              <div style={{ display: 'flex', alignItems: 'center', gap: '4px' }}>
                {isStale && (
                  <button
                    style={{
                      color: 'var(--hc-primary)',
                      padding: '4px',
                      borderRadius: '50%',
                      backgroundColor: 'transparent',
                      border: 'none',
                      cursor: currentTranslationLoading ? 'not-allowed' : 'pointer',
                      transition: 'background-color 0.15s ease',
                    }}
                    title="Re-translate current segment"
                    onClick={(e) => {
                      e.stopPropagation();
                      translate();
                    }}
                    disabled={currentTranslationLoading}
                  >
                    <RefreshOutlinedIcon sx={{ fontSize: 16 }} style={{ animation: currentTranslationLoading ? 'spin 1s linear infinite' : 'none' }} />
                  </button>
                )}
                <button
                  aria-label="Insert translation"
                  style={{
                    color: 'var(--hc-text-subtle)',
                    opacity: resultHovered ? 1 : 0,
                    transition: 'opacity 0.15s ease',
                    padding: '4px',
                    borderRadius: '50%',
                    backgroundColor: 'transparent',
                    border: 'none',
                    cursor: resultCanBeInserted ? 'pointer' : 'not-allowed',
                  }}
                  disabled={!resultCanBeInserted}
                  title="Insert (Ctrl+M)"
                  onClick={(e) => {
                    e.stopPropagation();
                    handleInsert();
                  }}
                >
                  <ContentPasteOutlinedIcon sx={{ fontSize: 16 }} />
                </button>
              </div>
            </div>

            {/* Translation result */}
            <div style={{ padding: '16px', fontSize: '14px' }}>
              <div style={{ color: 'var(--hc-text)', lineHeight: 1.6 }}>
                {currentResult.translated_text}
              </div>

              {/* Confidence indicator */}
              {currentResult.confidence !== undefined && (
                <div style={{ marginTop: '12px', display: 'flex', alignItems: 'center', gap: '8px' }}>
                  <div style={{
                    flex: 1,
                    height: '4px',
                    backgroundColor: 'var(--hc-bg-subtle)',
                    borderRadius: '9999px',
                    overflow: 'hidden',
                  }}>
                    <div
                      style={{
                        height: '100%',
                        backgroundColor: 'var(--hc-primary)',
                        borderRadius: '9999px',
                        transition: 'width 0.3s ease',
                        width: `${currentResult.confidence * 100}%`,
                      }}
                    />
                  </div>
                  <span style={{ fontSize: '10px', color: 'var(--hc-text-subtle)' }}>
                    {Math.round(currentResult.confidence * 100)}% confident
                  </span>
                </div>
              )}

              {/* Alternatives */}
              {currentResult.alternatives && currentResult.alternatives.length > 0 && (
                <div style={{
                  marginTop: '12px',
                  paddingTop: '12px',
                  borderTop: '1px solid var(--hc-border)',
                }}>
                  <div style={{
                    fontSize: '10px',
                    color: 'var(--hc-text-subtle)',
                    textTransform: 'uppercase',
                    letterSpacing: '0.05em',
                    marginBottom: '8px',
                  }}>
                    Alternatives
                  </div>
                  <div style={{ display: 'flex', flexDirection: 'column', gap: '4px' }}>
                    {currentResult.alternatives.map((alt: string, idx: number) => (
                      <button
                        key={idx}
                        onClick={(e) => {
                          e.stopPropagation();
                          if (resultCanBeInserted) {
                            insertMatch(alt);
                          }
                        }}
                        disabled={!resultCanBeInserted}
                        style={{
                          display: 'block',
                          width: '100%',
                          textAlign: 'left',
                          fontSize: '12px',
                          color: 'var(--hc-text-subtle)',
                          padding: '6px 8px',
                          borderRadius: '8px',
                          backgroundColor: 'transparent',
                          border: 'none',
                          cursor: resultCanBeInserted ? 'pointer' : 'not-allowed',
                          transition: 'all 0.15s ease',
                        }}
                      >
                        {alt}
                      </button>
                    ))}
                  </div>
                </div>
              )}
            </div>
          </div>
        )}

        {/* Empty state */}
        {!currentResult && !currentMtError && !currentTranslationLoading && (
          <div style={{
            display: 'flex',
            flexDirection: 'column',
            alignItems: 'center',
            justifyContent: 'center',
            height: '192px',
            color: 'var(--hc-text-subtle)',
          }}>
            <TranslateOutlinedIcon sx={{ fontSize: 40, opacity: 0.3 }} style={{ marginBottom: '12px' }} />
            <p style={{ fontSize: '14px' }}>No translation yet</p>
            <p style={{ fontSize: '12px', marginTop: '4px', opacity: 0.6 }}>
              Select a segment and click Translate
            </p>
          </div>
        )}
      </div>
    </div>
  );
}

export default MTPanel;
