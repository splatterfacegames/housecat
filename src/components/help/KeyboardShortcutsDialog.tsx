/**
 * Keyboard Shortcuts Dialog
 * 
 * Displays all available keyboard shortcuts organized by category.
 * Triggered by pressing F1 key or from Help menu.
 */

import { Modal } from '../ui/Modal';

interface KeyboardShortcutsDialogProps {
  isOpen: boolean;
  onClose: () => void;
}

// Categorize shortcuts for better organization
const shortcutCategories = [
  {
    name: 'Segment Navigation',
    shortcuts: [
      { keys: 'Ctrl/Cmd + ↓', action: 'Next segment' },
      { keys: 'Ctrl/Cmd + ↑', action: 'Previous segment' },
      { keys: 'Ctrl/Cmd + Shift + ↓', action: 'Next untranslated segment' },
      { keys: 'Ctrl/Cmd + J', action: 'Jump to segment by number' },
      { keys: 'Ctrl/Cmd + F', action: 'Search segments (with regex support)' },
      { keys: 'Ctrl/Cmd + H', action: 'Find and replace' },
    ],
  },
  {
    name: 'Translation Actions',
    shortcuts: [
      { keys: 'Ctrl/Cmd + Enter', action: 'Confirm segment and move to next' },
      { keys: 'Ctrl/Cmd + S', action: 'Save current segment' },
      { keys: 'Ctrl/Cmd + Shift + C', action: 'Copy source to target' },
      { keys: 'Ctrl/Cmd + 1-9', action: 'Insert TM match' },
      { keys: 'Ctrl/Cmd + L', action: 'Toggle segment lock' },
    ],
  },
  {
    name: 'Editing',
    shortcuts: [
      { keys: 'Ctrl/Cmd + Z', action: 'Undo (segment-level)' },
      { keys: 'Ctrl/Cmd + Y', action: 'Redo (segment-level)' },
      { keys: 'Ctrl/Cmd + Shift + Z', action: 'Redo (alternative)' },
      { keys: 'F8', action: 'Insert next missing tag' },
      { keys: 'Shift + F8', action: 'Insert all missing tags' },
      { keys: 'Ctrl/Cmd + T', action: 'Insert next missing tag (alternative)' },
    ],
  },
  {
    name: 'Project & Workflow',
    shortcuts: [
      { keys: 'Ctrl/Cmd + N', action: 'New project' },
      { keys: 'Ctrl/Cmd + I', action: 'Import file' },
      { keys: 'Ctrl/Cmd + Shift + S', action: 'Create checkpoint' },
      { keys: 'Ctrl/Cmd + Shift + P', action: 'Propagate translation' },
      { keys: 'Ctrl/Cmd + Shift + V', action: 'Check issues (batch QA)' },
      { keys: 'Ctrl/Cmd + Alt + S', action: 'Project statistics' },
      { keys: 'Ctrl/Cmd + Alt + T', action: 'Pre-translate project' },
    ],
  },
  {
    name: 'Panels',
    shortcuts: [
      { keys: 'F1', action: 'TM panel' },
      { keys: 'F2', action: 'QA panel' },
      { keys: 'F3', action: 'Glossary panel' },
      { keys: 'F4', action: 'MT panel' },
      { keys: 'F5', action: 'Notes panel' },
      { keys: 'Ctrl/Cmd + B', action: 'Toggle sidebar' },
      { keys: 'Ctrl/Cmd + Shift + B', action: 'Toggle right panel' },
    ],
  },
  {
    name: 'Application',
    shortcuts: [
      { keys: 'Ctrl/Cmd + ,', action: 'Open settings' },
      { keys: '?', action: 'Show keyboard shortcuts (this dialog)' },
    ],
  },
];

export function KeyboardShortcutsDialog({ isOpen, onClose }: KeyboardShortcutsDialogProps) {
  return (
    <Modal
      isOpen={isOpen}
      onClose={onClose}
      title="Keyboard Shortcuts"
      size="lg"
    >
      <div className="space-y-6 max-h-[70vh] overflow-y-auto pr-2">
        {shortcutCategories.map((category) => (
          <div key={category.name}>
            <h3 className="text-sm font-semibold text-primary uppercase tracking-wide mb-3">
              {category.name}
            </h3>
            <div className="space-y-1">
              {category.shortcuts.map((shortcut) => (
                <div
                  key={shortcut.keys}
                  className="flex items-center justify-between py-2 px-3 rounded-lg hover:bg-surface-container transition-colors"
                >
                  <span className="text-sm text-surface-onSurface">
                    {shortcut.action}
                  </span>
                  <kbd className="
                    inline-flex items-center px-2 py-1 
                    text-xs font-mono font-medium
                    bg-surface-containerHigh text-surface-onSurfaceVariant
                    border border-outline-variant rounded-md
                    whitespace-nowrap
                  ">
                    {shortcut.keys}
                  </kbd>
                </div>
              ))}
            </div>
          </div>
        ))}
        
        <div className="pt-4 border-t border-outline-variant">
          <p className="text-xs text-surface-onSurfaceVariant">
            <span className="font-medium">Tip:</span> Most shortcuts work globally. 
            Navigation shortcuts (Ctrl+↑/↓) also work while editing in the target field.
          </p>
        </div>
      </div>
    </Modal>
  );
}

export default KeyboardShortcutsDialog;
