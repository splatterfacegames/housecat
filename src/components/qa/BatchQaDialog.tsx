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

import { useState, useEffect, useCallback, useMemo, useRef, type CSSProperties } from 'react';
import { Modal } from '../ui/Modal';
import { useProjectStore } from '../../stores/projectStore';
import { useEditorStore } from '../../stores/editorStore';
import { qaApi } from '../../lib/api';
import type { BatchQaResult, QaResult, QaIssue, QaSeverity } from '../../types';
import { ArrowDown as ArrowDownwardOutlinedIcon, ArrowUp as ArrowUpwardOutlinedIcon, CircleCheck as CheckCircleOutlineIcon, CircleAlert as ErrorOutlineIcon, ListFilter as FilterListOutlinedIcon, Info as InfoOutlinedIcon, RefreshCw as RefreshOutlinedIcon, TriangleAlert as WarningAmberOutlinedIcon } from 'lucide-react';

// MUI Icons

interface BatchQaDialogProps {
  isOpen: boolean;
  onClose: () => void;
}

type SortField = 'segment' | 'severity' | 'rule';
type SortDirection = 'asc' | 'desc';
type SeverityFilter = 'all' | QaSeverity;

interface FlattenedIssue {
  segmentId: string;
  projectId: string | null;
  fileId: string | null;
  segmentNumber: number | null;
  issue: QaIssue;
}

interface BatchQaRequestOwner {
  requestId: number;
  projectId: string;
  projectSessionToken: number;
  fileProjectId: string | null;
  fileId: string | null;
}

interface OwnedBatchQaResult {
  owner: BatchQaRequestOwner;
  result: BatchQaResult;
}

interface OwnedBatchQaError {
  owner: BatchQaRequestOwner;
  message: string;
}

const SEVERITY_ORDER: Record<QaSeverity, number> = {
  error: 0,
  warning: 1,
  note: 2,
};

function isBatchQaRequestOwnedByCurrentView(owner: BatchQaRequestOwner, activeRequestId: number): boolean {
  const project = useProjectStore.getState();

  return owner.requestId === activeRequestId &&
    project.currentProject?.id === owner.projectId &&
    project.getProjectSessionToken() === owner.projectSessionToken &&
    (project.currentFile?.project_id ?? null) === owner.fileProjectId &&
    (project.currentFile?.id ?? null) === owner.fileId;
}

function batchQaErrorMessage(error: unknown): string {
  const detail = error instanceof Error
    ? error.message.trim()
    : typeof error === 'string' ? error.trim() : '';
  return detail ? `Batch QA check failed: ${detail}` : 'Batch QA check failed. Please try again.';
}

// Styles
const containerStyle: CSSProperties = {
  display: 'flex',
  flexDirection: 'column',
  gap: '16px',
};

const headerRowStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  justifyContent: 'space-between',
};

const summaryStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '24px',
};

const summaryItemStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '8px',
};

const summaryCountStyle: CSSProperties = {
  fontWeight: 600,
};

const summaryLabelStyle: CSSProperties = {
  marginLeft: '4px',
  color: 'var(--hc-text-muted)',
  fontSize: '14px',
};

const controlsStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '12px',
};

const filterContainerStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '8px',
};

const selectStyle: CSSProperties = {
  padding: '6px 12px',
  fontSize: '14px',
  borderRadius: '8px',
  backgroundColor: 'var(--hc-bg-secondary)',
  border: '1px solid var(--hc-border)',
  color: 'var(--hc-text)',
  cursor: 'pointer',
  outline: 'none',
};

const refreshButtonStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '8px',
  padding: '6px 12px',
  fontSize: '14px',
  backgroundColor: 'var(--hc-bg-secondary)',
  border: '1px solid var(--hc-border)',
  borderRadius: '8px',
  color: 'var(--hc-text)',
  cursor: 'pointer',
  transition: 'background-color 0.15s',
};

const statsTextStyle: CSSProperties = {
  fontSize: '14px',
  color: 'var(--hc-text-muted)',
};

const statsCountStyle: CSSProperties = {
  fontWeight: 500,
  color: 'var(--hc-text)',
};

const loadingStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  justifyContent: 'center',
  height: '256px',
  color: 'var(--hc-text-muted)',
};

const spinnerStyle: CSSProperties = {
  animation: 'spin 1s linear infinite',
  marginRight: '12px',
};

const successContainerStyle: CSSProperties = {
  display: 'flex',
  flexDirection: 'column',
  alignItems: 'center',
  justifyContent: 'center',
  height: '256px',
  color: 'var(--hc-success)',
};

const successIconStyle: CSSProperties = {
  opacity: 0.4,
  marginBottom: '16px',
};

const emptyStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  justifyContent: 'center',
  height: '256px',
  color: 'var(--hc-text-muted)',
  fontSize: '18px',
};

const tableContainerStyle: CSSProperties = {
  border: '1px solid var(--hc-border)',
  borderRadius: '8px',
  overflow: 'hidden',
};

const tableHeaderStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  backgroundColor: 'var(--hc-bg-hover)',
  fontSize: '14px',
  fontWeight: 500,
  color: 'var(--hc-text-muted)',
  borderBottom: '1px solid var(--hc-border)',
};

const tableHeaderCellStyle: CSSProperties = {
  padding: '10px 12px',
  display: 'flex',
  alignItems: 'center',
  gap: '4px',
  background: 'none',
  border: 'none',
  color: 'inherit',
  cursor: 'pointer',
  transition: 'background-color 0.15s',
};

const tableBodyStyle: CSSProperties = {
  maxHeight: '320px',
  overflowY: 'auto',
};

const tableRowStyle: CSSProperties = {
  width: '100%',
  display: 'flex',
  alignItems: 'center',
  textAlign: 'left',
  background: 'none',
  border: 'none',
  borderBottom: '1px solid var(--hc-border)',
  cursor: 'pointer',
  transition: 'background-color 0.15s',
};

const tableCellStyle: CSSProperties = {
  padding: '12px',
};

const segmentCellStyle: CSSProperties = {
  ...tableCellStyle,
  width: '80px',
  fontSize: '14px',
  fontFamily: 'monospace',
  color: 'var(--hc-primary)',
};

const severityCellStyle: CSSProperties = {
  ...tableCellStyle,
  width: '96px',
};

const ruleCellStyle: CSSProperties = {
  ...tableCellStyle,
  width: '160px',
  fontSize: '12px',
  color: 'var(--hc-text-muted)',
  textTransform: 'uppercase',
  fontWeight: 500,
};

const messageCellStyle: CSSProperties = {
  ...tableCellStyle,
  flex: 1,
  fontSize: '14px',
  color: 'var(--hc-text)',
  overflow: 'hidden',
  textOverflow: 'ellipsis',
  whiteSpace: 'nowrap',
};

const suggestionBadgeStyle: CSSProperties = {
  marginLeft: '8px',
  fontSize: '12px',
  color: 'var(--hc-primary)',
  backgroundColor: 'var(--hc-primary-subtle)',
  padding: '2px 8px',
  borderRadius: '4px',
};

const footerStyle: CSSProperties = {
  fontSize: '14px',
  color: 'var(--hc-text-muted)',
  textAlign: 'center',
};

export function BatchQaDialog({ isOpen, onClose }: BatchQaDialogProps) {
  const { currentProject, currentFile, getProjectSessionToken } = useProjectStore();
  const { segments, selectSegmentById } = useEditorStore();
  const currentProjectId = currentProject?.id;
  const projectSessionToken = getProjectSessionToken();

  const [isLoading, setIsLoading] = useState(false);
  const [resultState, setResultState] = useState<OwnedBatchQaResult | null>(null);
  const [errorState, setErrorState] = useState<OwnedBatchQaError | null>(null);
  const [severityFilter, setSeverityFilter] = useState<SeverityFilter>('all');
  const [sortField, setSortField] = useState<SortField>('severity');
  const [sortDirection, setSortDirection] = useState<SortDirection>('asc');
  const requestRef = useRef(0);

  // A file/project switch changes the identity of every rendered issue. Clear
  // the old result synchronously so a same-id row cannot be relabelled before
  // the next request settles.
  useEffect(() => {
    requestRef.current += 1;
    setResultState(null);
    setErrorState(null);
    setIsLoading(false);
  }, [currentProjectId, currentFile?.project_id, currentFile?.id, projectSessionToken]);

  // Run batch QA check
  const runBatchQa = useCallback(async () => {
    const project = useProjectStore.getState();
    const activeProject = project.currentProject;
    const requestId = ++requestRef.current;

    setResultState(null);
    setErrorState(null);

    if (!activeProject) {
      setIsLoading(false);
      return;
    }

    const owner: BatchQaRequestOwner = {
      requestId,
      projectId: activeProject.id,
      projectSessionToken: project.getProjectSessionToken(),
      fileProjectId: project.currentFile?.project_id ?? null,
      fileId: project.currentFile?.id ?? null,
    };

    setIsLoading(true);
    try {
      const qaResult = await qaApi.runBatch(owner.projectId);
      if (isBatchQaRequestOwnedByCurrentView(owner, requestRef.current)) {
        setResultState({ owner, result: qaResult });
        setErrorState(null);
      }
    } catch (error) {
      console.error('Batch QA check failed:', error);
      if (isBatchQaRequestOwnedByCurrentView(owner, requestRef.current)) {
        setResultState(null);
        setErrorState({ owner, message: batchQaErrorMessage(error) });
      }
    } finally {
      if (isBatchQaRequestOwnedByCurrentView(owner, requestRef.current)) setIsLoading(false);
    }
  }, []);

  // Run QA check when dialog opens
  useEffect(() => {
    if (isOpen && currentProjectId) {
      runBatchQa();
    }
  }, [isOpen, currentProjectId, currentFile?.project_id, currentFile?.id, projectSessionToken, runBatchQa]);

  const activeResultState = resultState &&
    isBatchQaRequestOwnedByCurrentView(resultState.owner, requestRef.current)
    ? resultState
    : null;
  const result = activeResultState?.result ?? null;
  const currentError = errorState &&
    isBatchQaRequestOwnedByCurrentView(errorState.owner, requestRef.current)
    ? errorState.message
    : null;

  // Flatten issues for display
  const flattenedIssues = useMemo((): FlattenedIssue[] => {
    if (!result) return [];

    const issues: FlattenedIssue[] = [];

    result.results.forEach((qaResult: QaResult) => {
      if (!qaResult.issues || qaResult.issues.length === 0) return;

      // A batch can contain findings from files that are not loaded in the
      // editor. Metadata enriches navigation when its identity is provable,
      // but never decides whether a returned finding is displayed.
      const candidates = segments.filter(s =>
        s.id === qaResult.segment_id &&
        s.project_id === activeResultState?.owner.projectId
      );
      const segment = currentFile && currentFile.project_id === activeResultState?.owner.projectId
        ? candidates.find(candidate => candidate.file_id === currentFile.id)
        : candidates.length === 1 ? candidates[0] : undefined;

      qaResult.issues.forEach((issue: QaIssue) => {
        issues.push({
          segmentId: qaResult.segment_id,
          projectId: segment?.project_id ?? null,
          fileId: segment?.file_id ?? null,
          segmentNumber: segment ? segment.segment_number + 1 : null,
          issue,
        });
      });
    });

    return issues;
  }, [result, segments, currentFile, activeResultState?.owner.projectId]);

  const severityTotals = useMemo(() => {
    const totals = { error: 0, warning: 0, note: 0 };
    flattenedIssues.forEach(({ issue }) => {
      totals[issue.severity] += 1;
    });
    return totals;
  }, [flattenedIssues]);

  const segmentsWithIssues = result
    ? result.results.filter(qaResult => qaResult.issues.length > 0).length
    : 0;
  const hasFindings = result
    ? result.results.some(qaResult => qaResult.issues.length > 0)
    : false;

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
          comparison = (a.segmentNumber ?? Number.POSITIVE_INFINITY) -
            (b.segmentNumber ?? Number.POSITIVE_INFINITY);
          break;
        case 'severity':
          comparison = SEVERITY_ORDER[a.issue.severity] - SEVERITY_ORDER[b.issue.severity];
          break;
        case 'rule':
          comparison = a.issue.rule_name.localeCompare(b.issue.rule_name);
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
  const jumpToSegment = useCallback((issue: FlattenedIssue) => {
    if (!issue.projectId || !issue.fileId) return;

    const project = useProjectStore.getState();
    const editor = useEditorStore.getState();
    const isLoaded = editor.segments.some(segment =>
      segment.project_id === issue.projectId &&
      segment.file_id === issue.fileId &&
      segment.id === issue.segmentId
    );
    const ownsCurrentFile = !project.currentFile || (
      project.currentFile.project_id === issue.projectId &&
      project.currentFile.id === issue.fileId
    );
    if (project.currentProject?.id !== issue.projectId || !isLoaded || !ownsCurrentFile) return;

    void selectSegmentById(issue.segmentId, { projectId: issue.projectId, fileId: issue.fileId }).then(selected => {
      if (selected) onClose();
    });
  }, [selectSegmentById, onClose]);

  // Render severity icon
  const SeverityIcon = ({ severity }: { severity: QaSeverity }) => {
    switch (severity) {
      case 'error':
        return <ErrorOutlineIcon size={18} style={{ color: 'var(--hc-error)' }} />;
      case 'warning':
        return <WarningAmberOutlinedIcon size={18} style={{ color: '#d97706' }} />;
      default:
        return <InfoOutlinedIcon size={18} style={{ color: 'var(--hc-primary)' }} />;
    }
  };

  // Sort indicator
  const SortIndicator = ({ field }: { field: SortField }) => {
    if (sortField !== field) return null;
    return sortDirection === 'asc'
      ? <ArrowUpwardOutlinedIcon size={14} />
      : <ArrowDownwardOutlinedIcon size={14} />;
  };

  return (
    <Modal
      isOpen={isOpen}
      onClose={onClose}
      title="Check Issues"
      size="xl"
    >
      <div style={containerStyle}>
        {/* Summary Header */}
        <div style={headerRowStyle}>
          <div style={summaryStyle}>
            {result && (
              <>
                <div style={summaryItemStyle}>
                  <ErrorOutlineIcon size={20} style={{ color: 'var(--hc-error)' }} />
                  <span style={{ fontSize: '14px' }}>
                    <span style={{ ...summaryCountStyle, color: 'var(--hc-error)' }}>{severityTotals.error}</span>
                    <span style={summaryLabelStyle}>errors</span>
                  </span>
                </div>
                <div style={summaryItemStyle}>
                  <WarningAmberOutlinedIcon size={20} style={{ color: '#d97706' }} />
                  <span style={{ fontSize: '14px' }}>
                    <span style={{ ...summaryCountStyle, color: '#d97706' }}>{severityTotals.warning}</span>
                    <span style={summaryLabelStyle}>warnings</span>
                  </span>
                </div>
                <div style={summaryItemStyle}>
                  <InfoOutlinedIcon size={20} style={{ color: 'var(--hc-primary)' }} />
                  <span style={{ fontSize: '14px' }}>
                    <span style={{ ...summaryCountStyle, color: 'var(--hc-primary)' }}>{severityTotals.note}</span>
                    <span style={summaryLabelStyle}>notes</span>
                  </span>
                </div>
              </>
            )}
          </div>

          <div style={controlsStyle}>
            {/* Severity filter */}
            <div style={filterContainerStyle}>
              <FilterListOutlinedIcon size={18} style={{ color: 'var(--hc-text-muted)' }} />
              <select
                value={severityFilter}
                onChange={(e) => setSeverityFilter(e.target.value as SeverityFilter)}
                style={selectStyle}
              >
                <option value="all">All issues</option>
                <option value="error">Errors only</option>
                <option value="warning">Warnings only</option>
                <option value="note">Notes only</option>
              </select>
            </div>

            {/* Refresh button */}
            <button
              onClick={runBatchQa}
              disabled={isLoading}
              style={{ ...refreshButtonStyle, opacity: isLoading ? 0.5 : 1 }}
              onMouseEnter={(e) => {
                if (!isLoading) {
                  e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)';
                }
              }}
              onMouseLeave={(e) => {
                e.currentTarget.style.backgroundColor = 'var(--hc-bg-secondary)';
              }}
            >
              <RefreshOutlinedIcon
                size={18}
                style={isLoading ? spinnerStyle : {}}
              />
              Re-check
            </button>
          </div>
        </div>

        {/* Stats bar */}
        {result && (
          <div style={statsTextStyle}>
            Checked <span style={statsCountStyle}>{result.total_segments}</span> segments,
            <span style={statsCountStyle}> {segmentsWithIssues}</span> with issues
          </div>
        )}

        {/* Content */}
        {isLoading ? (
          <div style={loadingStyle}>
            <RefreshOutlinedIcon size={32} style={spinnerStyle} />
            <span style={{ fontSize: '18px' }}>Checking all segments...</span>
          </div>
        ) : currentError ? (
          <div role="alert" style={{ ...emptyStyle, flexDirection: 'column', gap: '12px', color: 'var(--hc-error)' }}>
            <ErrorOutlineIcon size={40} style={{ opacity: 0.7 }} />
            <span>{currentError}</span>
            <button onClick={runBatchQa} style={refreshButtonStyle}>
              <RefreshOutlinedIcon size={18} />
              Retry batch QA
            </button>
          </div>
        ) : result && !hasFindings ? (
          <div style={successContainerStyle}>
            <CheckCircleOutlineIcon size={64} style={successIconStyle} />
            <span style={{ fontSize: '20px', fontWeight: 500 }}>All checks passed!</span>
            <span style={{ fontSize: '14px', color: 'var(--hc-text-muted)', marginTop: '8px' }}>
              No issues found in {result.total_segments} segments
            </span>
          </div>
        ) : displayedIssues.length === 0 ? (
          <div style={emptyStyle}>
            <span>No issues match the current filter</span>
          </div>
        ) : (
          <>
            {/* Issues table */}
            <div style={tableContainerStyle}>
              {/* Table header */}
              <div style={tableHeaderStyle}>
                <button
                  onClick={() => handleSort('segment')}
                  style={{ ...tableHeaderCellStyle, width: '80px' }}
                  onMouseEnter={(e) => {
                    e.currentTarget.style.backgroundColor = 'var(--hc-bg-secondary)';
                  }}
                  onMouseLeave={(e) => {
                    e.currentTarget.style.backgroundColor = 'transparent';
                  }}
                >
                  Segment <SortIndicator field="segment" />
                </button>
                <button
                  onClick={() => handleSort('severity')}
                  style={{ ...tableHeaderCellStyle, width: '96px' }}
                  onMouseEnter={(e) => {
                    e.currentTarget.style.backgroundColor = 'var(--hc-bg-secondary)';
                  }}
                  onMouseLeave={(e) => {
                    e.currentTarget.style.backgroundColor = 'transparent';
                  }}
                >
                  Severity <SortIndicator field="severity" />
                </button>
                <button
                  onClick={() => handleSort('rule')}
                  style={{ ...tableHeaderCellStyle, width: '160px' }}
                  onMouseEnter={(e) => {
                    e.currentTarget.style.backgroundColor = 'var(--hc-bg-secondary)';
                  }}
                  onMouseLeave={(e) => {
                    e.currentTarget.style.backgroundColor = 'transparent';
                  }}
                >
                  Rule <SortIndicator field="rule" />
                </button>
                <div style={{ ...tableCellStyle, flex: 1 }}>Message</div>
              </div>

              {/* Table body */}
              <div style={tableBodyStyle}>
                {displayedIssues.map((item, index) => (
                  <button
                    key={`${item.segmentId}-${index}`}
                    onClick={() => jumpToSegment(item)}
                    disabled={!item.projectId || !item.fileId}
                    title={!item.projectId || !item.fileId ? 'Segment location is unavailable in the loaded file' : 'Jump to segment'}
                    style={{
                      ...tableRowStyle,
                      cursor: item.projectId && item.fileId ? 'pointer' : 'default',
                    }}
                    onMouseEnter={(e) => {
                      if (item.projectId && item.fileId) {
                        e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)';
                      }
                    }}
                    onMouseLeave={(e) => {
                      e.currentTarget.style.backgroundColor = 'transparent';
                    }}
                  >
                    <div style={segmentCellStyle}>
                      {item.segmentNumber === null ? 'Unavailable' : `#${item.segmentNumber}`}
                    </div>
                    <div style={severityCellStyle}>
                      <SeverityIcon severity={item.issue.severity} />
                    </div>
                    <div style={ruleCellStyle}>
                      {item.issue.rule_name}
                    </div>
                    <div style={messageCellStyle}>
                      {item.issue.message}
                      {item.issue.suggestion && (
                        <span style={suggestionBadgeStyle}>
                          Fix: {item.issue.suggestion}
                        </span>
                      )}
                    </div>
                  </button>
                ))}
              </div>
            </div>

            {/* Footer */}
            <div style={footerStyle}>
              Showing {displayedIssues.length} of {flattenedIssues.length} issues -
              Click an available row to jump to the segment
            </div>
          </>
        )}
      </div>
    </Modal>
  );
}

export default BatchQaDialog;
