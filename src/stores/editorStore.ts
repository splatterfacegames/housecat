/**
 * Editor Store
 * 
 * Manages the translation editor state including segments,
 * current selection, and editing state.
 */

import { create } from 'zustand';
import { devtools } from 'zustand/middleware';
import type { Segment, SegmentStatus, SegmentWithContext, MatchType } from '../types';
import { segmentApi } from '../lib/api';

/** Match type filter values */
export type MatchFilter = MatchType | 'all' | 'has_match' | 'no_match';

/** Propagation result for tracking */
export interface PropagationResult {
  sourceSegmentId: string;
  targetSegmentIds: string[];
  translatedText: string;
  count: number;
}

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

  // Filter state
  filterStatus: SegmentStatus | 'all';
  filterMatchType: MatchFilter;
  searchQuery: string;
  filteredSegments: Segment[];
  
  // Propagation state
  lastPropagation: PropagationResult | null;

  // Actions
  loadSegments: (fileId: string) => Promise<void>;
  loadProjectSegments: (projectId: string) => Promise<void>;
  selectSegment: (index: number) => Promise<void>;
  selectSegmentById: (id: string) => Promise<void>;
  nextSegment: () => Promise<void>;
  previousSegment: () => Promise<void>;
  nextUntranslated: () => Promise<void>;
  
  // Editing actions
  setEditingTarget: (target: string) => void;
  saveSegment: () => Promise<void>;
  confirmSegment: () => Promise<void>;
  copySourceToTarget: () => void;
  insertMatch: (target: string) => void;
  lockSegment: (locked: boolean) => Promise<void>;
  setSegmentStatus: (segmentId: string, status: SegmentStatus) => Promise<void>;
  
  // Propagation actions
  getIdenticalSegments: (segmentId: string) => Segment[];
  propagateTranslation: (fromSegmentId: string, toSegmentIds: string[]) => Promise<PropagationResult>;
  undoLastPropagation: () => Promise<void>;
  
  // Filter actions
  setFilterStatus: (status: SegmentStatus | 'all') => void;
  setFilterMatchType: (matchType: MatchFilter) => void;
  setSearchQuery: (query: string) => void;
  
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
      segmentContext: null,
      editingTarget: '',
      isDirty: false,
      isLoading: false,
      error: null,
      filterStatus: 'all',
      filterMatchType: 'all',
      searchQuery: '',
      filteredSegments: [],
      lastPropagation: null,

      // Load segments by file
      loadSegments: async (fileId) => {
        set({ isLoading: true, error: null });
        try {
          const segments = await segmentApi.listByFile(fileId);
          const filtered = applyFilters(segments, 'all', 'all', '');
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
            const context = await segmentApi.getWithContext(filtered[0].id);
            set({ segmentContext: context });
          }
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to load segments',
            isLoading: false,
          });
        }
      },

      // Load segments by project
      loadProjectSegments: async (projectId) => {
        set({ isLoading: true, error: null });
        try {
          const segments = await segmentApi.listByProject(projectId);
          const filtered = applyFilters(segments, 'all', 'all', '');
          set({
            segments,
            filteredSegments: filtered,
            currentSegmentIndex: 0,
            currentSegment: filtered[0] || null,
            editingTarget: filtered[0]?.target || '',
            isDirty: false,
            isLoading: false,
          });
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to load segments',
            isLoading: false,
          });
        }
      },

      // Select segment by index
      selectSegment: async (index) => {
        const { filteredSegments, isDirty } = get();
        
        if (index < 0 || index >= filteredSegments.length) return;
        
        // Auto-save if dirty
        if (isDirty) {
          await get().saveSegment();
        }
        
        const segment = filteredSegments[index];
        if (!segment) return;
        
        set({
          currentSegmentIndex: index,
          currentSegment: segment,
          editingTarget: segment.target,
          isDirty: false,
        });
        
        // Load context
        try {
          const context = await segmentApi.getWithContext(segment.id);
          set({ segmentContext: context });
        } catch {
          // Ignore context errors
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
          (s, i) => i > currentSegmentIndex && s.status === 'initial'
        );
        if (nextIndex !== -1) {
          await get().selectSegment(nextIndex);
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
        const { currentSegment, editingTarget, isDirty } = get();
        if (!currentSegment || !isDirty) return;

        try {
          const newStatus: SegmentStatus = 
            editingTarget.trim() === '' ? 'initial' : 'draft';
          
          await segmentApi.updateTarget(
            currentSegment.id,
            editingTarget,
            newStatus
          );
          
          // Update local state
          set((state) => ({
            isDirty: false,
            segments: state.segments.map((s) =>
              s.id === currentSegment.id
                ? { ...s, target: editingTarget, status: newStatus }
                : s
            ),
            filteredSegments: state.filteredSegments.map((s) =>
              s.id === currentSegment.id
                ? { ...s, target: editingTarget, status: newStatus }
                : s
            ),
            currentSegment: {
              ...currentSegment,
              target: editingTarget,
              status: newStatus,
            },
          }));
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to save segment',
          });
        }
      },

      // Confirm segment (mark as reviewed)
      confirmSegment: async () => {
        const { currentSegment, editingTarget } = get();
        if (!currentSegment) return;

        try {
          // First save if dirty
          if (get().isDirty) {
            await get().saveSegment();
          }
          
          // Then confirm
          await segmentApi.confirm(currentSegment.id);
          
          // Update local state
          set((state) => ({
            segments: state.segments.map((s) =>
              s.id === currentSegment.id
                ? { ...s, status: 'reviewed' as SegmentStatus }
                : s
            ),
            filteredSegments: state.filteredSegments.map((s) =>
              s.id === currentSegment.id
                ? { ...s, status: 'reviewed' as SegmentStatus }
                : s
            ),
            currentSegment: {
              ...currentSegment,
              target: editingTarget,
              status: 'reviewed' as SegmentStatus,
            },
          }));
          
          // Move to next segment
          await get().nextSegment();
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

      // Lock/unlock segment
      lockSegment: async (locked) => {
        const { currentSegment } = get();
        if (!currentSegment) return;

        try {
          await segmentApi.lock(currentSegment.id, locked);
          
          set((state) => ({
            segments: state.segments.map((s) =>
              s.id === currentSegment.id ? { ...s, locked } : s
            ),
            filteredSegments: state.filteredSegments.map((s) =>
              s.id === currentSegment.id ? { ...s, locked } : s
            ),
            currentSegment: { ...currentSegment, locked },
          }));
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to lock segment',
          });
        }
      },

      // Set segment status
      setSegmentStatus: async (segmentId, status) => {
        const { segments, currentSegment } = get();
        const segment = segments.find(s => s.id === segmentId);
        if (!segment) return;

        try {
          await segmentApi.updateTarget(segmentId, segment.target, status);
          
          set((state) => ({
            segments: state.segments.map((s) =>
              s.id === segmentId ? { ...s, status } : s
            ),
            filteredSegments: state.filteredSegments.map((s) =>
              s.id === segmentId ? { ...s, status } : s
            ),
            currentSegment: currentSegment?.id === segmentId
              ? { ...currentSegment, status }
              : currentSegment,
          }));
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Failed to update segment status',
          });
        }
      },

      // Set filter status
      setFilterStatus: (status) => {
        const { segments, searchQuery, filterMatchType } = get();
        const filtered = applyFilters(segments, status, filterMatchType, searchQuery);
        set({
          filterStatus: status,
          filteredSegments: filtered,
          currentSegmentIndex: 0,
          currentSegment: filtered[0] || null,
          editingTarget: filtered[0]?.target || '',
        });
      },

      // Set filter match type
      setFilterMatchType: (matchType) => {
        const { segments, filterStatus, searchQuery } = get();
        const filtered = applyFilters(segments, filterStatus, matchType, searchQuery);
        set({
          filterMatchType: matchType,
          filteredSegments: filtered,
          currentSegmentIndex: 0,
          currentSegment: filtered[0] || null,
          editingTarget: filtered[0]?.target || '',
        });
      },

      // Set search query
      setSearchQuery: (query) => {
        const { segments, filterStatus, filterMatchType } = get();
        const filtered = applyFilters(segments, filterStatus, filterMatchType, query);
        set({
          searchQuery: query,
          filteredSegments: filtered,
          currentSegmentIndex: 0,
          currentSegment: filtered[0] || null,
          editingTarget: filtered[0]?.target || '',
        });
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
        const { segments, currentSegment, filterStatus, filterMatchType, searchQuery } = get();
        const sourceSegment = segments.find(s => s.id === fromSegmentId);
        
        if (!sourceSegment || !sourceSegment.target) {
          throw new Error('Source segment has no translation');
        }

        const translatedText = sourceSegment.target;
        const targetStatus: SegmentStatus = 'draft'; // Propagated translations start as draft

        // Update each target segment
        const errors: string[] = [];
        for (const targetId of toSegmentIds) {
          try {
            await segmentApi.updateTarget(targetId, translatedText, targetStatus);
          } catch (err) {
            errors.push(`Failed to propagate to segment ${targetId}`);
          }
        }

        if (errors.length > 0) {
          set({ error: errors.join('; ') });
        }

        // Update local state
        const updatedSegments = segments.map(s => {
          if (toSegmentIds.includes(s.id)) {
            return { ...s, target: translatedText, status: targetStatus };
          }
          return s;
        });

        const filtered = applyFilters(updatedSegments, filterStatus, filterMatchType, searchQuery);
        
        const result: PropagationResult = {
          sourceSegmentId: fromSegmentId,
          targetSegmentIds: toSegmentIds,
          translatedText,
          count: toSegmentIds.length - errors.length,
        };

        set({
          segments: updatedSegments,
          filteredSegments: filtered,
          lastPropagation: result,
          // Update current segment if it was one of the targets
          currentSegment: currentSegment && toSegmentIds.includes(currentSegment.id)
            ? { ...currentSegment, target: translatedText, status: targetStatus }
            : currentSegment,
        });

        return result;
      },

      // Undo last propagation
      undoLastPropagation: async () => {
        const { lastPropagation, segments, filterStatus, filterMatchType, searchQuery, currentSegment } = get();
        
        if (!lastPropagation) {
          throw new Error('No propagation to undo');
        }

        // Clear targets on propagated segments
        const errors: string[] = [];
        for (const targetId of lastPropagation.targetSegmentIds) {
          try {
            await segmentApi.updateTarget(targetId, '', 'initial');
          } catch (err) {
            errors.push(`Failed to undo propagation on segment ${targetId}`);
          }
        }

        if (errors.length > 0) {
          set({ error: errors.join('; ') });
        }

        // Update local state
        const updatedSegments = segments.map(s => {
          if (lastPropagation.targetSegmentIds.includes(s.id)) {
            return { ...s, target: '', status: 'initial' as SegmentStatus };
          }
          return s;
        });

        const filtered = applyFilters(updatedSegments, filterStatus, filterMatchType, searchQuery);

        set({
          segments: updatedSegments,
          filteredSegments: filtered,
          lastPropagation: null,
          currentSegment: currentSegment && lastPropagation.targetSegmentIds.includes(currentSegment.id)
            ? { ...currentSegment, target: '', status: 'initial' as SegmentStatus }
            : currentSegment,
        });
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
function applyFilters(
  segments: Segment[],
  status: SegmentStatus | 'all',
  matchType: MatchFilter,
  query: string
): Segment[] {
  let filtered = segments;

  // Filter by status
  if (status !== 'all') {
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
