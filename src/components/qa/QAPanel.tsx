/**
 * QA Panel Component
 * 
 * Google Blue styled Quality Assurance checks.
 * Supports both light and dark modes.
 */

import { useState, useEffect } from 'react';
import { useEditorStore } from '../../stores/editorStore';
import { qaApi } from '../../lib/api';
import type { QaResult, QaIssue } from '../../types';

// MUI Icons
import ErrorOutlineIcon from '@mui/icons-material/ErrorOutline';
import WarningAmberOutlinedIcon from '@mui/icons-material/WarningAmberOutlined';
import InfoOutlinedIcon from '@mui/icons-material/InfoOutlined';
import CheckCircleOutlineIcon from '@mui/icons-material/CheckCircleOutline';
import RefreshOutlinedIcon from '@mui/icons-material/RefreshOutlined';

export function QAPanel() {
  const { currentSegment } = useEditorStore();
  const [qaResult, setQaResult] = useState<QaResult | null>(null);
  const [isLoading, setIsLoading] = useState(false);

  useEffect(() => {
    if (currentSegment) {
      runQaCheck();
    } else {
      setQaResult(null);
    }
  }, [currentSegment?.id, currentSegment?.target]);

  const runQaCheck = async () => {
    if (!currentSegment) return;
    
    setIsLoading(true);
    try {
      const result = await qaApi.runCheck(currentSegment.id);
      setQaResult(result);
    } catch (error) {
      console.error('QA check failed:', error);
    } finally {
      setIsLoading(false);
    }
  };

  if (!currentSegment) {
    return (
      <div className="h-full flex items-center justify-center text-surface-700 dark:text-surface-500 text-sm bg-surface dark:bg-surface-900">
        No segment selected
      </div>
    );
  }

  return (
    <div className="h-full flex flex-col bg-surface dark:bg-surface-900">
      {/* Header */}
      <div className="flex items-center justify-between px-4 py-3 border-b border-surface-400 dark:border-surface-600 bg-surface-100 dark:bg-surface-700">
        <div className="flex items-center gap-3">
          <span className="text-xs font-semibold text-surface-900 dark:text-surface-100 uppercase tracking-wide">
            QA Check
          </span>
          {qaResult && !qaResult.passed && qaResult.issues && (
            <SeveritySummary issues={qaResult.issues} />
          )}
        </div>
        <button 
          onClick={runQaCheck} 
          disabled={isLoading}
          className="text-surface-800 dark:text-surface-400 hover:text-primary dark:hover:text-primary-300 disabled:opacity-50 p-1.5 rounded-full hover:bg-primary-100 dark:hover:bg-primary-800 transition-colors"
          title="Re-run QA"
        >
          <RefreshOutlinedIcon sx={{ fontSize: 20 }} className={isLoading ? 'animate-spin' : ''} />
        </button>
      </div>

      {/* Content */}
      <div className="flex-1 overflow-y-auto p-3">
        {isLoading ? (
          <div className="flex items-center justify-center h-32 text-surface-700 dark:text-surface-500 text-sm">
            Checking...
          </div>
        ) : qaResult?.passed ? (
          <div className="flex flex-col items-center justify-center h-48 text-success dark:text-success-light">
            <CheckCircleOutlineIcon sx={{ fontSize: 48, opacity: 0.4 }} className="mb-3" />
            <span className="text-sm font-medium">All checks passed</span>
          </div>
        ) : qaResult?.issues && qaResult.issues.length > 0 ? (
          <div className="space-y-3">
            <div className="px-1 py-1 text-xs text-surface-700 dark:text-surface-500">
              {qaResult.issues.length} issue{qaResult.issues.length > 1 ? 's' : ''} found
            </div>
            {qaResult.issues.map((issue, index) => (
              <IssueItem key={index} issue={issue} />
            ))}
          </div>
        ) : (
          <div className="flex items-center justify-center h-32 text-surface-700 dark:text-surface-500 text-sm">
            No QA data available
          </div>
        )}
      </div>
    </div>
  );
}

/** Compact severity summary badges */
function SeveritySummary({ issues }: { issues: QaIssue[] }) {
  const errors = issues.filter(i => i.severity === 'error').length;
  const warnings = issues.filter(i => i.severity === 'warning').length;
  const info = issues.filter(i => i.severity === 'info').length;

  return (
    <div className="flex items-center gap-1.5">
      {errors > 0 && (
        <span className="flex items-center gap-1 px-2 py-0.5 text-[10px] font-bold rounded-full bg-error-container dark:bg-error-dark/30 text-error dark:text-error-light">
          <ErrorOutlineIcon sx={{ fontSize: 12 }} />
          {errors}
        </span>
      )}
      {warnings > 0 && (
        <span className="flex items-center gap-1 px-2 py-0.5 text-[10px] font-bold rounded-full bg-warning-container dark:bg-warning-dark/30 text-warning-dark dark:text-warning-light">
          <WarningAmberOutlinedIcon sx={{ fontSize: 12 }} />
          {warnings}
        </span>
      )}
      {info > 0 && (
        <span className="flex items-center gap-1 px-2 py-0.5 text-[10px] font-bold rounded-full bg-info-container dark:bg-info-dark/30 text-primary dark:text-primary-300">
          <InfoOutlinedIcon sx={{ fontSize: 12 }} />
          {info}
        </span>
      )}
    </div>
  );
}

function IssueItem({ issue }: { issue: QaIssue }) {
  const getIcon = () => {
    switch (issue.severity) {
      case 'error': return <ErrorOutlineIcon sx={{ fontSize: 20 }} className="text-error dark:text-error-light" />;
      case 'warning': return <WarningAmberOutlinedIcon sx={{ fontSize: 20 }} className="text-warning-dark dark:text-warning-light" />;
      default: return <InfoOutlinedIcon sx={{ fontSize: 20 }} className="text-primary dark:text-primary-300" />;
    }
  };

  const getBorderColor = () => {
    switch (issue.severity) {
      case 'error': return 'border-l-error dark:border-l-error-light';
      case 'warning': return 'border-l-warning-dark dark:border-l-warning-light';
      default: return 'border-l-primary dark:border-l-primary-300';
    }
  };

  const getBgColor = () => {
    switch (issue.severity) {
      case 'error': return 'bg-error-container dark:bg-error-dark/20';
      case 'warning': return 'bg-warning-container dark:bg-warning-dark/20';
      default: return 'bg-info-container dark:bg-info-dark/20';
    }
  };

  return (
    <div className={`p-4 rounded-2xl border border-surface-400 dark:border-surface-600 border-l-4 ${getBorderColor()} ${getBgColor()}`}>
      <div className="flex items-start gap-3">
        <div className="mt-0.5 shrink-0">{getIcon()}</div>
        <div className="flex-1 min-w-0">
          <div className="text-sm text-surface-900 dark:text-surface-100 leading-tight font-medium">
            {issue.message}
          </div>
          <div className="text-[10px] text-surface-700 dark:text-surface-500 mt-2 uppercase font-semibold tracking-wide">
            {issue.rule_type.replace(/_/g, ' ')}
          </div>
          {issue.suggestion && (
            <div className="text-xs text-primary dark:text-primary-300 mt-2.5 bg-primary-100 dark:bg-primary-800 p-2.5 rounded-xl inline-block">
              <span className="opacity-70 font-medium">Suggestion: </span>
              <span className="font-mono">{issue.suggestion}</span>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
