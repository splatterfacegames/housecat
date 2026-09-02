/**
 * Global Dialogs
 *
 * Dialogs reachable from anywhere — keyboard shortcuts, the command palette or
 * a menu — so they are mounted next to the app shell rather than inside a view.
 */

import { useEditorStore } from '../../stores/editorStore';
import { useUIStore } from '../../stores/uiStore';

import { PropagationDialog } from '../editor/PropagationDialog';
import { JumpToSegmentDialog } from '../editor/JumpToSegmentDialog';
import { SearchSegmentDialog } from '../editor/SearchSegmentDialog';
import { BatchQaDialog } from '../qa/BatchQaDialog';
import { StatisticsDialog } from '../project/StatisticsDialog';
import { PreTranslationDialog } from '../project/PreTranslationDialog';
import { FindReplaceDialog } from '../editor/FindReplaceDialog';
import { KeyboardShortcutsDialog } from '../help/KeyboardShortcutsDialog';
import { AddGlossaryTermDialog } from '../glossary/AddGlossaryTermDialog';
import { CheckpointDialog } from '../git/CheckpointDialog';

export function GlobalDialogs() {
  const { currentSegment, getIdenticalSegments } = useEditorStore();
  const {
    propagationModalOpen,
    closePropagationModal,
    jumpToSegmentModalOpen,
    closeJumpToSegmentModal,
    searchSegmentModalOpen,
    closeSearchSegmentModal,
    batchQaModalOpen,
    closeBatchQaModal,
    statisticsModalOpen,
    closeStatisticsModal,
    pretranslateModalOpen,
    closePretranslateModal,
    findReplaceModalOpen,
    closeFindReplaceModal,
    keyboardShortcutsModalOpen,
    closeKeyboardShortcutsModal,
    addGlossaryTermModalOpen,
    closeAddGlossaryTermModal,
    checkpointModalOpen,
    closeCheckpointModal,
  } = useUIStore();

  return (
    <>
      <PropagationDialog
        isOpen={propagationModalOpen}
        onClose={closePropagationModal}
        sourceSegment={currentSegment}
        identicalSegments={currentSegment ? getIdenticalSegments(currentSegment.id, { projectId: currentSegment.project_id, fileId: currentSegment.file_id }) : []}
      />
      <JumpToSegmentDialog isOpen={jumpToSegmentModalOpen} onClose={closeJumpToSegmentModal} />
      <SearchSegmentDialog isOpen={searchSegmentModalOpen} onClose={closeSearchSegmentModal} />
      <BatchQaDialog isOpen={batchQaModalOpen} onClose={closeBatchQaModal} />
      <StatisticsDialog isOpen={statisticsModalOpen} onClose={closeStatisticsModal} />
      <PreTranslationDialog isOpen={pretranslateModalOpen} onClose={closePretranslateModal} />
      <FindReplaceDialog isOpen={findReplaceModalOpen} onClose={closeFindReplaceModal} />
      <KeyboardShortcutsDialog
        isOpen={keyboardShortcutsModalOpen}
        onClose={closeKeyboardShortcutsModal}
      />
      <AddGlossaryTermDialog
        isOpen={addGlossaryTermModalOpen}
        onClose={closeAddGlossaryTermModal}
      />
      <CheckpointDialog isOpen={checkpointModalOpen} onClose={closeCheckpointModal} />
    </>
  );
}
