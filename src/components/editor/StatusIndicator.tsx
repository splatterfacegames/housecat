/** HouseCat status semantics; popup interaction belongs to the shared context menu. */
import { useState } from 'react';
import { ContextMenu, type ActionPresentation } from '@jethac/tools-frontend-stack/ui';
import { CircleCheck as CheckCircleIcon, Lock as LockOutlinedIcon, Check as CheckOutlinedIcon } from 'lucide-react';
import type { SegmentStatus } from '../../types';
import { canEditEditor } from '../../lib/editorAuthority';
import { Button } from '../ui/Button';
import { toast } from '../ui/Toast';

interface StatusIndicatorProps {
  status: SegmentStatus;
  locked?: boolean;
  onStatusChange?: (status: SegmentStatus) => void | Promise<void>;
  disabled?: boolean;
}

const STATUS_OPTIONS: { value: SegmentStatus; label: string }[] = [
  { value: 'draft', label: 'Draft' },
  { value: 'translated', label: 'Translated' },
  { value: 'reviewed', label: 'Reviewed' },
  { value: 'approved', label: 'Approved' },
  { value: 'rejected', label: 'Rejected' },
];
const items = STATUS_OPTIONS.map(option => ({ id: option.value, actionId: option.value }));

export function StatusIndicator({ status, locked = false, onStatusChange, disabled = false }: StatusIndicatorProps) {
  const [position, setPosition] = useState<{ x: number; y: number } | null>(null);
  const actions: ActionPresentation[] = STATUS_OPTIONS.map(option => ({
    id: option.value,
    label: `${option.label}${option.value === status ? ' (current)' : ''}`,
    disabled: option.value === status || locked || disabled || !onStatusChange,
    onInvoke: async () => {
      if (locked || disabled || !onStatusChange || option.value === status) return;
      if (!canEditEditor()) { toast.error('Use the editor window to change segment status.'); return; }
      try { await onStatusChange(option.value); }
      catch (error) { toast.error(error instanceof Error ? error.message : 'Could not change segment status.'); }
    },
  }));

  if (locked || disabled || !onStatusChange) {
    return <div title={locked ? `${status} (Locked)` : status}
      style={{ position: 'relative', display: 'flex', alignItems: 'center', justifyContent: 'center' }}>
      {renderStatusIcon(status)}
      {locked && <span style={{ position: 'absolute', bottom: -2, right: -2, backgroundColor: 'var(--hc-bg-card)', borderRadius: '50%', padding: 2 }}>
        <LockOutlinedIcon aria-hidden="true" size={10} style={{ color: '#d97706' }} />
      </span>}
    </div>;
  }

  return <div onClick={event => event.stopPropagation()}>
    <Button variant="ghost" size="sm" iconOnly aria-haspopup="menu" aria-expanded={position !== null}
      title={`Status: ${status} (click to change)`} aria-label={`Status: ${status} (click to change)`}
      onClick={event => {
        if (!canEditEditor()) { toast.error('Use the editor window to change segment status.'); return; }
        event.currentTarget.focus();
        const rect = event.currentTarget.getBoundingClientRect();
        setPosition(position ? null : { x: rect.left, y: rect.bottom + 4 });
      }}>
      {renderStatusIcon(status)}
    </Button>
    <ContextMenu position={position} onClose={() => setPosition(null)} label="Segment status" items={items} actions={actions} />
  </div>;
}

function renderStatusIcon(status: SegmentStatus) {
  switch (status) {
    case 'approved':
      return <CheckOutlinedIcon aria-hidden="true" size={20} style={{ flexShrink: 0, color: '#16a34a' }} />;
    case 'reviewed':
      return <CheckCircleIcon aria-hidden="true" size={20} style={{ flexShrink: 0, color: 'var(--hc-primary)' }} />;
    case 'translated':
      return (
        <div
          style={{
            width: '12px',
            height: '12px',
            borderRadius: '9999px',
            backgroundColor: '#16a34a',
          }}
        />
      );
    case 'draft':
      return (
        <div
          style={{
            width: '12px',
            height: '12px',
            borderRadius: '9999px',
            backgroundColor: '#d97706',
          }}
        />
      );
    case 'rejected':
      return (
        <div
          style={{
            width: '12px',
            height: '12px',
            borderRadius: '9999px',
            backgroundColor: '#dc2626',
          }}
        />
      );
    default:
      return (
        <div
          style={{
            width: '12px',
            height: '12px',
            borderRadius: '9999px',
            border: '2px solid var(--hc-border)',
          }}
        />
      );
  }
}

export default StatusIndicator;
