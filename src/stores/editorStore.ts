/**
 * Editor Store
 * 
 * Manages the translation editor state including segments,
 * current selection, and editing state.
 */

import { create } from 'zustand';
import { canEditEditor, canSaveEditor } from '../lib/editorAuthority';
import { devtools } from 'zustand/middleware';
import type { Segment, SegmentStatus, SegmentStatusFilter, SegmentWithContext, MatchType, BatchQaResult } from '../types';
import { segmentApi, qaApi, isBrowserMode } from '../lib/api';
import type { SegmentPatch } from '../types/operation';
import { EMPTY_TARGET_STATUS, isUntranslated } from '../lib/segmentStatus';
import { getMissingTags } from '../lib/tagUtils';
import { useProjectStore } from './projectStore';
import { useSettingsStore } from './settingsStore';

/** Reject acknowledgements from a workspace that has since been replaced. */
let editorScopeGeneration = 0;
let observingEditorScope = false;
function captureMutationScope(): () => boolean {
  // The project store imports this store, so subscribe only after initialization.
  if (!observingEditorScope) {
    observingEditorScope = true;
    useProjectStore.subscribe((state, previous) => {
      if (state.currentProject?.id !== previous.currentProject?.id ||
          state.currentFile?.id !== previous.currentFile?.id ||
          state.isTransitioning !== previous.isTransitioning) editorScopeGeneration += 1;
    });
  }
  const scope = editorScopeGeneration;
  const load = segmentsRequest;
  return () => canEditEditor() && scope === editorScopeGeneration && load === segmentsRequest;
}

/** Coalesce project counter refreshes caused by rapid segment edits. */
let statsRefreshTimer: ReturnType<typeof setTimeout> | null = null;
let pendingSave: Promise<boolean> | null = null;
let pendingConfirmation: Promise<boolean> | null = null;
let completedSaveGeneration = 0;
let segmentsRequest = 0;
let committedRefreshRequest = 0;
const scheduleStatsRefresh = (): void => {
  if (statsRefreshTimer) clearTimeout(statsRefreshTimer);
  statsRefreshTimer = setTimeout(() => {
    statsRefreshTimer = null;
    void useProjectStore.getState().refreshStats();
  }, 400);
};

class EditorRevisionConflict extends Error {
  constructor() {
    super('Translation conflict: the committed segment changed. Your draft is preserved; copy it before discarding and reloading.');
  }
}

/** Target/status edits keep other fields, and use the acknowledged revision as the next base. */
async function applyCheckedEditorEdit(segment: Segment, patch: SegmentPatch): Promise<Segment> {
  const response = await segmentApi.applyEdit({
    operation_id: crypto.randomUUID(), segment_id: segment.id,
    expected_revision: segment.revision, patch,
  });
  if ('conflict' in response.outcome) throw new EditorRevisionConflict();
  if ('rejected' in response.outcome) throw new Error(response.outcome.rejected.message);
  const snapshot = response.outcome.applied.value.segment;
  return { ...segment, revision: snapshot.revision, target: snapshot.target, status: snapshot.status,
    locked: snapshot.locked, staged: snapshot.staged, ...snapshot.voice };
}

/** Match type filter values */
export type MatchFilter = MatchType | 'all' | 'has_match' | 'no_match';

/** Propagation result for tracking */
export interface PropagationResult {
  sourceSegmentId: string;
  targetSegmentIds: string[];
  translatedText: string;
  count: number;
}

/** Undo/redo history entry */
export interface HistoryEntry {
  segmentId: string;
  previousValue: string;
  newValue: string;
  timestamp: number;
}

/** Maximum history entries to keep per segment */
const MAX_HISTORY_PER_SEGMENT = 50;

/** Maximum navigation history length */
const MAX_NAVIGATION_HISTORY = 100;
/** Current history entry was removed before every surviving entry. */
const HISTORY_BEFORE_FIRST = -2;

interface EditorState {
  // State
  segments: Segment[];
  currentSegmentIndex: number;
  currentSegment: Segment | null;
  segmentContext: SegmentWithContext | null;
  editingTarget: string;
  isDirty: boolean;
  isLoading: boolean;
  error: string | null;
  committedConflict: string | null;

  // Filter state
  filterStatus: SegmentStatusFilter;
  filterMatchType: MatchFilter;
  filterQaIssues: boolean;
  searchQuery: string;
  filteredSegments: Segment[];
  
  // QA state
  segmentsWithQaIssues: Set<string>;
  qaLoading: boolean;
  
  // Propagation state
  lastPropagation: PropagationResult | null;
  
  // Undo/redo state
  undoStack: HistoryEntry[];
  redoStack: HistoryEntry[];
  
  // Navigation history state
  navigationHistory: number[];  // Array of segment indices
  navigationHistoryIndex: number;  // -1: latest; -2: before the first surviving entry
  
  // Bookmark state
  bookmarkedSegments: Set<string>;  // Set of segment IDs that are bookmarked

  // Actions
  loadSegments: (fileId: string) => Promise<void>;
  loadProjectSegments: (projectId: string) => Promise<void>;
  refreshCommittedSegments: () => Promise<void>;
  discardConflictedDraft: () => Promise<boolean>;
  selectSegment: (index: number) => Promise<void>;
  selectSegmentById: (id: string) => Promise<void>;
  nextSegment: () => Promise<void>;
  previousSegment: () => Promise<void>;
  nextUntranslated: () => Promise<void>;
  nextTranslated: () => Promise<void>;
  previousUntranslated: () => Promise<void>;
  nextWithNote: () => Promise<void>;
  previousWithNote: () => Promise<void>;
  nextUniqueSegment: () => Promise<void>;
  
  // Editing actions
  setEditingTarget: (target: string) => void;
  saveSegment: () => Promise<boolean>;
  confirmSegment: () => Promise<void>;
  copySourceToTarget: () => void;
  insertMatch: (target: string) => void;
  lockSegment: (locked: boolean) => Promise<void>;
  setSegmentStatus: (segmentId: string, status: SegmentStatus) => Promise<void>;
  cycleCase: () => void;
  insertAllMissingTags: () => void;
  
  // Propagation actions
  getIdenticalSegments: (segmentId: string) => Segment[];
  propagateTranslation: (fromSegmentId: string, toSegmentIds: string[]) => Promise<PropagationResult>;
  undoLastPropagation: () => Promise<void>;
  batchPropagate: () => Promise<{ propagated: number; skipped: number }>;
  
  // Batch operations
  confirmAllSegments: () => Promise<{ confirmed: number; skipped: number }>;
  clearAllTargets: () => Promise<{ cleared: number; skipped: number }>;
  
  // Filter actions
  setFilterStatus: (status: SegmentStatusFilter) => void;
  setFilterMatchType: (matchType: MatchFilter) => void;
  setFilterQaIssues: (enabled: boolean) => void;
  setSearchQuery: (query: string) => void;
  loadQaResults: (projectId: string) => Promise<void>;
  
  // Undo/redo actions
  undo: () => void;
  redo: () => void;
  canUndo: () => boolean;
  canRedo: () => boolean;
  pushHistory: (previousValue: string, newValue: string) => void;
  
  // Navigation history actions
  historyBack: () => Promise<void>;
  historyForward: () => Promise<void>;
  canHistoryBack: () => boolean;
  canHistoryForward: () => boolean;
  
  // Bookmark actions
  toggleBookmark: (segmentId?: string) => void;
  isBookmarked: (segmentId: string) => boolean;
  nextBookmark: () => Promise<void>;
  previousBookmark: () => Promise<void>;
  clearAllBookmarks: () => void;
  
  // Utility
  clearError: () => void;
}

/** A response may only replace the editor that requested it. */
async function loadEditorSegments(
  list: () => Promise<Segment[]>,
  withContext: boolean,
  set: (state: Partial<EditorState>) => void,
  get: () => EditorState,
): Promise<void> {
  const request = ++segmentsRequest;
  const initial = get();
  if (initial.isDirty || pendingSave || pendingConfirmation) {
    set({ isLoading: false });
    return;
  }
  const project = useProjectStore.getState();
  let contextChanged = false;
  const unsubscribe = useProjectStore.subscribe(state => {
    if (state.currentProject?.id !== project.currentProject?.id ||
        state.currentFile?.id !== project.currentFile?.id ||
        (!project.isTransitioning && state.isTransitioning)) contextChanged = true;
  });
  const isCurrent = () => request === segmentsRequest && !contextChanged;
  const draftUnchanged = () => !get().isDirty && !pendingSave && !pendingConfirmation &&
    get().currentSegment === initial.currentSegment && get().editingTarget === initial.editingTarget;
  set({ isLoading: true, error: null });
  try {
    const segments = await list();
    if (!isCurrent() || !draftUnchanged()) return;
    const filtered = applyFilters(segments, 'all', 'all', false, new Set(), '');
    const first = filtered[0] || null;
    set({ segments, filteredSegments: filtered, currentSegmentIndex: 0,
      currentSegment: first, editingTarget: first?.target || '', isDirty: false,
      isLoading: false, segmentContext: null, committedConflict: null });
    if (withContext && first) {
      // Context is supplementary: its failure must not replace a newer error.
      try {
        const context = await segmentApi.getWithContext(first.id);
        if (isCurrent() && get().currentSegment === first) set({ segmentContext: context });
      } catch { /* Keep the successfully loaded segments. */ }
    }
  } catch (error) {
    if (isCurrent() && draftUnchanged()) {
      set({ error: error instanceof Error ? error.message : 'Failed to load segments' });
    }
  } finally {
    unsubscribe();
    if (request === segmentsRequest) set({ isLoading: false });
  }
}

function remapNavigationHistory(state: EditorState, filtered: Segment[]): Partial<EditorState> {
  const positions = new Map(filtered.map((segment, index) => [segment.id, index]));
  const navigationHistory: number[] = [];
  let navigationHistoryIndex = -1;
  state.navigationHistory.forEach((oldIndex, historyIndex) => {
    const id = state.filteredSegments[oldIndex]?.id;
    const nextIndex = id === undefined ? undefined : positions.get(id);
    if (nextIndex === undefined) return;
    navigationHistory.push(nextIndex);
    if (state.navigationHistoryIndex >= 0 && historyIndex <= state.navigationHistoryIndex) {
      navigationHistoryIndex = navigationHistory.length - 1;
    }
  });
  if (navigationHistoryIndex === -1 && state.navigationHistoryIndex !== -1 && navigationHistory.length) {
    navigationHistoryIndex = HISTORY_BEFORE_FIRST;
  }
  return { navigationHistory, navigationHistoryIndex };
}

async function reconcileCommittedSegments(
  discard: boolean,
  set: (state: Partial<EditorState>) => void,
  get: () => EditorState,
): Promise<boolean> {
  const request = ++committedRefreshRequest;
  const project = useProjectStore.getState();
  if (!project.currentProject || project.isTransitioning || get().isLoading || pendingSave || pendingConfirmation ||
      (discard && !get().committedConflict)) return false;
  const initial = get();
  let draftChanged = false;
  const unsubscribeDraft = discard ? useEditorStore.subscribe(state => {
    if (state.currentSegment !== initial.currentSegment || state.editingTarget !== initial.editingTarget) draftChanged = true;
  }) : () => {};
  const loadGeneration = segmentsRequest;
  const saveGeneration = completedSaveGeneration;
  let contextChanged = false;
  const unsubscribe = useProjectStore.subscribe(state => {
    if (state.currentProject?.id !== project.currentProject?.id ||
        state.currentFile?.id !== project.currentFile?.id || state.isTransitioning) contextChanged = true;
  });
  const isCurrent = () => request === committedRefreshRequest && !contextChanged &&
    loadGeneration === segmentsRequest && saveGeneration === completedSaveGeneration && !pendingSave && !pendingConfirmation && !draftChanged && (!discard || canEditEditor());
  try {
    const segments = project.currentFile
      ? await segmentApi.listByFile(project.currentFile.id)
      : await segmentApi.listByProject(project.currentProject.id);
    if (!isCurrent()) return false;
    const state = get();
    const byId = new Map(segments.map(segment => [segment.id, segment]));
    const committed = state.currentSegment ? byId.get(state.currentSegment.id) ?? null : null;
    const baseline = state.currentSegment;
    const conflict = discard ? null : state.isDirty && baseline && (!committed ||
      committed.revision !== baseline.revision || committed.target !== baseline.target)
      ? 'Translation conflict: the committed segment changed or was removed. Your draft is preserved; copy it before discarding and reloading.'
      : state.committedConflict;
    const keepDraft = !discard && (state.isDirty || !!conflict);
    const currentSegment = keepDraft ? baseline : committed;
    const filteredSegments = applyFilters(segments, state.filterStatus, state.filterMatchType,
      state.filterQaIssues, state.segmentsWithQaIssues, state.searchQuery);
    set({
      segments, filteredSegments, currentSegment,
      ...remapNavigationHistory(state, filteredSegments),
      currentSegmentIndex: currentSegment ? filteredSegments.findIndex(segment => segment.id === currentSegment.id) : -1,
      editingTarget: keepDraft ? state.editingTarget : committed?.target ?? '',
      isDirty: discard ? false : state.isDirty,
      committedConflict: conflict,
      error: discard ? null : conflict || state.error,
      segmentContext: state.segmentContext && currentSegment
        ? { ...state.segmentContext, current: currentSegment } : null,
    });
    return true;
  } catch (error) {
    if (isCurrent()) set({ error: get().committedConflict ||
      (error instanceof Error ? error.message : 'Failed to refresh committed segments') });
    return false;
  } finally {
    unsubscribe();
    unsubscribeDraft();
  }
}


/** Flush the draft without waiting on a confirmation that owns this prerequisite. */
async function saveEditorDraft(
  set: (state: Partial<EditorState> | ((state: EditorState) => Partial<EditorState>)) => void,
  get: () => EditorState,
): Promise<boolean> {
  if (!get().currentSegment || (!get().isDirty && !pendingSave)) return true;
  if (!canSaveEditor()) {
    set({ error: 'Cannot save: this window does not have editor ownership.' });
    return false;
  }
  if (get().committedConflict) {
    set({ error: get().committedConflict });
    return false;
  }
  if (pendingSave) return pendingSave;
  const { currentSegment, editingTarget, isDirty } = get();
  if (!currentSegment || !isDirty) return true;

  pendingSave = (async () => {
    try {
      const newStatus: SegmentStatus = 'draft';

      const saved = isBrowserMode()
        ? (await segmentApi.updateTarget(currentSegment.id, editingTarget, newStatus),
          { ...currentSegment, target: editingTarget, status: newStatus })
        : await applyCheckedEditorEdit(currentSegment, {
          target: { set: editingTarget }, status: { set: newStatus },
        });

      completedSaveGeneration += 1;
      // Update local state
      set((state) => ({
        isDirty: state.currentSegment?.id === currentSegment.id
          ? state.editingTarget !== saved.target : state.isDirty,
        error: null,
        segments: state.segments.map((s) =>
          s.id === currentSegment.id
            ? { ...s, ...saved }
            : s
        ),
        filteredSegments: state.filteredSegments.map((s) =>
          s.id === currentSegment.id
            ? { ...s, ...saved }
            : s
        ),
        currentSegment: state.currentSegment?.id === currentSegment.id ? saved : state.currentSegment,
      }));

      scheduleStatsRefresh();
      return true;
    } catch (error) {
      set({
        error: error instanceof Error ? error.message : 'Failed to save segment',
        ...(error instanceof EditorRevisionConflict ? { committedConflict: error.message } : {}),
      });
      return false;
    }
  })();
  try {
    return await pendingSave;
  } finally {
    pendingSave = null;
  }
}

export const useEditorStore = create<EditorState>()(
  devtools(
    (set, get) => ({
      // Initial state
      segments: [],
      currentSegmentIndex: 0,
      currentSegment: null,
      segmentContext: null,
      editingTarget: '',
      isDirty: false,
      isLoading: false,
      error: null,
      committedConflict: null,
      filterStatus: 'all',
      filterMatchType: 'all',
      filterQaIssues: false,
      searchQuery: '',
      filteredSegments: [],
      segmentsWithQaIssues: new Set<string>(),
      qaLoading: false,
      lastPropagation: null,
      undoStack: [],
      redoStack: [],
      navigationHistory: [],
      navigationHistoryIndex: -1,
      bookmarkedSegments: new Set<string>(),

      // Load segments by file
      loadSegments: async (fileId) => {
        const project = useProjectStore.getState();
        if (!project.currentProject || project.currentFile?.id !== fileId ||
            project.currentFile.project_id !== project.currentProject.id) return;
        await loadEditorSegments(() => segmentApi.listByFile(fileId), true, set, get);
      },

      // Load segments by project
      loadProjectSegments: async (projectId) => {
        const project = useProjectStore.getState();
        if (project.currentProject?.id !== projectId || project.currentFile) return;
        await loadEditorSegments(() => segmentApi.listByProject(projectId), false, set, get);
      },

      // Reconcile committed authority without replacing the local editing buffer.
      refreshCommittedSegments: async () => {
        await reconcileCommittedSegments(false, set, get);
      },
      discardConflictedDraft: async () => canEditEditor() ? reconcileCommittedSegments(true, set, get) : false,

      // Select segment by index
      selectSegment: async (index) => {
        if (!canEditEditor()) return;
        const { filteredSegments, isDirty, navigationHistory, currentSegmentIndex } = get();
        
        if (index < 0 || index >= filteredSegments.length) return;
        
        // Auto-save if dirty
        if (isDirty || pendingSave || pendingConfirmation) {
          if (!await get().saveSegment() || get().isDirty || !canEditEditor()) return;
        }
        
        const segment = get().filteredSegments.find(s => s.id === filteredSegments[index]?.id);
        if (!segment) return;
        const resolvedIndex = get().filteredSegments.findIndex(s => s.id === segment.id);
        
        // Push to navigation history (only if different from current)
        let newHistory = [...navigationHistory];
        if (newHistory.length === 0 || newHistory[newHistory.length - 1] !== currentSegmentIndex) {
          // Add current position to history before moving
          if (filteredSegments[currentSegmentIndex]) {
            newHistory.push(currentSegmentIndex);
          }
        }
        // Add the new position
        if (newHistory.length === 0 || newHistory[newHistory.length - 1] !== resolvedIndex) {
          newHistory.push(resolvedIndex);
        }
        // Trim history if too long
        if (newHistory.length > MAX_NAVIGATION_HISTORY) {
          newHistory = newHistory.slice(-MAX_NAVIGATION_HISTORY);
        }
        
        set({
          currentSegmentIndex: resolvedIndex,
          currentSegment: segment,
          editingTarget: segment.target,
          isDirty: false,
          navigationHistory: newHistory,
          navigationHistoryIndex: -1, // Reset to latest
        });
        
        // Load context
        try {
          const context = await segmentApi.getWithContext(segment.id);
          if (get().currentSegment === segment) set({ segmentContext: context });
        } catch {
          // Ignore context errors
        }
      },

      // Select segment by ID
      selectSegmentById: async (id) => {
        if (!canEditEditor()) return;
        const { filteredSegments } = get();
        const index = filteredSegments.findIndex((s) => s.id === id);
        if (index !== -1) {
          await get().selectSegment(index);
        }
      },

      // Navigate to next segment
      nextSegment: async () => {
        if (!canEditEditor()) return;
        const { currentSegmentIndex, filteredSegments } = get();
        if (currentSegmentIndex < filteredSegments.length - 1) {
          await get().selectSegment(currentSegmentIndex + 1);
        }
      },

      // Navigate to previous segment
      previousSegment: async () => {
        if (!canEditEditor()) return;
        const { currentSegmentIndex } = get();
        if (currentSegmentIndex > 0) {
          await get().selectSegment(currentSegmentIndex - 1);
        }
      },

      // Navigate to next untranslated segment
      nextUntranslated: async () => {
        if (!canEditEditor()) return;
        const { currentSegmentIndex, filteredSegments } = get();
        const nextIndex = filteredSegments.findIndex(
          (s, i) => i > currentSegmentIndex && isUntranslated(s)
        );
        if (nextIndex !== -1) {
          await get().selectSegment(nextIndex);
        }
      },

      // Navigate to next translated segment (has content)
      nextTranslated: async () => {
        if (!canEditEditor()) return;
        const { currentSegmentIndex, filteredSegments } = get();
        const nextIndex = filteredSegments.findIndex(
          (s, i) => i > currentSegmentIndex && s.target && s.target.trim() !== ''
        );
        if (nextIndex !== -1) {
          await get().selectSegment(nextIndex);
        }
      },

      // Navigate to previous untranslated segment
      previousUntranslated: async () => {
        if (!canEditEditor()) return;
        const { currentSegmentIndex, filteredSegments } = get();
        // Search backwards from current position
        for (let i = currentSegmentIndex - 1; i >= 0; i--) {
          const candidate = filteredSegments[i];
          if (candidate && isUntranslated(candidate)) {
            await get().selectSegment(i);
            return;
          }
        }
      },

      // Navigate to next segment with notes
      nextWithNote: async () => {
        if (!canEditEditor()) return;
        const { currentSegmentIndex, filteredSegments } = get();
        const nextIndex = filteredSegments.findIndex(
          (s, i) => i > currentSegmentIndex && s.notes && s.notes.length > 0
        );
        if (nextIndex !== -1) {
          await get().selectSegment(nextIndex);
        }
      },

      // Navigate to previous segment with notes
      previousWithNote: async () => {
        if (!canEditEditor()) return;
        const { currentSegmentIndex, filteredSegments } = get();
        // Search backwards from current position
        for (let i = currentSegmentIndex - 1; i >= 0; i--) {
          const segment = filteredSegments[i];
          if (segment?.notes && segment.notes.length > 0) {
            await get().selectSegment(i);
            return;
          }
        }
      },

      // Navigate to next unique segment (first occurrence of repeated source)
      nextUniqueSegment: async () => {
        if (!canEditEditor()) return;
        const { currentSegmentIndex, filteredSegments } = get();
        
        // Build a set of source texts we've seen before current position
        const seenSources = new Set<string>();
        for (let i = 0; i <= currentSegmentIndex; i++) {
          const seg = filteredSegments[i];
          if (seg) {
            seenSources.add(seg.source.toLowerCase().trim());
          }
        }
        
        // Find next segment whose source hasn't been seen yet
        for (let i = currentSegmentIndex + 1; i < filteredSegments.length; i++) {
          const seg = filteredSegments[i];
          if (seg) {
            const normalizedSource = seg.source.toLowerCase().trim();
            if (!seenSources.has(normalizedSource)) {
              await get().selectSegment(i);
              return;
            }
            seenSources.add(normalizedSource);
          }
        }
      },

      // Set editing target (called on every keystroke)
      setEditingTarget: (target) => {
        if (!canEditEditor()) return;
        const { currentSegment } = get();
        set({
          editingTarget: target,
          isDirty: target !== currentSegment?.target,
        });
      },

      // Save current segment
      saveSegment: async () => {
        // A confirmation is a write too: its receipt supplies the base for newer typing.
        if (pendingConfirmation) {
          if (!canSaveEditor()) {
            set({ error: 'Cannot save: this window does not have editor ownership.' });
            return false;
          }
          if (!await pendingConfirmation) return false;
        }
        return saveEditorDraft(set, get);
      },

      // Confirm segment (mark as reviewed)
      confirmSegment: async () => {
        if (!canEditEditor()) return;
        if (pendingConfirmation) {
          await pendingConfirmation;
          return;
        }
        const { currentSegment } = get();
        if (!currentSegment) return;

        // Register the entire save/confirm sequence before yielding to another flush.
        pendingConfirmation = (async () => {
          try {
            if (get().isDirty || pendingSave) {
              if (!await saveEditorDraft(set, get) || get().isDirty || !canEditEditor()) return false;
            }
            if (get().currentSegment?.id !== currentSegment.id) return false;
            const base = get().currentSegment!;
            const confirmed = isBrowserMode()
              ? (await segmentApi.confirm(base.id), { ...base, status: 'reviewed' as SegmentStatus })
              : await applyCheckedEditorEdit(base, { status: { set: 'reviewed' } });
            completedSaveGeneration += 1;
            set((state) => ({
              segments: state.segments.map(s => s.id === base.id ? { ...s, ...confirmed } : s),
              filteredSegments: state.filteredSegments.map(s => s.id === base.id ? { ...s, ...confirmed } : s),
              currentSegment: state.currentSegment?.id === base.id ? confirmed : state.currentSegment,
            }));
            scheduleStatsRefresh();
            return true;
          } catch (error) {
            set({
              error: error instanceof Error ? error.message : 'Failed to confirm segment',
              ...(error instanceof EditorRevisionConflict ? { committedConflict: error.message } : {}),
            });
            return false;
          }
        })().finally(() => { pendingConfirmation = null; });
        if (!await pendingConfirmation) return;

        // Release the write barrier before navigation can request its own flush.
        if (get().isDirty || get().currentSegment?.id !== currentSegment.id || !canEditEditor()) return;
        const goToUntranslated =
          useSettingsStore.getState().settings.go_to_next_untranslated_after_confirm;
        const indexBefore = get().currentSegmentIndex;
        if (goToUntranslated) await get().nextUntranslated();
        if (get().currentSegmentIndex === indexBefore) await get().nextSegment();
      },

      // Copy source to target
      copySourceToTarget: () => {
        if (!canEditEditor()) return;
        const { currentSegment } = get();
        if (currentSegment) {
          set({
            editingTarget: currentSegment.source,
            isDirty: true,
          });
        }
      },

      // Insert TM match into target
      insertMatch: (target) => {
        if (!canEditEditor()) return;
        set({
          editingTarget: target,
          isDirty: true,
        });
      },

      // Cycle through case transformations: lower -> UPPER -> Title -> Sentence
      cycleCase: () => {
        if (!canEditEditor()) return;
        const { editingTarget } = get();
        if (!editingTarget) return;
        
        const text = editingTarget;
        const isAllLower = text === text.toLowerCase();
        const isAllUpper = text === text.toUpperCase();
        const isTitleCase = text.split(/\s+/).every(word => {
          if (word.length === 0) return true;
          const firstChar = word.charAt(0);
          if (!firstChar) return true;
          return firstChar === firstChar.toUpperCase() && word.slice(1) === word.slice(1).toLowerCase();
        });
        
        let newText: string;
        
        if (isAllLower) {
          // lower -> UPPER
          newText = text.toUpperCase();
        } else if (isAllUpper) {
          // UPPER -> Title Case
          newText = text.toLowerCase().replace(/\b\w/g, c => c.toUpperCase());
        } else if (isTitleCase) {
          // Title -> Sentence case (capitalize first letter only)
          newText = text.toLowerCase().replace(/^\w/, c => c.toUpperCase());
        } else {
          // Any other -> lower
          newText = text.toLowerCase();
        }
        
        set({
          editingTarget: newText,
          isDirty: true,
        });
      },

      // Insert all missing tags at the end of target
      insertAllMissingTags: () => {
        if (!canEditEditor()) return;
        const { currentSegment, editingTarget } = get();
        if (!currentSegment) return;
        
        const missingTags = getMissingTags(currentSegment.source, editingTarget);
        if (missingTags.length === 0) return;
        
        const allTags = missingTags.map(t => t.content).join('');
        const newValue = editingTarget + allTags;
        
        set({
          editingTarget: newValue,
          isDirty: true,
        });
      },

      // Lock/unlock segment
      lockSegment: async (locked) => {
        if (!canEditEditor()) return;
        const { currentSegment } = get();
        if (!currentSegment) return;

        const isCurrent = captureMutationScope();
        try {
          await segmentApi.lock(currentSegment.id, locked);
          
          if (!isCurrent()) return;
          set((state) => ({
            segments: state.segments.map((s) =>
              s.id === currentSegment.id ? { ...s, locked } : s
            ),
            filteredSegments: state.filteredSegments.map((s) =>
              s.id === currentSegment.id ? { ...s, locked } : s
            ),
            currentSegment: state.currentSegment?.id === currentSegment.id
              ? { ...state.currentSegment, locked } : state.currentSegment,
          }));
        } catch (error) {
          if (!isCurrent()) return;
          set({
            error: error instanceof Error ? error.message : 'Failed to lock segment',
          });
        }
      },

      // Set segment status
      setSegmentStatus: async (segmentId, status) => {
        if (!canEditEditor()) return;
        const { segments } = get();
        const segment = segments.find(s => s.id === segmentId);
        if (!segment) return;

        const isCurrent = captureMutationScope();
        try {
          await segmentApi.updateTarget(segmentId, segment.target, status);
          
          if (!isCurrent()) return;
          set((state) => ({
            segments: state.segments.map((s) =>
              s.id === segmentId ? { ...s, status } : s
            ),
            filteredSegments: state.filteredSegments.map((s) =>
              s.id === segmentId ? { ...s, status } : s
            ),
            currentSegment: state.currentSegment?.id === segmentId
              ? { ...state.currentSegment, status }
              : state.currentSegment,
          }));
        } catch (error) {
          if (!isCurrent()) return;
          set({
            error: error instanceof Error ? error.message : 'Failed to update segment status',
          });
        }
      },

      // Set filter status
      setFilterStatus: (status) => {
        if (!canEditEditor()) return;
        const { segments, searchQuery, filterMatchType, filterQaIssues, segmentsWithQaIssues } = get();
        const filtered = applyFilters(segments, status, filterMatchType, filterQaIssues, segmentsWithQaIssues, searchQuery);
        set({
          filterStatus: status,
          filteredSegments: filtered,
          ...retainEditorSelection(get(), filtered),
        });
      },

      // Set filter match type
      setFilterMatchType: (matchType) => {
        if (!canEditEditor()) return;
        const { segments, filterStatus, searchQuery, filterQaIssues, segmentsWithQaIssues } = get();
        const filtered = applyFilters(segments, filterStatus, matchType, filterQaIssues, segmentsWithQaIssues, searchQuery);
        set({
          filterMatchType: matchType,
          filteredSegments: filtered,
          ...retainEditorSelection(get(), filtered),
        });
      },

      // Set search query
      setSearchQuery: (query) => {
        if (!canEditEditor()) return;
        const { segments, filterStatus, filterMatchType, filterQaIssues, segmentsWithQaIssues } = get();
        const filtered = applyFilters(segments, filterStatus, filterMatchType, filterQaIssues, segmentsWithQaIssues, query);
        set({
          searchQuery: query,
          filteredSegments: filtered,
          ...retainEditorSelection(get(), filtered),
        });
      },

      // Set QA issues filter
      setFilterQaIssues: (enabled) => {
        if (!canEditEditor()) return;
        const { segments, filterStatus, filterMatchType, segmentsWithQaIssues, searchQuery } = get();
        const filtered = applyFilters(segments, filterStatus, filterMatchType, enabled, segmentsWithQaIssues, searchQuery);
        set({
          filterQaIssues: enabled,
          filteredSegments: filtered,
          ...retainEditorSelection(get(), filtered),
        });
      },

      // Load QA results for filtering
      loadQaResults: async (projectId) => {
        set({ qaLoading: true });
        try {
          const result: BatchQaResult = await qaApi.runBatch(projectId);
          const issueIds = new Set<string>();
          for (const qaResult of result.results) {
            if (qaResult.issues && qaResult.issues.length > 0) {
              issueIds.add(qaResult.segment_id);
            }
          }
          set({ segmentsWithQaIssues: issueIds, qaLoading: false });
        } catch (error) {
          console.error('Failed to load QA results:', error);
          set({ qaLoading: false });
        }
      },

      // Get identical segments (same source text)
      getIdenticalSegments: (segmentId) => {
        const { segments } = get();
        const sourceSegment = segments.find(s => s.id === segmentId);
        if (!sourceSegment) return [];
        
        // Find all segments with identical source text (excluding the source segment itself)
        const normalizedSource = sourceSegment.source.toLowerCase().trim();
        return segments.filter(s => 
          s.id !== segmentId && 
          s.source.toLowerCase().trim() === normalizedSource &&
          !s.locked
        );
      },

      // Propagate translation to identical segments
      propagateTranslation: async (fromSegmentId, toSegmentIds) => {
        if (!canEditEditor()) return { sourceSegmentId: fromSegmentId, targetSegmentIds: [], translatedText: '', count: 0 };
        const { segments } = get();
        const isCurrent = captureMutationScope();
        const sourceSegment = segments.find(s => s.id === fromSegmentId);
        
        if (!sourceSegment || !sourceSegment.target) {
          throw new Error('Source segment has no translation');
        }

        const translatedText = sourceSegment.target;
        const targetStatus: SegmentStatus = 'draft'; // Propagated translations start as draft

        // Update each target segment
        const errors: string[] = [];
        const updatedIds = new Set<string>();
        for (const targetId of toSegmentIds) {
          try {
            if (!isCurrent()) break;
            await segmentApi.updateTarget(targetId, translatedText, targetStatus);
            updatedIds.add(targetId);
          } catch {
            errors.push(`Failed to propagate to segment ${targetId}`);
          }
        }

        if (!isCurrent()) return { sourceSegmentId: fromSegmentId, targetSegmentIds: [...updatedIds], translatedText, count: updatedIds.size };
        if (errors.length > 0) {
          set({ error: errors.join('; ') });
        }

        const { currentSegment, filterStatus, filterMatchType, filterQaIssues, segmentsWithQaIssues, searchQuery } = get();
        // Merge acknowledgements into the live rows and selection.
        const updatedSegments = get().segments.map(s => {
          if (updatedIds.has(s.id)) {
            return { ...s, target: translatedText, status: targetStatus };
          }
          return s;
        });

        const filtered = applyFilters(updatedSegments, filterStatus, filterMatchType, filterQaIssues, segmentsWithQaIssues, searchQuery);
        
        const result: PropagationResult = {
          sourceSegmentId: fromSegmentId,
          targetSegmentIds: [...updatedIds],
          translatedText,
          count: updatedIds.size,
        };

        set({
          segments: updatedSegments,
          filteredSegments: filtered,
          lastPropagation: result,
          // Update current segment if it was one of the targets
          currentSegment: currentSegment && updatedIds.has(currentSegment.id)
            ? { ...currentSegment, target: translatedText, status: targetStatus }
            : currentSegment,
        });

        return result;
      },

      // Undo last propagation
      undoLastPropagation: async () => {
        if (!canEditEditor()) return;
        const { lastPropagation } = get();
        const isCurrent = captureMutationScope();
        
        if (!lastPropagation) {
          throw new Error('No propagation to undo');
        }

        // Clear targets on propagated segments
        const errors: string[] = [];
        const updatedIds = new Set<string>();
        for (const targetId of lastPropagation.targetSegmentIds) {
          try {
            if (!isCurrent()) break;
            await segmentApi.updateTarget(targetId, '', EMPTY_TARGET_STATUS);
            updatedIds.add(targetId);
          } catch {
            errors.push(`Failed to undo propagation on segment ${targetId}`);
          }
        }

        if (!isCurrent()) return;
        if (errors.length > 0) {
          set({ error: errors.join('; ') });
        }

        const { currentSegment, filterStatus, filterMatchType, filterQaIssues, segmentsWithQaIssues, searchQuery } = get();
        // Merge acknowledgements into the live rows and selection.
        const updatedSegments = get().segments.map(s => {
          if (updatedIds.has(s.id)) {
            return { ...s, target: '', status: EMPTY_TARGET_STATUS };
          }
          return s;
        });

        const filtered = applyFilters(updatedSegments, filterStatus, filterMatchType, filterQaIssues, segmentsWithQaIssues, searchQuery);

        set({
          segments: updatedSegments,
          filteredSegments: filtered,
          lastPropagation: lastPropagation.targetSegmentIds.every(id => updatedIds.has(id)) ? null : {
            ...lastPropagation,
            targetSegmentIds: lastPropagation.targetSegmentIds.filter(id => !updatedIds.has(id)),
            count: lastPropagation.targetSegmentIds.filter(id => !updatedIds.has(id)).length,
          },
          currentSegment: currentSegment && updatedIds.has(currentSegment.id)
            ? { ...currentSegment, target: '', status: EMPTY_TARGET_STATUS }
            : currentSegment,
        });
      },

      // Batch propagate all identical segments in the project
      batchPropagate: async () => {
        if (!canEditEditor()) return { propagated: 0, skipped: get().segments.length };
        const { segments } = get();
        const isCurrent = captureMutationScope();
        
        // Find all segments that have translations
        const translatedSegments = segments.filter(s => s.target && !s.locked);
        
        // Group segments by normalized source text
        const sourceGroups = new Map<string, Segment[]>();
        for (const segment of segments) {
          const normalizedSource = segment.source.toLowerCase().trim();
          if (!sourceGroups.has(normalizedSource)) {
            sourceGroups.set(normalizedSource, []);
          }
          sourceGroups.get(normalizedSource)!.push(segment);
        }
        
        let propagated = 0;
        let skipped = 0;
        const errors: string[] = [];
        const updatedSegmentIds = new Set<string>();
        
        // For each group with multiple segments
        for (const [, group] of sourceGroups) {
          if (group.length <= 1) continue;
          
          // Find the first translated segment in the group
          const sourceSegment = group.find(s => s.target && !s.locked);
          if (!sourceSegment) {
            skipped += group.length;
            continue;
          }
          
          // Propagate to all other segments in the group that don't have translations
          for (const targetSegment of group) {
            if (targetSegment.id === sourceSegment.id) continue;
            if (targetSegment.locked) {
              skipped++;
              continue;
            }
            if (targetSegment.target) {
              skipped++;
              continue; // Already has translation
            }
            
            try {
              if (!isCurrent()) break;
              await segmentApi.updateTarget(targetSegment.id, sourceSegment.target, 'draft');
              updatedSegmentIds.add(targetSegment.id);
              propagated++;
            } catch {
              errors.push(`Failed to propagate to segment ${targetSegment.segment_number + 1}`);
            }
          }
        }
        
        if (!isCurrent()) return { propagated, skipped };
        if (errors.length > 0) {
          set({ error: errors.slice(0, 5).join('; ') + (errors.length > 5 ? ` and ${errors.length - 5} more...` : '') });
        }
        
        const { filterStatus, filterMatchType, filterQaIssues, segmentsWithQaIssues, searchQuery } = get();
        // Merge acknowledgements into the live rows and selection.
        const translationMap = new Map<string, string>();
        for (const segment of translatedSegments) {
          const normalizedSource = segment.source.toLowerCase().trim();
          if (!translationMap.has(normalizedSource)) {
            translationMap.set(normalizedSource, segment.target);
          }
        }
        
        const updatedSegments = get().segments.map(s => {
          if (updatedSegmentIds.has(s.id)) {
            const normalizedSource = s.source.toLowerCase().trim();
            const translation = translationMap.get(normalizedSource);
            if (translation) {
              return { ...s, target: translation, status: 'draft' as SegmentStatus };
            }
          }
          return s;
        });
        
        const filtered = applyFilters(updatedSegments, filterStatus, filterMatchType, filterQaIssues, segmentsWithQaIssues, searchQuery);
        
        set({
          segments: updatedSegments,
          filteredSegments: filtered,
        });
        
        return { propagated, skipped };
      },

      // Confirm all segments with translations
      confirmAllSegments: async () => {
        if (!canEditEditor()) return { confirmed: 0, skipped: get().segments.length };
        const { segments } = get();
        const isCurrent = captureMutationScope();
        
        // Find all segments that have translations and are not already reviewed/approved
        const segmentsToConfirm = segments.filter(s => 
          s.target && 
          s.target.trim() !== '' &&
          !s.locked &&
          s.status !== 'reviewed' &&
          s.status !== 'approved'
        );
        
        let confirmed = 0;
        let skipped = 0;
        const errors: string[] = [];
        const confirmedIds = new Set<string>();
        
        for (const segment of segmentsToConfirm) {
          try {
            if (!isCurrent()) break;
            await segmentApi.confirm(segment.id);
            confirmedIds.add(segment.id);
            confirmed++;
          } catch {
            errors.push(`Failed to confirm segment ${segment.segment_number + 1}`);
            skipped++;
          }
        }
        
        if (!isCurrent()) return { confirmed, skipped };
        if (errors.length > 0) {
          set({ error: errors.slice(0, 5).join('; ') + (errors.length > 5 ? ` and ${errors.length - 5} more...` : '') });
        }
        
        const { currentSegment, filterStatus, filterMatchType, filterQaIssues, segmentsWithQaIssues, searchQuery } = get();
        // Merge acknowledgements into the live rows and selection.
        const updatedSegments = get().segments.map(s => {
          if (confirmedIds.has(s.id)) {
            return { ...s, status: 'reviewed' as SegmentStatus };
          }
          return s;
        });
        
        const filtered = applyFilters(updatedSegments, filterStatus, filterMatchType, filterQaIssues, segmentsWithQaIssues, searchQuery);
        
        set({
          segments: updatedSegments,
          filteredSegments: filtered,
          currentSegment: currentSegment && confirmedIds.has(currentSegment.id)
            ? { ...currentSegment, status: 'reviewed' as SegmentStatus }
            : currentSegment,
        });
        
        return { confirmed, skipped };
      },

      // Clear all targets (reset to empty)
      clearAllTargets: async () => {
        if (!canEditEditor()) return { cleared: 0, skipped: get().segments.length };
        const { segments } = get();
        const isCurrent = captureMutationScope();
        
        // Find all segments that have translations and are not locked
        const segmentsToClear = segments.filter(s => 
          s.target && 
          s.target.trim() !== '' &&
          !s.locked
        );
        
        let cleared = 0;
        let skipped = 0;
        const errors: string[] = [];
        const clearedIds = new Set<string>();
        
        for (const segment of segmentsToClear) {
          try {
            if (!isCurrent()) break;
            await segmentApi.updateTarget(segment.id, '', EMPTY_TARGET_STATUS);
            clearedIds.add(segment.id);
            cleared++;
          } catch {
            errors.push(`Failed to clear segment ${segment.segment_number + 1}`);
            skipped++;
          }
        }
        
        if (!isCurrent()) return { cleared, skipped };
        if (errors.length > 0) {
          set({ error: errors.slice(0, 5).join('; ') + (errors.length > 5 ? ` and ${errors.length - 5} more...` : '') });
        }
        
        const { currentSegment, filterStatus, filterMatchType, filterQaIssues, segmentsWithQaIssues, searchQuery } = get();
        // Merge acknowledgements into the live rows and selection.
        const updatedSegments = get().segments.map(s => {
          if (clearedIds.has(s.id)) {
            return { ...s, target: '', status: EMPTY_TARGET_STATUS };
          }
          return s;
        });
        
        const filtered = applyFilters(updatedSegments, filterStatus, filterMatchType, filterQaIssues, segmentsWithQaIssues, searchQuery);
        
        set({
          segments: updatedSegments,
          filteredSegments: filtered,
          editingTarget: currentSegment && clearedIds.has(currentSegment.id) && !get().isDirty ? '' : get().editingTarget,
          currentSegment: currentSegment && clearedIds.has(currentSegment.id)
            ? { ...currentSegment, target: '', status: EMPTY_TARGET_STATUS }
            : currentSegment,
        });
        
        return { cleared, skipped };
      },

      // Push to undo history (called when editing)
      pushHistory: (previousValue, newValue) => {
        if (!canEditEditor()) return;
        const { currentSegment, undoStack } = get();
        if (!currentSegment || previousValue === newValue) return;
        
        const entry: HistoryEntry = {
          segmentId: currentSegment.id,
          previousValue,
          newValue,
          timestamp: Date.now(),
        };
        
        // Limit history size
        const newStack = [...undoStack, entry].slice(-MAX_HISTORY_PER_SEGMENT);
        
        set({
          undoStack: newStack,
          redoStack: [], // Clear redo on new action
        });
      },

      // Undo last change
      undo: () => {
        if (!canEditEditor()) return;
        const { undoStack, redoStack, currentSegment } = get();
        
        if (undoStack.length === 0 || !currentSegment) return;
        
        const lastEntry = undoStack[undoStack.length - 1];
        if (!lastEntry || lastEntry.segmentId !== currentSegment.id) return;
        
        // Move to redo stack
        const newUndoStack = undoStack.slice(0, -1);
        const newRedoStack = [...redoStack, lastEntry];
        
        // Update editing target
        set({
          undoStack: newUndoStack,
          redoStack: newRedoStack,
          editingTarget: lastEntry.previousValue,
          isDirty: lastEntry.previousValue !== currentSegment.target,
        });
      },

      // Redo last undone change
      redo: () => {
        if (!canEditEditor()) return;
        const { undoStack, redoStack, currentSegment } = get();
        
        if (redoStack.length === 0 || !currentSegment) return;
        
        const lastEntry = redoStack[redoStack.length - 1];
        if (!lastEntry || lastEntry.segmentId !== currentSegment.id) return;
        
        // Move back to undo stack
        const newRedoStack = redoStack.slice(0, -1);
        const newUndoStack = [...undoStack, lastEntry];
        
        // Update editing target
        set({
          undoStack: newUndoStack,
          redoStack: newRedoStack,
          editingTarget: lastEntry.newValue,
          isDirty: lastEntry.newValue !== currentSegment.target,
        });
      },

      // Check if undo is available
      canUndo: () => {
        const { undoStack, currentSegment } = get();
        if (!currentSegment || undoStack.length === 0) return false;
        const lastEntry = undoStack[undoStack.length - 1];
        return !!lastEntry && lastEntry.segmentId === currentSegment.id;
      },

      // Check if redo is available
      canRedo: () => {
        const { redoStack, currentSegment } = get();
        if (!currentSegment || redoStack.length === 0) return false;
        const lastEntry = redoStack[redoStack.length - 1];
        return !!lastEntry && lastEntry.segmentId === currentSegment.id;
      },

      // Navigate back in history
      historyBack: async () => {
        if (!canEditEditor()) return;
        const { navigationHistory, navigationHistoryIndex, filteredSegments, isDirty } = get();
        
        if (navigationHistory.length === 0) return;
        
        // Calculate the new index
        const currentIdx = navigationHistoryIndex === -1 
          ? navigationHistory.length - 1 
          : navigationHistoryIndex;
        
        if (currentIdx <= 0) return; // Already at the beginning
        
        const newIdx = currentIdx - 1;
        const targetSegmentIndex = navigationHistory[newIdx];
        
        if (targetSegmentIndex === undefined || targetSegmentIndex >= filteredSegments.length) return;
        
        // Auto-save if dirty
        if (isDirty || pendingSave || pendingConfirmation) {
          if (!await get().saveSegment() || get().isDirty || !canEditEditor()) return;
        }
        
        const segment = get().filteredSegments.find(s => s.id === filteredSegments[targetSegmentIndex]?.id);
        if (!segment) return;
        const resolvedIndex = get().filteredSegments.findIndex(s => s.id === segment.id);
        
        set({
          navigationHistoryIndex: newIdx,
          currentSegmentIndex: resolvedIndex,
          currentSegment: segment,
          editingTarget: segment.target,
          isDirty: false,
        });
      },

      // Navigate forward in history
      historyForward: async () => {
        if (!canEditEditor()) return;
        const { navigationHistory, navigationHistoryIndex, filteredSegments, isDirty } = get();
        
        if (navigationHistoryIndex === -1 || navigationHistoryIndex >= navigationHistory.length - 1) {
          return; // Already at the latest
        }
        
        const newIdx = navigationHistoryIndex === HISTORY_BEFORE_FIRST ? 0 : navigationHistoryIndex + 1;
        const targetSegmentIndex = navigationHistory[newIdx];
        
        if (targetSegmentIndex === undefined || targetSegmentIndex >= filteredSegments.length) return;
        
        // Auto-save if dirty
        if (isDirty || pendingSave || pendingConfirmation) {
          if (!await get().saveSegment() || get().isDirty || !canEditEditor()) return;
        }
        
        const segment = get().filteredSegments.find(s => s.id === filteredSegments[targetSegmentIndex]?.id);
        if (!segment) return;
        const resolvedIndex = get().filteredSegments.findIndex(s => s.id === segment.id);
        
        // If we're at the end, reset to -1
        const finalIdx = newIdx === navigationHistory.length - 1 ? -1 : newIdx;
        
        set({
          navigationHistoryIndex: finalIdx,
          currentSegmentIndex: resolvedIndex,
          currentSegment: segment,
          editingTarget: segment.target,
          isDirty: false,
        });
      },

      // Check if can go back in history
      canHistoryBack: () => {
        const { navigationHistory, navigationHistoryIndex } = get();
        if (navigationHistory.length === 0) return false;
        const currentIdx = navigationHistoryIndex === -1 
          ? navigationHistory.length - 1 
          : navigationHistoryIndex;
        return currentIdx > 0;
      },

      // Check if can go forward in history
      canHistoryForward: () => {
        const { navigationHistory, navigationHistoryIndex } = get();
        return navigationHistory.length > 0 && navigationHistoryIndex !== -1 && navigationHistoryIndex < navigationHistory.length - 1;
      },

      // Toggle bookmark on a segment (defaults to current segment)
      toggleBookmark: (segmentId?: string) => {
        if (!canEditEditor()) return;
        const { currentSegment, bookmarkedSegments } = get();
        const targetId = segmentId || currentSegment?.id;
        if (!targetId) return;
        
        const newBookmarks = new Set(bookmarkedSegments);
        if (newBookmarks.has(targetId)) {
          newBookmarks.delete(targetId);
        } else {
          newBookmarks.add(targetId);
        }
        
        set({ bookmarkedSegments: newBookmarks });
      },

      // Check if a segment is bookmarked
      isBookmarked: (segmentId: string) => {
        return get().bookmarkedSegments.has(segmentId);
      },

      // Navigate to next bookmarked segment
      nextBookmark: async () => {
        if (!canEditEditor()) return;
        const { currentSegmentIndex, filteredSegments, bookmarkedSegments, isDirty } = get();
        
        if (bookmarkedSegments.size === 0) return;
        
        // Find next bookmarked segment after current position
        for (let i = currentSegmentIndex + 1; i < filteredSegments.length; i++) {
          const segment = filteredSegments[i];
          if (segment && bookmarkedSegments.has(segment.id)) {
            if (isDirty || pendingSave || pendingConfirmation) {
              if (!await get().saveSegment() || get().isDirty || !canEditEditor()) return;
            }
            await get().selectSegmentById(segment.id);
            return;
          }
        }
        
        // Wrap around to beginning
        for (let i = 0; i < currentSegmentIndex; i++) {
          const segment = filteredSegments[i];
          if (segment && bookmarkedSegments.has(segment.id)) {
            if (isDirty || pendingSave || pendingConfirmation) {
              if (!await get().saveSegment() || get().isDirty || !canEditEditor()) return;
            }
            await get().selectSegmentById(segment.id);
            return;
          }
        }
      },

      // Navigate to previous bookmarked segment
      previousBookmark: async () => {
        if (!canEditEditor()) return;
        const { currentSegmentIndex, filteredSegments, bookmarkedSegments, isDirty } = get();
        
        if (bookmarkedSegments.size === 0) return;
        
        // Find previous bookmarked segment before current position
        for (let i = currentSegmentIndex - 1; i >= 0; i--) {
          const segment = filteredSegments[i];
          if (segment && bookmarkedSegments.has(segment.id)) {
            if (isDirty || pendingSave || pendingConfirmation) {
              if (!await get().saveSegment() || get().isDirty || !canEditEditor()) return;
            }
            await get().selectSegmentById(segment.id);
            return;
          }
        }
        
        // Wrap around to end
        for (let i = filteredSegments.length - 1; i > currentSegmentIndex; i--) {
          const segment = filteredSegments[i];
          if (segment && bookmarkedSegments.has(segment.id)) {
            if (isDirty || pendingSave || pendingConfirmation) {
              if (!await get().saveSegment() || get().isDirty || !canEditEditor()) return;
            }
            await get().selectSegmentById(segment.id);
            return;
          }
        }
      },

      // Clear all bookmarks
      clearAllBookmarks: () => {
        if (!canEditEditor()) return;
        set({ bookmarkedSegments: new Set<string>() });
      },

      // Clear error
      clearError: () => {
        set({ error: null });
      },
    }),
    { name: 'editor-store' }
  )
);

// Filtering changes the visible list, never the in-progress editor buffer.
// A hidden current segment remains editable; its row index is -1 until visible.
function retainEditorSelection(state: EditorState, filtered: Segment[]): Partial<EditorState> {
  if (state.currentSegment) {
    return { currentSegmentIndex: filtered.findIndex(segment => segment.id === state.currentSegment!.id) };
  }
  return { currentSegmentIndex: filtered.length ? 0 : -1, currentSegment: filtered[0] ?? null, editingTarget: filtered[0]?.target ?? '' };
}

// Helper function to apply filters
function applyFilters(
  segments: Segment[],
  status: SegmentStatusFilter,
  matchType: MatchFilter,
  filterQaIssues: boolean,
  segmentsWithQaIssues: Set<string>,
  query: string
): Segment[] {
  let filtered = segments;

  // Filter by status
  if (status === 'untranslated') {
    filtered = filtered.filter(isUntranslated);
  } else if (status !== 'all') {
    filtered = filtered.filter((s) => s.status === status);
  }

  // Filter by match type
  if (matchType !== 'all') {
    filtered = filtered.filter((s) => {
      const hasMatch = s.match_info && s.match_info.match_type !== 'none';
      
      switch (matchType) {
        case 'has_match':
          return hasMatch;
        case 'no_match':
          return !hasMatch;
        case 'exact':
          return s.match_info?.match_type === 'exact' ||
                 s.match_info?.match_type === 'context_101' ||
                 s.match_info?.match_type === 'context_102';
        case 'fuzzy':
          return s.match_info?.match_type === 'fuzzy';
        case 'mt':
          return s.match_info?.match_type === 'mt';
        default:
          return s.match_info?.match_type === matchType;
      }
    });
  }

  // Filter by QA issues
  if (filterQaIssues) {
    filtered = filtered.filter((s) => segmentsWithQaIssues.has(s.id));
  }

  // Filter by search query
  if (query.trim()) {
    const lowerQuery = query.toLowerCase();
    filtered = filtered.filter(
      (s) =>
        s.source.toLowerCase().includes(lowerQuery) ||
        s.target.toLowerCase().includes(lowerQuery)
    );
  }

  return filtered;
}
