/**
 * QA Panel Component
 *
 * Google Blue styled Quality Assurance checks.
 * Supports both light and dark modes.
 */

import { useState, useEffect, useRef } from 'react';
import { useEditorStore } from '../../stores/editorStore';
import { useProjectStore } from '../../stores/projectStore';
import { qaApi } from '../../lib/api';
import type { ApiInvokeOptions } from '../../lib/api';
import type { QaResult, QaIssue } from '../../types';
import { CollapsiblePanel } from '../common/CollapsiblePanel';
import { CircleCheck as CheckCircleOutlineIcon, CircleAlert as ErrorOutlineIcon, ClipboardCheck as FactCheckOutlinedIcon, Info as InfoOutlinedIcon, RefreshCw as RefreshOutlinedIcon, EyeOff as VisibilityOffOutlinedIcon, Eye as VisibilityOutlinedIcon, TriangleAlert as WarningAmberOutlinedIcon } from 'lucide-react';

// MUI Icons

// Global store for ignored QA issues (keyed by segment ID + rule type + message hash)
const ignoredIssuesStore = new Map<string, Set<string>>();

interface QaRequestOwner {
  requestId: number;
  projectId: string;
  projectSessionToken: number;
  fileId: string;
  segmentId: string;
  selectionGeneration: number;
  selectionToken: string;
  target: string;
}

interface OwnedQaResult {
  owner: QaRequestOwner;
  result: QaResult;
}

interface OwnedQaError {
  owner: QaRequestOwner;
  message: string;
}

function getIssueKey(segmentId: string, issue: QaIssue): string {
  return `${segmentId}:${issue.rule_id}:${issue.message}`;
}

function getSegmentKey(segment: { project_id: string; file_id: string; id: string }): string {
  return `${segment.project_id}\u0000${segment.file_id}\u0000${segment.id}`;
}

function isQaRequestOwnedByCurrentView(owner: QaRequestOwner, activeRequestId: number): boolean {
  const editor = useEditorStore.getState();
  const project = useProjectStore.getState();
  const segment = editor.currentSegment;

  return owner.requestId === activeRequestId &&
    project.currentProject?.id === owner.projectId &&
    project.getProjectSessionToken() === owner.projectSessionToken &&
    (!project.currentFile || (
      project.currentFile.project_id === owner.projectId &&
      project.currentFile.id === owner.fileId
    )) &&
    editor.selectionGeneration === owner.selectionGeneration &&
    editor.selectionToken === owner.selectionToken &&
    segment?.project_id === owner.projectId &&
    segment.file_id === owner.fileId &&
    segment.id === owner.segmentId &&
    segment.target === owner.target;
}

function qaErrorMessage(error: unknown): string {
  const detail = error instanceof Error
    ? error.message.trim()
    : typeof error === 'string' ? error.trim() : '';
  return detail ? `QA check failed: ${detail}` : 'QA check failed. Please try again.';
}

export function QAPanel() {
  const { currentSegment, selectionGeneration, selectionToken } = useEditorStore();
  const { currentProject, currentFile, getProjectSessionToken } = useProjectStore();
  const qaRequestRef = useRef(0);
  const [qaResultState, setQaResultState] = useState<OwnedQaResult | null>(null);
  const [qaErrorState, setQaErrorState] = useState<OwnedQaError | null>(null);
  const [isLoading, setIsLoading] = useState(false);
  const [ignoredIssues, setIgnoredIssues] = useState<Set<string>>(new Set());
  const [showIgnored, setShowIgnored] = useState(false);
  const currentSegmentId = currentSegment?.id;
  const currentSegmentProjectId = currentSegment?.project_id;
  const currentSegmentFileId = currentSegment?.file_id;
  const currentSegmentTarget = currentSegment?.target;
  const projectSessionToken = getProjectSessionToken();

  // Load ignored issues for current segment
  useEffect(() => {
    qaRequestRef.current += 1;
    setQaResultState(null);
    setQaErrorState(null);
    setIsLoading(false);
    if (currentSegmentId && currentSegmentProjectId && currentSegmentFileId) {
      const segmentIgnored = ignoredIssuesStore.get(getSegmentKey({
        id: currentSegmentId,
        project_id: currentSegmentProjectId,
        file_id: currentSegmentFileId,
      })) || new Set();
      setIgnoredIssues(segmentIgnored);
      void runQaCheck({
        notification: 'silent',
        operation: 'qa-auto-check',
        context: { segmentId: currentSegmentId },
      });
    } else {
      setIgnoredIssues(new Set());
    }
    return () => { qaRequestRef.current += 1; };
  }, [currentSegmentId, currentSegmentProjectId, currentSegmentFileId, currentSegmentTarget, currentProject?.id, currentFile?.id, projectSessionToken, selectionGeneration, selectionToken]);

  const toggleIgnoreIssue = (issue: QaIssue) => {
    if (!currentSegment) return;

    const segmentKey = getSegmentKey(currentSegment);
    const issueKey = getIssueKey(segmentKey, issue);
    const segmentIgnored = ignoredIssuesStore.get(segmentKey) || new Set();

    if (segmentIgnored.has(issueKey)) {
      segmentIgnored.delete(issueKey);
    } else {
      segmentIgnored.add(issueKey);
    }

    ignoredIssuesStore.set(segmentKey, segmentIgnored);
    setIgnoredIssues(new Set(segmentIgnored));
  };

  const isIssueIgnored = (issue: QaIssue): boolean => {
    if (!currentSegment) return false;
    const issueKey = getIssueKey(getSegmentKey(currentSegment), issue);
    return ignoredIssues.has(issueKey);
  };

  const runQaCheck = async (options: ApiInvokeOptions) => {
    const requestId = ++qaRequestRef.current;
    const editor = useEditorStore.getState();
    const project = useProjectStore.getState();
    const segment = editor.currentSegment;
    const activeProject = project.currentProject;

    setQaResultState(null);
    setQaErrorState(null);

    if (!segment || !activeProject || activeProject.id !== segment.project_id ||
      (project.currentFile && (
        project.currentFile.project_id !== segment.project_id ||
        project.currentFile.id !== segment.file_id
      ))) {
      setIsLoading(false);
      return;
    }

    const owner: QaRequestOwner = {
      requestId,
      projectId: segment.project_id,
      projectSessionToken: project.getProjectSessionToken(),
      fileId: segment.file_id,
      segmentId: segment.id,
      selectionGeneration: editor.selectionGeneration,
      selectionToken: editor.selectionToken,
      target: segment.target,
    };

    setIsLoading(true);
    try {
      const result = await qaApi.runCheck(owner.segmentId, undefined, options);
      if (isQaRequestOwnedByCurrentView(owner, qaRequestRef.current)) {
        setQaResultState({ owner, result });
        setQaErrorState(null);
      }
    } catch (error) {
      console.error('QA check failed:', error);
      if (isQaRequestOwnedByCurrentView(owner, qaRequestRef.current)) {
        setQaResultState(null);
        setQaErrorState({ owner, message: qaErrorMessage(error) });
      }
    } finally {
      if (isQaRequestOwnedByCurrentView(owner, qaRequestRef.current)) setIsLoading(false);
    }
  };

  if (!currentSegment) {
    return (
      <div style={{
        height: '100%',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        color: 'var(--hc-text-subtle)',
        fontSize: '14px',
        backgroundColor: 'var(--hc-bg-card)',
      }}>
        No segment selected
      </div>
    );
  }

  const currentQaResult = qaResultState &&
    isQaRequestOwnedByCurrentView(qaResultState.owner, qaRequestRef.current)
    ? qaResultState.result
    : null;
  const currentQaError = qaErrorState &&
    isQaRequestOwnedByCurrentView(qaErrorState.owner, qaRequestRef.current)
    ? qaErrorState.message
    : null;

  return (
    <CollapsiblePanel
      panelType="qa"
      title="QA Check"
      icon={<FactCheckOutlinedIcon size={18} style={{ color: 'var(--hc-primary)' }} />}
      badge={currentQaResult && currentQaResult.issues.length > 0 && (
        <SeveritySummary issues={currentQaResult.issues} />
      )}
      headerActions={
        <button
          onClick={(e) => {
            e.stopPropagation();
            runQaCheck({ notification: 'interactive' });
          }}
          disabled={isLoading}
          style={{
            color: 'var(--hc-text-subtle)',
            padding: '6px',
            borderRadius: '50%',
            backgroundColor: 'transparent',
            border: 'none',
            cursor: isLoading ? 'not-allowed' : 'pointer',
            opacity: isLoading ? 0.5 : 1,
            transition: 'all 0.15s ease',
          }}
          title="Re-run QA"
        >
          <RefreshOutlinedIcon
            size={18}
            style={{
              animation: isLoading ? 'spin 1s linear infinite' : 'none',
            }}
          />
        </button>
      }
    >
      {/* Content */}
      <div style={{ flex: 1, overflowY: 'auto', padding: '12px' }}>
        {isLoading ? (
          <div style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            height: '128px',
            color: 'var(--hc-text-subtle)',
            fontSize: '14px',
          }}>
            Checking...
          </div>
        ) : currentQaError ? (
          <div
            role="alert"
            style={{
              display: 'flex',
              flexDirection: 'column',
              alignItems: 'center',
              justifyContent: 'center',
              gap: '12px',
              minHeight: '128px',
              color: 'var(--hc-error)',
              textAlign: 'center',
              fontSize: '14px',
            }}
          >
            <ErrorOutlineIcon size={32} style={{ opacity: 0.7 }} />
            <span>{currentQaError}</span>
            <button
              onClick={() => runQaCheck({ notification: 'interactive' })}
              style={{
                padding: '6px 12px',
                borderRadius: '8px',
                border: '1px solid var(--hc-border)',
                backgroundColor: 'var(--hc-bg-subtle)',
                color: 'var(--hc-text)',
                cursor: 'pointer',
              }}
            >
              Retry QA check
            </button>
          </div>
        ) : currentQaResult && currentQaResult.issues.length > 0 ? (
          <div style={{ display: 'flex', flexDirection: 'column', gap: '12px' }}>
            {/* Filter bar */}
            <div style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              padding: '4px',
            }}>
              <div style={{ fontSize: '12px', color: 'var(--hc-text-subtle)' }}>
                {(() => {
                  const visibleIssues = currentQaResult.issues.filter(i => showIgnored || !isIssueIgnored(i));
                  const ignoredCount = currentQaResult.issues.filter(i => isIssueIgnored(i)).length;
                  return (
                    <>
                      {visibleIssues.length} issue{visibleIssues.length !== 1 ? 's' : ''}
                      {ignoredCount > 0 && !showIgnored && (
                        <span style={{ color: 'var(--hc-text-subtlest)' }}> ({ignoredCount} hidden)</span>
                      )}
                    </>
                  );
                })()}
              </div>
              {currentQaResult.issues.some(i => isIssueIgnored(i)) && (
                <button
                  onClick={() => setShowIgnored(!showIgnored)}
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    gap: '4px',
                    fontSize: '12px',
                    color: 'var(--hc-text-subtle)',
                    backgroundColor: 'transparent',
                    border: 'none',
                    cursor: 'pointer',
                    transition: 'color 0.15s ease',
                  }}
                  title={showIgnored ? 'Hide ignored issues' : 'Show ignored issues'}
                >
                  {showIgnored ? (
                    <VisibilityOutlinedIcon size={14} />
                  ) : (
                    <VisibilityOffOutlinedIcon size={14} />
                  )}
                  {showIgnored ? 'Hide ignored' : 'Show all'}
                </button>
              )}
            </div>
            {currentQaResult.issues
              .filter(issue => showIgnored || !isIssueIgnored(issue))
              .map((issue, index) => (
                <IssueItem
                  key={index}
                  issue={issue}
                  isIgnored={isIssueIgnored(issue)}
                  onToggleIgnore={() => toggleIgnoreIssue(issue)}
                />
              ))}
          </div>
        ) : currentQaResult?.passed ? (
          <div style={{
            display: 'flex',
            flexDirection: 'column',
            alignItems: 'center',
            justifyContent: 'center',
            height: '192px',
            color: 'var(--hc-success)',
          }}>
            <CheckCircleOutlineIcon size={48} style={{ opacity: 0.4, marginBottom: '12px' }} />
            <span style={{ fontSize: '14px', fontWeight: 500 }}>All checks passed</span>
          </div>
        ) : (
          <div style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            height: '128px',
            color: 'var(--hc-text-subtle)',
            fontSize: '14px',
          }}>
            No QA data available
          </div>
        )}
      </div>
    </CollapsiblePanel>
  );
}

/** Compact severity summary badges */
function SeveritySummary({ issues }: { issues: QaIssue[] }) {
  const errors = issues.filter(i => i.severity === 'error').length;
  const warnings = issues.filter(i => i.severity === 'warning').length;
  const info = issues.filter(i => i.severity === 'note').length;

  return (
    <div style={{ display: 'flex', alignItems: 'center', gap: '6px' }}>
      {errors > 0 && (
        <span style={{
          display: 'flex',
          alignItems: 'center',
          gap: '4px',
          padding: '2px 8px',
          fontSize: '10px',
          fontWeight: 700,
          borderRadius: '9999px',
          backgroundColor: 'var(--hc-error-container)',
          color: 'var(--hc-error)',
        }}>
          <ErrorOutlineIcon size={12} />
          {errors}
        </span>
      )}
      {warnings > 0 && (
        <span style={{
          display: 'flex',
          alignItems: 'center',
          gap: '4px',
          padding: '2px 8px',
          fontSize: '10px',
          fontWeight: 700,
          borderRadius: '9999px',
          backgroundColor: 'var(--hc-warning-container)',
          color: 'var(--hc-warning)',
        }}>
          <WarningAmberOutlinedIcon size={12} />
          {warnings}
        </span>
      )}
      {info > 0 && (
        <span style={{
          display: 'flex',
          alignItems: 'center',
          gap: '4px',
          padding: '2px 8px',
          fontSize: '10px',
          fontWeight: 700,
          borderRadius: '9999px',
          backgroundColor: 'var(--hc-info-container)',
          color: 'var(--hc-primary)',
        }}>
          <InfoOutlinedIcon size={12} />
          {info}
        </span>
      )}
    </div>
  );
}

function IssueItem({ issue, isIgnored = false, onToggleIgnore }: {
  issue: QaIssue;
  isIgnored?: boolean;
  onToggleIgnore?: () => void;
}) {
  const [isHovered, setIsHovered] = useState(false);

  const getIcon = () => {
    switch (issue.severity) {
      case 'error': return <ErrorOutlineIcon size={20} style={{ color: 'var(--hc-error)' }} />;
      case 'warning': return <WarningAmberOutlinedIcon size={20} style={{ color: 'var(--hc-warning)' }} />;
      default: return <InfoOutlinedIcon size={20} style={{ color: 'var(--hc-primary)' }} />;
    }
  };

  const getBorderColor = () => {
    switch (issue.severity) {
      case 'error': return 'var(--hc-error)';
      case 'warning': return 'var(--hc-warning)';
      default: return 'var(--hc-primary)';
    }
  };

  const getBgColor = () => {
    switch (issue.severity) {
      case 'error': return 'var(--hc-error-container)';
      case 'warning': return 'var(--hc-warning-container)';
      default: return 'var(--hc-info-container)';
    }
  };

  return (
    <div
      style={{
        padding: '16px',
        borderRadius: '16px',
        border: '1px solid var(--hc-border)',
        borderLeft: `4px solid ${getBorderColor()}`,
        backgroundColor: getBgColor(),
        opacity: isIgnored ? 0.5 : 1,
      }}
      onMouseEnter={() => setIsHovered(true)}
      onMouseLeave={() => setIsHovered(false)}
    >
      <div style={{ display: 'flex', alignItems: 'flex-start', gap: '12px' }}>
        <div style={{ marginTop: '2px', flexShrink: 0 }}>{getIcon()}</div>
        <div style={{ flex: 1, minWidth: 0 }}>
          <div style={{ display: 'flex', alignItems: 'flex-start', justifyContent: 'space-between', gap: '8px' }}>
            <div style={{
              fontSize: '14px',
              color: 'var(--hc-text)',
              lineHeight: 1.4,
              fontWeight: 500,
            }}>
              {issue.message}
            </div>
            {onToggleIgnore && (
              <button
                onClick={onToggleIgnore}
                style={{
                  flexShrink: 0,
                  padding: '4px',
                  borderRadius: '50%',
                  backgroundColor: 'transparent',
                  border: 'none',
                  cursor: 'pointer',
                  transition: 'all 0.15s ease',
                  color: isIgnored ? 'var(--hc-text-subtle)' : 'var(--hc-text-subtlest)',
                  opacity: isIgnored ? 1 : (isHovered ? 1 : 0),
                }}
                title={isIgnored ? 'Show this warning' : 'Ignore this warning'}
              >
                {isIgnored ? (
                  <VisibilityOutlinedIcon size={16} />
                ) : (
                  <VisibilityOffOutlinedIcon size={16} />
                )}
              </button>
            )}
          </div>
          <div style={{
            fontSize: '10px',
            color: 'var(--hc-text-subtle)',
            marginTop: '8px',
            textTransform: 'uppercase',
            fontWeight: 600,
            letterSpacing: '0.05em',
          }}>
            {issue.rule_name}
            {isIgnored && <span style={{ marginLeft: '8px', color: 'var(--hc-text-subtlest)' }}>(ignored)</span>}
          </div>
          {issue.suggestion && (
            <div style={{
              fontSize: '12px',
              color: 'var(--hc-primary)',
              marginTop: '10px',
              backgroundColor: 'var(--hc-primary-100)',
              padding: '10px',
              borderRadius: '12px',
              display: 'inline-block',
            }}>
              <span style={{ opacity: 0.7, fontWeight: 500 }}>Suggestion: </span>
              <span style={{ fontFamily: 'monospace' }}>{issue.suggestion}</span>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
