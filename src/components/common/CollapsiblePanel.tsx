/**
 * Collapsible Panel Wrapper
 *
 * Wraps panel content with a header that can collapse/expand the content.
 */

import { ReactNode, useState } from 'react';
import { useUIStore } from '../../stores/uiStore';
import {
  ChevronDown as KeyboardArrowDownIcon,
  ChevronUp as KeyboardArrowUpIcon,
} from 'lucide-react';

type PanelType = 'tm' | 'glossary' | 'qa' | 'mt' | 'notes';

interface CollapsiblePanelProps {
  panelType: PanelType;
  title: string;
  icon?: ReactNode;
  badge?: ReactNode;
  headerActions?: ReactNode;
  children: ReactNode;
}

export function CollapsiblePanel({
  panelType,
  title,
  icon,
  badge,
  headerActions,
  children,
}: CollapsiblePanelProps) {
  const { collapsedPanels, togglePanelCollapsed } = useUIStore();
  const isCollapsed = collapsedPanels[panelType];
  const [isHeaderHovered, setIsHeaderHovered] = useState(false);

  return (
    <div style={{
      height: '100%',
      display: 'flex',
      flexDirection: 'column',
      backgroundColor: 'var(--hc-bg-card)',
    }}>
      {/* Header */}
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          padding: '12px 16px',
          borderBottom: '1px solid var(--hc-border)',
          backgroundColor: isHeaderHovered ? 'var(--hc-bg-hover)' : 'var(--hc-bg-subtle)',
          cursor: 'pointer',
          userSelect: 'none',
          transition: 'background-color 0.15s ease',
        }}
        onClick={() => togglePanelCollapsed(panelType)}
        onMouseEnter={() => setIsHeaderHovered(true)}
        onMouseLeave={() => setIsHeaderHovered(false)}
      >
        <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
          {icon}
          <span style={{
            fontSize: '12px',
            fontWeight: 600,
            color: 'var(--hc-text)',
            textTransform: 'uppercase',
            letterSpacing: '0.05em',
          }}>
            {title}
          </span>
          {badge}
        </div>
        <div style={{ display: 'flex', alignItems: 'center', gap: '4px' }}>
          {headerActions}
          <button
            onClick={(e) => {
              e.stopPropagation();
              togglePanelCollapsed(panelType);
            }}
            style={{
              padding: '4px',
              borderRadius: '50%',
              color: 'var(--hc-text-subtle)',
              backgroundColor: 'transparent',
              border: 'none',
              cursor: 'pointer',
              transition: 'background-color 0.15s ease',
            }}
            title={isCollapsed ? 'Expand panel' : 'Collapse panel'}
          >
            {isCollapsed ? (
              <KeyboardArrowDownIcon aria-hidden="true" size={18} style={{ flexShrink: 0 }} />
            ) : (
              <KeyboardArrowUpIcon aria-hidden="true" size={18} style={{ flexShrink: 0 }} />
            )}
          </button>
        </div>
      </div>

      {/* Content (collapsible) */}
      {!isCollapsed && (
        <div style={{ flex: 1, overflowY: 'auto' }}>
          {children}
        </div>
      )}

      {/* Collapsed state message */}
      {isCollapsed && (
        <div style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          padding: '16px',
          fontSize: '12px',
          color: 'var(--hc-text-subtlest)',
        }}>
          Click header to expand
        </div>
      )}
    </div>
  );
}
