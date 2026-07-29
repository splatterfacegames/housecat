/**
 * Segment Context Menu Component
 *
 * Right-click context menu for segment operations.
 */

import { useEffect, useRef, useCallback, type CSSProperties } from 'react';
import { createPortal } from 'react-dom';

// Icons
import ContentCopyOutlinedIcon from '@mui/icons-material/ContentCopyOutlined';
import CallSplitOutlinedIcon from '@mui/icons-material/CallSplitOutlined';
import LockOutlinedIcon from '@mui/icons-material/LockOutlined';
import LockOpenOutlinedIcon from '@mui/icons-material/LockOpenOutlined';
import CheckCircleOutlineIcon from '@mui/icons-material/CheckCircleOutline';
import DeleteOutlineIcon from '@mui/icons-material/DeleteOutline';
import TranslateOutlinedIcon from '@mui/icons-material/TranslateOutlined';
import AltRouteOutlinedIcon from '@mui/icons-material/AltRouteOutlined';

export interface ContextMenuPosition {
  x: number;
  y: number;
}

interface SegmentContextMenuProps {
  /** Position of the context menu */
  position: ContextMenuPosition | null;
  /** Whether the segment has a translation */
  hasTranslation: boolean;
  /** Whether the segment is locked */
  isLocked: boolean;
  /** Number of identical segments available for propagation */
  identicalCount: number;
  /** Called when menu should close */
  onClose: () => void;
  /** Copy source to target */
  onCopySource: () => void;
  /** Propagate to identical segments */
  onPropagate: () => void;
  /** Toggle segment lock */
  onToggleLock: () => void;
  /** Confirm/approve segment */
  onConfirm: () => void;
  /** Clear target translation */
  onClearTarget: () => void;
  /** Batch translate with MT */
  onBatchTranslate: () => void;
  /**
   * Open the dialog that marks a narrative phase boundary starting at this
   * segment. Restamps a range, so it never runs straight from the menu.
   */
  onMarkPhaseBoundary: () => void;
}

interface MenuItemProps {
  icon: React.ReactNode;
  label: string;
  onClick: () => void;
  disabled?: boolean;
  variant?: 'default' | 'danger';
  shortcut?: string;
}

// Styles
const menuContainerStyle: CSSProperties = {
  position: 'fixed',
  zIndex: 100,
  minWidth: '200px',
  backgroundColor: 'var(--hc-bg-card)',
  borderRadius: '12px',
  boxShadow: '0 10px 15px -3px rgba(0, 0, 0, 0.1), 0 4px 6px -2px rgba(0, 0, 0, 0.05)',
  border: '1px solid var(--hc-border)',
  padding: '8px 4px',
};

const menuItemStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '12px',
  width: '100%',
  padding: '8px 12px',
  fontSize: '14px',
  borderRadius: '8px',
  transition: 'background-color 150ms',
  border: 'none',
  backgroundColor: 'transparent',
  textAlign: 'left',
};

const iconContainerStyle: CSSProperties = {
  width: '20px',
  height: '20px',
  display: 'flex',
  alignItems: 'center',
  justifyContent: 'center',
  opacity: 0.7,
};

const labelStyle: CSSProperties = {
  flex: 1,
  textAlign: 'left',
};

const shortcutStyle: CSSProperties = {
  fontSize: '12px',
  color: 'var(--hc-text-muted)',
  opacity: 0.6,
};

const dividerStyle: CSSProperties = {
  margin: '4px 0',
  borderTop: '1px solid var(--hc-border)',
};

function MenuItem({ icon, label, onClick, disabled, variant = 'default', shortcut }: MenuItemProps) {
  const getMenuItemStyle = (): CSSProperties => ({
    ...menuItemStyle,
    color: variant === 'danger' ? 'var(--hc-error)' : 'var(--hc-text)',
    opacity: disabled ? 0.5 : 1,
    cursor: disabled ? 'not-allowed' : 'pointer',
  });

  const handleMouseEnter = (e: React.MouseEvent<HTMLButtonElement>) => {
    if (!disabled) {
      e.currentTarget.style.backgroundColor = variant === 'danger'
        ? 'rgba(239, 68, 68, 0.1)'
        : 'var(--hc-bg-hover)';
    }
  };

  const handleMouseLeave = (e: React.MouseEvent<HTMLButtonElement>) => {
    e.currentTarget.style.backgroundColor = 'transparent';
  };

  return (
    <button
      type="button"
      onClick={disabled ? undefined : onClick}
      disabled={disabled}
      style={getMenuItemStyle()}
      onMouseEnter={handleMouseEnter}
      onMouseLeave={handleMouseLeave}
    >
      <span style={iconContainerStyle}>
        {icon}
      </span>
      <span style={labelStyle}>{label}</span>
      {shortcut && (
        <span style={shortcutStyle}>
          {shortcut}
        </span>
      )}
    </button>
  );
}

function MenuDivider() {
  return <div style={dividerStyle} />;
}

export function SegmentContextMenu({
  position,
  hasTranslation,
  isLocked,
  identicalCount,
  onClose,
  onCopySource,
  onPropagate,
  onToggleLock,
  onConfirm,
  onClearTarget,
  onBatchTranslate,
  onMarkPhaseBoundary,
}: SegmentContextMenuProps) {
  const menuRef = useRef<HTMLDivElement>(null);

  // Close on click outside
  const handleClickOutside = useCallback((e: MouseEvent) => {
    if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
      onClose();
    }
  }, [onClose]);

  // Close on escape
  const handleKeyDown = useCallback((e: KeyboardEvent) => {
    if (e.key === 'Escape') {
      onClose();
    }
  }, [onClose]);

  useEffect(() => {
    if (position) {
      document.addEventListener('mousedown', handleClickOutside);
      document.addEventListener('keydown', handleKeyDown);
    }
    return () => {
      document.removeEventListener('mousedown', handleClickOutside);
      document.removeEventListener('keydown', handleKeyDown);
    };
  }, [position, handleClickOutside, handleKeyDown]);

  // Adjust position to stay within viewport
  const adjustedPosition = position ? {
    x: Math.min(position.x, window.innerWidth - 220),
    y: Math.min(position.y, window.innerHeight - 330),
  } : null;

  if (!adjustedPosition) return null;

  const menu = (
    <div
      ref={menuRef}
      style={{
        ...menuContainerStyle,
        left: adjustedPosition.x,
        top: adjustedPosition.y,
      }}
    >
      <MenuItem
        icon={<ContentCopyOutlinedIcon sx={{ fontSize: 18 }} />}
        label="Copy source to target"
        onClick={() => { onCopySource(); onClose(); }}
        shortcut="Ctrl+Shift+C"
      />

      <MenuItem
        icon={<CallSplitOutlinedIcon sx={{ fontSize: 18 }} />}
        label={`Propagate to ${identicalCount} identical`}
        onClick={() => { onPropagate(); onClose(); }}
        disabled={!hasTranslation || identicalCount === 0}
        shortcut="Ctrl+Shift+P"
      />

      <MenuItem
        icon={<TranslateOutlinedIcon sx={{ fontSize: 18 }} />}
        label="Batch Translate (MT)"
        onClick={() => { onBatchTranslate(); onClose(); }}
      />

      <MenuDivider />

      {/* Marks a narrative phase transition from this segment onward. Opens a
          dialog because it restamps a range and must never be a stray click. */}
      <MenuItem
        icon={<AltRouteOutlinedIcon sx={{ fontSize: 18 }} />}
        label="Mark phase boundary here…"
        onClick={() => { onMarkPhaseBoundary(); onClose(); }}
      />

      <MenuDivider />

      <MenuItem
        icon={<CheckCircleOutlineIcon sx={{ fontSize: 18 }} />}
        label="Confirm segment"
        onClick={() => { onConfirm(); onClose(); }}
        disabled={!hasTranslation}
        shortcut="Ctrl+Enter"
      />

      <MenuItem
        icon={isLocked ? <LockOpenOutlinedIcon sx={{ fontSize: 18 }} /> : <LockOutlinedIcon sx={{ fontSize: 18 }} />}
        label={isLocked ? "Unlock segment" : "Lock segment"}
        onClick={() => { onToggleLock(); onClose(); }}
      />

      <MenuDivider />

      <MenuItem
        icon={<DeleteOutlineIcon sx={{ fontSize: 18 }} />}
        label="Clear target"
        onClick={() => { onClearTarget(); onClose(); }}
        disabled={!hasTranslation}
        variant="danger"
      />
    </div>
  );

  return createPortal(menu, document.body);
}

export default SegmentContextMenu;
