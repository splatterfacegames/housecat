/**
 * Keyboard Shortcuts Dialog
 *
 * Displays all available keyboard shortcuts organized by category.
 * Triggered by pressing F1 key or from Help menu.
 */

import { type CSSProperties } from 'react';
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
      { keys: 'Ctrl/Cmd + Down', action: 'Next segment' },
      { keys: 'Ctrl/Cmd + Up', action: 'Previous segment' },
      { keys: 'Ctrl/Cmd + Shift + Down', action: 'Next untranslated segment' },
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
      { keys: 'Ctrl/Cmd + K', action: 'Open the command palette' },
      { keys: 'Ctrl/Cmd + ,', action: 'Open settings' },
      { keys: '?', action: 'Show keyboard shortcuts (this dialog)' },
    ],
  },
];

// Styles
const containerStyle: CSSProperties = {
  display: 'flex',
  flexDirection: 'column',
  gap: '24px',
  maxHeight: '70vh',
  overflowY: 'auto',
  paddingRight: '8px',
};

const categoryStyle: CSSProperties = {};

const categoryTitleStyle: CSSProperties = {
  fontSize: '14px',
  fontWeight: 600,
  color: 'var(--hc-primary)',
  textTransform: 'uppercase',
  letterSpacing: '0.05em',
  marginBottom: '12px',
};

const shortcutListStyle: CSSProperties = {
  display: 'flex',
  flexDirection: 'column',
  gap: '4px',
};

const shortcutRowStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  justifyContent: 'space-between',
  padding: '8px 12px',
  borderRadius: '8px',
  transition: 'background-color 0.15s',
};

const actionTextStyle: CSSProperties = {
  fontSize: '14px',
  color: 'var(--hc-text)',
};

const kbdStyle: CSSProperties = {
  display: 'inline-flex',
  alignItems: 'center',
  padding: '4px 8px',
  fontSize: '12px',
  fontFamily: 'monospace',
  fontWeight: 500,
  backgroundColor: 'var(--hc-bg-hover)',
  color: 'var(--hc-text-muted)',
  border: '1px solid var(--hc-border)',
  borderRadius: '6px',
  whiteSpace: 'nowrap',
};

const tipContainerStyle: CSSProperties = {
  paddingTop: '16px',
  borderTop: '1px solid var(--hc-border)',
};

const tipTextStyle: CSSProperties = {
  fontSize: '12px',
  color: 'var(--hc-text-muted)',
};

const tipLabelStyle: CSSProperties = {
  fontWeight: 500,
};

export function KeyboardShortcutsDialog({ isOpen, onClose }: KeyboardShortcutsDialogProps) {
  return (
    <Modal
      isOpen={isOpen}
      onClose={onClose}
      title="Keyboard Shortcuts"
      size="lg"
    >
      <div style={containerStyle}>
        {shortcutCategories.map((category) => (
          <div key={category.name} style={categoryStyle}>
            <h3 style={categoryTitleStyle}>
              {category.name}
            </h3>
            <div style={shortcutListStyle}>
              {category.shortcuts.map((shortcut) => (
                <div
                  key={shortcut.keys}
                  style={shortcutRowStyle}
                  onMouseEnter={(e) => {
                    e.currentTarget.style.backgroundColor = 'var(--hc-bg-secondary)';
                  }}
                  onMouseLeave={(e) => {
                    e.currentTarget.style.backgroundColor = 'transparent';
                  }}
                >
                  <span style={actionTextStyle}>
                    {shortcut.action}
                  </span>
                  <kbd style={kbdStyle}>
                    {shortcut.keys}
                  </kbd>
                </div>
              ))}
            </div>
          </div>
        ))}

        <div style={tipContainerStyle}>
          <p style={tipTextStyle}>
            <span style={tipLabelStyle}>Tip:</span> Most shortcuts work globally.
            Navigation shortcuts (Ctrl+Up/Down) also work while editing in the target field.
          </p>
          <p style={{ ...tipTextStyle, marginTop: '8px' }}>
            In development builds, Ctrl/Cmd + Shift + I may be claimed by the WebKit inspector.
            Release bundles disable devtools, so Insert source at cursor works normally there.
          </p>
        </div>
      </div>
    </Modal>
  );
}

export default KeyboardShortcutsDialog;
