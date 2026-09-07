/**
 * Jump To Segment Dialog
 *
 * Quick navigation dialog to jump to a specific segment by number.
 * Triggered by Ctrl+J keyboard shortcut.
 */

import { useState, useEffect, useRef, type CSSProperties } from 'react';
import { Modal } from '../ui/Modal';
import { Button } from '../ui/Button';
import { Input } from '../ui/Input';
import { useEditorStore } from '../../stores/editorStore';
import { isComposing } from '../../lib/composition';

interface JumpToSegmentDialogProps {
  isOpen: boolean;
  onClose: () => void;
}

// Styles
const containerStyle: CSSProperties = {
  display: 'flex',
  flexDirection: 'column',
  gap: '16px',
};

const errorStyle: CSSProperties = {
  fontSize: '14px',
  color: 'var(--hc-error)',
  margin: 0,
};

const helpTextStyle: CSSProperties = {
  fontSize: '12px',
  color: 'var(--hc-text-muted)',
  margin: 0,
};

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
    const input = segmentNumber.trim();
    if (!input) {
      setError('Please enter a segment number or ID');
      return;
    }

    // First try to find by original_id or resname (string ID)
    let index = filteredSegments.findIndex(s =>
      s.metadata?.original_id === input || s.metadata?.resname === input
    );

    // If not found by resname, try numeric segment_number
    if (index === -1) {
      const num = parseInt(input, 10);
      if (!isNaN(num) && num >= 1) {
        index = filteredSegments.findIndex(s => s.segment_number + 1 === num);
      }
    }

    if (index === -1) {
      setError(`Segment "${input}" not found or hidden by filter`);
      return;
    }

    selectSegment(index);
    onClose();
  };

  // Handle key press
  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (isComposing(e)) return;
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
          <Button variant="secondary"
            type="button"
            onClick={onClose}
          >
            Cancel
          </Button>
          <Button variant="primary"
            type="button"
            onClick={handleJump}
          >
            Jump
          </Button>
        </>
      }
    >
      <div style={containerStyle}>
        <div>
          <Input fullWidth label="Segment Number or ID"
            ref={inputRef}
            id="segment-number"
            type="text"
            value={segmentNumber}
            onChange={(e) => {
              setSegmentNumber(e.target.value);
              setError(null);
            }}
            onKeyDown={handleKeyDown}
            placeholder="Enter number or ID..."
            style={{ fontFamily: 'monospace' }}
          />
        </div>

        {error && (
          <p style={errorStyle}>{error}</p>
        )}

        <p style={helpTextStyle}>
          Currently showing {filteredSegments.length} segments. Enter segment number or ID.
        </p>
      </div>
    </Modal>
  );
}

export default JumpToSegmentDialog;
