import type { DockPanel } from '@jethac/tools-frontend-stack/ui';
import { TMPanel } from '../tm/TMPanel';
import { QAPanel } from '../qa/QAPanel';
import { GlossaryPanel } from '../glossary/GlossaryPanel';
import { MTPanel } from '../mt/MTPanel';
import { NotesPanel } from '../notes/NotesPanel';
import { LLMChatPanel } from '../chat/LLMChatPanel';

export const editorToolIds = ['tm', 'qa', 'glossary', 'mt', 'notes', 'chat'] as const;
export const editorToolPanelId = (tool: typeof editorToolIds[number]) => `housecat.tool.${tool}`;

/** Tools share the owning window's editor selection; none mounts another editor. */
export function createEditorToolPanels(): DockPanel[] {
  return [
    { id: editorToolPanelId('tm'), title: 'TM matches', content: <TMPanel /> },
    { id: editorToolPanelId('qa'), title: 'Quality checks', content: <QAPanel /> },
    { id: editorToolPanelId('glossary'), title: 'Terminology', content: <GlossaryPanel /> },
    { id: editorToolPanelId('mt'), title: 'Machine translation', content: <MTPanel /> },
    { id: editorToolPanelId('notes'), title: 'Segment notes', content: <NotesPanel /> },
    { id: editorToolPanelId('chat'), title: 'Translation chat', content: <LLMChatPanel /> },
  ].map(panel => ({ ...panel, minWidth: 240, minHeight: 180 }));
}
