/**
 * Right Panel Toolbar Component
 *
 * Vertical toolbar for switching between right panel views:
 * TM, Glossary, QA, MT, Notes, and Chat.
 */

import { useUIStore } from '../../stores/uiStore';

// MUI Icons
import TranslateOutlinedIcon from '@mui/icons-material/TranslateOutlined';
import MenuBookOutlinedIcon from '@mui/icons-material/MenuBookOutlined';
import VerifiedUserOutlinedIcon from '@mui/icons-material/VerifiedUserOutlined';
import SmartToyOutlinedIcon from '@mui/icons-material/SmartToyOutlined';
import NotesOutlinedIcon from '@mui/icons-material/NotesOutlined';
import ChatOutlinedIcon from '@mui/icons-material/ChatOutlined';
import ChevronRightOutlinedIcon from '@mui/icons-material/ChevronRightOutlined';
import ChevronLeftOutlinedIcon from '@mui/icons-material/ChevronLeftOutlined';

type PanelType = 'tm' | 'glossary' | 'qa' | 'mt' | 'notes' | 'chat';

interface PanelButton {
  id: PanelType;
  label: string;
  icon: React.ReactNode;
}

const panelButtons: PanelButton[] = [
  { id: 'tm', label: 'TM Matches', icon: <TranslateOutlinedIcon sx={{ fontSize: 20 }} /> },
  { id: 'glossary', label: 'Glossary', icon: <MenuBookOutlinedIcon sx={{ fontSize: 20 }} /> },
  { id: 'qa', label: 'QA Check', icon: <VerifiedUserOutlinedIcon sx={{ fontSize: 20 }} /> },
  { id: 'mt', label: 'MT', icon: <SmartToyOutlinedIcon sx={{ fontSize: 20 }} /> },
  { id: 'notes', label: 'Notes', icon: <NotesOutlinedIcon sx={{ fontSize: 20 }} /> },
  { id: 'chat', label: 'LLM Chat', icon: <ChatOutlinedIcon sx={{ fontSize: 20 }} /> },
];

export function RightPanelToolbar() {
  const {
    rightPanelOpen,
    toggleRightPanel,
    activeRightPanel,
    setActiveRightPanel,
  } = useUIStore();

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
        const isActive = rightPanelOpen && activeRightPanel === panel.id;

        return (
          <button
            key={panel.id}
            onClick={() => {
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
        onClick={toggleRightPanel}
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
        title={rightPanelOpen ? 'Hide panel' : 'Show panel'}
        onMouseEnter={(e) => {
          e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)';
          e.currentTarget.style.color = 'var(--hc-text)';
        }}
        onMouseLeave={(e) => {
          e.currentTarget.style.backgroundColor = 'transparent';
          e.currentTarget.style.color = 'var(--hc-text-subtle)';
        }}
      >
        {rightPanelOpen ? (
          <ChevronRightOutlinedIcon sx={{ fontSize: 20 }} />
        ) : (
          <ChevronLeftOutlinedIcon sx={{ fontSize: 20 }} />
        )}
      </button>
    </div>
  );
}

export default RightPanelToolbar;
