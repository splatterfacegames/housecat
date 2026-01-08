/**
 * Propagation Dialog Component
 * 
 * Confirmation dialog for propagating translations to identical segments.
 * Shows a preview of which segments will receive the translation.
 */

import { useState, useMemo } from 'react';
import { Modal } from '../ui/Modal';
import { toast } from '../ui/Toast';
import type { Segment } from '../../types';
import { useEditorStore } from '../../stores/editorStore';

interface PropagationDialogProps {
  /** Whether the dialog is open */
  isOpen: boolean;
  /** Callback when dialog should close */
  onClose: () => void;
  /** The source segment being propagated from */
  sourceSegment: Segment | null;
  /** List of identical segments that can receive the translation */
  identicalSegments: Segment[];
}

/**
 * Checkbox icon for selection state
 */
function CheckboxIcon({ checked }: { checked: boolean }) {
  if (checked) {
    return (
      <svg className="w-5 h-5 text-primary" fill="currentColor" viewBox="0 0 20 20">
        <path
          fillRule="evenodd"
          d="M16.707 5.293a1 1 0 010 1.414l-8 8a1 1 0 01-1.414 0l-4-4a1 1 0 011.414-1.414L8 12.586l7.293-7.293a1 1 0 011.414 0z"
          clipRule="evenodd"
        />
      </svg>
    );
  }
  return (
    <svg className="w-5 h-5 text-gray-400" fill="none" viewBox="0 0 24 24" stroke="currentColor">
      <rect x="3" y="3" width="18" height="18" rx="2" strokeWidth="2" />
    </svg>
  );
}

/**
 * Propagation Dialog
 */
export function PropagationDialog({
  isOpen,
  onClose,
  sourceSegment,
  identicalSegments,
}: PropagationDialogProps) {
  const { propagateTranslation, undoLastPropagation } = useEditorStore();
  
  // Track which segments are selected for propagation
  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set());
  const [loading, setLoading] = useState(false);
  const [selectAll, setSelectAll] = useState(true);
  
  // Reset selection when dialog opens
  useMemo(() => {
    if (isOpen) {
      setSelectedIds(new Set(identicalSegments.map(s => s.id)));
      setSelectAll(true);
    }
  }, [isOpen, identicalSegments]);
  
  // Toggle a single segment
  const toggleSegment = (id: string) => {
    setSelectedIds(prev => {
      const next = new Set(prev);
      if (next.has(id)) {
        next.delete(id);
      } else {
        next.add(id);
      }
      // Update selectAll state
      setSelectAll(next.size === identicalSegments.length);
      return next;
    });
  };
  
  // Toggle all segments
  const toggleAll = () => {
    if (selectAll) {
      setSelectedIds(new Set());
    } else {
      setSelectedIds(new Set(identicalSegments.map(s => s.id)));
    }
    setSelectAll(!selectAll);
  };
  
  // Handle propagation
  const handlePropagate = async () => {
    if (!sourceSegment || selectedIds.size === 0) return;
    
    setLoading(true);
    try {
      const result = await propagateTranslation(sourceSegment.id, Array.from(selectedIds));
      onClose();
      
      // Show success toast with undo action
      toast.success(`Propagated to ${result.count} segment${result.count !== 1 ? 's' : ''}`, {
        title: 'Translation Propagated',
        duration: 8000,
        action: {
          label: 'Undo',
          onClick: () => {
            undoLastPropagation().catch(err => {
              console.error('Undo failed:', err);
              toast.error('Failed to undo propagation');
            });
          },
        },
      });
    } catch (err) {
      console.error('Propagation failed:', err);
      toast.error('Failed to propagate translation');
    } finally {
      setLoading(false);
    }
  };
  
  // Guard clause
  if (!sourceSegment) return null;
  
  const selectedCount = selectedIds.size;
  const totalCount = identicalSegments.length;
  
  return (
    <Modal
      isOpen={isOpen}
      onClose={onClose}
      title="Propagate Translation"
      size="lg"
      footer={
        <>
          <button
            type="button"
            onClick={onClose}
            disabled={loading}
            className="
              px-4 py-2 text-sm font-medium rounded-lg
              text-surface-onSurface bg-surface-container
              hover:bg-surface-containerHigh
              disabled:opacity-50 disabled:cursor-not-allowed
              transition-colors duration-150
            "
          >
            Cancel
          </button>
          <button
            type="button"
            onClick={handlePropagate}
            disabled={loading || selectedCount === 0}
            className="
              px-4 py-2 text-sm font-medium rounded-lg
              bg-primary text-white hover:bg-primary-dark
              disabled:opacity-50 disabled:cursor-not-allowed
              transition-colors duration-150
              flex items-center gap-2
            "
          >
            {loading && (
              <svg
                className="animate-spin w-4 h-4"
                xmlns="http://www.w3.org/2000/svg"
                fill="none"
                viewBox="0 0 24 24"
              >
                <circle
                  className="opacity-25"
                  cx="12"
                  cy="12"
                  r="10"
                  stroke="currentColor"
                  strokeWidth="4"
                />
                <path
                  className="opacity-75"
                  fill="currentColor"
                  d="M4 12a8 8 0 018-8V0C5.373 0 0 5.373 0 12h4zm2 5.291A7.962 7.962 0 014 12H0c0 3.042 1.135 5.824 3 7.938l3-2.647z"
                />
              </svg>
            )}
            Propagate to {selectedCount} segment{selectedCount !== 1 ? 's' : ''}
          </button>
        </>
      }
    >
      <div className="space-y-4">
        {/* Source segment preview */}
        <div className="p-4 bg-surface-containerLow rounded-lg border border-outline-variant">
          <div className="text-xs font-medium text-surface-onSurfaceVariant uppercase tracking-wide mb-2">
            Source Segment #{sourceSegment.segment_number + 1}
          </div>
          <div className="text-sm text-surface-onSurface mb-2">
            <span className="font-medium">Source:</span> {sourceSegment.source}
          </div>
          <div className="text-sm text-surface-onSurface">
            <span className="font-medium">Translation:</span>{' '}
            <span className="text-primary">{sourceSegment.target}</span>
          </div>
        </div>
        
        {/* Segment count info */}
        <div className="flex items-center justify-between text-sm">
          <span className="text-surface-onSurfaceVariant">
            Found {totalCount} identical segment{totalCount !== 1 ? 's' : ''} to propagate to:
          </span>
          <button
            type="button"
            onClick={toggleAll}
            className="text-primary hover:text-primary-dark font-medium"
          >
            {selectAll ? 'Deselect All' : 'Select All'}
          </button>
        </div>
        
        {/* Segment list */}
        <div className="max-h-64 overflow-y-auto border border-outline-variant rounded-lg divide-y divide-outline-variant">
          {identicalSegments.map(segment => {
            const isSelected = selectedIds.has(segment.id);
            const hasExistingTranslation = !!segment.target;
            
            return (
              <div
                key={segment.id}
                onClick={() => toggleSegment(segment.id)}
                className={`
                  flex items-start gap-3 p-3 cursor-pointer transition-colors
                  ${isSelected ? 'bg-primary/5' : 'hover:bg-surface-containerLow'}
                `}
              >
                {/* Checkbox */}
                <div className="pt-0.5">
                  <CheckboxIcon checked={isSelected} />
                </div>
                
                {/* Segment info */}
                <div className="flex-1 min-w-0">
                  <div className="flex items-center gap-2 mb-1">
                    <span className="text-xs font-mono text-surface-onSurfaceVariant">
                      #{segment.segment_number + 1}
                    </span>
                    {hasExistingTranslation && (
                      <span className="text-xs px-1.5 py-0.5 bg-warning/10 text-warning rounded">
                        Has translation
                      </span>
                    )}
                    {segment.locked && (
                      <span className="text-xs px-1.5 py-0.5 bg-error/10 text-error rounded">
                        Locked
                      </span>
                    )}
                  </div>
                  
                  {/* Current translation if exists */}
                  {hasExistingTranslation && (
                    <div className="text-xs text-surface-onSurfaceVariant truncate">
                      Current: <span className="italic">{segment.target}</span>
                    </div>
                  )}
                </div>
              </div>
            );
          })}
        </div>
        
        {/* Warning for segments with existing translations */}
        {identicalSegments.some(s => s.target) && (
          <div className="flex items-start gap-2 p-3 bg-warning/10 rounded-lg text-sm text-warning-dark">
            <svg className="w-5 h-5 shrink-0 mt-0.5" fill="currentColor" viewBox="0 0 20 20">
              <path
                fillRule="evenodd"
                d="M8.257 3.099c.765-1.36 2.722-1.36 3.486 0l5.58 9.92c.75 1.334-.213 2.98-1.742 2.98H4.42c-1.53 0-2.493-1.646-1.743-2.98l5.58-9.92zM11 13a1 1 0 11-2 0 1 1 0 012 0zm-1-8a1 1 0 00-1 1v3a1 1 0 002 0V6a1 1 0 00-1-1z"
                clipRule="evenodd"
              />
            </svg>
            <span>
              Some segments already have translations. Propagating will overwrite them.
            </span>
          </div>
        )}
      </div>
    </Modal>
  );
}

export default PropagationDialog;
