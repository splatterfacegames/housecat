/**
 * StatusBar Component
 *
 * Clean Atlassian-style bottom status bar.
 */

import { useProjectStore } from '../../stores/projectStore';
import { useEditorStore } from '../../stores/editorStore';

// MUI Icons
import CheckCircleOutlineIcon from '@mui/icons-material/CheckCircleOutline';

export function StatusBar() {
  const { currentProject } = useProjectStore();
  const { currentSegment, filteredSegments } = useEditorStore();

  const getStatusColor = (status: string) => {
    switch (status) {
      case 'approved':
      case 'translated':
        return {
          bg: 'var(--hc-success-subtle)',
          text: 'var(--hc-green-700)',
        };
      case 'draft':
        return {
          bg: 'var(--hc-warning-subtle)',
          text: 'var(--hc-yellow-700)',
        };
      default:
        return {
          bg: 'var(--hc-n40)',
          text: 'var(--hc-n500)',
        };
    }
  };

  return (
    <footer
      style={{
        height: '32px',
        padding: '0 16px',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
        fontSize: '12px',
        backgroundColor: 'var(--hc-bg-card)',
        borderTop: '1px solid var(--hc-border)',
        color: 'var(--hc-text-subtle)',
        userSelect: 'none',
        flexShrink: 0,
      }}
    >
      {/* Left: Status */}
      <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
        {currentProject ? (
          <>
            <CheckCircleOutlineIcon
              sx={{ fontSize: 14 }}
              style={{ color: 'var(--hc-success)' }}
            />
            <span style={{ color: 'var(--hc-success)' }}>Ready</span>
          </>
        ) : (
          <span>No project open</span>
        )}
      </div>

      {/* Center: Segment Info */}
      {currentSegment && (
        <div style={{ display: 'flex', alignItems: 'center', gap: '16px' }}>
          <span>
            Segment {currentSegment.segment_number + 1} of {filteredSegments.length}
          </span>
          <span
            style={{
              display: 'inline-block',
              padding: '2px 8px',
              fontSize: '11px',
              fontWeight: 600,
              borderRadius: '3px',
              textTransform: 'uppercase',
              backgroundColor: getStatusColor(currentSegment.status).bg,
              color: getStatusColor(currentSegment.status).text,
            }}
          >
            {currentSegment.status}
          </span>
        </div>
      )}

      {/* Right: Project Stats */}
      {currentProject && (
        <div style={{ display: 'flex', alignItems: 'center', gap: '12px' }}>
          <span>
            {currentProject.source_lang.toUpperCase()} → {currentProject.target_lang.toUpperCase()}
          </span>
          <span style={{ color: 'var(--hc-primary)', fontWeight: 500 }}>
            {currentProject.stats.translated_segments}/{currentProject.stats.total_segments}
          </span>
        </div>
      )}
    </footer>
  );
}
