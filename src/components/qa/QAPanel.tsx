/**
 * QA Panel Component
 * 
 * Material Design 3 styled Quality Assurance checks.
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
      <div className="h-full flex items-center justify-center text-[#79747E] text-sm bg-[#FFFBFE]">
        No segment selected
      </div>
    );
  }

  return (
    <div className="h-full flex flex-col bg-[#FFFBFE]">
      {/* Header */}
      <div className="flex items-center justify-between px-4 py-3 border-b border-[#CAC4D0] bg-[#F7F2FA]">
        <span className="text-xs font-semibold text-[#1D1B20] uppercase tracking-wide">
          QA Check
        </span>
        <button 
          onClick={runQaCheck} 
          disabled={isLoading}
          className="text-[#49454F] hover:text-[#6750A4] disabled:opacity-50 p-1.5 rounded-full hover:bg-[#E8DEF8] transition-colors"
          title="Re-run QA"
        >
          <RefreshOutlinedIcon sx={{ fontSize: 20 }} className={isLoading ? 'animate-spin' : ''} />
        </button>
      </div>

      {/* Content */}
      <div className="flex-1 overflow-y-auto p-3">
        {isLoading ? (
          <div className="flex items-center justify-center h-32 text-[#79747E] text-sm">
            Checking...
          </div>
        ) : qaResult?.passed ? (
          <div className="flex flex-col items-center justify-center h-48 text-[#1E6F1E]">
            <CheckCircleOutlineIcon sx={{ fontSize: 48, opacity: 0.4 }} className="mb-3" />
            <span className="text-sm font-medium">All checks passed</span>
          </div>
        ) : qaResult?.issues && qaResult.issues.length > 0 ? (
          <div className="space-y-3">
            <div className="px-1 py-1 text-xs text-[#79747E]">
              {qaResult.issues.length} issue{qaResult.issues.length > 1 ? 's' : ''} found
            </div>
            {qaResult.issues.map((issue, index) => (
              <IssueItem key={index} issue={issue} />
            ))}
          </div>
        ) : (
          <div className="flex items-center justify-center h-32 text-[#79747E] text-sm">
            No QA data available
          </div>
        )}
      </div>
    </div>
  );
}

function IssueItem({ issue }: { issue: QaIssue }) {
  const getIcon = () => {
    switch (issue.severity) {
      case 'error': return <ErrorOutlineIcon sx={{ fontSize: 20 }} className="text-[#B3261E]" />;
      case 'warning': return <WarningAmberOutlinedIcon sx={{ fontSize: 20 }} className="text-[#7D5700]" />;
      default: return <InfoOutlinedIcon sx={{ fontSize: 20 }} className="text-[#6750A4]" />;
    }
  };

  const getBorderColor = () => {
    switch (issue.severity) {
      case 'error': return 'border-l-[#B3261E]';
      case 'warning': return 'border-l-[#7D5700]';
      default: return 'border-l-[#6750A4]';
    }
  };

  const getBgColor = () => {
    switch (issue.severity) {
      case 'error': return 'bg-[#FEF7F7]';
      case 'warning': return 'bg-[#FEF9F0]';
      default: return 'bg-[#F9F7FE]';
    }
  };

  return (
    <div className={`p-4 rounded-2xl border border-[#CAC4D0] border-l-4 ${getBorderColor()} ${getBgColor()}`}>
      <div className="flex items-start gap-3">
        <div className="mt-0.5 shrink-0">{getIcon()}</div>
        <div className="flex-1 min-w-0">
          <div className="text-sm text-[#1D1B20] leading-tight font-medium">
            {issue.message}
          </div>
          <div className="text-[10px] text-[#79747E] mt-2 uppercase font-semibold tracking-wide">
            {issue.rule_type.replace(/_/g, ' ')}
          </div>
          {issue.suggestion && (
            <div className="text-xs text-[#6750A4] mt-2.5 bg-[#E8DEF8] p-2.5 rounded-xl inline-block">
              <span className="opacity-70 font-medium">Suggestion: </span>
              <span className="font-mono">{issue.suggestion}</span>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
