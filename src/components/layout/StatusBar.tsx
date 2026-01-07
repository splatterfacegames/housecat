/**
 * StatusBar Component
 * 
 * Google Blue themed bottom status bar.
 */

import { useProjectStore } from '../../stores/projectStore';
import { useEditorStore } from '../../stores/editorStore';

// MUI Icons
import CheckCircleOutlineIcon from '@mui/icons-material/CheckCircleOutline';
import WarningAmberOutlinedIcon from '@mui/icons-material/WarningAmberOutlined';

export function StatusBar() {
  const { currentProject } = useProjectStore();
  const { currentSegment, filteredSegments } = useEditorStore();

  const getStatusColor = () => {
    if (!currentProject) return 'text-[#80868B]';
    return 'text-[#188038]';
  };

  const getStatusIcon = () => {
    if (!currentProject) return null;
    return <CheckCircleOutlineIcon sx={{ fontSize: 16 }} className="text-[#188038]" />;
  };

  return (
    <footer className="h-9 px-8 flex items-center justify-between bg-[#F8F9FA] border-t border-[#DADCE0] text-sm select-none shrink-0">
      {/* Left: Status */}
      <div className="flex items-center gap-2">
        {getStatusIcon()}
        <span className={getStatusColor()}>
          {currentProject ? 'Ready' : 'No project open'}
        </span>
      </div>

      {/* Center: Segment Info */}
      {currentSegment && (
        <div className="flex items-center gap-4 text-[#5F6368]">
          <span>
            Segment {currentSegment.segment_number + 1} of {filteredSegments.length}
          </span>
          <span className={`px-2.5 py-1 rounded text-xs font-semibold uppercase ${
            currentSegment.status === 'approved' ? 'bg-[#E6F4EA] text-[#188038]' :
            currentSegment.status === 'translated' ? 'bg-[#E6F4EA] text-[#188038]' :
            currentSegment.status === 'draft' ? 'bg-[#FEF3E0] text-[#E37400]' :
            'bg-[#F1F3F4] text-[#5F6368]'
          }`}>
            {currentSegment.status}
          </span>
        </div>
      )}

      {/* Right: Project Stats */}
      {currentProject && (
        <div className="flex items-center gap-3 text-[#5F6368]">
          <span>{currentProject.source_lang} → {currentProject.target_lang}</span>
          <span className="text-[#1A73E8] font-medium">
            {currentProject.stats.translated_segments}/{currentProject.stats.total_segments}
          </span>
        </div>
      )}
    </footer>
  );
}
