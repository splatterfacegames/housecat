import { ContextMenu, type ActionPresentation, type ContextMenuItem } from '@jethac/tools-frontend-stack/ui';

export interface ContextMenuPosition { x: number; y: number }

interface SegmentContextMenuProps {
  position: ContextMenuPosition | null;
  hasTranslation: boolean;
  isLocked: boolean;
  identicalCount: number;
  onClose: () => void;
  onCopySource: () => void;
  onPropagate: () => void;
  onToggleLock: () => void;
  onConfirm: () => void;
  onClearTarget: () => void;
  onBatchTranslate: () => void;
  onMarkPhaseBoundary: () => void;
}

const items: ContextMenuItem[] = [
  { id: 'copy', actionId: 'copy' },
  { id: 'propagate', actionId: 'propagate' },
  { id: 'translate', actionId: 'translate' },
  { id: 'phase-separator', kind: 'separator' },
  { id: 'phase', actionId: 'phase' },
  { id: 'status-separator', kind: 'separator' },
  { id: 'confirm', actionId: 'confirm' },
  { id: 'lock', actionId: 'lock' },
  { id: 'clear-separator', kind: 'separator' },
  { id: 'clear', actionId: 'clear' },
];

/** HouseCat supplies domain commands; the shared menu owns popup interaction. */
export function SegmentContextMenu({ position, hasTranslation, isLocked, identicalCount,
  onClose, onCopySource, onPropagate, onToggleLock, onConfirm, onClearTarget,
  onBatchTranslate, onMarkPhaseBoundary }: SegmentContextMenuProps) {
  const actions: ActionPresentation[] = [
    { id: 'copy', label: 'Copy source to target', shortcut: 'Ctrl+Shift+C', onInvoke: onCopySource },
    { id: 'propagate', label: `Propagate to ${identicalCount} identical`, shortcut: 'Ctrl+Shift+P',
      disabled: !hasTranslation || identicalCount === 0, onInvoke: onPropagate },
    { id: 'translate', label: 'Batch Translate (MT)', onInvoke: onBatchTranslate },
    { id: 'phase', label: 'Mark phase boundary here…', onInvoke: onMarkPhaseBoundary },
    { id: 'confirm', label: 'Confirm segment', shortcut: 'Ctrl+Enter', disabled: !hasTranslation, onInvoke: onConfirm },
    { id: 'lock', label: isLocked ? 'Unlock segment' : 'Lock segment', onInvoke: onToggleLock },
    { id: 'clear', label: 'Clear target', disabled: !hasTranslation, onInvoke: onClearTarget },
  ];
  return <ContextMenu position={position} onClose={onClose} label="Segment actions" items={items} actions={actions} />;
}

export default SegmentContextMenu;
