/**
 * Jump To Segment Dialog
 * 
 * Quick navigation dialog to jump to a specific segment by number.
 * Triggered by Ctrl+J keyboard shortcut.
 */

import { useState, useEffect, useRef } from 'react';
import { Modal } from '../ui/Modal';
import { useEditorStore } from '../../stores/editorStore';

interface JumpToSegmentDialogProps {
  isOpen: boolean;
  onClose: () => void;
}

export function JumpToSegmentDialog({ isOpen, onClose }: JumpToSegmentDialogProps) {
  const { filteredSegments, selectSegment } = useEditorStore();
  const [segmentNumber, setSegmentNumber] = useState('');
  const [error, setError] = useState<string | null>(null);
  const inputRef = useRef<HTMLInputElement>(null);

  // Focus input when dialog opens
  useEffect(() => {
    if (isOpen) {
      setSegmentNumber('');
      setError(null);
      setTimeout(() => inputRef.current?.focus(), 100);
    }
  }, [isOpen]);

  // Handle jump
  const handleJump = () => {
    const num = parseInt(segmentNumber, 10);
    
    if (isNaN(num) || num < 1) {
      setError('Please enter a valid segment number');
      return;
    }

    // Find segment index by segment_number
    const index = filteredSegments.findIndex(s => s.segment_number + 1 === num);
    
    if (index === -1) {
      // Check if it's in the unfiltered list
      const maxNum = Math.max(...filteredSegments.map(s => s.segment_number + 1));
      if (num > maxNum) {
        setError(`Segment ${num} does not exist (max: ${maxNum})`);
      } else {
        setError(`Segment ${num} is hidden by current filter`);
      }
      return;
    }

    selectSegment(index);
    onClose();
  };

  // Handle key press
  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === 'Enter') {
      e.preventDefault();
      handleJump();
    }
  };

  return (
    <Modal
      isOpen={isOpen}
      onClose={onClose}
      title="Jump to Segment"
      size="sm"
      footer={
        <>
          <button
            type="button"
            onClick={onClose}
            className="
              px-4 py-2 text-sm font-medium rounded-lg
              text-surface-onSurface bg-surface-container
              hover:bg-surface-containerHigh
              transition-colors duration-150
            "
          >
            Cancel
          </button>
          <button
            type="button"
            onClick={handleJump}
            className="
              px-4 py-2 text-sm font-medium rounded-lg
              bg-primary text-white hover:bg-primary-dark
              transition-colors duration-150
            "
          >
            Jump
          </button>
        </>
      }
    >
      <div className="space-y-4">
        <div>
          <label htmlFor="segment-number" className="block text-sm font-medium text-surface-onSurface mb-2">
            Segment Number
          </label>
          <input
            ref={inputRef}
            id="segment-number"
            type="number"
            min="1"
            value={segmentNumber}
            onChange={(e) => {
              setSegmentNumber(e.target.value);
              setError(null);
            }}
            onKeyDown={handleKeyDown}
            placeholder="Enter segment number..."
            className="
              w-full px-4 py-3 text-lg
              bg-surface-container border border-outline-variant rounded-lg
              text-surface-onSurface placeholder-surface-onSurfaceVariant
              focus:outline-none focus:border-primary focus:ring-2 focus:ring-primary/20
              transition-all
            "
          />
        </div>
        
        {error && (
          <p className="text-sm text-error">{error}</p>
        )}
        
        <p className="text-xs text-surface-onSurfaceVariant">
          Currently showing {filteredSegments.length} segments
          {filteredSegments.length > 0 && (
            <> (#{(filteredSegments[0]?.segment_number ?? 0) + 1} to #{(filteredSegments[filteredSegments.length - 1]?.segment_number ?? 0) + 1})</>
          )}
        </p>
      </div>
    </Modal>
  );
}

export default JumpToSegmentDialog;
