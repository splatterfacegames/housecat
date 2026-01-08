/**
 * Batch QA Dialog
 * 
 * Check Issues dialog that runs QA checks on all segments in the project.
 * Features:
 * - Summary of errors, warnings, and info issues
 * - Sortable results table
 * - Click to navigate to segment
 * - Filter by issue severity
 * 
 * Google Blue styled with dark mode support.
 * Triggered by Ctrl+Shift+V keyboard shortcut.
 */

import { useState, useEffect, useCallback, useMemo } from 'react';
import { Modal } from '../ui/Modal';
import { useProjectStore } from '../../stores/projectStore';
import { useEditorStore } from '../../stores/editorStore';
import { qaApi } from '../../lib/api';
import type { BatchQaResult, QaResult, QaIssue, QaSeverity } from '../../types';

// MUI Icons
import ErrorOutlineIcon from '@mui/icons-material/ErrorOutline';
import WarningAmberOutlinedIcon from '@mui/icons-material/WarningAmberOutlined';
import InfoOutlinedIcon from '@mui/icons-material/InfoOutlined';
import CheckCircleOutlineIcon from '@mui/icons-material/CheckCircleOutline';
import RefreshOutlinedIcon from '@mui/icons-material/RefreshOutlined';
import FilterListOutlinedIcon from '@mui/icons-material/FilterListOutlined';
import ArrowUpwardOutlinedIcon from '@mui/icons-material/ArrowUpwardOutlined';
import ArrowDownwardOutlinedIcon from '@mui/icons-material/ArrowDownwardOutlined';

interface BatchQaDialogProps {
  isOpen: boolean;
  onClose: () => void;
}

type SortField = 'segment' | 'severity' | 'rule';
type SortDirection = 'asc' | 'desc';
type SeverityFilter = 'all' | QaSeverity;

interface FlattenedIssue {
  segmentId: string;
  segmentNumber: number;
  issue: QaIssue;
}

const SEVERITY_ORDER: Record<QaSeverity, number> = {
  error: 0,
  warning: 1,
  info: 2,
};

export function BatchQaDialog({ isOpen, onClose }: BatchQaDialogProps) {
  const { currentProject } = useProjectStore();
  const { segments, filteredSegments, selectSegment } = useEditorStore();
  
  const [isLoading, setIsLoading] = useState(false);
  const [result, setResult] = useState<BatchQaResult | null>(null);
  const [severityFilter, setSeverityFilter] = useState<SeverityFilter>('all');
  const [sortField, setSortField] = useState<SortField>('severity');
  const [sortDirection, setSortDirection] = useState<SortDirection>('asc');

  // Run batch QA check
  const runBatchQa = useCallback(async () => {
    if (!currentProject) return;
    
    setIsLoading(true);
    try {
      const qaResult = await qaApi.runBatch(currentProject.id);
      setResult(qaResult);
    } catch (error) {
      console.error('Batch QA check failed:', error);
    } finally {
      setIsLoading(false);
    }
  }, [currentProject]);

  // Run QA check when dialog opens
  useEffect(() => {
    if (isOpen && currentProject) {
      runBatchQa();
    }
  }, [isOpen, currentProject, runBatchQa]);

  // Flatten issues for display
  const flattenedIssues = useMemo((): FlattenedIssue[] => {
    if (!result) return [];
    
    const issues: FlattenedIssue[] = [];
    
    result.results.forEach((qaResult: QaResult) => {
      if (!qaResult.issues || qaResult.issues.length === 0) return;
      
      // Find segment number from segments list
      const segment = segments.find(s => s.id === qaResult.segment_id);
      const segmentNumber = segment?.segment_number ?? 0;
      
      qaResult.issues.forEach((issue: QaIssue) => {
        issues.push({
          segmentId: qaResult.segment_id,
          segmentNumber: segmentNumber + 1,
          issue,
        });
      });
    });
    
    return issues;
  }, [result, segments]);

  // Filter and sort issues
  const displayedIssues = useMemo(() => {
    let filtered = flattenedIssues;
    
    // Apply severity filter
    if (severityFilter !== 'all') {
      filtered = filtered.filter(i => i.issue.severity === severityFilter);
    }
    
    // Apply sorting
    return [...filtered].sort((a, b) => {
      let comparison = 0;
      
      switch (sortField) {
        case 'segment':
          comparison = a.segmentNumber - b.segmentNumber;
          break;
        case 'severity':
          comparison = SEVERITY_ORDER[a.issue.severity] - SEVERITY_ORDER[b.issue.severity];
          break;
        case 'rule':
          comparison = a.issue.rule_type.localeCompare(b.issue.rule_type);
          break;
      }
      
      return sortDirection === 'asc' ? comparison : -comparison;
    });
  }, [flattenedIssues, severityFilter, sortField, sortDirection]);

  // Handle sort toggle
  const handleSort = (field: SortField) => {
    if (sortField === field) {
      setSortDirection(d => d === 'asc' ? 'desc' : 'asc');
    } else {
      setSortField(field);
      setSortDirection('asc');
    }
  };

  // Jump to segment
  const jumpToSegment = useCallback((segmentId: string) => {
    const filteredIndex = filteredSegments.findIndex(s => s.id === segmentId);
    if (filteredIndex !== -1) {
      selectSegment(filteredIndex);
      onClose();
    }
  }, [filteredSegments, selectSegment, onClose]);

  // Render severity icon
  const SeverityIcon = ({ severity }: { severity: QaSeverity }) => {
    switch (severity) {
      case 'error':
        return <ErrorOutlineIcon sx={{ fontSize: 18 }} className="text-error dark:text-error-light" />;
      case 'warning':
        return <WarningAmberOutlinedIcon sx={{ fontSize: 18 }} className="text-warning-dark dark:text-warning-light" />;
      default:
        return <InfoOutlinedIcon sx={{ fontSize: 18 }} className="text-primary dark:text-primary-300" />;
    }
  };

  // Sort indicator
  const SortIndicator = ({ field }: { field: SortField }) => {
    if (sortField !== field) return null;
    return sortDirection === 'asc' 
      ? <ArrowUpwardOutlinedIcon sx={{ fontSize: 14 }} />
      : <ArrowDownwardOutlinedIcon sx={{ fontSize: 14 }} />;
  };

  return (
    <Modal
      isOpen={isOpen}
      onClose={onClose}
      title="Check Issues"
      size="xl"
    >
      <div className="space-y-4">
        {/* Summary Header */}
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-6">
            {result && (
              <>
                <div className="flex items-center gap-2">
                  <ErrorOutlineIcon sx={{ fontSize: 20 }} className="text-error dark:text-error-light" />
                  <span className="text-sm">
                    <span className="font-semibold text-error dark:text-error-light">{result.total_errors}</span>
                    <span className="text-surface-onSurfaceVariant ml-1">errors</span>
                  </span>
                </div>
                <div className="flex items-center gap-2">
                  <WarningAmberOutlinedIcon sx={{ fontSize: 20 }} className="text-warning-dark dark:text-warning-light" />
                  <span className="text-sm">
                    <span className="font-semibold text-warning-dark dark:text-warning-light">{result.total_warnings}</span>
                    <span className="text-surface-onSurfaceVariant ml-1">warnings</span>
                  </span>
                </div>
                <div className="flex items-center gap-2">
                  <InfoOutlinedIcon sx={{ fontSize: 20 }} className="text-primary dark:text-primary-300" />
                  <span className="text-sm">
                    <span className="font-semibold text-primary dark:text-primary-300">{result.total_info}</span>
                    <span className="text-surface-onSurfaceVariant ml-1">info</span>
                  </span>
                </div>
              </>
            )}
          </div>
          
          <div className="flex items-center gap-3">
            {/* Severity filter */}
            <div className="flex items-center gap-2">
              <FilterListOutlinedIcon sx={{ fontSize: 18 }} className="text-surface-onSurfaceVariant" />
              <select
                value={severityFilter}
                onChange={(e) => setSeverityFilter(e.target.value as SeverityFilter)}
                className="
                  px-3 py-1.5 text-sm rounded-lg
                  bg-surface-container border border-outline-variant
                  text-surface-onSurface
                  focus:outline-none focus:border-primary
                  cursor-pointer
                "
              >
                <option value="all">All issues</option>
                <option value="error">Errors only</option>
                <option value="warning">Warnings only</option>
                <option value="info">Info only</option>
              </select>
            </div>
            
            {/* Refresh button */}
            <button
              onClick={runBatchQa}
              disabled={isLoading}
              className="
                flex items-center gap-2 px-3 py-1.5 text-sm
                bg-surface-container hover:bg-surface-containerHigh
                border border-outline-variant rounded-lg
                text-surface-onSurface
                transition-colors disabled:opacity-50
              "
            >
              <RefreshOutlinedIcon 
                sx={{ fontSize: 18 }} 
                className={isLoading ? 'animate-spin' : ''} 
              />
              Re-check
            </button>
          </div>
        </div>

        {/* Stats bar */}
        {result && (
          <div className="text-sm text-surface-onSurfaceVariant">
            Checked <span className="font-medium text-surface-onSurface">{result.total_segments}</span> segments, 
            <span className="font-medium text-surface-onSurface"> {result.segments_with_issues}</span> with issues
          </div>
        )}

        {/* Content */}
        {isLoading ? (
          <div className="flex items-center justify-center h-64 text-surface-onSurfaceVariant">
            <RefreshOutlinedIcon sx={{ fontSize: 32 }} className="animate-spin mr-3" />
            <span className="text-lg">Checking all segments...</span>
          </div>
        ) : result && result.segments_with_issues === 0 ? (
          <div className="flex flex-col items-center justify-center h-64 text-success dark:text-success-light">
            <CheckCircleOutlineIcon sx={{ fontSize: 64, opacity: 0.4 }} className="mb-4" />
            <span className="text-xl font-medium">All checks passed!</span>
            <span className="text-sm text-surface-onSurfaceVariant mt-2">
              No issues found in {result.total_segments} segments
            </span>
          </div>
        ) : displayedIssues.length === 0 ? (
          <div className="flex items-center justify-center h-64 text-surface-onSurfaceVariant">
            <span className="text-lg">No issues match the current filter</span>
          </div>
        ) : (
          <>
            {/* Issues table */}
            <div className="border border-outline-variant rounded-lg overflow-hidden">
              {/* Table header */}
              <div className="flex items-center bg-surface-containerHigh text-sm font-medium text-surface-onSurfaceVariant border-b border-outline-variant">
                <button
                  onClick={() => handleSort('segment')}
                  className="w-20 px-3 py-2.5 flex items-center gap-1 hover:bg-surface-containerHighest transition-colors"
                >
                  Segment <SortIndicator field="segment" />
                </button>
                <button
                  onClick={() => handleSort('severity')}
                  className="w-24 px-3 py-2.5 flex items-center gap-1 hover:bg-surface-containerHighest transition-colors"
                >
                  Severity <SortIndicator field="severity" />
                </button>
                <button
                  onClick={() => handleSort('rule')}
                  className="w-40 px-3 py-2.5 flex items-center gap-1 hover:bg-surface-containerHighest transition-colors"
                >
                  Rule <SortIndicator field="rule" />
                </button>
                <div className="flex-1 px-3 py-2.5">Message</div>
              </div>
              
              {/* Table body */}
              <div className="max-h-80 overflow-y-auto divide-y divide-outline-variant">
                {displayedIssues.map((item, index) => (
                  <button
                    key={`${item.segmentId}-${index}`}
                    onClick={() => jumpToSegment(item.segmentId)}
                    className="w-full flex items-center text-left hover:bg-surface-containerHigh transition-colors group"
                  >
                    <div className="w-20 px-3 py-3 text-sm font-mono text-primary dark:text-primary-300 group-hover:underline">
                      #{item.segmentNumber}
                    </div>
                    <div className="w-24 px-3 py-3">
                      <SeverityIcon severity={item.issue.severity} />
                    </div>
                    <div className="w-40 px-3 py-3 text-xs text-surface-onSurfaceVariant uppercase font-medium">
                      {item.issue.rule_type.replace(/_/g, ' ')}
                    </div>
                    <div className="flex-1 px-3 py-3 text-sm text-surface-onSurface truncate">
                      {item.issue.message}
                      {item.issue.suggestion && (
                        <span className="ml-2 text-xs text-primary dark:text-primary-300 bg-primary-100 dark:bg-primary-800 px-2 py-0.5 rounded">
                          Fix: {item.issue.suggestion}
                        </span>
                      )}
                    </div>
                  </button>
                ))}
              </div>
            </div>
            
            {/* Footer */}
            <div className="text-sm text-surface-onSurfaceVariant text-center">
              Showing {displayedIssues.length} of {flattenedIssues.length} issues • 
              Click a row to jump to the segment
            </div>
          </>
        )}
      </div>
    </Modal>
  );
}

export default BatchQaDialog;
