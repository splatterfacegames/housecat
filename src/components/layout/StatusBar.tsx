/**
 * StatusBar Component
 * 
 * Google Blue themed bottom status bar.
 */

import { useProjectStore } from '../../stores/projectStore';
import { useEditorStore } from '../../stores/editorStore';

// MUI Icons
import CheckCircleOutlineIcon from '@mui/icons-material/CheckCircleOutline';
// Note: WarningAmberOutlinedIcon reserved for future QA warnings display

export function StatusBar() {
  const { currentProject } = useProjectStore();
  const { currentSegment, filteredSegments } = useEditorStore();

  const getStatusColor = () => {
    if (!currentProject) return 'text-[var(--hc-outline)]';
    return 'text-[var(--hc-success)]';
  };

  const getStatusIcon = () => {
    if (!currentProject) return null;
    return <CheckCircleOutlineIcon sx={{ fontSize: 16 }} className="text-[var(--hc-success)]" />;
  };

  return (
    <footer className="h-9 px-8 flex items-center justify-between bg-[var(--hc-surface-container-low)] border-t border-[var(--hc-outline-variant)] text-sm select-none shrink-0">
      {/* Left: Status */}
      <div className="flex items-center gap-2">
        {getStatusIcon()}
        <span className={getStatusColor()}>
          {currentProject ? 'Ready' : 'No project open'}
        </span>
      </div>

      {/* Center: Segment Info */}
      {currentSegment && (
        <div className="flex items-center gap-4 text-[var(--hc-on-surface-variant)]">
          <span>
            Segment {currentSegment.segment_number + 1} of {filteredSegments.length}
          </span>
          <span className={`px-2.5 py-1 rounded text-xs font-semibold uppercase ${
            currentSegment.status === 'approved' ? 'bg-[var(--hc-success-container)] text-[var(--hc-success)]' :
            currentSegment.status === 'translated' ? 'bg-[var(--hc-success-container)] text-[var(--hc-success)]' :
            currentSegment.status === 'draft' ? 'bg-[var(--hc-secondary-container)] text-[var(--hc-secondary)]' :
            'bg-[var(--hc-surface-container)] text-[var(--hc-on-surface-variant)]'
          }`}>
            {currentSegment.status}
          </span>
        </div>
      )}

      {/* Right: Project Stats */}
      {currentProject && (
        <div className="flex items-center gap-3 text-[var(--hc-on-surface-variant)]">
          <span>{currentProject.source_lang} → {currentProject.target_lang}</span>
          <span className="text-[var(--hc-primary)] font-medium">
            {currentProject.stats.translated_segments}/{currentProject.stats.total_segments}
          </span>
        </div>
      )}
    </footer>
  );
}
