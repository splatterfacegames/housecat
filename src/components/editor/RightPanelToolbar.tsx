/**
 * Right Panel Toolbar Component
 *
 * Vertical toolbar for switching between right panel views:
 * TM, Glossary, QA, MT, Notes, and Chat.
 */

import { useUIStore } from '../../stores/uiStore';
import { useEffect, useState, type ReactNode } from 'react';
import { Modal } from '../ui/Modal';

// Icons
import {
  Languages as TranslateOutlinedIcon,
  BookOpen as MenuBookOutlinedIcon,
  ShieldCheck as VerifiedUserOutlinedIcon,
  Bot as SmartToyOutlinedIcon,
  NotebookText as NotesOutlinedIcon,
  MessagesSquare as ChatOutlinedIcon,
  ChevronRight as ChevronRightOutlinedIcon,
  ChevronLeft as ChevronLeftOutlinedIcon,
} from 'lucide-react';

type PanelType = 'tm' | 'glossary' | 'qa' | 'mt' | 'notes' | 'chat';

interface PanelButton {
  id: PanelType;
  label: string;
  icon: React.ReactNode;
}

const panelButtons: PanelButton[] = [
  { id: 'tm', label: 'TM Matches', icon: <TranslateOutlinedIcon aria-hidden="true" size={20} style={{ flexShrink: 0 }} /> },
  { id: 'glossary', label: 'Glossary', icon: <MenuBookOutlinedIcon aria-hidden="true" size={20} style={{ flexShrink: 0 }} /> },
  { id: 'qa', label: 'QA Check', icon: <VerifiedUserOutlinedIcon aria-hidden="true" size={20} style={{ flexShrink: 0 }} /> },
  { id: 'mt', label: 'MT', icon: <SmartToyOutlinedIcon aria-hidden="true" size={20} style={{ flexShrink: 0 }} /> },
  { id: 'notes', label: 'Notes', icon: <NotesOutlinedIcon aria-hidden="true" size={20} style={{ flexShrink: 0 }} /> },
  { id: 'chat', label: 'LLM Chat', icon: <ChatOutlinedIcon aria-hidden="true" size={20} style={{ flexShrink: 0 }} /> },
];

interface ToolbarProps {
  open?: boolean;
  onSelect?: (panel: PanelType) => void;
  onToggle?: () => void;
}

export function RightPanelToolbar({ open, onSelect, onToggle }: ToolbarProps = {}) {
  const {
    rightPanelOpen,
    toggleRightPanel,
    activeRightPanel,
    setActiveRightPanel,
  } = useUIStore();
  const isOpen = open ?? rightPanelOpen;

  return (
    <div
      style={{
        display: 'flex',
        flexDirection: 'column',
        alignItems: 'center',
        padding: '8px 0',
        backgroundColor: 'var(--hc-bg-subtle)',
        borderLeft: '1px solid var(--hc-border)',
        width: '44px',
        flexShrink: 0,
      }}
    >
      {/* Panel toggle buttons */}
      {panelButtons.map((panel) => {
        const isActive = isOpen && activeRightPanel === panel.id;

        return (
          <button
            key={panel.id}
            onClick={() => {
              if (onSelect) { onSelect(panel.id); return; }
              if (rightPanelOpen && activeRightPanel === panel.id) {
                toggleRightPanel();
              } else {
                setActiveRightPanel(panel.id);
              }
            }}
            style={{
              width: '36px',
              height: '36px',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              borderRadius: '8px',
              backgroundColor: isActive ? 'var(--hc-primary-subtle)' : 'transparent',
              color: isActive ? 'var(--hc-primary)' : 'var(--hc-text-subtle)',
              border: 'none',
              cursor: 'pointer',
              marginBottom: '4px',
              position: 'relative',
              transition: 'all 0.15s ease',
            }}
            title={panel.label}
            aria-label={panel.label}
            aria-expanded={isActive}
            aria-controls="editor-tools-panel"
            onMouseEnter={(e) => {
              if (!isActive) {
                e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)';
                e.currentTarget.style.color = 'var(--hc-text)';
              }
            }}
            onMouseLeave={(e) => {
              if (!isActive) {
                e.currentTarget.style.backgroundColor = 'transparent';
                e.currentTarget.style.color = 'var(--hc-text-subtle)';
              }
            }}
          >
            {panel.icon}
            {/* Active indicator */}
            {isActive && (
              <div
                style={{
                  position: 'absolute',
                  left: 0,
                  top: '50%',
                  transform: 'translateY(-50%)',
                  width: '3px',
                  height: '20px',
                  borderRadius: '0 2px 2px 0',
                  backgroundColor: 'var(--hc-primary)',
                }}
              />
            )}
          </button>
        );
      })}

      {/* Spacer */}
      <div style={{ flex: 1 }} />

      {/* Toggle panel visibility */}
      <button
        onClick={onToggle ?? toggleRightPanel}
        style={{
          width: '36px',
          height: '36px',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          borderRadius: '8px',
          backgroundColor: 'transparent',
          color: 'var(--hc-text-subtle)',
          border: 'none',
          cursor: 'pointer',
          transition: 'all 0.15s ease',
        }}
        title={isOpen ? 'Hide panel' : 'Show panel'}
        aria-label={isOpen ? 'Hide panel' : 'Show panel'}
        aria-expanded={isOpen}
        aria-controls="editor-tools-panel"
        onMouseEnter={(e) => {
          e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)';
          e.currentTarget.style.color = 'var(--hc-text)';
        }}
        onMouseLeave={(e) => {
          e.currentTarget.style.backgroundColor = 'transparent';
          e.currentTarget.style.color = 'var(--hc-text-subtle)';
        }}
      >
        {isOpen ? (
          <ChevronRightOutlinedIcon aria-hidden="true" size={20} style={{ flexShrink: 0 }} />
        ) : (
          <ChevronLeftOutlinedIcon aria-hidden="true" size={20} style={{ flexShrink: 0 }} />
        )}
      </button>
    </div>
  );
}

/** Dock tools on wide workspaces; narrow workspaces open them explicitly. */
export function EditorTools({ compact, width, children }: { compact: boolean; width: number; children: ReactNode }) {
  const desktopOpen = useUIStore(state => state.rightPanelOpen);
  const activePanel = useUIStore(state => state.activeRightPanel);
  const [drawerOpen, setDrawerOpen] = useState(false);
  useEffect(() => { setDrawerOpen(false); }, [compact]);
  const openDrawer = () => setDrawerOpen(true);
  const label = panelButtons.find(panel => panel.id === activePanel)?.label ?? 'Editor tools';
  return (
    <div style={{ display: 'flex', flexShrink: 0, minHeight: 0 }}>
      {!compact && desktopOpen && (
        <section id="editor-tools-panel" aria-label={label} style={{ width: Math.min(280, Math.max(240, width)), minHeight: 0, display: 'flex', flexDirection: 'column', overflow: 'hidden', margin: '12px 0', border: '1px solid var(--hc-border)', borderRadius: '6px', backgroundColor: 'var(--hc-bg-card)' }}>
          {children}
        </section>
      )}
      {compact ? <RightPanelToolbar open={drawerOpen} onToggle={() => drawerOpen ? setDrawerOpen(false) : openDrawer()} onSelect={panel => {
        // Selection must not alter the user's persisted desktop visibility.
        useUIStore.setState({ activeRightPanel: panel });
        openDrawer();
      }} /> : <RightPanelToolbar />}
      {compact && <Modal isOpen={drawerOpen} onClose={() => setDrawerOpen(false)} title={label} placement="right" size="sm">
        <div id="editor-tools-panel" style={{ flex: 1, minHeight: 0, display: 'flex', flexDirection: 'column', overflow: 'auto' }}>{children}</div>
      </Modal>}

    </div>
  );
}

export default RightPanelToolbar;
