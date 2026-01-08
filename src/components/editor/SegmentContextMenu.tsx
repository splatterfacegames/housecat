/**
 * Segment Context Menu Component
 * 
 * Right-click context menu for segment operations.
 */

import { useEffect, useRef, useCallback } from 'react';
import { createPortal } from 'react-dom';

// Icons
import ContentCopyOutlinedIcon from '@mui/icons-material/ContentCopyOutlined';
import CallSplitOutlinedIcon from '@mui/icons-material/CallSplitOutlined';
import LockOutlinedIcon from '@mui/icons-material/LockOutlined';
import LockOpenOutlinedIcon from '@mui/icons-material/LockOpenOutlined';
import CheckCircleOutlineIcon from '@mui/icons-material/CheckCircleOutline';
import DeleteOutlineIcon from '@mui/icons-material/DeleteOutline';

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
}

interface MenuItemProps {
  icon: React.ReactNode;
  label: string;
  onClick: () => void;
  disabled?: boolean;
  variant?: 'default' | 'danger';
  shortcut?: string;
}

function MenuItem({ icon, label, onClick, disabled, variant = 'default', shortcut }: MenuItemProps) {
  const baseClasses = "flex items-center gap-3 w-full px-3 py-2 text-sm rounded-lg transition-colors";
  const variantClasses = variant === 'danger'
    ? "text-error hover:bg-error/10"
    : "text-surface-onSurface hover:bg-surface-containerHigh";
  const disabledClasses = disabled ? "opacity-50 cursor-not-allowed" : "cursor-pointer";

  return (
    <button
      type="button"
      onClick={disabled ? undefined : onClick}
      disabled={disabled}
      className={`${baseClasses} ${variantClasses} ${disabledClasses}`}
    >
      <span className="w-5 h-5 flex items-center justify-center opacity-70">
        {icon}
      </span>
      <span className="flex-1 text-left">{label}</span>
      {shortcut && (
        <span className="text-xs text-surface-onSurfaceVariant opacity-60">
          {shortcut}
        </span>
      )}
    </button>
  );
}

function MenuDivider() {
  return <div className="my-1 border-t border-outline-variant" />;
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
    y: Math.min(position.y, window.innerHeight - 280),
  } : null;

  if (!adjustedPosition) return null;

  const menu = (
    <div
      ref={menuRef}
      className="fixed z-[100] min-w-[200px] bg-surface rounded-xl shadow-lg border border-outline-variant py-2 px-1 animate-in fade-in zoom-in-95 duration-100"
      style={{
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
