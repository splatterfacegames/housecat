/**
 * Jump To Segment Dialog
 *
 * Quick navigation dialog to jump to a specific segment by number.
 * Triggered by Ctrl+J keyboard shortcut.
 */

import { useState, useEffect, useRef, type CSSProperties } from 'react';
import { Modal } from '../ui/Modal';
import { useEditorStore } from '../../stores/editorStore';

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

const labelStyle: CSSProperties = {
  display: 'block',
  fontSize: '14px',
  fontWeight: 500,
  color: 'var(--hc-text)',
  marginBottom: '8px',
};

const inputStyle: CSSProperties = {
  width: '100%',
  padding: '12px 16px',
  fontSize: '18px',
  backgroundColor: 'var(--hc-bg-secondary)',
  border: '1px solid var(--hc-border)',
  borderRadius: '12px',
  color: 'var(--hc-text)',
  outline: 'none',
  boxSizing: 'border-box',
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

const cancelButtonStyle: CSSProperties = {
  padding: '8px 16px',
  fontSize: '14px',
  fontWeight: 500,
  borderRadius: '12px',
  backgroundColor: 'var(--hc-bg-secondary)',
  color: 'var(--hc-text)',
  border: 'none',
  cursor: 'pointer',
  transition: 'background-color 0.15s',
};

const jumpButtonStyle: CSSProperties = {
  padding: '8px 16px',
  fontSize: '14px',
  fontWeight: 500,
  borderRadius: '12px',
  backgroundColor: 'var(--hc-primary)',
  color: 'white',
  border: 'none',
  cursor: 'pointer',
  transition: 'background-color 0.15s',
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
            style={cancelButtonStyle}
            onMouseEnter={(e) => {
              e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)';
            }}
            onMouseLeave={(e) => {
              e.currentTarget.style.backgroundColor = 'var(--hc-bg-secondary)';
            }}
          >
            Cancel
          </button>
          <button
            type="button"
            onClick={handleJump}
            style={jumpButtonStyle}
            onMouseEnter={(e) => {
              e.currentTarget.style.opacity = '0.9';
            }}
            onMouseLeave={(e) => {
              e.currentTarget.style.opacity = '1';
            }}
          >
            Jump
          </button>
        </>
      }
    >
      <div style={containerStyle}>
        <div>
          <label htmlFor="segment-number" style={labelStyle}>
            Segment Number or ID
          </label>
          <input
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
            style={{...inputStyle, fontFamily: 'monospace'}}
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
