/**
 * Editor Store
 * 
 * Manages the translation editor state including segments,
 * current selection, and editing state.
 */

import { create } from 'zustand';
import { devtools } from 'zustand/middleware';
import type { Segment, SegmentStatus, SegmentStatusFilter, SegmentWithContext, MatchType, BatchQaResult } from '../types';
import { segmentApi, qaApi } from '../lib/api';
import { isUntranslated, EMPTY_TARGET_STATUS } from '../lib/segmentStatus';
import { getMissingTags } from '../lib/tagUtils';
import { useProjectStore } from './projectStore';
import { useSettingsStore } from './settingsStore';
import { useTmStore } from './tmStore';

/** Coalesce the project stat refreshes triggered by rapid segment edits */
let statsRefreshTimer: ReturnType<typeof setTimeout> | null = null;
let contextRequestToken = 0;
let selectionRequestToken = 0;
let nextSelectionGeneration = 0;
let nextSelectionOperationToken = 0;
const allocateSelectionGeneration = (): number => {
  const currentGeneration = useEditorStore.getState().selectionGeneration ?? 0;
  nextSelectionGeneration = Math.max(nextSelectionGeneration, currentGeneration) + 1;
  return nextSelectionGeneration;
};
const invalidateSegmentOwnership = (): number => {
  // All selection replacements share this operation token. This invalidates
  // autosave, list, navigation, context, and batch continuations together.
  selectionRequestToken += 1;
  const generation = allocateSelectionGeneration();
  const token = `selection-${++nextSelectionOperationToken}`;
  useEditorStore.setState({ selectionGeneration: generation, selectionToken: token });
  contextRequestToken += 1;
  useTmStore.getState().clearMatches();
  return generation;
};
const scheduleStatsRefresh = (): void => {
  if (statsRefreshTimer) clearTimeout(statsRefreshTimer);
  statsRefreshTimer = setTimeout(() => {
    statsRefreshTimer = null;
    void useProjectStore.getState().refreshStats();
  }, 400);
};

/** Human-readable text for a thrown value */
const errorText = (err: unknown): string =>
  err instanceof Error ? err.message : String(err);

/** Match type filter values */
export type MatchFilter = MatchType | 'all' | 'has_match' | 'no_match';

/** Propagation result for tracking */
export interface PropagationResult {
  projectId: string;
  fileId: string;
  sourceSegmentId: string;
  targetSegmentIds: string[];
  translatedText: string;
  count: number;
  /** Number of selected targets whose backend update failed. */
  failed?: number;
}

/** Undo/redo history entry */
export interface HistoryEntry {
  projectId: string;
  fileId: string;
  segmentId: string;
  previousValue: string;
  newValue: string;
  timestamp: number;
}

interface SegmentContextRequest {
  projectId: string;
  fileId: string;
  segmentId: string;
  token: string;
  status: 'pending' | 'succeeded' | 'failed';
}

/** Maximum history entries to keep per segment */
const MAX_HISTORY_PER_SEGMENT = 50;

/** Maximum navigation history length */
const MAX_NAVIGATION_HISTORY = 100;

interface EditorState {
  // State
  segments: Segment[];
  currentSegmentIndex: number;
  currentSegment: Segment | null;
  selectionGeneration: number;
  selectionToken: string;
  segmentContext: SegmentWithContext | null;
  segmentContextRequest: SegmentContextRequest | null;
  editingTarget: string;
  isDirty: boolean;
  isLoading: boolean;
  error: string | null;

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
  navigationHistoryIndex: number;  // Current position in history (-1 means at latest)
  
  // Bookmark state
  bookmarkedSegments: Set<string>;  // Set of segment IDs that are bookmarked

  // Actions
  loadSegments: (fileId: string) => Promise<void>;
  loadProjectSegments: (projectId: string) => Promise<void>;
  selectSegment: (index: number) => Promise<void>;
  selectSegmentById: (id: string) => Promise<void>;
  refreshContext: (segment: Segment, selectionGeneration: number) => Promise<void>;
  clearSelectionOwnership: () => void;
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
  saveSegment: () => Promise<void>;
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
  batchPropagate: () => Promise<{ propagated: number; skipped: number; failed: number }>;
  
  // Batch operations
  confirmAllSegments: () => Promise<{ confirmed: number; skipped: number; failed: number }>;
  clearAllTargets: () => Promise<{ cleared: number; skipped: number; failed: number }>;
  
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

export const useEditorStore = create<EditorState>()(
  devtools(
    (set, get) => ({
      // Initial state
      segments: [],
      currentSegmentIndex: 0,
      currentSegment: null,
      selectionGeneration: 0,
      selectionToken: 'selection-0',
      segmentContext: null,
      segmentContextRequest: null,
      editingTarget: '',
      isDirty: false,
      isLoading: false,
      error: null,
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

      clearSelectionOwnership: () => {
        // Cancel list/select/history continuations as part of teardown. The
        // generation alone protects editor publishers; this token also
        // prevents a late list response from repopulating a closed project.
        const selectionGeneration = invalidateSegmentOwnership();
        set({
          currentSegment: null,
          segmentContext: null,
          segmentContextRequest: null,
          editingTarget: '',
          isDirty: false,
          selectionGeneration,
        });
      },

      refreshContext: async (segment, selectionGeneration) => {
        const contextToken = ++contextRequestToken;
        const contextRequest = {
          projectId: segment.project_id,
          fileId: segment.file_id,
          segmentId: segment.id,
          token: `segment-context-${contextToken}`,
          status: 'pending' as const,
        };
        set({ segmentContext: null, segmentContextRequest: contextRequest });
        try {
          const context = await segmentApi.getWithContext(segment.id, {
            notification: 'silent',
            context: { segmentId: segment.id },
          });
          const current = get().currentSegment;
          if (
            get().selectionGeneration === selectionGeneration &&
            get().segmentContextRequest?.token === contextRequest.token &&
            useProjectStore.getState().currentProject?.id === segment.project_id &&
            current?.project_id === segment.project_id &&
            current.file_id === segment.file_id &&
            current.id === segment.id
          ) set({ segmentContext: context, segmentContextRequest: { ...contextRequest, status: 'succeeded' } });
        } catch {
          if (get().segmentContextRequest?.token === contextRequest.token) {
            set({ segmentContext: null, segmentContextRequest: { ...contextRequest, status: 'failed' } });
          }
        }
      },

      // Load segments by file
      loadSegments: async (fileId) => {
        const activeProjectId = useProjectStore.getState().currentProject?.id;
        const selectionGeneration = invalidateSegmentOwnership();
        const loadToken = selectionRequestToken;
        const activeFileId = useProjectStore.getState().currentFile?.id;
        if (!activeProjectId || activeFileId !== fileId) {
          set({ currentSegment: null, editingTarget: '', isDirty: false, segmentContext: null, segmentContextRequest: null, isLoading: false });
          return;
        }
        set({ isLoading: true, error: null, selectionGeneration, currentSegment: null, editingTarget: '', isDirty: false, segmentContext: null, segmentContextRequest: null });
        try {
          const segments = await segmentApi.listByFile(fileId);
          if (
            loadToken !== selectionRequestToken ||
            get().selectionGeneration !== selectionGeneration ||
            useProjectStore.getState().currentProject?.id !== activeProjectId ||
            useProjectStore.getState().currentFile?.id !== activeFileId
          ) return;
          const filtered = applyFilters(segments, 'all', 'all', false, new Set(), '');
          set({
            segments,
            filteredSegments: filtered,
            currentSegmentIndex: 0,
            currentSegment: filtered[0] || null,
            editingTarget: filtered[0]?.target || '',
            isDirty: false,
            isLoading: false,
          });
          
          // Load context for first segment
          if (filtered[0]) {
            const contextToken = ++contextRequestToken;
            const contextOwner = filtered[0];
            const contextRequest = {
              projectId: contextOwner.project_id,
              fileId: contextOwner.file_id,
              segmentId: contextOwner.id,
              token: `segment-context-${contextToken}`,
              status: 'pending' as const,
            };
            set({ segmentContextRequest: contextRequest });
            try {
              const context = await segmentApi.getWithContext(filtered[0].id, {
                notification: 'silent',
                context: { segmentId: filtered[0].id },
              });
              const current = get().currentSegment;
              if (
                loadToken === selectionRequestToken &&
                contextToken === contextRequestToken &&
                get().segmentContextRequest?.token === contextRequest.token &&
                useProjectStore.getState().currentProject?.id === contextOwner.project_id &&
                useProjectStore.getState().currentFile?.id === contextOwner.file_id &&
                current?.project_id === contextOwner.project_id &&
                current.file_id === contextOwner.file_id &&
                current.id === contextOwner.id
              ) {
                set({ segmentContext: context, segmentContextRequest: { ...contextRequest, status: 'succeeded' } });
              }
            } catch {
              if (get().segmentContextRequest?.token === contextRequest.token) {
                set({ segmentContext: null, segmentContextRequest: { ...contextRequest, status: 'failed' } });
              }
            }
          }
        } catch (error) {
          if (
            loadToken !== selectionRequestToken ||
            get().selectionGeneration !== selectionGeneration ||
            useProjectStore.getState().currentProject?.id !== activeProjectId ||
            useProjectStore.getState().currentFile?.id !== activeFileId
          ) return;
          set({
            error: error instanceof Error ? error.message : 'Failed to load segments',
            isLoading: false,
          });
        }
      },

      // Load segments by project
      loadProjectSegments: async (projectId) => {
        const selectionGeneration = invalidateSegmentOwnership();
        const loadToken = selectionRequestToken;
        set({ isLoading: true, error: null, selectionGeneration, currentSegment: null, editingTarget: '', isDirty: false, segmentContext: null, segmentContextRequest: null });
        try {
          const segments = await segmentApi.listByProject(projectId);
          if (
            loadToken !== selectionRequestToken ||
            get().selectionGeneration !== selectionGeneration ||
            useProjectStore.getState().currentProject?.id !== projectId
          ) return;
          const filtered = applyFilters(segments, 'all', 'all', false, new Set(), '');
          set({
            segments,
            filteredSegments: filtered,
            currentSegmentIndex: 0,
            currentSegment: filtered[0] || null,
            editingTarget: filtered[0]?.target || '',
            isDirty: false,
            isLoading: false,
          });
          if (filtered[0]) {
            const contextToken = ++contextRequestToken;
            const contextOwner = filtered[0];
            const contextRequest = {
              projectId: contextOwner.project_id,
              fileId: contextOwner.file_id,
              segmentId: contextOwner.id,
              token: `segment-context-${contextToken}`,
              status: 'pending' as const,
            };
            set({ segmentContextRequest: contextRequest });
            try {
              const context = await segmentApi.getWithContext(contextOwner.id, {
                notification: 'silent',
                context: { segmentId: contextOwner.id },
              });
              const current = get().currentSegment;
              if (
                loadToken === selectionRequestToken &&
                contextToken === contextRequestToken &&
                get().segmentContextRequest?.token === contextRequest.token &&
                useProjectStore.getState().currentProject?.id === contextOwner.project_id &&
                (!useProjectStore.getState().currentFile || useProjectStore.getState().currentFile?.id === contextOwner.file_id) &&
                current?.project_id === contextOwner.project_id &&
                current.file_id === contextOwner.file_id &&
                current.id === contextOwner.id
              ) {
                set({ segmentContext: context, segmentContextRequest: { ...contextRequest, status: 'succeeded' } });
              }
            } catch {
              if (get().segmentContextRequest?.token === contextRequest.token) {
                set({ segmentContext: null, segmentContextRequest: { ...contextRequest, status: 'failed' } });
              }
            }
          }
        } catch (error) {
          if (
            loadToken !== selectionRequestToken ||
            get().selectionGeneration !== selectionGeneration ||
            useProjectStore.getState().currentProject?.id !== projectId
          ) return;
          set({
            error: error instanceof Error ? error.message : 'Failed to load segments',
            isLoading: false,
          });
        }
      },

      // Select segment by index
      selectSegment: async (index) => {
        const { filteredSegments, isDirty, navigationHistory, currentSegmentIndex } = get();
        
        if (index < 0 || index >= filteredSegments.length) return;
        const segment = filteredSegments[index];
        if (!segment) return;
        const selectionGeneration = invalidateSegmentOwnership();
        const requestToken = selectionRequestToken;
        set({ selectionGeneration, segmentContext: null, segmentContextRequest: null });
        
        // Auto-save if dirty
        if (isDirty) {
          await get().saveSegment();
          if (requestToken !== selectionRequestToken) return;
        }
        
        // Push to navigation history (only if different from current)
        let newHistory = [...navigationHistory];
        if (newHistory.length === 0 || newHistory[newHistory.length - 1] !== currentSegmentIndex) {
          // Add current position to history before moving
          if (filteredSegments[currentSegmentIndex]) {
            newHistory.push(currentSegmentIndex);
          }
        }
        // Add the new position
        if (newHistory.length === 0 || newHistory[newHistory.length - 1] !== index) {
          newHistory.push(index);
        }
        // Trim history if too long
        if (newHistory.length > MAX_NAVIGATION_HISTORY) {
          newHistory = newHistory.slice(-MAX_NAVIGATION_HISTORY);
        }
        
        set({
          currentSegmentIndex: index,
          currentSegment: segment,
          editingTarget: segment.target,
          isDirty: false,
          segmentContext: null,
          segmentContextRequest: null,
          navigationHistory: newHistory,
          navigationHistoryIndex: -1, // Reset to latest
        });
        
        // Load context
        const contextToken = ++contextRequestToken;
        const contextRequest = {
          projectId: segment.project_id,
          fileId: segment.file_id,
          segmentId: segment.id,
          token: `segment-context-${contextToken}`,
          status: 'pending' as const,
        };
        set({ segmentContextRequest: contextRequest });
        try {
          const context = await segmentApi.getWithContext(segment.id, {
            notification: 'silent',
            context: { segmentId: segment.id },
          });
          const current = get().currentSegment;
          if (
            requestToken === selectionRequestToken &&
            contextToken === contextRequestToken &&
            get().segmentContextRequest?.token === contextRequest.token &&
            useProjectStore.getState().currentProject?.id === segment.project_id &&
            (!useProjectStore.getState().currentFile || useProjectStore.getState().currentFile?.id === segment.file_id) &&
            current?.project_id === segment.project_id &&
            current.file_id === segment.file_id &&
            current.id === segment.id
          ) {
            set({ segmentContext: context, segmentContextRequest: { ...contextRequest, status: 'succeeded' } });
          }
        } catch {
          if (get().segmentContextRequest?.token === contextRequest.token) {
            set({ segmentContext: null, segmentContextRequest: { ...contextRequest, status: 'failed' } });
          }
        }
      },

      // Select segment by ID
      selectSegmentById: async (id) => {
        const { filteredSegments } = get();
        const index = filteredSegments.findIndex((s) => s.id === id);
        if (index !== -1) {
          await get().selectSegment(index);
        }
      },

      // Navigate to next segment
      nextSegment: async () => {
        const { currentSegmentIndex, filteredSegments } = get();
        if (currentSegmentIndex < filteredSegments.length - 1) {
          await get().selectSegment(currentSegmentIndex + 1);
        }
      },

      // Navigate to previous segment
      previousSegment: async () => {
        const { currentSegmentIndex } = get();
        if (currentSegmentIndex > 0) {
          await get().selectSegment(currentSegmentIndex - 1);
        }
      },

      // Navigate to next untranslated segment
      nextUntranslated: async () => {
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
        const { currentSegment } = get();
        set({
          editingTarget: target,
          isDirty: target !== currentSegment?.target,
        });
      },

      // Save current segment
      saveSegment: async () => {
        const { currentSegment, editingTarget, isDirty, selectionGeneration } = get();
        const activeProject = useProjectStore.getState().currentProject;
        const activeFile = useProjectStore.getState().currentFile;
        if (!currentSegment || !isDirty || activeProject?.id !== currentSegment.project_id || (activeFile && activeFile.id !== currentSegment.file_id)) return;
        const savedSegment = currentSegment;
        const savedTarget = editingTarget;
        const savedGeneration = selectionGeneration;

        try {
          const newStatus: SegmentStatus = 'draft';
          
          await segmentApi.updateTarget(
            savedSegment.id,
            savedTarget,
            newStatus
          );

          // The native update succeeded even when navigation/filtering moved
          // the editor elsewhere. Never restore the old editor snapshot into
          // the new selection; the durable result remains successful.
          const latest = get();
          const latestSegment = latest.currentSegment;
          const ownsEditor = latest.selectionGeneration === savedGeneration &&
            sameSegment(latestSegment, savedSegment) &&
            latest.editingTarget === savedTarget;

          // Always reconcile the durable response into canonical segment data,
          // even when navigation/filtering moved the editor elsewhere. Only an
          // exact, unchanged editor operation may reclaim its clean state.
          set((state) => ({
            isDirty: ownsEditor ? false : state.isDirty,
            segments: state.segments.map((s) =>
              sameSegment(s, savedSegment)
                ? { ...s, target: savedTarget, status: newStatus }
                : s
            ),
            filteredSegments: state.filteredSegments.map((s) =>
              sameSegment(s, savedSegment)
                ? { ...s, target: savedTarget, status: newStatus }
                : s
            ),
            currentSegment: ownsEditor && state.currentSegment
              ? { ...state.currentSegment, target: savedTarget, status: newStatus }
              : state.currentSegment,
          }));

          scheduleStatsRefresh();
        } catch (error) {
          const latest = get();
          const latestSegment = latest.currentSegment;
          if (
            latest.selectionGeneration !== savedGeneration ||
            latestSegment?.id !== savedSegment.id ||
            latestSegment?.file_id !== savedSegment.file_id ||
            latestSegment?.project_id !== savedSegment.project_id
          ) return;
          set({
            error: error instanceof Error ? error.message : 'Failed to save segment',
          });
        }
      },

      // Confirm segment (mark as reviewed)
      confirmSegment: async () => {
        const { currentSegment, selectionGeneration } = get();
        if (!currentSegment) return;
        const ownedSegment = currentSegment;

        try {
          // First save if dirty
          if (get().isDirty) {
            await get().saveSegment();
          }
          if (get().selectionGeneration !== selectionGeneration || !sameSegment(get().currentSegment, ownedSegment)) return;
          // Then confirm
          await segmentApi.confirm(ownedSegment.id);
          const latest = get();
          const ownsCurrent = latest.selectionGeneration === selectionGeneration && sameSegment(latest.currentSegment, ownedSegment);
          
          // Update local state
          set((state) => ({
            segments: state.segments.map((s) =>
              sameSegment(s, ownedSegment)
                ? { ...s, status: 'reviewed' as SegmentStatus }
                : s
            ),
            filteredSegments: state.filteredSegments.map((s) =>
              sameSegment(s, ownedSegment)
                ? { ...s, status: 'reviewed' as SegmentStatus }
                : s
            ),
            currentSegment: ownsCurrent && state.currentSegment
              ? { ...state.currentSegment, target: latest.editingTarget, status: 'reviewed' as SegmentStatus }
              : state.currentSegment,
          }));

          if (!ownsCurrent) return;

          scheduleStatsRefresh();

          // Move on: to the next untranslated segment when configured, else the
          // next segment; fall back to the next segment when none is left.
          const goToUntranslated =
            useSettingsStore.getState().settings.go_to_next_untranslated_after_confirm;
          const indexBefore = get().currentSegmentIndex;
          if (goToUntranslated) {
            await get().nextUntranslated();
          }
          if (get().currentSegmentIndex === indexBefore) {
            await get().nextSegment();
          }
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to confirm segment',
          });
        }
      },

      // Copy source to target
      copySourceToTarget: () => {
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
        set({
          editingTarget: target,
          isDirty: true,
        });
      },

      // Cycle through case transformations: lower -> UPPER -> Title -> Sentence
      cycleCase: () => {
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
        const { currentSegment, selectionGeneration } = get();
        if (!currentSegment) return;
        const ownedSegment = currentSegment;

        try {
          await segmentApi.lock(currentSegment.id, locked);
          const latest = get();
          const ownsCurrent = latest.selectionGeneration === selectionGeneration &&
            sameSegment(latest.currentSegment, ownedSegment);
          set((state) => ({
            segments: state.segments.map((s) =>
              sameSegment(s, ownedSegment) ? { ...s, locked } : s
            ),
            filteredSegments: state.filteredSegments.map((s) =>
              sameSegment(s, ownedSegment) ? { ...s, locked } : s
            ),
            currentSegment: ownsCurrent && state.currentSegment
              ? { ...state.currentSegment, locked }
              : state.currentSegment,
          }));
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to lock segment',
          });
        }
      },

      // Set segment status
      setSegmentStatus: async (segmentId, status) => {
        const { segments, currentSegment, selectionGeneration } = get();
        const segment = currentSegment?.id === segmentId
          ? currentSegment
          : segments.find(s => s.id === segmentId);
        if (!segment) return;
        const ownedSegment = currentSegment && sameSegment(currentSegment, segment) ? currentSegment : null;

        try {
          await segmentApi.updateTarget(segmentId, segment.target, status);
          const latest = get();
          const ownsCurrent = Boolean(ownedSegment) && latest.selectionGeneration === selectionGeneration && sameSegment(latest.currentSegment, ownedSegment);
          set((state) => ({
            segments: state.segments.map((s) =>
              sameSegment(s, segment) ? { ...s, status } : s
            ),
            filteredSegments: state.filteredSegments.map((s) =>
              sameSegment(s, segment) ? { ...s, status } : s
            ),
            currentSegment: ownsCurrent && state.currentSegment
              ? { ...state.currentSegment, status }
              : state.currentSegment,
          }));
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to update segment status',
          });
        }
      },

      // Set filter status
      setFilterStatus: (status) => {
        const selectionGeneration = invalidateSegmentOwnership();
        const { segments, searchQuery, filterMatchType, filterQaIssues, segmentsWithQaIssues, currentSegment, editingTarget, isDirty } = get();
        const filtered = applyFilters(segments, status, filterMatchType, filterQaIssues, segmentsWithQaIssues, searchQuery);
        const selection = selectionForFilter(filtered, currentSegment, editingTarget, isDirty);
        set({
          filterStatus: status,
          filteredSegments: filtered,
          ...selection,
          selectionGeneration,
          segmentContext: null,
          segmentContextRequest: null,
        });
        if (selection.currentSegment) void get().refreshContext(selection.currentSegment, selectionGeneration);
      },

      // Set filter match type
      setFilterMatchType: (matchType) => {
        const selectionGeneration = invalidateSegmentOwnership();
        const { segments, filterStatus, searchQuery, filterQaIssues, segmentsWithQaIssues, currentSegment, editingTarget, isDirty } = get();
        const filtered = applyFilters(segments, filterStatus, matchType, filterQaIssues, segmentsWithQaIssues, searchQuery);
        const selection = selectionForFilter(filtered, currentSegment, editingTarget, isDirty);
        set({
          filterMatchType: matchType,
          filteredSegments: filtered,
          ...selection,
          selectionGeneration,
          segmentContext: null,
          segmentContextRequest: null,
        });
        if (selection.currentSegment) void get().refreshContext(selection.currentSegment, selectionGeneration);
      },

      // Set search query
      setSearchQuery: (query) => {
        const selectionGeneration = invalidateSegmentOwnership();
        const { segments, filterStatus, filterMatchType, filterQaIssues, segmentsWithQaIssues, currentSegment, editingTarget, isDirty } = get();
        const filtered = applyFilters(segments, filterStatus, filterMatchType, filterQaIssues, segmentsWithQaIssues, query);
        const selection = selectionForFilter(filtered, currentSegment, editingTarget, isDirty);
        set({
          searchQuery: query,
          filteredSegments: filtered,
          ...selection,
          selectionGeneration,
          segmentContext: null,
          segmentContextRequest: null,
        });
        if (selection.currentSegment) void get().refreshContext(selection.currentSegment, selectionGeneration);
      },

      // Set QA issues filter
      setFilterQaIssues: (enabled) => {
        const selectionGeneration = invalidateSegmentOwnership();
        const { segments, filterStatus, filterMatchType, segmentsWithQaIssues, searchQuery, currentSegment, editingTarget, isDirty } = get();
        const filtered = applyFilters(segments, filterStatus, filterMatchType, enabled, segmentsWithQaIssues, searchQuery);
        const selection = selectionForFilter(filtered, currentSegment, editingTarget, isDirty);
        set({
          filterQaIssues: enabled,
          filteredSegments: filtered,
          ...selection,
          selectionGeneration,
          segmentContext: null,
          segmentContextRequest: null,
        });
        if (selection.currentSegment) void get().refreshContext(selection.currentSegment, selectionGeneration);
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
        const { segments, currentSegment } = get();
        const sourceSegment = currentSegment?.id === segmentId
          ? currentSegment
          : segments.find(s => s.id === segmentId);
        if (!sourceSegment) return [];
        
        // Find all segments with identical source text (excluding the source segment itself)
        const normalizedSource = sourceSegment.source.toLowerCase().trim();
        return segments.filter(s => 
          !sameSegment(s, sourceSegment) &&
          s.project_id === sourceSegment.project_id &&
          s.file_id === sourceSegment.file_id &&
          s.source.toLowerCase().trim() === normalizedSource &&
          !s.locked
        );
      },

      // Propagate translation to identical segments
      propagateTranslation: async (fromSegmentId, toSegmentIds) => {
        const { segments, currentSegment, selectionGeneration } = get();
        const sourceSegment = currentSegment?.id === fromSegmentId
          ? currentSegment
          : segments.find(s => s.id === fromSegmentId && s.project_id === currentSegment?.project_id && s.file_id === currentSegment?.file_id);
        
        if (!sourceSegment || !sourceSegment.target) {
          throw new Error('Source segment has no translation');
        }

        const translatedText = sourceSegment.target;
        const ownedCurrent = currentSegment;
        const targetStatus: SegmentStatus = 'draft'; // Propagated translations start as draft
        const targetIds = new Set(
          toSegmentIds.filter(targetId => segments.some(s =>
            s.id === targetId &&
            s.project_id === sourceSegment.project_id &&
            s.file_id === sourceSegment.file_id
          ))
        );

        // Update each target segment
        const errors: string[] = [];
        const successfulTargetIds: string[] = [];
        for (const targetId of targetIds) {
          try {
            await segmentApi.updateTarget(targetId, translatedText, targetStatus, {
              notification: 'silent',
              operation: 'segment-propagation',
              context: { segmentId: targetId },
            });
            successfulTargetIds.push(targetId);
          } catch (err) {
            errors.push(`Failed to propagate to segment ${targetId}: ${errorText(err)}`);
          }
        }

        if (errors.length > 0) {
          set({ error: errors.join('; ') });
        }

        // Update local state only for targets that were persisted successfully.
        const latest = get();
        const ownsCurrent = latest.selectionGeneration === selectionGeneration && sameSegment(latest.currentSegment, ownedCurrent);
        const updatedSegments = latest.segments.map(s => {
          if (successfulTargetIds.includes(s.id) && s.project_id === sourceSegment.project_id && s.file_id === sourceSegment.file_id) {
            return { ...s, target: translatedText, status: targetStatus };
          }
          return s;
        });

        const currentFilters = get();
        const filtered = applyFilters(updatedSegments, currentFilters.filterStatus, currentFilters.filterMatchType, currentFilters.filterQaIssues, currentFilters.segmentsWithQaIssues, currentFilters.searchQuery);
        
        const result: PropagationResult = {
          projectId: sourceSegment.project_id,
          fileId: sourceSegment.file_id,
          sourceSegmentId: fromSegmentId,
          targetSegmentIds: successfulTargetIds,
          translatedText,
          count: successfulTargetIds.length,
          failed: errors.length,
        };

        set({
          segments: updatedSegments,
          filteredSegments: filtered,
          lastPropagation: result,
          // Update current segment if it was one of the targets
          currentSegment: ownsCurrent && latest.currentSegment && successfulTargetIds.includes(latest.currentSegment.id)
            ? { ...latest.currentSegment, target: translatedText, status: targetStatus }
            : latest.currentSegment,
        });

        return result;
      },

      // Undo last propagation
      undoLastPropagation: async () => {
        const { lastPropagation, currentSegment, selectionGeneration } = get();
        
        if (!lastPropagation) {
          throw new Error('No propagation to undo');
        }
        const activeProject = useProjectStore.getState().currentProject;
        const activeFile = useProjectStore.getState().currentFile;
        if (
          activeProject?.id !== lastPropagation.projectId ||
          (activeFile && activeFile.id !== lastPropagation.fileId)
        ) return;

        // Clear targets on propagated segments, retaining any target whose undo
        // failed so the local state does not diverge from the backend.
        const errors: string[] = [];
        const successfulUndoIds: string[] = [];
        for (const targetId of lastPropagation.targetSegmentIds) {
          try {
            await segmentApi.updateTarget(targetId, '', EMPTY_TARGET_STATUS, {
              notification: 'silent',
              operation: 'segment-propagation-undo',
              context: { segmentId: targetId },
            });
            successfulUndoIds.push(targetId);
          } catch (err) {
            errors.push(`Failed to undo propagation on segment ${targetId}: ${errorText(err)}`);
          }
        }

        if (errors.length > 0) {
          set({ error: errors.join('; ') });
        }

        // Update local state
        const latest = get();
        const ownsCurrent = latest.selectionGeneration === selectionGeneration && sameSegment(latest.currentSegment, currentSegment);
        const updatedSegments = latest.segments.map(s => {
          if (successfulUndoIds.includes(s.id) && s.project_id === lastPropagation.projectId && s.file_id === lastPropagation.fileId) {
            return { ...s, target: '', status: EMPTY_TARGET_STATUS };
          }
          return s;
        });

        const currentFilters = get();
        const filtered = applyFilters(updatedSegments, currentFilters.filterStatus, currentFilters.filterMatchType, currentFilters.filterQaIssues, currentFilters.segmentsWithQaIssues, currentFilters.searchQuery);

        set({
          segments: updatedSegments,
          filteredSegments: filtered,
          lastPropagation: successfulUndoIds.length === lastPropagation.targetSegmentIds.length
            ? null
            : { ...lastPropagation, targetSegmentIds: lastPropagation.targetSegmentIds.filter(id => !successfulUndoIds.includes(id)), count: lastPropagation.targetSegmentIds.length - successfulUndoIds.length },
          currentSegment: ownsCurrent && latest.currentSegment && successfulUndoIds.includes(latest.currentSegment.id)
            ? { ...latest.currentSegment, target: '', status: EMPTY_TARGET_STATUS }
            : latest.currentSegment,
        });
      },

      // Batch propagate all identical segments in the project
      batchPropagate: async () => {
        const { segments } = get();
        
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
        let failed = 0;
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
              await segmentApi.updateTarget(targetSegment.id, sourceSegment.target, 'draft', {
                notification: 'silent',
                operation: 'segment-batch-propagation',
                context: { segmentId: targetSegment.id },
              });
              updatedSegmentIds.add(targetSegment.id);
              propagated++;
            } catch (err) {
              failed++;
              errors.push(
                `Failed to propagate to segment ${targetSegment.segment_number + 1}: ${errorText(err)}`
              );
            }
          }
        }
        
        if (errors.length > 0) {
          set({ error: errors.slice(0, 5).join('; ') + (errors.length > 5 ? ` and ${errors.length - 5} more...` : '') });
        }
        
        // Update local state
        const translationMap = new Map<string, string>();
        for (const segment of translatedSegments) {
          const normalizedSource = segment.source.toLowerCase().trim();
          if (!translationMap.has(normalizedSource)) {
            translationMap.set(normalizedSource, segment.target);
          }
        }
        
        const latest = get();
        const updatedKeys = new Set(
          segments.filter(s => updatedSegmentIds.has(s.id)).map(compositeKey)
        );
        const updatedSegments = latest.segments.map(s => {
          if (updatedKeys.has(compositeKey(s))) {
            const normalizedSource = s.source.toLowerCase().trim();
            const translation = translationMap.get(normalizedSource);
            if (translation) {
              return { ...s, target: translation, status: 'draft' as SegmentStatus };
            }
          }
          return s;
        });
        
        const filtered = applyFilters(updatedSegments, latest.filterStatus, latest.filterMatchType, latest.filterQaIssues, latest.segmentsWithQaIssues, latest.searchQuery);
        
        set({
          segments: updatedSegments,
          filteredSegments: filtered,
        });
        
        return { propagated, skipped, failed };
      },

      // Confirm all segments with translations
      confirmAllSegments: async () => {
        const { segments, currentSegment, selectionGeneration } = get();
        
        // Find all segments that have translations and are not already reviewed/approved
        const segmentsToConfirm = segments.filter(s => 
          s.target && 
          s.target.trim() !== '' &&
          !s.locked &&
          s.status !== 'reviewed' &&
          s.status !== 'approved'
        );
        
        let confirmed = 0;
        let failed = 0;
        let skipped = 0;
        const errors: string[] = [];
        const confirmedIds = new Set<string>();
        
        for (const segment of segmentsToConfirm) {
          try {
            await segmentApi.confirm(segment.id, {
              notification: 'silent',
              operation: 'segment-batch-confirm',
              context: { segmentId: segment.id },
            });
            confirmedIds.add(segment.id);
            confirmed++;
          } catch (err) {
            failed++;
            errors.push(`Failed to confirm segment ${segment.segment_number + 1}: ${errorText(err)}`);
            skipped++;
          }
        }
        
        if (errors.length > 0) {
          set({ error: errors.slice(0, 5).join('; ') + (errors.length > 5 ? ` and ${errors.length - 5} more...` : '') });
        }
        
        // Update local state
        const latest = get();
        const ownsCurrent = latest.selectionGeneration === selectionGeneration && sameSegment(latest.currentSegment, currentSegment);
        const confirmedKeys = new Set(
          segmentsToConfirm.filter(s => confirmedIds.has(s.id)).map(compositeKey)
        );
        const updatedSegments = latest.segments.map(s => {
          if (confirmedKeys.has(compositeKey(s))) {
            return { ...s, status: 'reviewed' as SegmentStatus };
          }
          return s;
        });
        
        const filtered = applyFilters(updatedSegments, latest.filterStatus, latest.filterMatchType, latest.filterQaIssues, latest.segmentsWithQaIssues, latest.searchQuery);
        
        set({
          segments: updatedSegments,
          filteredSegments: filtered,
          currentSegment: ownsCurrent && latest.currentSegment && confirmedIds.has(latest.currentSegment.id)
            ? { ...latest.currentSegment, status: 'reviewed' as SegmentStatus }
            : latest.currentSegment,
        });
        
        return { confirmed, skipped, failed };
      },

      // Clear all targets (reset to empty)
      clearAllTargets: async () => {
        const { segments, currentSegment, selectionGeneration } = get();
        
        // Find all segments that have translations and are not locked
        const segmentsToClear = segments.filter(s => 
          s.target && 
          s.target.trim() !== '' &&
          !s.locked
        );
        
        let cleared = 0;
        let failed = 0;
        let skipped = 0;
        const errors: string[] = [];
        const clearedIds = new Set<string>();
        
        for (const segment of segmentsToClear) {
          try {
            await segmentApi.updateTarget(segment.id, '', EMPTY_TARGET_STATUS, {
              notification: 'silent',
              operation: 'segment-batch-clear',
              context: { segmentId: segment.id },
            });
            clearedIds.add(segment.id);
            cleared++;
          } catch (err) {
            failed++;
            errors.push(`Failed to clear segment ${segment.segment_number + 1}: ${errorText(err)}`);
            skipped++;
          }
        }
        
        if (errors.length > 0) {
          set({ error: errors.slice(0, 5).join('; ') + (errors.length > 5 ? ` and ${errors.length - 5} more...` : '') });
        }
        
        // Update local state
        const latest = get();
        const ownsCurrent = latest.selectionGeneration === selectionGeneration && sameSegment(latest.currentSegment, currentSegment);
        const clearedKeys = new Set(
          segmentsToClear.filter(s => clearedIds.has(s.id)).map(compositeKey)
        );
        const updatedSegments = latest.segments.map(s => {
          if (clearedKeys.has(compositeKey(s))) {
            return { ...s, target: '', status: EMPTY_TARGET_STATUS };
          }
          return s;
        });
        
        const filtered = applyFilters(updatedSegments, latest.filterStatus, latest.filterMatchType, latest.filterQaIssues, latest.segmentsWithQaIssues, latest.searchQuery);
        
        set({
          segments: updatedSegments,
          filteredSegments: filtered,
          editingTarget: ownsCurrent && latest.currentSegment && clearedIds.has(latest.currentSegment.id) ? '' : latest.editingTarget,
          currentSegment: ownsCurrent && latest.currentSegment && clearedIds.has(latest.currentSegment.id)
            ? { ...latest.currentSegment, target: '', status: EMPTY_TARGET_STATUS }
            : latest.currentSegment,
        });
        
        return { cleared, skipped, failed };
      },

      // Push to undo history (called when editing)
      pushHistory: (previousValue, newValue) => {
        const { currentSegment, undoStack } = get();
        if (!currentSegment || previousValue === newValue) return;
        
        const entry: HistoryEntry = {
          projectId: currentSegment.project_id,
          fileId: currentSegment.file_id,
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
        const { undoStack, redoStack, currentSegment } = get();
        
        if (undoStack.length === 0 || !currentSegment) return;
        
        const lastEntry = undoStack[undoStack.length - 1];
        if (!lastEntry || lastEntry.projectId !== currentSegment.project_id || lastEntry.fileId !== currentSegment.file_id || lastEntry.segmentId !== currentSegment.id) return;
        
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
        const { undoStack, redoStack, currentSegment } = get();
        
        if (redoStack.length === 0 || !currentSegment) return;
        
        const lastEntry = redoStack[redoStack.length - 1];
        if (!lastEntry || lastEntry.projectId !== currentSegment.project_id || lastEntry.fileId !== currentSegment.file_id || lastEntry.segmentId !== currentSegment.id) return;
        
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
        return !!lastEntry && lastEntry.projectId === currentSegment.project_id && lastEntry.fileId === currentSegment.file_id && lastEntry.segmentId === currentSegment.id;
      },

      // Check if redo is available
      canRedo: () => {
        const { redoStack, currentSegment } = get();
        if (!currentSegment || redoStack.length === 0) return false;
        const lastEntry = redoStack[redoStack.length - 1];
        return !!lastEntry && lastEntry.projectId === currentSegment.project_id && lastEntry.fileId === currentSegment.file_id && lastEntry.segmentId === currentSegment.id;
      },

      // Navigate back in history
      historyBack: async () => {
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
        const segment = filteredSegments[targetSegmentIndex];
        if (!segment) return;
        const selectionGeneration = invalidateSegmentOwnership();
        const requestToken = selectionRequestToken;
        set({ selectionGeneration, segmentContext: null, segmentContextRequest: null });
        
        // Auto-save if dirty
        if (isDirty) {
          await get().saveSegment();
          if (requestToken !== selectionRequestToken) return;
        }
        
        set({
          navigationHistoryIndex: newIdx,
          currentSegmentIndex: targetSegmentIndex,
          currentSegment: segment,
          editingTarget: segment.target,
          isDirty: false,
        });
        const contextToken = ++contextRequestToken;
        const contextRequest = {
          projectId: segment.project_id,
          fileId: segment.file_id,
          segmentId: segment.id,
          token: `segment-context-${contextToken}`,
          status: 'pending' as const,
        };
        set({ segmentContextRequest: contextRequest });
        try {
          const context = await segmentApi.getWithContext(segment.id, {
            notification: 'silent',
            context: { segmentId: segment.id },
          });
          const current = get().currentSegment;
          if (
            requestToken === selectionRequestToken &&
            contextToken === contextRequestToken &&
            get().segmentContextRequest?.token === contextRequest.token &&
            useProjectStore.getState().currentProject?.id === segment.project_id &&
            (!useProjectStore.getState().currentFile || useProjectStore.getState().currentFile?.id === segment.file_id) &&
            current?.project_id === segment.project_id &&
            current.file_id === segment.file_id &&
            current.id === segment.id
          ) set({ segmentContext: context, segmentContextRequest: { ...contextRequest, status: 'succeeded' } });
        } catch {
          if (get().segmentContextRequest?.token === contextRequest.token) {
            set({ segmentContext: null, segmentContextRequest: { ...contextRequest, status: 'failed' } });
          }
        }
      },

      // Navigate forward in history
      historyForward: async () => {
        const { navigationHistory, navigationHistoryIndex, filteredSegments, isDirty } = get();
        
        if (navigationHistoryIndex === -1 || navigationHistoryIndex >= navigationHistory.length - 1) {
          return; // Already at the latest
        }
        
        const newIdx = navigationHistoryIndex + 1;
        const targetSegmentIndex = navigationHistory[newIdx];
        
        if (targetSegmentIndex === undefined || targetSegmentIndex >= filteredSegments.length) return;
        const segment = filteredSegments[targetSegmentIndex];
        if (!segment) return;
        const selectionGeneration = invalidateSegmentOwnership();
        const requestToken = selectionRequestToken;
        set({ selectionGeneration, segmentContext: null, segmentContextRequest: null });
        
        // Auto-save if dirty
        if (isDirty) {
          await get().saveSegment();
          if (requestToken !== selectionRequestToken) return;
        }
        
        // If we're at the end, reset to -1
        const finalIdx = newIdx === navigationHistory.length - 1 ? -1 : newIdx;
        
        set({
          navigationHistoryIndex: finalIdx,
          currentSegmentIndex: targetSegmentIndex,
          currentSegment: segment,
          editingTarget: segment.target,
          isDirty: false,
        });
        const contextToken = ++contextRequestToken;
        const contextRequest = {
          projectId: segment.project_id,
          fileId: segment.file_id,
          segmentId: segment.id,
          token: `segment-context-${contextToken}`,
          status: 'pending' as const,
        };
        set({ segmentContextRequest: contextRequest });
        try {
          const context = await segmentApi.getWithContext(segment.id, {
            notification: 'silent',
            context: { segmentId: segment.id },
          });
          const current = get().currentSegment;
          if (
            requestToken === selectionRequestToken &&
            contextToken === contextRequestToken &&
            get().segmentContextRequest?.token === contextRequest.token &&
            current?.project_id === segment.project_id &&
            current.file_id === segment.file_id &&
            current.id === segment.id
          ) set({ segmentContext: context, segmentContextRequest: { ...contextRequest, status: 'succeeded' } });
        } catch {
          if (get().segmentContextRequest?.token === contextRequest.token) {
            set({ segmentContext: null, segmentContextRequest: { ...contextRequest, status: 'failed' } });
          }
        }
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
        return navigationHistoryIndex !== -1 && navigationHistoryIndex < navigationHistory.length - 1;
      },

      // Toggle bookmark on a segment (defaults to current segment)
      toggleBookmark: (segmentId?: string) => {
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
        const { currentSegmentIndex, filteredSegments, bookmarkedSegments, isDirty } = get();
        
        if (bookmarkedSegments.size === 0) return;
        
        // Find next bookmarked segment after current position
        for (let i = currentSegmentIndex + 1; i < filteredSegments.length; i++) {
          const segment = filteredSegments[i];
          if (segment && bookmarkedSegments.has(segment.id)) {
            if (isDirty) {
              await get().saveSegment();
            }
            await get().selectSegment(i);
            return;
          }
        }
        
        // Wrap around to beginning
        for (let i = 0; i < currentSegmentIndex; i++) {
          const segment = filteredSegments[i];
          if (segment && bookmarkedSegments.has(segment.id)) {
            if (isDirty) {
              await get().saveSegment();
            }
            await get().selectSegment(i);
            return;
          }
        }
      },

      // Navigate to previous bookmarked segment
      previousBookmark: async () => {
        const { currentSegmentIndex, filteredSegments, bookmarkedSegments, isDirty } = get();
        
        if (bookmarkedSegments.size === 0) return;
        
        // Find previous bookmarked segment before current position
        for (let i = currentSegmentIndex - 1; i >= 0; i--) {
          const segment = filteredSegments[i];
          if (segment && bookmarkedSegments.has(segment.id)) {
            if (isDirty) {
              await get().saveSegment();
            }
            await get().selectSegment(i);
            return;
          }
        }
        
        // Wrap around to end
        for (let i = filteredSegments.length - 1; i > currentSegmentIndex; i--) {
          const segment = filteredSegments[i];
          if (segment && bookmarkedSegments.has(segment.id)) {
            if (isDirty) {
              await get().saveSegment();
            }
            await get().selectSegment(i);
            return;
          }
        }
      },

      // Clear all bookmarks
      clearAllBookmarks: () => {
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

// Helper function to apply filters
function sameSegment(a: Segment | null, b: Segment | null): boolean {
  return Boolean(
    a && b &&
    a.id === b.id &&
    a.file_id === b.file_id &&
    a.project_id === b.project_id
  );
}

function compositeKey(segment: Segment): string {
  return `${segment.project_id}\u0000${segment.file_id}\u0000${segment.id}`;
}

function selectionForFilter(
  filtered: Segment[],
  previous: Segment | null,
  previousTarget: string,
  wasDirty: boolean,
): Pick<EditorState, 'currentSegmentIndex' | 'currentSegment' | 'editingTarget' | 'isDirty'> {
  const retainedIndex = previous ? filtered.findIndex(segment => sameSegment(segment, previous)) : -1;
  if (retainedIndex >= 0 && previous) {
    return {
      currentSegmentIndex: retainedIndex,
      currentSegment: previous,
      editingTarget: previousTarget,
      isDirty: wasDirty,
    };
  }
  const first = filtered[0] || null;
  return {
    currentSegmentIndex: 0,
    currentSegment: first,
    editingTarget: first?.target || '',
    isDirty: false,
  };
}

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
