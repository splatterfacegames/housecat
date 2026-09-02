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

// MUI Icons
import ErrorOutlineIcon from '@mui/icons-material/ErrorOutline';
import WarningAmberOutlinedIcon from '@mui/icons-material/WarningAmberOutlined';
import InfoOutlinedIcon from '@mui/icons-material/InfoOutlined';
import CheckCircleOutlineIcon from '@mui/icons-material/CheckCircleOutline';
import RefreshOutlinedIcon from '@mui/icons-material/RefreshOutlined';
import VisibilityOffOutlinedIcon from '@mui/icons-material/VisibilityOffOutlined';
import VisibilityOutlinedIcon from '@mui/icons-material/VisibilityOutlined';
import FactCheckOutlinedIcon from '@mui/icons-material/FactCheckOutlined';

// Global store for ignored QA issues (keyed by segment ID + rule type + message hash)
const ignoredIssuesStore = new Map<string, Set<string>>();

function getIssueKey(segmentId: string, issue: QaIssue): string {
  return `${segmentId}:${issue.rule_id}:${issue.message}`;
}

function getSegmentKey(segment: { project_id: string; file_id: string; id: string }): string {
  return `${segment.project_id}\u0000${segment.file_id}\u0000${segment.id}`;
}

export function QAPanel() {
  const { currentSegment, selectionGeneration, selectionToken } = useEditorStore();
  const { currentProject, currentFile } = useProjectStore();
  const qaRequestRef = useRef(0);
  const [qaResult, setQaResult] = useState<QaResult | null>(null);
  const [qaResultOwnerToken, setQaResultOwnerToken] = useState<string | null>(null);
  const [isLoading, setIsLoading] = useState(false);
  const [ignoredIssues, setIgnoredIssues] = useState<Set<string>>(new Set());
  const [showIgnored, setShowIgnored] = useState(false);

  // Load ignored issues for current segment
  useEffect(() => {
    if (currentSegment) {
      setQaResult(null);
      setQaResultOwnerToken(null);
      const segmentIgnored = ignoredIssuesStore.get(getSegmentKey(currentSegment)) || new Set();
      setIgnoredIssues(segmentIgnored);
      runQaCheck({
        notification: 'silent',
        operation: 'qa-auto-check',
        context: { segmentId: currentSegment.id },
      });
    } else {
      setQaResult(null);
      setQaResultOwnerToken(null);
      setIgnoredIssues(new Set());
    }
    return () => { qaRequestRef.current += 1; };
  }, [currentSegment?.id, currentSegment?.project_id, currentSegment?.file_id, currentSegment?.target, currentProject?.id, currentFile?.id, selectionGeneration, selectionToken]);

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
    if (!currentSegment) return;

      const owner = { ...currentSegment, generation: useEditorStore.getState().selectionGeneration, token: useEditorStore.getState().selectionToken };
    const requestId = ++qaRequestRef.current;
    setIsLoading(true);
    try {
      const result = await qaApi.runCheck(owner.id, undefined, options);
      const latest = useEditorStore.getState();
      const activeProject = useProjectStore.getState().currentProject;
      const activeFile = useProjectStore.getState().currentFile;
      if (requestId === qaRequestRef.current && activeProject?.id === owner.project_id && (!activeFile || (activeFile.project_id === owner.project_id && activeFile.id === owner.file_id)) && latest.selectionGeneration === owner.generation && latest.selectionToken === owner.token && latest.currentSegment?.project_id === owner.project_id && latest.currentSegment.file_id === owner.file_id && latest.currentSegment.id === owner.id && latest.currentSegment.target === owner.target) {
        setQaResult(result);
        setQaResultOwnerToken(owner.token);
      }
    } catch (error) {
      console.error('QA check failed:', error);
    } finally {
      if (requestId === qaRequestRef.current) setIsLoading(false);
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

  const currentQaResult = qaResultOwnerToken === selectionToken ? qaResult : null;

  return (
    <CollapsiblePanel
      panelType="qa"
      title="QA Check"
      icon={<FactCheckOutlinedIcon sx={{ fontSize: 18 }} style={{ color: 'var(--hc-primary)' }} />}
      badge={currentQaResult && !currentQaResult.passed && currentQaResult.issues && (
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
            sx={{ fontSize: 18 }}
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
        ) : currentQaResult?.passed ? (
          <div style={{
            display: 'flex',
            flexDirection: 'column',
            alignItems: 'center',
            justifyContent: 'center',
            height: '192px',
            color: 'var(--hc-success)',
          }}>
            <CheckCircleOutlineIcon sx={{ fontSize: 48, opacity: 0.4 }} style={{ marginBottom: '12px' }} />
            <span style={{ fontSize: '14px', fontWeight: 500 }}>All checks passed</span>
          </div>
        ) : currentQaResult?.issues && currentQaResult.issues.length > 0 ? (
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
                    <VisibilityOutlinedIcon sx={{ fontSize: 14 }} />
                  ) : (
                    <VisibilityOffOutlinedIcon sx={{ fontSize: 14 }} />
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
          <ErrorOutlineIcon sx={{ fontSize: 12 }} />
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
          <WarningAmberOutlinedIcon sx={{ fontSize: 12 }} />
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
          <InfoOutlinedIcon sx={{ fontSize: 12 }} />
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
      case 'error': return <ErrorOutlineIcon sx={{ fontSize: 20 }} style={{ color: 'var(--hc-error)' }} />;
      case 'warning': return <WarningAmberOutlinedIcon sx={{ fontSize: 20 }} style={{ color: 'var(--hc-warning)' }} />;
      default: return <InfoOutlinedIcon sx={{ fontSize: 20 }} style={{ color: 'var(--hc-primary)' }} />;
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
                  <VisibilityOutlinedIcon sx={{ fontSize: 16 }} />
                ) : (
                  <VisibilityOffOutlinedIcon sx={{ fontSize: 16 }} />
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
