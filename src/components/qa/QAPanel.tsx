/**
 * QA Panel Component
 *
 * Google Blue styled Quality Assurance checks.
 * Supports both light and dark modes.
 */

import { useState, useEffect, useCallback } from 'react';
import { useEditorStore } from '../../stores/editorStore';
import { qaApi } from '../../lib/api';
import type { QaResult, QaIssue } from '../../types';
import { CollapsiblePanel } from '../common/CollapsiblePanel';

// Icons
import {
  CircleAlert as ErrorOutlineIcon,
  TriangleAlert as WarningAmberOutlinedIcon,
  Info as InfoOutlinedIcon,
  CircleCheck as CheckCircleOutlineIcon,
  RefreshCw as RefreshOutlinedIcon,
  EyeOff as VisibilityOffOutlinedIcon,
  Eye as VisibilityOutlinedIcon,
  ListChecks as FactCheckOutlinedIcon,
} from 'lucide-react';

// Global store for ignored QA issues (keyed by segment ID + rule type + message hash)
const ignoredIssuesStore = new Map<string, Set<string>>();

function getIssueKey(segmentId: string, issue: QaIssue): string {
  return `${segmentId}:${issue.rule_type}:${issue.message}`;
}

export function QAPanel() {
  const { currentSegment } = useEditorStore();
  const [qaResult, setQaResult] = useState<QaResult | null>(null);
  const [isLoading, setIsLoading] = useState(false);
  const [ignoredIssues, setIgnoredIssues] = useState<Set<string>>(new Set());
  const [showIgnored, setShowIgnored] = useState(false);

  const toggleIgnoreIssue = (issue: QaIssue) => {
    if (!currentSegment) return;

    const issueKey = getIssueKey(currentSegment.id, issue);
    const segmentIgnored = ignoredIssuesStore.get(currentSegment.id) || new Set();

    if (segmentIgnored.has(issueKey)) {
      segmentIgnored.delete(issueKey);
    } else {
      segmentIgnored.add(issueKey);
    }

    ignoredIssuesStore.set(currentSegment.id, segmentIgnored);
    setIgnoredIssues(new Set(segmentIgnored));
  };

  const isIssueIgnored = (issue: QaIssue): boolean => {
    if (!currentSegment) return false;
    const issueKey = getIssueKey(currentSegment.id, issue);
    return ignoredIssues.has(issueKey);
  };

  const runQaCheck = useCallback(async () => {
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
  }, [currentSegment]);

  useEffect(() => {
    if (currentSegment) {
      const segmentIgnored = ignoredIssuesStore.get(currentSegment.id) || new Set();
      setIgnoredIssues(segmentIgnored);
      void runQaCheck();
    } else {
      setQaResult(null);
      setIgnoredIssues(new Set());
    }
  }, [currentSegment, runQaCheck]);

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

  return (
    <CollapsiblePanel
      panelType="qa"
      title="QA Check"
      icon={<FactCheckOutlinedIcon aria-hidden="true" size={18} style={{ flexShrink: 0, color: 'var(--hc-primary)' }} />}
      badge={qaResult && qaResult.issues.length > 0 && (
        <SeveritySummary issues={qaResult.issues} />
      )}
      headerActions={
        <button
          onClick={(e) => {
            e.stopPropagation();
            runQaCheck();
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
          <RefreshOutlinedIcon aria-hidden="true"
            size={18} style={{ flexShrink: 0, animation: isLoading ? 'spin 1s linear infinite' : 'none', }}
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
        ) : qaResult?.issues.length === 0 ? (
          <div style={{
            display: 'flex',
            flexDirection: 'column',
            alignItems: 'center',
            justifyContent: 'center',
            height: '192px',
            color: 'var(--hc-success)',
          }}>
            <CheckCircleOutlineIcon aria-hidden="true" size={48} style={{ flexShrink: 0, opacity: 0.4, marginBottom: '12px' }} />
            <span style={{ fontSize: '14px', fontWeight: 500 }}>All checks passed</span>
          </div>
        ) : qaResult?.issues && qaResult.issues.length > 0 ? (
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
                  const visibleIssues = qaResult.issues.filter(i => showIgnored || !isIssueIgnored(i));
                  const ignoredCount = qaResult.issues.filter(i => isIssueIgnored(i)).length;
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
              {qaResult.issues.some(i => isIssueIgnored(i)) && (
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
                    <VisibilityOutlinedIcon aria-hidden="true" size={14} style={{ flexShrink: 0 }} />
                  ) : (
                    <VisibilityOffOutlinedIcon aria-hidden="true" size={14} style={{ flexShrink: 0 }} />
                  )}
                  {showIgnored ? 'Hide ignored' : 'Show all'}
                </button>
              )}
            </div>
            {qaResult.issues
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
  const info = issues.filter(i => i.severity === 'info').length;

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
          <ErrorOutlineIcon aria-hidden="true" size={12} style={{ flexShrink: 0 }} />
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
          <WarningAmberOutlinedIcon aria-hidden="true" size={12} style={{ flexShrink: 0 }} />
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
          <InfoOutlinedIcon aria-hidden="true" size={12} style={{ flexShrink: 0 }} />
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
      case 'error': return <ErrorOutlineIcon aria-hidden="true" size={20} style={{ flexShrink: 0, color: 'var(--hc-error)' }} />;
      case 'warning': return <WarningAmberOutlinedIcon aria-hidden="true" size={20} style={{ flexShrink: 0, color: 'var(--hc-warning)' }} />;
      default: return <InfoOutlinedIcon aria-hidden="true" size={20} style={{ flexShrink: 0, color: 'var(--hc-primary)' }} />;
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
                  <VisibilityOutlinedIcon aria-hidden="true" size={16} style={{ flexShrink: 0 }} />
                ) : (
                  <VisibilityOffOutlinedIcon aria-hidden="true" size={16} style={{ flexShrink: 0 }} />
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
            {issue.rule_type.replace(/_/g, ' ')}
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
