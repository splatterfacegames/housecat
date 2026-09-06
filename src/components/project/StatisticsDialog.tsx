/**
 * Statistics Dialog
 *
 * Displays detailed project statistics including:
 * - Segment counts by status
 * - Word counts (source and target)
 * - Progress percentages
 * - Match leverage breakdown
 *
 * Features real-time calculation from segments.
 */

import { useState, useEffect, useCallback, type CSSProperties } from 'react';
import { Modal } from '../ui/Modal';
import { useProjectStore } from '../../stores/projectStore';
import { projectApi } from '../../lib/api';
import type { DetailedProjectStats } from '../../types';

// Icons
import {
  ChartColumn as BarChartOutlinedIcon,
  RefreshCw as RefreshOutlinedIcon,
  CaseSensitive as TextFieldsOutlinedIcon,
  Languages as TranslateOutlinedIcon,
  CircleCheck as CheckCircleOutlineIcon,
  Lock as LockOutlinedIcon,
  Sparkles as AutoAwesomeOutlinedIcon,
} from 'lucide-react';

interface StatisticsDialogProps {
  isOpen: boolean;
  onClose: () => void;
}

function formatNumber(num: number): string {
  return num.toLocaleString();
}

function formatPercent(num: number): string {
  return `${num.toFixed(1)}%`;
}

// Styles
const containerStyle: CSSProperties = {
  display: 'flex',
  flexDirection: 'column',
  gap: '24px',
};

const headerRowStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  justifyContent: 'space-between',
};

const headerLeftStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '8px',
  color: 'var(--hc-text-muted)',
  fontSize: '14px',
};

const refreshButtonStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '8px',
  padding: '6px 12px',
  fontSize: '14px',
  backgroundColor: 'var(--hc-bg-secondary)',
  border: 'none',
  borderRadius: '8px',
  color: 'var(--hc-text)',
  cursor: 'pointer',
  transition: 'background-color 0.15s',
};

const errorContainerStyle: CSSProperties = {
  padding: '16px',
  backgroundColor: 'rgba(239, 68, 68, 0.1)',
  color: 'var(--hc-error)',
  borderRadius: '12px',
  fontSize: '14px',
};

const loadingContainerStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  justifyContent: 'center',
  height: '192px',
  color: 'var(--hc-text-muted)',
};

const spinnerStyle: CSSProperties = {
  animation: 'spin 1s linear infinite',
  marginRight: '12px',
};

const progressOverviewStyle: CSSProperties = {
  backgroundColor: 'var(--hc-primary-subtle)',
  borderRadius: '12px',
  padding: '20px',
};

const progressHeaderStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  justifyContent: 'space-between',
  marginBottom: '12px',
};

const progressLabelStyle: CSSProperties = {
  fontSize: '14px',
  fontWeight: 500,
  color: 'var(--hc-primary)',
};

const progressValueStyle: CSSProperties = {
  fontSize: '24px',
  fontWeight: 700,
  color: 'var(--hc-primary)',
};

const progressBarContainerStyle: CSSProperties = {
  height: '12px',
  backgroundColor: 'var(--hc-bg-secondary)',
  borderRadius: '6px',
  overflow: 'hidden',
};

const progressBarStyle: CSSProperties = {
  height: '100%',
  backgroundColor: 'var(--hc-primary)',
  borderRadius: '6px',
  transition: 'width 0.5s ease',
};

const progressFooterStyle: CSSProperties = {
  display: 'flex',
  justifyContent: 'space-between',
  fontSize: '12px',
  color: 'var(--hc-text-muted)',
  marginTop: '8px',
};

const sectionTitleStyle: CSSProperties = {
  fontSize: '14px',
  fontWeight: 600,
  color: 'var(--hc-text)',
  marginBottom: '12px',
  display: 'flex',
  alignItems: 'center',
  gap: '8px',
};

const statsGridStyle: CSSProperties = {
  display: 'grid',
  gridTemplateColumns: 'repeat(4, 1fr)',
  gap: '12px',
};

const statCardStyle: CSSProperties = {
  backgroundColor: 'var(--hc-bg-secondary)',
  borderRadius: '12px',
  padding: '16px',
};

const statCardHeaderStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '8px',
  color: 'var(--hc-text-muted)',
  marginBottom: '8px',
};

const statCardLabelStyle: CSSProperties = {
  fontSize: '12px',
  fontWeight: 500,
  textTransform: 'uppercase',
  letterSpacing: '0.04em',
};

const statCardValueStyle: CSSProperties = {
  fontSize: '24px',
  fontWeight: 700,
};

const statCardSubValueStyle: CSSProperties = {
  fontSize: '12px',
  color: 'var(--hc-text-muted)',
  marginTop: '4px',
};

const wordCountsContainerStyle: CSSProperties = {
  backgroundColor: 'var(--hc-bg-secondary)',
  borderRadius: '12px',
  padding: '16px',
};

const wordCountsGridStyle: CSSProperties = {
  display: 'grid',
  gridTemplateColumns: '1fr 1fr',
  gap: '24px',
};

const wordCountLabelStyle: CSSProperties = {
  fontSize: '12px',
  color: 'var(--hc-text-muted)',
  textTransform: 'uppercase',
  letterSpacing: '0.04em',
  marginBottom: '4px',
};

const wordCountValueStyle: CSSProperties = {
  fontSize: '20px',
  fontWeight: 700,
  color: 'var(--hc-text)',
};

const wordCountUnitStyle: CSSProperties = {
  fontSize: '14px',
  fontWeight: 400,
  color: 'var(--hc-text-muted)',
};

const wordCountSubStyle: CSSProperties = {
  fontSize: '14px',
  color: 'var(--hc-text-muted)',
};

const dividerStyle: CSSProperties = {
  paddingTop: '12px',
  marginTop: '12px',
  borderTop: '1px solid var(--hc-border)',
};

const progressBarRowStyle: CSSProperties = {
  marginBottom: '12px',
};

const progressBarLabelRowStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  justifyContent: 'space-between',
  fontSize: '14px',
  marginBottom: '4px',
};

const progressBarLabelStyle: CSSProperties = {
  color: 'var(--hc-text-muted)',
};

const progressBarValueTextStyle: CSSProperties = {
  fontWeight: 500,
  color: 'var(--hc-text)',
};

const progressBarPercentStyle: CSSProperties = {
  color: 'var(--hc-text-muted)',
  marginLeft: '4px',
};

const smallProgressContainerStyle: CSSProperties = {
  height: '8px',
  backgroundColor: 'var(--hc-bg-hover)',
  borderRadius: '4px',
  overflow: 'hidden',
};

const matchLeverageContainerStyle: CSSProperties = {
  backgroundColor: 'var(--hc-bg-secondary)',
  borderRadius: '12px',
  padding: '16px',
  display: 'flex',
  flexDirection: 'column',
  gap: '12px',
};

const footerStyle: CSSProperties = {
  fontSize: '12px',
  color: 'var(--hc-text-muted)',
  textAlign: 'center',
  paddingTop: '8px',
  borderTop: '1px solid var(--hc-border)',
};

interface StatCardProps {
  icon: React.ReactNode;
  label: string;
  value: string | number;
  subValue?: string;
  color?: string;
}

function StatCard({ icon, label, value, subValue, color = 'var(--hc-primary)' }: StatCardProps) {
  return (
    <div style={statCardStyle}>
      <div style={statCardHeaderStyle}>
        {icon}
        <span style={statCardLabelStyle}>{label}</span>
      </div>
      <div style={{ ...statCardValueStyle, color }}>
        {typeof value === 'number' ? formatNumber(value) : value}
      </div>
      {subValue && (
        <div style={statCardSubValueStyle}>{subValue}</div>
      )}
    </div>
  );
}

interface ProgressBarProps {
  label: string;
  value: number;
  total: number;
  color: string;
  showPercent?: boolean;
}

function ProgressBar({ label, value, total, color, showPercent = true }: ProgressBarProps) {
  const percent = total > 0 ? (value / total) * 100 : 0;

  return (
    <div style={progressBarRowStyle}>
      <div style={progressBarLabelRowStyle}>
        <span style={progressBarLabelStyle}>{label}</span>
        <span style={progressBarValueTextStyle}>
          {formatNumber(value)}
          {showPercent && <span style={progressBarPercentStyle}>({formatPercent(percent)})</span>}
        </span>
      </div>
      <div style={smallProgressContainerStyle}>
        <div
          style={{
            height: '100%',
            borderRadius: '4px',
            transition: 'width 0.3s ease',
            backgroundColor: color,
            width: `${Math.min(percent, 100)}%`,
          }}
        />
      </div>
    </div>
  );
}

export function StatisticsDialog({ isOpen, onClose }: StatisticsDialogProps) {
  const { currentProject } = useProjectStore();
  const [stats, setStats] = useState<DetailedProjectStats | null>(null);
  const [isLoading, setIsLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const loadStats = useCallback(async () => {
    if (!currentProject) return;

    setIsLoading(true);
    setError(null);

    try {
      const result = await projectApi.calculateDetailedStats(currentProject.id);
      setStats(result);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to load statistics');
    } finally {
      setIsLoading(false);
    }
  }, [currentProject]);

  useEffect(() => {
    if (isOpen && currentProject) {
      loadStats();
    }
  }, [isOpen, currentProject, loadStats]);

  return (
    <Modal
      isOpen={isOpen}
      onClose={onClose}
      title="Project Statistics"
      size="lg"
    >
      <div style={containerStyle}>
        {/* Header with refresh */}
        <div style={headerRowStyle}>
          <div style={headerLeftStyle}>
            <BarChartOutlinedIcon aria-hidden="true" size={20} style={{ flexShrink: 0 }} />
            <span>{currentProject?.name || 'Project'}</span>
          </div>
          <button
            onClick={loadStats}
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
            <RefreshOutlinedIcon aria-hidden="true"
              size={16}
              style={{ flexShrink: 0, ...(isLoading ? spinnerStyle : {}) }}
             />
            Refresh
          </button>
        </div>

        {/* Error state */}
        {error && (
          <div style={errorContainerStyle}>{error}</div>
        )}

        {/* Loading state */}
        {isLoading && !stats && (
          <div style={loadingContainerStyle}>
            <RefreshOutlinedIcon aria-hidden="true" size={32} style={{ flexShrink: 0, ...spinnerStyle }} />
            <span style={{ fontSize: '18px' }}>Calculating statistics...</span>
          </div>
        )}

        {/* Stats content */}
        {stats && (
          <>
            {/* Progress Overview */}
            <div style={progressOverviewStyle}>
              <div style={progressHeaderStyle}>
                <span style={progressLabelStyle}>Overall Progress</span>
                <span style={progressValueStyle}>
                  {formatPercent(stats.word_progress)}
                </span>
              </div>
              <div style={progressBarContainerStyle}>
                <div
                  style={{ ...progressBarStyle, width: `${stats.word_progress}%` }}
                />
              </div>
              <div style={progressFooterStyle}>
                <span>{formatNumber(stats.translated_source_words)} words translated</span>
                <span>{formatNumber(stats.total_source_words)} total words</span>
              </div>
            </div>

            {/* Segment Stats */}
            <div>
              <h3 style={sectionTitleStyle}>
                <TranslateOutlinedIcon aria-hidden="true" size={18} style={{ flexShrink: 0 }} />
                Segment Statistics
              </h3>
              <div style={statsGridStyle}>
                <StatCard
                  icon={<TextFieldsOutlinedIcon aria-hidden="true" size={16} style={{ flexShrink: 0 }} />}
                  label="Total"
                  value={stats.total_segments}
                />
                <StatCard
                  icon={<CheckCircleOutlineIcon aria-hidden="true" size={16} style={{ flexShrink: 0 }} />}
                  label="Translated"
                  value={stats.translated_segments}
                  subValue={formatPercent(stats.segment_progress)}
                  color="#16a34a"
                />
                <StatCard
                  icon={<CheckCircleOutlineIcon aria-hidden="true" size={16} style={{ flexShrink: 0 }} />}
                  label="Reviewed"
                  value={stats.reviewed_segments}
                  color="#2563eb"
                />
                <StatCard
                  icon={<LockOutlinedIcon aria-hidden="true" size={16} style={{ flexShrink: 0 }} />}
                  label="Locked"
                  value={stats.locked_segments}
                  color="#d97706"
                />
              </div>
            </div>

            {/* Word Stats */}
            <div>
              <h3 style={sectionTitleStyle}>
                <TextFieldsOutlinedIcon aria-hidden="true" size={18} style={{ flexShrink: 0 }} />
                Word Counts
              </h3>
              <div style={wordCountsContainerStyle}>
                <div style={wordCountsGridStyle}>
                  <div>
                    <div style={wordCountLabelStyle}>Source</div>
                    <div style={wordCountValueStyle}>
                      {formatNumber(stats.total_source_words)} <span style={wordCountUnitStyle}>words</span>
                    </div>
                    <div style={wordCountSubStyle}>
                      {formatNumber(stats.total_source_chars)} characters
                    </div>
                  </div>
                  <div>
                    <div style={wordCountLabelStyle}>Target</div>
                    <div style={wordCountValueStyle}>
                      {formatNumber(stats.total_target_words)} <span style={wordCountUnitStyle}>words</span>
                    </div>
                    <div style={wordCountSubStyle}>
                      {formatNumber(stats.total_target_chars)} characters
                    </div>
                  </div>
                </div>

                <div style={dividerStyle}>
                  <ProgressBar
                    label="Translated"
                    value={stats.translated_source_words}
                    total={stats.total_source_words}
                    color="#22c55e"
                  />
                </div>
                <ProgressBar
                  label="Untranslated"
                  value={stats.untranslated_source_words}
                  total={stats.total_source_words}
                  color="#f59e0b"
                />
              </div>
            </div>

            {/* Match Leverage */}
            <div>
              <h3 style={sectionTitleStyle}>
                <AutoAwesomeOutlinedIcon aria-hidden="true" size={18} style={{ flexShrink: 0 }} />
                Match Leverage (by source words)
              </h3>
              <div style={matchLeverageContainerStyle}>
                <ProgressBar
                  label="100% Matches (Exact/Context)"
                  value={stats.exact_match_words}
                  total={stats.total_source_words}
                  color="#22c55e"
                />
                <ProgressBar
                  label="Fuzzy Matches (75-99%)"
                  value={stats.fuzzy_match_words}
                  total={stats.total_source_words}
                  color="#3b82f6"
                />
                <ProgressBar
                  label="Machine Translation"
                  value={stats.mt_words}
                  total={stats.total_source_words}
                  color="#a855f7"
                />
                <ProgressBar
                  label="No Match"
                  value={stats.no_match_words}
                  total={stats.total_source_words}
                  color="#9ca3af"
                />
              </div>
            </div>

            {/* Summary Table */}
            <div style={footerStyle}>
              Last calculated: {new Date().toLocaleString()}
            </div>
          </>
        )}
      </div>
    </Modal>
  );
}

export default StatisticsDialog;
