/**
 * QA Panel Component
 * 
 * Displays QA issues for the current segment.
 */

import { useState, useEffect } from 'react';
import { useEditorStore } from '../../stores/editorStore';
import { qaApi } from '../../lib/api';
import type { QaResult, QaIssue } from '../../types';
import {
  ExclamationCircleIcon,
  ExclamationTriangleIcon,
  InformationCircleIcon,
  CheckCircleIcon,
} from '@heroicons/react/24/outline';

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
      <div className="h-full flex items-center justify-center text-[var(--text-muted)] text-sm">
        No segment selected
      </div>
    );
  }

  return (
    <div className="h-full flex flex-col">
      {/* Header */}
      <div className="p-3 border-b border-[var(--border-color)] flex items-center justify-between">
        <span className="text-sm font-medium text-[var(--text-primary)]">
          QA Check
        </span>
        {qaResult && (
          <StatusBadge passed={qaResult.passed} issues={qaResult.issues} />
        )}
      </div>

      {/* Content */}
      <div className="flex-1 overflow-y-auto">
        {isLoading ? (
          <div className="flex items-center justify-center h-32 text-[var(--text-muted)] text-sm">
            Checking...
          </div>
        ) : qaResult?.passed ? (
          <div className="flex flex-col items-center justify-center h-32 text-[var(--accent-success)]">
            <CheckCircleIcon className="w-8 h-8 mb-2" />
            <span className="text-sm">All checks passed</span>
          </div>
        ) : qaResult?.issues && qaResult.issues.length > 0 ? (
          <div className="divide-y divide-[var(--border-color)]">
            {qaResult.issues.map((issue, index) => (
              <IssueItem key={index} issue={issue} />
            ))}
          </div>
        ) : (
          <div className="flex items-center justify-center h-32 text-[var(--text-muted)] text-sm">
            No QA data available
          </div>
        )}
      </div>
    </div>
  );
}

function StatusBadge({ passed, issues }: { passed: boolean; issues: QaIssue[] }) {
  if (passed) {
    return (
      <span className="px-2 py-0.5 text-xs bg-[var(--accent-success)] bg-opacity-20 text-[var(--accent-success)] rounded">
        Passed
      </span>
    );
  }

  const errors = issues.filter((i) => i.severity === 'error').length;
  const warnings = issues.filter((i) => i.severity === 'warning').length;

  return (
    <div className="flex items-center gap-2">
      {errors > 0 && (
        <span className="px-2 py-0.5 text-xs bg-[var(--accent-error)] bg-opacity-20 text-[var(--accent-error)] rounded">
          {errors} error{errors !== 1 ? 's' : ''}
        </span>
      )}
      {warnings > 0 && (
        <span className="px-2 py-0.5 text-xs bg-[var(--accent-warning)] bg-opacity-20 text-[var(--accent-warning)] rounded">
          {warnings} warning{warnings !== 1 ? 's' : ''}
        </span>
      )}
    </div>
  );
}

function IssueItem({ issue }: { issue: QaIssue }) {
  const getIcon = () => {
    switch (issue.severity) {
      case 'error':
        return <ExclamationCircleIcon className="w-5 h-5 text-[var(--accent-error)]" />;
      case 'warning':
        return <ExclamationTriangleIcon className="w-5 h-5 text-[var(--accent-warning)]" />;
      default:
        return <InformationCircleIcon className="w-5 h-5 text-[var(--accent-primary)]" />;
    }
  };

  const getBgColor = () => {
    switch (issue.severity) {
      case 'error':
        return 'qa-error';
      case 'warning':
        return 'qa-warning';
      default:
        return 'qa-info';
    }
  };

  return (
    <div className={`p-3 ${getBgColor()}`}>
      <div className="flex items-start gap-2">
        {getIcon()}
        <div className="flex-1">
          <div className="text-sm text-[var(--text-primary)]">
            {issue.message}
          </div>
          <div className="text-xs text-[var(--text-muted)] mt-1 capitalize">
            {issue.rule_type.replace(/_/g, ' ')}
          </div>
          {issue.suggestion && (
            <div className="text-xs text-[var(--accent-primary)] mt-2">
              Suggestion: {issue.suggestion}
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
