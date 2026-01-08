/**
 * Collapsible Panel Wrapper
 * 
 * Wraps panel content with a header that can collapse/expand the content.
 */

import { ReactNode } from 'react';
import { useUIStore } from '../../stores/uiStore';
import KeyboardArrowDownIcon from '@mui/icons-material/KeyboardArrowDown';
import KeyboardArrowUpIcon from '@mui/icons-material/KeyboardArrowUp';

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

  return (
    <div className="h-full flex flex-col bg-surface dark:bg-surface-900">
      {/* Header */}
      <div 
        className="flex items-center justify-between px-4 py-3 border-b border-surface-400 dark:border-surface-600 bg-surface-100 dark:bg-surface-700 cursor-pointer select-none"
        onClick={() => togglePanelCollapsed(panelType)}
      >
        <div className="flex items-center gap-2">
          {icon}
          <span className="text-xs font-semibold text-surface-900 dark:text-surface-100 uppercase tracking-wide">
            {title}
          </span>
          {badge}
        </div>
        <div className="flex items-center gap-1">
          {headerActions}
          <button
            onClick={(e) => {
              e.stopPropagation();
              togglePanelCollapsed(panelType);
            }}
            className="p-1 rounded-full text-surface-600 dark:text-surface-400 hover:bg-surface-200 dark:hover:bg-surface-600 transition-colors"
            title={isCollapsed ? 'Expand panel' : 'Collapse panel'}
          >
            {isCollapsed ? (
              <KeyboardArrowDownIcon sx={{ fontSize: 18 }} />
            ) : (
              <KeyboardArrowUpIcon sx={{ fontSize: 18 }} />
            )}
          </button>
        </div>
      </div>

      {/* Content (collapsible) */}
      {!isCollapsed && (
        <div className="flex-1 overflow-y-auto">
          {children}
        </div>
      )}
      
      {/* Collapsed state message */}
      {isCollapsed && (
        <div className="flex items-center justify-center py-4 text-xs text-surface-500 dark:text-surface-600">
          Click header to expand
        </div>
      )}
    </div>
  );
}
