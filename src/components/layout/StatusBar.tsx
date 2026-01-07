/**
 * Status Bar Component
 * 
 * Bottom status bar showing segment status, position, and quick actions.
 */

import { useEditorStore } from '../../stores/editorStore';
import { useProjectStore } from '../../stores/projectStore';
import { useUIStore } from '../../stores/uiStore';
import {
  CheckCircleIcon,
  ExclamationCircleIcon,
  InformationCircleIcon,
} from '@heroicons/react/24/solid';

export function StatusBar() {
  const { currentProject } = useProjectStore();
  const { 
    currentSegment, 
    currentSegmentIndex, 
    filteredSegments,
    isDirty,
  } = useEditorStore();
  const { notifications, rightPanelOpen, toggleRightPanel } = useUIStore();

  // Get the latest notification
  const latestNotification = notifications[notifications.length - 1];

  return (
    <footer className="h-6 bg-[var(--bg-secondary)] border-t border-[var(--border-color)] flex items-center justify-between px-3 text-xs">
      {/* Left section - Status */}
      <div className="flex items-center gap-4">
        {/* Project status */}
        {currentProject ? (
          <>
            <span className="text-[var(--text-secondary)]">
              {currentProject.stats.translated_segments} / {currentProject.stats.total_segments} segments
            </span>
            
            {/* Current segment info */}
            {currentSegment && (
              <>
                <span className="text-[var(--text-muted)]">|</span>
                <span className="text-[var(--text-secondary)]">
                  Segment {currentSegmentIndex + 1} of {filteredSegments.length}
                </span>
                <span className={`capitalize ${getStatusColor(currentSegment.status)}`}>
                  {currentSegment.status}
                </span>
                {isDirty && (
                  <span className="text-[var(--accent-warning)]">
                    (unsaved)
                  </span>
                )}
              </>
            )}
          </>
        ) : (
          <span className="text-[var(--text-muted)]">No project open</span>
        )}
      </div>

      {/* Center - Notifications */}
      <div className="flex-1 flex justify-center">
        {latestNotification && (
          <div className={`flex items-center gap-1 ${getNotificationColor(latestNotification.type)}`}>
            {getNotificationIcon(latestNotification.type)}
            <span>{latestNotification.title}</span>
          </div>
        )}
      </div>

      {/* Right section - Quick actions */}
      <div className="flex items-center gap-3">
        {/* Panel toggle */}
        {currentProject && (
          <button
            onClick={toggleRightPanel}
            className={`text-[var(--text-secondary)] hover:text-[var(--text-primary)] transition-colors ${
              rightPanelOpen ? 'text-[var(--accent-primary)]' : ''
            }`}
          >
            {rightPanelOpen ? 'Hide Panel' : 'Show Panel'}
          </button>
        )}

        {/* Version */}
        <span className="text-[var(--text-muted)]">v0.1.0</span>
      </div>
    </footer>
  );
}

function getStatusColor(status: string): string {
  switch (status) {
    case 'initial':
      return 'text-[var(--status-initial)]';
    case 'draft':
      return 'text-[var(--status-draft)]';
    case 'translated':
      return 'text-[var(--status-translated)]';
    case 'reviewed':
      return 'text-[var(--status-reviewed)]';
    case 'approved':
      return 'text-[var(--status-approved)]';
    case 'locked':
      return 'text-[var(--status-locked)]';
    default:
      return 'text-[var(--text-secondary)]';
  }
}

function getNotificationColor(type: string): string {
  switch (type) {
    case 'success':
      return 'text-[var(--accent-success)]';
    case 'error':
      return 'text-[var(--accent-error)]';
    case 'warning':
      return 'text-[var(--accent-warning)]';
    default:
      return 'text-[var(--accent-primary)]';
  }
}

function getNotificationIcon(type: string) {
  const className = 'w-4 h-4';
  switch (type) {
    case 'success':
      return <CheckCircleIcon className={className} />;
    case 'error':
      return <ExclamationCircleIcon className={className} />;
    case 'warning':
      return <ExclamationCircleIcon className={className} />;
    default:
      return <InformationCircleIcon className={className} />;
  }
}
