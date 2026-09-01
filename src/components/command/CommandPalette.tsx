/**
 * Command Palette
 *
 * A cmdk-style overlay listing every action available in the current context.
 * Opens with Ctrl/Cmd+K, filters with fuzzy matching, navigates with the arrow
 * keys and runs the highlighted command with Enter.
 */

import { useEffect, useMemo, useRef, useState, type CSSProperties } from 'react';
import { createPortal } from 'react-dom';
import SearchIcon from '@mui/icons-material/Search';
import { useUIStore } from '../../stores/uiStore';
import { useCommands, COMMAND_GROUP_ORDER, type Command, type CommandGroup } from '../../hooks/useCommands';
import { rankCandidate } from '../../lib/fuzzyMatch';

interface Entry {
  command: Command;
  /** Indices in the title to highlight, empty when unfiltered. */
  indices: number[];
}

interface Section {
  label: string;
  entries: Entry[];
}

const RECENT_LABEL = 'Recent';

/** Group matched commands into sections, recents first when unfiltered. */
function buildSections(commands: Command[], query: string, recentIds: string[]): Section[] {
  const trimmed = query.trim();

  if (!trimmed) {
    const recentEntries = recentIds
      .map((id) => commands.find((c) => c.id === id))
      .filter((c): c is Command => c !== undefined)
      .map((command) => ({ command, indices: [] }));
    const recentSet = new Set(recentEntries.map((e) => e.command.id));

    const sections: Section[] = recentEntries.length > 0
      ? [{ label: RECENT_LABEL, entries: recentEntries }]
      : [];

    for (const group of COMMAND_GROUP_ORDER) {
      const entries = commands
        .filter((c) => c.group === group && !recentSet.has(c.id))
        .map((command) => ({ command, indices: [] }));
      if (entries.length > 0) sections.push({ label: group, entries });
    }
    return sections;
  }

  const scored = commands
    .map((command) => {
      const ranking = rankCandidate(trimmed, {
        title: command.title,
        ...(command.keywords ? { keywords: command.keywords } : {}),
      });
      return ranking ? { command, ranking } : null;
    })
    .filter((r): r is { command: Command; ranking: { score: number; indices: number[] } } => r !== null)
    .sort((a, b) => {
      if (b.ranking.score !== a.ranking.score) return b.ranking.score - a.ranking.score;
      const recentDelta = recentIndex(recentIds, a.command.id) - recentIndex(recentIds, b.command.id);
      if (recentDelta !== 0) return recentDelta;
      return a.command.title.localeCompare(b.command.title);
    });

  const byGroup = new Map<CommandGroup, Entry[]>();
  for (const { command, ranking } of scored) {
    const entries = byGroup.get(command.group) ?? [];
    entries.push({ command, indices: ranking.indices });
    byGroup.set(command.group, entries);
  }

  // Groups appear in best-match order so the top hit is always first.
  const sections: Section[] = [];
  const seen = new Set<CommandGroup>();
  for (const { command } of scored) {
    if (seen.has(command.group)) continue;
    seen.add(command.group);
    sections.push({ label: command.group, entries: byGroup.get(command.group)! });
  }
  return sections;
}

const recentIndex = (recentIds: string[], id: string): number => {
  const index = recentIds.indexOf(id);
  return index === -1 ? Number.MAX_SAFE_INTEGER : index;
};

/** Render a title with its matched characters emphasised. */
function HighlightedTitle({ title, indices }: { title: string; indices: number[] }) {
  if (indices.length === 0) return <>{title}</>;

  const matched = new Set(indices);
  return (
    <>
      {Array.from(title).map((char, i) =>
        matched.has(i) ? (
          <span key={i} style={{ color: 'var(--hc-primary)', fontWeight: 600 }}>
            {char}
          </span>
        ) : (
          <span key={i}>{char}</span>
        )
      )}
    </>
  );
}

const overlayStyle: CSSProperties = {
  position: 'fixed',
  inset: 0,
  zIndex: 1100,
  display: 'flex',
  alignItems: 'flex-start',
  justifyContent: 'center',
  paddingTop: '12vh',
  backgroundColor: 'rgba(9, 30, 66, 0.54)',
  backdropFilter: 'blur(3px)',
};

const dialogStyle: CSSProperties = {
  width: '100%',
  maxWidth: '620px',
  margin: '0 16px',
  display: 'flex',
  flexDirection: 'column',
  backgroundColor: 'var(--hc-bg-card)',
  border: '1px solid var(--hc-border)',
  borderRadius: '12px',
  boxShadow: '0 24px 48px -12px rgba(9, 30, 66, 0.45)',
  overflow: 'hidden',
};

const inputStyle: CSSProperties = {
  flex: 1,
  padding: '16px 8px',
  fontSize: '16px',
  backgroundColor: 'transparent',
  border: 'none',
  outline: 'none',
  color: 'var(--hc-text)',
};

const groupLabelStyle: CSSProperties = {
  padding: '10px 16px 4px',
  fontSize: '11px',
  fontWeight: 600,
  letterSpacing: '0.06em',
  textTransform: 'uppercase',
  color: 'var(--hc-text-subtle)',
};

const shortcutStyle: CSSProperties = {
  padding: '2px 6px',
  fontSize: '11px',
  fontFamily: 'var(--hc-font-mono, ui-monospace, monospace)',
  color: 'var(--hc-text-muted)',
  backgroundColor: 'var(--hc-bg-secondary)',
  border: '1px solid var(--hc-border)',
  borderRadius: '4px',
  whiteSpace: 'nowrap',
};

const footerStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '16px',
  padding: '8px 16px',
  fontSize: '11px',
  color: 'var(--hc-text-subtle)',
  borderTop: '1px solid var(--hc-border)',
  backgroundColor: 'var(--hc-bg-secondary)',
};

export function CommandPalette() {
  const commandPaletteOpen = useUIStore((s) => s.commandPaletteOpen);
  const closeCommandPalette = useUIStore((s) => s.closeCommandPalette);
  const recordCommandUse = useUIStore((s) => s.recordCommandUse);
  const recentCommandIds = useUIStore((s) => s.recentCommandIds);

  const commands = useCommands();
  const [query, setQuery] = useState('');
  const [activeIndex, setActiveIndex] = useState(0);
  const listRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const restoreFocusTo = useRef<HTMLElement | null>(null);

  const sections = useMemo(
    () => buildSections(commands, query, recentCommandIds),
    [commands, query, recentCommandIds]
  );
  const flat = useMemo(() => sections.flatMap((s) => s.entries), [sections]);

  // Reset per opening so the palette always starts clean.
  useEffect(() => {
    if (!commandPaletteOpen) return;
    restoreFocusTo.current = document.activeElement as HTMLElement | null;
    setQuery('');
    setActiveIndex(0);
    inputRef.current?.focus();
    return () => restoreFocusTo.current?.focus();
  }, [commandPaletteOpen]);

  useEffect(() => setActiveIndex(0), [query]);

  // Keep the highlighted row visible while navigating with the keyboard.
  useEffect(() => {
    listRef.current
      ?.querySelector(`[data-command-index="${activeIndex}"]`)
      ?.scrollIntoView({ block: 'nearest' });
  }, [activeIndex]);

  if (!commandPaletteOpen) return null;

  const runCommand = (command: Command) => {
    closeCommandPalette();
    recordCommandUse(command.id);
    void command.run();
  };

  const handleKeyDown = (e: React.KeyboardEvent) => {
    switch (e.key) {
      case 'ArrowDown':
        e.preventDefault();
        if (flat.length > 0) setActiveIndex((i) => (i + 1) % flat.length);
        break;
      case 'ArrowUp':
        e.preventDefault();
        if (flat.length > 0) setActiveIndex((i) => (i - 1 + flat.length) % flat.length);
        break;
      case 'Home':
        e.preventDefault();
        setActiveIndex(0);
        break;
      case 'End':
        e.preventDefault();
        setActiveIndex(Math.max(flat.length - 1, 0));
        break;
      case 'Enter': {
        e.preventDefault();
        const entry = flat[activeIndex];
        if (entry) runCommand(entry.command);
        break;
      }
      case 'Escape':
        e.preventDefault();
        closeCommandPalette();
        break;
      default:
        break;
    }
  };

  let cursor = -1;

  const palette = (
    <div
      style={overlayStyle}
      onMouseDown={(e) => {
        if (e.target === e.currentTarget) closeCommandPalette();
      }}
    >
      <div
        style={dialogStyle}
        role="dialog"
        aria-modal="true"
        aria-label="Command palette"
        onKeyDown={handleKeyDown}
      >
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            padding: '0 16px',
            borderBottom: '1px solid var(--hc-border)',
          }}
        >
          <SearchIcon aria-hidden sx={{ fontSize: 20 }} style={{ color: 'var(--hc-text-subtle)' }} />
          <input
            ref={inputRef}
            style={inputStyle}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Type a command or search…"
            aria-label="Search commands"
            aria-controls="command-palette-list"
            aria-activedescendant={flat[activeIndex] ? `command-option-${activeIndex}` : undefined}
            autoComplete="off"
            spellCheck={false}
          />
        </div>

        <div
          ref={listRef}
          id="command-palette-list"
          role="listbox"
          aria-label="Commands"
          style={{ maxHeight: '52vh', overflowY: 'auto', padding: '4px 0' }}
        >
          {flat.length === 0 && (
            <div style={{ padding: '28px 16px', textAlign: 'center', color: 'var(--hc-text-muted)' }}>
              <div style={{ fontSize: '14px', marginBottom: '4px' }}>No matching commands</div>
              <div style={{ fontSize: '12px', color: 'var(--hc-text-subtle)' }}>
                Open a project to unlock editor, TM and QA commands.
              </div>
            </div>
          )}

          {sections.map((section) => (
            <div key={section.label} role="group" aria-labelledby={`command-group-${section.label}`}>
              <div id={`command-group-${section.label}`} style={groupLabelStyle}>
                {section.label}
              </div>
              {section.entries.map((entry) => {
                cursor += 1;
                const index = cursor;
                const isActive = index === activeIndex;
                return (
                  <div
                    key={entry.command.id}
                    id={`command-option-${index}`}
                    data-command-index={index}
                    role="option"
                    aria-selected={isActive}
                    onMouseMove={() => setActiveIndex(index)}
                    onClick={() => runCommand(entry.command)}
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                      gap: '12px',
                      margin: '0 6px',
                      padding: '9px 10px',
                      borderRadius: '6px',
                      cursor: 'pointer',
                      fontSize: '14px',
                      color: 'var(--hc-text)',
                      backgroundColor: isActive ? 'var(--hc-bg-hover)' : 'transparent',
                    }}
                  >
                    <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                      <HighlightedTitle title={entry.command.title} indices={entry.indices} />
                    </span>
                    {entry.command.shortcut && <span style={shortcutStyle}>{entry.command.shortcut}</span>}
                  </div>
                );
              })}
            </div>
          ))}
        </div>

        <div style={footerStyle}>
          <span>↑↓ navigate</span>
          <span>↵ run</span>
          <span>esc close</span>
        </div>
      </div>
    </div>
  );

  return createPortal(palette, document.body);
}
