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

import { useState, useEffect, useCallback } from 'react';
import { Modal } from '../ui/Modal';
import { useProjectStore } from '../../stores/projectStore';
import { projectApi } from '../../lib/api';
import type { DetailedProjectStats } from '../../types';

// MUI Icons
import BarChartOutlinedIcon from '@mui/icons-material/BarChartOutlined';
import RefreshOutlinedIcon from '@mui/icons-material/RefreshOutlined';
import TextFieldsOutlinedIcon from '@mui/icons-material/TextFieldsOutlined';
import TranslateOutlinedIcon from '@mui/icons-material/TranslateOutlined';
import CheckCircleOutlineIcon from '@mui/icons-material/CheckCircleOutline';
import LockOutlinedIcon from '@mui/icons-material/LockOutlined';
import AutoAwesomeOutlinedIcon from '@mui/icons-material/AutoAwesomeOutlined';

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

interface StatCardProps {
  icon: React.ReactNode;
  label: string;
  value: string | number;
  subValue?: string;
  color?: string;
}

function StatCard({ icon, label, value, subValue, color = 'text-primary' }: StatCardProps) {
  return (
    <div className="bg-surface-container rounded-xl p-4">
      <div className="flex items-center gap-2 text-surface-onSurfaceVariant mb-2">
        {icon}
        <span className="text-xs font-medium uppercase tracking-wide">{label}</span>
      </div>
      <div className={`text-2xl font-bold ${color}`}>
        {typeof value === 'number' ? formatNumber(value) : value}
      </div>
      {subValue && (
        <div className="text-xs text-surface-onSurfaceVariant mt-1">{subValue}</div>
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
    <div className="space-y-1">
      <div className="flex items-center justify-between text-sm">
        <span className="text-surface-onSurfaceVariant">{label}</span>
        <span className="font-medium text-surface-onSurface">
          {formatNumber(value)} {showPercent && <span className="text-surface-onSurfaceVariant">({formatPercent(percent)})</span>}
        </span>
      </div>
      <div className="h-2 bg-surface-containerHigh rounded-full overflow-hidden">
        <div 
          className={`h-full rounded-full transition-all duration-300 ${color}`}
          style={{ width: `${Math.min(percent, 100)}%` }}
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
      <div className="space-y-6">
        {/* Header with refresh */}
        <div className="flex items-center justify-between">
          <div className="flex items-center gap-2 text-surface-onSurfaceVariant">
            <BarChartOutlinedIcon sx={{ fontSize: 20 }} />
            <span className="text-sm">
              {currentProject?.name || 'Project'}
            </span>
          </div>
          <button
            onClick={loadStats}
            disabled={isLoading}
            className="flex items-center gap-2 px-3 py-1.5 text-sm bg-surface-container hover:bg-surface-containerHigh rounded-lg transition-colors disabled:opacity-50"
          >
            <RefreshOutlinedIcon 
              sx={{ fontSize: 16 }} 
              className={isLoading ? 'animate-spin' : ''} 
            />
            Refresh
          </button>
        </div>

        {/* Error state */}
        {error && (
          <div className="p-4 bg-error-container text-error-onContainer rounded-xl text-sm">
            {error}
          </div>
        )}

        {/* Loading state */}
        {isLoading && !stats && (
          <div className="flex items-center justify-center h-48 text-surface-onSurfaceVariant">
            <RefreshOutlinedIcon sx={{ fontSize: 32 }} className="animate-spin mr-3" />
            <span className="text-lg">Calculating statistics...</span>
          </div>
        )}

        {/* Stats content */}
        {stats && (
          <>
            {/* Progress Overview */}
            <div className="grid grid-cols-2 gap-4">
              <div className="bg-primary/10 rounded-xl p-5 col-span-2">
                <div className="flex items-center justify-between mb-3">
                  <span className="text-sm font-medium text-primary">Overall Progress</span>
                  <span className="text-2xl font-bold text-primary">
                    {formatPercent(stats.word_progress)}
                  </span>
                </div>
                <div className="h-3 bg-surface-container rounded-full overflow-hidden">
                  <div 
                    className="h-full bg-primary rounded-full transition-all duration-500"
                    style={{ width: `${stats.word_progress}%` }}
                  />
                </div>
                <div className="flex justify-between text-xs text-surface-onSurfaceVariant mt-2">
                  <span>{formatNumber(stats.translated_source_words)} words translated</span>
                  <span>{formatNumber(stats.total_source_words)} total words</span>
                </div>
              </div>
            </div>

            {/* Segment Stats */}
            <div>
              <h3 className="text-sm font-semibold text-surface-onSurface mb-3 flex items-center gap-2">
                <TranslateOutlinedIcon sx={{ fontSize: 18 }} />
                Segment Statistics
              </h3>
              <div className="grid grid-cols-4 gap-3">
                <StatCard
                  icon={<TextFieldsOutlinedIcon sx={{ fontSize: 16 }} />}
                  label="Total"
                  value={stats.total_segments}
                />
                <StatCard
                  icon={<CheckCircleOutlineIcon sx={{ fontSize: 16 }} />}
                  label="Translated"
                  value={stats.translated_segments}
                  subValue={formatPercent(stats.segment_progress)}
                  color="text-green-600"
                />
                <StatCard
                  icon={<CheckCircleOutlineIcon sx={{ fontSize: 16 }} />}
                  label="Reviewed"
                  value={stats.reviewed_segments}
                  color="text-blue-600"
                />
                <StatCard
                  icon={<LockOutlinedIcon sx={{ fontSize: 16 }} />}
                  label="Locked"
                  value={stats.locked_segments}
                  color="text-amber-600"
                />
              </div>
            </div>

            {/* Word Stats */}
            <div>
              <h3 className="text-sm font-semibold text-surface-onSurface mb-3 flex items-center gap-2">
                <TextFieldsOutlinedIcon sx={{ fontSize: 18 }} />
                Word Counts
              </h3>
              <div className="bg-surface-container rounded-xl p-4 space-y-4">
                <div className="grid grid-cols-2 gap-6">
                  <div>
                    <div className="text-xs text-surface-onSurfaceVariant uppercase tracking-wide mb-1">Source</div>
                    <div className="text-xl font-bold text-surface-onSurface">
                      {formatNumber(stats.total_source_words)} <span className="text-sm font-normal text-surface-onSurfaceVariant">words</span>
                    </div>
                    <div className="text-sm text-surface-onSurfaceVariant">
                      {formatNumber(stats.total_source_chars)} characters
                    </div>
                  </div>
                  <div>
                    <div className="text-xs text-surface-onSurfaceVariant uppercase tracking-wide mb-1">Target</div>
                    <div className="text-xl font-bold text-surface-onSurface">
                      {formatNumber(stats.total_target_words)} <span className="text-sm font-normal text-surface-onSurfaceVariant">words</span>
                    </div>
                    <div className="text-sm text-surface-onSurfaceVariant">
                      {formatNumber(stats.total_target_chars)} characters
                    </div>
                  </div>
                </div>
                
                <div className="pt-3 border-t border-outline-variant">
                  <ProgressBar
                    label="Translated"
                    value={stats.translated_source_words}
                    total={stats.total_source_words}
                    color="bg-green-500"
                  />
                </div>
                <ProgressBar
                  label="Untranslated"
                  value={stats.untranslated_source_words}
                  total={stats.total_source_words}
                  color="bg-amber-500"
                />
              </div>
            </div>

            {/* Match Leverage */}
            <div>
              <h3 className="text-sm font-semibold text-surface-onSurface mb-3 flex items-center gap-2">
                <AutoAwesomeOutlinedIcon sx={{ fontSize: 18 }} />
                Match Leverage (by source words)
              </h3>
              <div className="bg-surface-container rounded-xl p-4 space-y-3">
                <ProgressBar
                  label="100% Matches (Exact/Context)"
                  value={stats.exact_match_words}
                  total={stats.total_source_words}
                  color="bg-green-500"
                />
                <ProgressBar
                  label="Fuzzy Matches (75-99%)"
                  value={stats.fuzzy_match_words}
                  total={stats.total_source_words}
                  color="bg-blue-500"
                />
                <ProgressBar
                  label="Machine Translation"
                  value={stats.mt_words}
                  total={stats.total_source_words}
                  color="bg-purple-500"
                />
                <ProgressBar
                  label="No Match"
                  value={stats.no_match_words}
                  total={stats.total_source_words}
                  color="bg-gray-400"
                />
              </div>
            </div>

            {/* Summary Table */}
            <div className="text-xs text-surface-onSurfaceVariant text-center pt-2 border-t border-outline-variant">
              Last calculated: {new Date().toLocaleString()}
            </div>
          </>
        )}
      </div>
    </Modal>
  );
}

export default StatisticsDialog;
