/**
 * Compare Panel — diff two revisions of the project.
 *
 * `git_compare` supplies the file list and line-level stats; expanding a file
 * calls `git_get_file_diff` for a segment-level view (bilingual formats) or a
 * unified text diff (everything else). Refs accept anything git revparse
 * understands — branch names, tags, commit SHAs, HEAD.
 */

import { useMemo, useState } from 'react';
import { gitApi } from '../../lib/api';
import { errorMessage } from '../../lib/errors';
import { computeWordDiff } from '../../lib/diff';
import type {
  BranchInfo,
  DiffHunk,
  FileStatus,
  SegmentDiffEntry,
  SegmentFileDiff,
  VersionDiff,
} from '../../types';
import {
  ChevronDown as ChevronDownIcon,
  ChevronRight as ChevronRightIcon,
  ArrowLeftRight as CompareIcon,
} from 'lucide-react';

interface ComparePanelProps {
  projectPath: string;
  branches: BranchInfo[];
}

const STATUS_COLORS: Record<FileStatus, string> = {
  added: 'var(--hc-success, #16a34a)',
  modified: 'var(--hc-primary)',
  deleted: 'var(--hc-danger)',
  renamed: 'var(--hc-warning, #d97706)',
};

export function ComparePanel({ projectPath, branches }: ComparePanelProps) {
  const [fromRef, setFromRef] = useState('HEAD');
  const [toRef, setToRef] = useState('');
  const [diff, setDiff] = useState<VersionDiff | null>(null);
  const [isComparing, setIsComparing] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [expanded, setExpanded] = useState<string | null>(null);
  const [fileDiffs, setFileDiffs] = useState<Record<string, SegmentFileDiff | 'loading'>>({});

  const refSuggestions = useMemo(
    () => ['HEAD', ...branches.map((b) => b.name)],
    [branches]
  );

  const handleCompare = async () => {
    const from = fromRef.trim() || 'HEAD';
    const to = toRef.trim();
    if (to && to === from) {
      setError('Pick two different revisions to compare');
      return;
    }
    setIsComparing(true);
    setError(null);
    setDiff(null);
    setExpanded(null);
    setFileDiffs({});
    try {
      // An empty "to" ref means the working tree: compare HEAD..worktree is a
      // per-file concern, so require an explicit target ref for the overview.
      if (!to) {
        throw new Error('Enter a target revision (branch, tag, or commit)');
      }
      const result = await gitApi.compare(projectPath, from, to);
      setDiff(result);
    } catch (err) {
      setError(errorMessage(err, 'Failed to compare revisions'));
    } finally {
      setIsComparing(false);
    }
  };

  const toggleFile = async (filename: string) => {
    if (expanded === filename) {
      setExpanded(null);
      return;
    }
    setExpanded(filename);
    if (fileDiffs[filename]) return;
    setFileDiffs((prev) => ({ ...prev, [filename]: 'loading' }));
    try {
      const fd = await gitApi.getFileDiff(
        projectPath,
        filename,
        fromRef.trim() || 'HEAD',
        toRef.trim()
      );
      setFileDiffs((prev) => ({ ...prev, [filename]: fd }));
    } catch (err) {
      setFileDiffs((prev) => {
        const next = { ...prev };
        delete next[filename];
        return next;
      });
      setError(errorMessage(err, `Failed to diff ${filename}`));
    }
  };

  return (
    <div style={{ flex: 1, display: 'flex', flexDirection: 'column', overflow: 'hidden' }}>
      {/* Ref pickers */}
      <div
        style={{
          padding: '16px',
          borderBottom: '1px solid var(--hc-border)',
          display: 'flex',
          alignItems: 'flex-end',
          gap: '12px',
          flexWrap: 'wrap',
        }}
      >
        <label style={{ display: 'flex', flexDirection: 'column', gap: '4px' }}>
          <span
            style={{
              fontSize: '11px',
              fontWeight: 600,
              color: 'var(--hc-text-subtlest)',
              textTransform: 'uppercase',
            }}
          >
            From
          </span>
          <input
            list="hc-compare-refs"
            value={fromRef}
            onChange={(e) => setFromRef(e.target.value)}
            aria-label="From revision"
            style={{
              padding: '6px 10px',
              fontSize: '13px',
              fontFamily: 'monospace',
              border: '1px solid var(--hc-border)',
              borderRadius: '4px',
              backgroundColor: 'var(--hc-bg)',
              color: 'var(--hc-text)',
              width: '200px',
            }}
          />
        </label>
        <CompareIcon
          style={{ width: '16px', height: '16px', color: 'var(--hc-text-subtlest)', marginBottom: '8px' }}
        />
        <label style={{ display: 'flex', flexDirection: 'column', gap: '4px' }}>
          <span
            style={{
              fontSize: '11px',
              fontWeight: 600,
              color: 'var(--hc-text-subtlest)',
              textTransform: 'uppercase',
            }}
          >
            To
          </span>
          <input
            list="hc-compare-refs"
            value={toRef}
            onChange={(e) => setToRef(e.target.value)}
            onKeyDown={(e) => e.key === 'Enter' && void handleCompare()}
            placeholder="branch, tag, or commit"
            aria-label="To revision"
            style={{
              padding: '6px 10px',
              fontSize: '13px',
              fontFamily: 'monospace',
              border: '1px solid var(--hc-border)',
              borderRadius: '4px',
              backgroundColor: 'var(--hc-bg)',
              color: 'var(--hc-text)',
              width: '200px',
            }}
          />
        </label>
        <datalist id="hc-compare-refs">
          {refSuggestions.map((r) => (
            <option key={r} value={r} />
          ))}
        </datalist>
        <button
          onClick={() => void handleCompare()}
          disabled={isComparing}
          style={{
            padding: '7px 18px',
            fontSize: '13px',
            fontWeight: 500,
            backgroundColor: 'var(--hc-primary)',
            color: 'white',
            border: 'none',
            borderRadius: '6px',
            cursor: isComparing ? 'not-allowed' : 'pointer',
            opacity: isComparing ? 0.7 : 1,
          }}
        >
          {isComparing ? 'Comparing…' : 'Compare'}
        </button>
      </div>

      {/* Results */}
      <div style={{ flex: 1, overflowY: 'auto' }}>
        {error && (
          <div style={{ padding: '16px', color: 'var(--hc-danger)', fontSize: '13px' }}>{error}</div>
        )}
        {!error && !diff && !isComparing && (
          <div
            style={{
              display: 'flex',
              flexDirection: 'column',
              alignItems: 'center',
              justifyContent: 'center',
              height: '200px',
              color: 'var(--hc-text-subtle)',
            }}
          >
            <CompareIcon style={{ width: '40px', height: '40px', opacity: 0.4 }} />
            <p style={{ marginTop: '12px' }}>Pick two revisions to compare</p>
          </div>
        )}
        {diff && (
          <div>
            {/* Stats header */}
            <div
              style={{
                padding: '10px 16px',
                fontSize: '12px',
                color: 'var(--hc-text-subtle)',
                borderBottom: '1px solid var(--hc-border)',
                backgroundColor: 'var(--hc-bg-subtle)',
              }}
            >
              <code>{diff.from_ref}</code> → <code>{diff.to_ref}</code>
              {' · '}
              {diff.stats.files_changed} file{diff.stats.files_changed === 1 ? '' : 's'} changed
              {', '}
              <span style={{ color: 'var(--hc-success, #16a34a)' }}>
                +{diff.stats.insertions}
              </span>{' '}
              <span style={{ color: 'var(--hc-danger)' }}>−{diff.stats.deletions}</span>
            </div>
            {diff.files.length === 0 && (
              <div style={{ padding: '24px', textAlign: 'center', color: 'var(--hc-text-subtle)' }}>
                No differences between these revisions
              </div>
            )}
            {diff.files.map((file) => (
              <div key={file.filename} style={{ borderBottom: '1px solid var(--hc-border)' }}>
                <button
                  onClick={() => void toggleFile(file.filename)}
                  style={{
                    width: '100%',
                    display: 'flex',
                    alignItems: 'center',
                    gap: '10px',
                    padding: '10px 16px',
                    backgroundColor: 'transparent',
                    border: 'none',
                    cursor: 'pointer',
                    textAlign: 'left',
                  }}
                >
                  {expanded === file.filename ? (
                    <ChevronDownIcon
                      style={{ width: '14px', height: '14px', color: 'var(--hc-text-subtlest)' }}
                    />
                  ) : (
                    <ChevronRightIcon
                      style={{ width: '14px', height: '14px', color: 'var(--hc-text-subtlest)' }}
                    />
                  )}
                  <span
                    style={{
                      fontSize: '11px',
                      fontWeight: 600,
                      color: STATUS_COLORS[file.status],
                      width: '64px',
                      flexShrink: 0,
                    }}
                  >
                    {file.status}
                  </span>
                  <span
                    style={{
                      flex: 1,
                      fontSize: '13px',
                      fontFamily: 'monospace',
                      color: 'var(--hc-text)',
                      overflow: 'hidden',
                      textOverflow: 'ellipsis',
                      whiteSpace: 'nowrap',
                    }}
                  >
                    {file.filename}
                  </span>
                  <span style={{ fontSize: '12px', flexShrink: 0 }}>
                    <span style={{ color: 'var(--hc-success, #16a34a)' }}>+{file.additions}</span>{' '}
                    <span style={{ color: 'var(--hc-danger)' }}>−{file.deletions}</span>
                  </span>
                </button>
                {expanded === file.filename && (
                  <FileDiffView
                    fileDiff={fileDiffs[file.filename]}
                    hunks={file.hunks}
                  />
                )}
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}

function FileDiffView({
  fileDiff,
  hunks,
}: {
  fileDiff: SegmentFileDiff | 'loading' | undefined;
  hunks: DiffHunk[];
}) {
  if (!fileDiff || fileDiff === 'loading') {
    return (
      <div style={{ padding: '12px 32px', fontSize: '12px', color: 'var(--hc-text-subtle)' }}>
        Loading segment diff…
      </div>
    );
  }

  if (fileDiff.segments.length > 0) {
    return (
      <div style={{ padding: '8px 16px 16px 40px' }}>
        {fileDiff.segments.map((seg) => (
          <SegmentDiffRow key={`${seg.index}-${seg.change_type}`} segment={seg} />
        ))}
      </div>
    );
  }

  if (fileDiff.raw_diff) {
    return (
      <pre
        style={{
          margin: '0 16px 16px 40px',
          padding: '12px',
          fontSize: '12px',
          fontFamily: 'monospace',
          backgroundColor: 'var(--hc-bg-subtle)',
          border: '1px solid var(--hc-border)',
          borderRadius: '6px',
          overflowX: 'auto',
          color: 'var(--hc-text)',
        }}
      >
        {fileDiff.raw_diff}
      </pre>
    );
  }

  // No segment or raw diff — render the line hunks from git_compare.
  if (hunks.length > 0) {
    return (
      <pre
        style={{
          margin: '0 16px 16px 40px',
          padding: '12px',
          fontSize: '12px',
          fontFamily: 'monospace',
          backgroundColor: 'var(--hc-bg-subtle)',
          border: '1px solid var(--hc-border)',
          borderRadius: '6px',
          overflowX: 'auto',
          color: 'var(--hc-text)',
        }}
      >
        {hunks.map((hunk, i) => (
          <span key={i}>
            <span style={{ color: 'var(--hc-text-subtlest)' }}>
              {`@@ -${hunk.old_start},${hunk.old_lines} +${hunk.new_start},${hunk.new_lines} @@\n`}
            </span>
            {hunk.lines.map((line, j) => (
              <span
                key={j}
                style={{
                  color:
                    line.line_type === 'addition'
                      ? 'var(--hc-success, #16a34a)'
                      : line.line_type === 'deletion'
                        ? 'var(--hc-danger)'
                        : 'var(--hc-text-subtle)',
                }}
              >
                {line.line_type === 'addition' ? '+' : line.line_type === 'deletion' ? '-' : ' '}
                {line.content}
                {'\n'}
              </span>
            ))}
          </span>
        ))}
      </pre>
    );
  }

  return (
    <div style={{ padding: '12px 32px', fontSize: '12px', color: 'var(--hc-text-subtle)' }}>
      No textual changes to display
    </div>
  );
}

const CHANGE_BADGES: Record<SegmentDiffEntry['change_type'], { label: string; color: string }> = {
  modified: { label: 'modified', color: 'var(--hc-primary)' },
  added: { label: 'added', color: 'var(--hc-success, #16a34a)' },
  deleted: { label: 'deleted', color: 'var(--hc-danger)' },
};

function SegmentDiffRow({ segment }: { segment: SegmentDiffEntry }) {
  const badge = CHANGE_BADGES[segment.change_type];
  // Word diff treats the new target as "current": added chunks are new text,
  // removed chunks are old text.
  const chunks =
    segment.change_type === 'modified'
      ? computeWordDiff(segment.new_target, segment.old_target).source_diff
      : null;

  return (
    <div
      style={{
        padding: '10px 12px',
        marginBottom: '8px',
        backgroundColor: 'var(--hc-bg)',
        border: '1px solid var(--hc-border)',
        borderRadius: '6px',
      }}
    >
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          gap: '8px',
          marginBottom: '6px',
        }}
      >
        <span
          style={{
            fontSize: '10px',
            fontWeight: 700,
            textTransform: 'uppercase',
            color: badge.color,
            backgroundColor: 'var(--hc-bg-subtle)',
            padding: '2px 6px',
            borderRadius: '4px',
          }}
        >
          {badge.label}
        </span>
        {segment.original_id && (
          <code style={{ fontSize: '11px', color: 'var(--hc-text-subtlest)' }}>
            {segment.original_id}
          </code>
        )}
        <span
          style={{
            fontSize: '12px',
            color: 'var(--hc-text-subtle)',
            overflow: 'hidden',
            textOverflow: 'ellipsis',
            whiteSpace: 'nowrap',
          }}
        >
          {segment.source}
        </span>
      </div>

      {segment.change_type !== 'added' && (
        <div
          style={{
            fontSize: '13px',
            lineHeight: 1.5,
            color: 'var(--hc-text)',
            marginBottom: '4px',
          }}
        >
          <span style={{ color: 'var(--hc-text-subtlest)', marginRight: '6px' }}>−</span>
          {chunks
            ? chunks
                .filter((c) => c.type !== 'added')
                .map((c, i) => (
                  <span
                    key={i}
                    style={
                      c.type === 'removed'
                        ? {
                            backgroundColor: 'var(--hc-danger-subtle, rgba(220,38,38,0.15))',
                            color: 'var(--hc-danger)',
                            textDecoration: 'line-through',
                          }
                        : undefined
                    }
                  >
                    {c.text}
                  </span>
                ))
            : segment.old_target}
        </div>
      )}
      {segment.change_type !== 'deleted' && (
        <div style={{ fontSize: '13px', lineHeight: 1.5, color: 'var(--hc-text)' }}>
          <span style={{ color: 'var(--hc-text-subtlest)', marginRight: '6px' }}>+</span>
          {chunks
            ? chunks
                .filter((c) => c.type !== 'removed')
                .map((c, i) => (
                  <span
                    key={i}
                    style={
                      c.type === 'added'
                        ? {
                            backgroundColor: 'var(--hc-success-subtle, rgba(22,163,74,0.15))',
                            color: 'var(--hc-success, #16a34a)',
                          }
                        : undefined
                    }
                  >
                    {c.text}
                  </span>
                ))
            : segment.new_target}
        </div>
      )}
    </div>
  );
}
