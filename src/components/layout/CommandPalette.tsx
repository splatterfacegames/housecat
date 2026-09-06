import { useEffect, useId, useRef, useState } from 'react';
import Dialog from '@mui/material/Dialog';
import SearchIcon from '@mui/icons-material/Search';
import { useUIStore } from '../../stores/uiStore';
import { useProjectStore } from '../../stores/projectStore';

interface Command {
  id: string;
  label: string;
  keywords?: string;
  unavailable?: string | undefined;
  run: () => void;
}

/** Header trigger and application-wide command launcher. Dialog supplies focus trapping/restoration. */
export function CommandPalette() {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState('');
  const [selected, setSelected] = useState(0);
  const composing = useRef(false);
  const id = useId();
  const ui = useUIStore();
  const { currentProject, currentFile } = useProjectStore();
  const needsProject = currentProject ? undefined : 'Open a project first';
  const shortcut = /Mac|iPhone|iPad/.test(navigator.platform) ? '⌘ K' : 'Ctrl K';

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.defaultPrevented || event.isComposing || event.keyCode === 229 || composing.current) return;
      if ((event.ctrlKey || event.metaKey) && !event.altKey && !event.shiftKey && event.key.toLowerCase() === 'k') {
        // Do not stack competing focus traps over an existing task dialog.
        const taskDialogOpen = Object.entries(useUIStore.getState()).some(([key, value]) => key.endsWith('ModalOpen') && value === true);
        if (taskDialogOpen || document.querySelector('[role="dialog"], [role="alertdialog"]')) return;
        event.preventDefault();
        setQuery('');
        setSelected(0);
        setOpen(value => !value);
      }
    };
    window.addEventListener('keydown', onKeyDown);
    return () => window.removeEventListener('keydown', onKeyDown);
  }, []);

  const views = [
    ['editor', 'Translation editor'], ['context', 'Project context'],
    ['tm', 'Translation memories'], ['glossary', 'Glossaries'],
    ['characters', 'Character cards'], ['voice', 'Voice'], ['prompts', 'Prompts'],
    ['git', 'Version control'], ['project-settings', 'Project settings'],
  ] as const;
  const commands: Command[] = [
    { id: 'new', label: 'New project', keywords: 'create', run: ui.openNewProjectModal },
    { id: 'settings', label: 'Settings', keywords: 'preferences theme account', run: ui.openSettingsModal },
    { id: 'import', label: 'Import file', unavailable: needsProject, run: ui.openImportFileModal },
    { id: 'export', label: 'Export current file', unavailable: needsProject ?? (currentFile ? undefined : 'Select a file first'), run: () => {
      if (currentProject && currentFile) ui.openExportFileModal(currentFile.id, currentFile.filename);
    } },
    ...views.map(([view, label]) => ({ id: view, label, keywords: 'go navigate open', unavailable: needsProject, run: () => ui.setCurrentView(view) })),
    { id: 'shortcuts', label: 'Keyboard shortcuts', keywords: 'help keys', run: ui.openKeyboardShortcutsModal },
  ];
  const words = query.trim().toLowerCase().split(/\s+/);
  const filtered = commands.filter(command => words.every(word => `${command.label} ${command.keywords ?? ''}`.toLowerCase().includes(word)));
  const enabled = filtered.filter(command => !command.unavailable);
  const active = enabled[Math.min(selected, enabled.length - 1)];
  const execute = (command: Command) => {
    if (command.unavailable) return;
    setOpen(false);
    command.run();
  };

  const activeId = active?.id;
  useEffect(() => {
    if (open && activeId) document.getElementById(`${id}-${activeId}`)?.scrollIntoView?.({ block: 'nearest' });
  }, [open, id, activeId]);

  return <>
    <button type="button" onClick={() => { setQuery(''); setSelected(0); setOpen(true); }}
      aria-haspopup="dialog" aria-expanded={open} aria-keyshortcuts="Control+k Meta+k"
      className="command-palette-trigger"
      style={{ display: 'flex', alignItems: 'center', gap: 8, width: '100%', maxWidth: 400, padding: '8px 12px', border: '1px solid var(--hc-border)', borderRadius: 6, background: 'var(--hc-bg-card)', color: 'var(--hc-text-subtle)', cursor: 'pointer', textAlign: 'left' }}>
      <SearchIcon sx={{ fontSize: 18 }} /><span style={{ flex: 1 }}>Commands</span><kbd style={{ fontSize: 11 }}>{shortcut}</kbd>
    </button>
    <Dialog open={open} onClose={() => { if (!composing.current) setOpen(false); }}
      aria-labelledby={`${id}-title`} maxWidth="sm" fullWidth transitionDuration={0}
      slotProps={{ paper: { style: { alignSelf: 'flex-start', marginTop: '12vh', background: 'var(--hc-bg-card)', color: 'var(--hc-text)', border: '1px solid var(--hc-border)', borderRadius: 10 } } }}
      onKeyDown={event => {
        // Keep editor shortcuts from acting on the segment behind this dialog.
        event.stopPropagation();
        if (event.nativeEvent.isComposing || event.nativeEvent.keyCode === 229 || composing.current) return;
        if (event.key === 'Escape' || ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'k')) {
          event.preventDefault(); setOpen(false);
        } else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
          event.preventDefault();
          setSelected(value => enabled.length ? (value + (event.key === 'ArrowDown' ? 1 : -1) + enabled.length) % enabled.length : 0);
        } else if (event.key === 'Enter' && active) {
          event.preventDefault(); execute(active);
        }
      }}>
      <h2 id={`${id}-title`} style={{ margin: '16px 20px 8px', fontSize: 13 }}>Commands</h2>
      <input autoFocus role="combobox" aria-label="Search commands" aria-expanded="true" aria-autocomplete="list"
        aria-controls={`${id}-list`} aria-activedescendant={active ? `${id}-${active.id}` : undefined}
        placeholder="Search commands…" value={query}
        onChange={event => { setQuery(event.target.value); setSelected(0); }}
        onCompositionStart={() => { composing.current = true; }} onCompositionEnd={() => { composing.current = false; }}
        style={{ margin: '0 12px 12px', padding: '12px 8px', fontSize: 16, color: 'var(--hc-text)', background: 'var(--hc-bg-card)', border: '1px solid var(--hc-border)', borderRadius: 6 }} />
      <div role="listbox" id={`${id}-list`} aria-label="Available commands" style={{ overflowY: 'auto', maxHeight: '45vh', padding: '0 8px 8px' }}>
        {filtered.map(command => <div key={command.id} id={`${id}-${command.id}`} role="option"
          aria-selected={active?.id === command.id} aria-disabled={Boolean(command.unavailable)}
          onMouseDown={event => event.preventDefault()} onClick={() => execute(command)}
          onMouseMove={() => { const index = enabled.indexOf(command); if (index >= 0) setSelected(index); }}
          style={{ padding: '10px 12px', borderRadius: 5, display: 'flex', justifyContent: 'space-between', gap: 12, fontSize: 14, cursor: command.unavailable ? 'default' : 'pointer', color: command.unavailable ? 'var(--hc-text-subtle)' : 'var(--hc-text)', background: active?.id === command.id ? 'var(--hc-bg-hover)' : 'transparent' }}>
          <span>{command.label}</span>{command.unavailable && <span style={{ fontSize: 12 }}>{command.unavailable}</span>}
        </div>)}
      </div>
      {!filtered.length && <p role="status" style={{ margin: '12px 20px 24px', color: 'var(--hc-text-subtle)' }}>No commands found.</p>}
      <div style={{ borderTop: '1px solid var(--hc-border)', padding: '10px 20px', fontSize: 12, color: 'var(--hc-text-subtle)' }}>↑ ↓ navigate · Enter run · Esc close</div>
    </Dialog>
  </>;
}
