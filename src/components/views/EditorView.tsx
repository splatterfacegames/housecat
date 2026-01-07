/**
 * Editor View
 * 
 * Main translation editor with segment grid and TM panel.
 */

import { useEffect } from 'react';
import { useEditorStore } from '../../stores/editorStore';
import { useProjectStore } from '../../stores/projectStore';
import { useUIStore } from '../../stores/uiStore';
import { useTmStore } from '../../stores/tmStore';

import { SegmentGrid } from '../editor/SegmentGrid';
import { SourcePanel } from '../editor/SourcePanel';
import { TargetEditor } from '../editor/TargetEditor';
import { TMPanel } from '../tm/TMPanel';
import { QAPanel } from '../qa/QAPanel';
import { GlossaryPanel } from '../glossary/GlossaryPanel';

export function EditorView() {
  const { currentProject, currentFile } = useProjectStore();
  const { 
    loadSegments, 
    loadProjectSegments,
    currentSegment,
    segmentContext,
    filteredSegments,
  } = useEditorStore();
  const { 
    rightPanelOpen, 
    rightPanelWidth, 
    activeRightPanel,
    splitViewHorizontal,
  } = useUIStore();
  const { findMatches, clearMatches } = useTmStore();

  // Load segments when file or project changes
  useEffect(() => {
    if (currentFile) {
      loadSegments(currentFile.id);
    } else if (currentProject) {
      loadProjectSegments(currentProject.id);
    }
  }, [currentFile, currentProject, loadSegments, loadProjectSegments]);

  // Find TM matches when current segment changes
  useEffect(() => {
    if (currentSegment && currentProject) {
      const tmIds = currentProject.settings.tm_ids || [];
      findMatches(
        currentSegment.source,
        currentProject.source_lang,
        currentProject.target_lang,
        tmIds,
        currentProject.id,
        segmentContext?.previous?.source,
        segmentContext?.next?.source
      );
    } else {
      clearMatches();
    }
  }, [currentSegment?.id, currentProject, segmentContext, findMatches, clearMatches]);

  // Render the active right panel
  const renderRightPanel = () => {
    switch (activeRightPanel) {
      case 'tm':
        return <TMPanel />;
      case 'qa':
        return <QAPanel />;
      case 'glossary':
        return <GlossaryPanel />;
      default:
        return <TMPanel />;
    }
  };

  if (filteredSegments.length === 0) {
    return (
      <div className="h-full flex items-center justify-center text-[var(--text-muted)]">
        <div className="text-center">
          <p className="text-lg">No segments to display</p>
          <p className="text-sm mt-1">Import a file to start translating</p>
        </div>
      </div>
    );
  }

  return (
    <div className="h-full flex">
      {/* Main editor area */}
      <div className="flex-1 flex flex-col overflow-hidden">
        {/* Segment grid */}
        <div className="flex-1 overflow-hidden">
          <SegmentGrid />
        </div>

        {/* Source/Target editor */}
        {currentSegment && (
          <div 
            className={`border-t border-[var(--border-color)] ${
              splitViewHorizontal ? 'flex flex-row' : 'flex flex-col'
            }`}
            style={{ height: '40%' }}
          >
            <div className={splitViewHorizontal ? 'w-1/2 border-r border-[var(--border-color)]' : 'h-1/2 border-b border-[var(--border-color)]'}>
              <SourcePanel segment={currentSegment} context={segmentContext} />
            </div>
            <div className={splitViewHorizontal ? 'w-1/2' : 'h-1/2'}>
              <TargetEditor segment={currentSegment} />
            </div>
          </div>
        )}
      </div>

      {/* Right panel (TM/QA/Glossary) */}
      {rightPanelOpen && (
        <div 
          className="border-l border-[var(--border-color)] bg-[var(--bg-secondary)] flex flex-col"
          style={{ width: rightPanelWidth }}
        >
          {renderRightPanel()}
        </div>
      )}
    </div>
  );
}
