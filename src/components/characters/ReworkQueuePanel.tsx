/**
 * Rework Queue Panel
 *
 * Lines queued for rework because the character card they were written against
 * has moved on. The queue is provider-agnostic: marking a request for a human or
 * for AI records who is expected to handle it, and nothing here rewrites a
 * translation.
 */

import { useEffect, useRef, useState } from 'react';
import type { ReworkAssignee, ReworkStatus } from '../../types';
import { useCharacterStore } from '../../stores/characterStore';

interface Props {
  projectId: string;
}

const STATUS_FILTERS: Array<{ id: ReworkStatus | 'all'; label: string }> = [
  { id: 'pending', label: 'Pending' },
  { id: 'in_progress', label: 'In progress' },
  { id: 'done', label: 'Done' },
  { id: 'dismissed', label: 'Dismissed' },
  { id: 'all', label: 'All' },
];

const ASSIGNEES: Array<{ id: ReworkAssignee; label: string }> = [
  { id: 'unassigned', label: 'Unassigned' },
  { id: 'human', label: 'Human' },
  { id: 'ai', label: 'AI' },
];

export function ReworkQueuePanel({ projectId }: Props) {
  const { reworkRequests, cards, loadReworkRequests, updateReworkRequest } =
    useCharacterStore();
  const [filter, setFilter] = useState<ReworkStatus | 'all'>('pending');
  const ownerGeneration = useRef(0);

  useEffect(() => {
    const generation = ++ownerGeneration.current;
    void loadReworkRequests(projectId, filter === 'all' ? undefined : filter);
    return () => {
      if (ownerGeneration.current === generation) ownerGeneration.current += 1;
    };
  }, [projectId, filter, loadReworkRequests]);

  const cardName = (cardId: string) =>
    cards.find((c) => c.id === cardId)?.data.name ?? 'Unknown character';

  const visibleRequests = reworkRequests.filter(
    (request) => filter === 'all' || request.status === filter
  );

  const updateAndRefresh = async (
    requestId: string,
    patch: Partial<{ status: ReworkStatus; assignee: ReworkAssignee }>
  ) => {
    const generation = ownerGeneration.current;
    await updateReworkRequest(requestId, patch);
    if (ownerGeneration.current !== generation) return;
    await loadReworkRequests(projectId, filter === 'all' ? undefined : filter);
  };

  return (
    <div style={{ flex: 1, overflowY: 'auto', padding: '16px 24px' }}>
      <div style={{ display: 'flex', gap: '4px', marginBottom: '16px' }}>
        {STATUS_FILTERS.map(({ id, label }) => (
          <button
            key={id}
            onClick={() => setFilter(id)}
            style={{
              padding: '6px 12px',
              fontSize: '12px',
              borderRadius: '999px',
              cursor: 'pointer',
              border: `1px solid ${filter === id ? 'var(--hc-primary)' : 'var(--hc-border)'}`,
              backgroundColor: filter === id ? 'var(--hc-bg-hover)' : 'transparent',
              color: 'var(--hc-text)',
            }}
          >
            {label}
          </button>
        ))}
      </div>

      {visibleRequests.length === 0 ? (
        <div
          style={{
            padding: '32px 0',
            textAlign: 'center',
            fontSize: '13px',
            color: 'var(--hc-text-subtle)',
            lineHeight: 1.6,
          }}
        >
          Nothing queued. Saving a character card offers to queue that
          character&apos;s older lines; only requests you make explicitly land
          here.
        </div>
      ) : (
        visibleRequests.map((request) => (
          <div
            key={request.id}
            style={{
              padding: '12px 0',
              borderBottom: '1px solid var(--hc-border)',
              display: 'flex',
              gap: '12px',
              alignItems: 'center',
            }}
          >
            <div style={{ flex: 1, minWidth: 0 }}>
              <div style={{ fontSize: '13px', color: 'var(--hc-text)' }}>
                {cardName(request.card_id)} · card revision {request.card_revision}
              </div>
              <div style={{ fontSize: '12px', color: 'var(--hc-text-subtle)' }}>
                Segment {request.segment_id.slice(0, 8)} · queued{' '}
                {new Date(request.created_at).toLocaleString()}
                {request.note ? ` · ${request.note}` : ''}
              </div>
            </div>

            <select
              value={request.assignee}
              onChange={(e) =>
                updateAndRefresh(
                  request.id,
                  { assignee: e.target.value as ReworkAssignee }
                )
              }
              style={{
                padding: '6px 8px',
                backgroundColor: 'var(--hc-bg-input)',
                border: '1px solid var(--hc-border)',
                borderRadius: '4px',
                fontSize: '12px',
                color: 'var(--hc-text)',
              }}
            >
              {ASSIGNEES.map(({ id, label }) => (
                <option key={id} value={id}>
                  {label}
                </option>
              ))}
            </select>

            <select
              value={request.status}
              onChange={(e) =>
                updateAndRefresh(
                  request.id,
                  { status: e.target.value as ReworkStatus }
                )
              }
              style={{
                padding: '6px 8px',
                backgroundColor: 'var(--hc-bg-input)',
                border: '1px solid var(--hc-border)',
                borderRadius: '4px',
                fontSize: '12px',
                color: 'var(--hc-text)',
              }}
            >
              <option value="pending">Pending</option>
              <option value="in_progress">In progress</option>
              <option value="done">Done</option>
              <option value="dismissed">Dismissed</option>
            </select>
          </div>
        ))
      )}
    </div>
  );
}
