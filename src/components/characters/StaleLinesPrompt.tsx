/**
 * Opt-in rework prompt
 *
 * Shown after a card is saved when the character already has translated lines
 * from an older revision. Nothing happens unless the translator asks for it:
 * the action only queues the chosen lines for rework, leaving the translations
 * and their review state untouched. Who does the rework — a human or an AI — is
 * decided when the queue is worked, not here.
 */

import { useEffect, useRef, useState } from 'react';
import type { CharacterCard } from '../../types';
import { useCharacterStore } from '../../stores/characterStore';

interface Props {
  card: CharacterCard;
  count: number;
  projectId: string;
}

/** Keeps selected line IDs scoped to the prompt's card revision and project. */
export function useStalePromptSelection(
  cardId: string,
  revision: number,
  projectId: string
) {
  const [selected, setSelected] = useState<Set<string>>(new Set());

  useEffect(() => {
    setSelected(new Set());
  }, [cardId, revision, projectId]);

  return [selected, setSelected] as const;
}

export function StaleLinesPrompt({ card, count, projectId }: Props) {
  const {
    staleSegments,
    loadStaleSegments,
    requestRework,
    dismissStalePrompt,
  } = useCharacterStore();
  const [expanded, setExpanded] = useState(false);
  const [selected, setSelected] = useStalePromptSelection(card.id, card.revision, projectId);
  const [queued, setQueued] = useState<number | null>(null);
  const [note, setNote] = useState('');
  const interactionGeneration = useRef(0);

  useEffect(() => {
    interactionGeneration.current += 1;
    setExpanded(false);
    setQueued(null);
    setNote('');
  }, [card.id, card.revision, projectId]);

  const handleReview = async () => {
    const generation = ++interactionGeneration.current;
    await loadStaleSegments(card.id, projectId);
    if (interactionGeneration.current !== generation) return;
    const segments = useCharacterStore.getState().staleSegments;
    setSelected(new Set(segments.map((s) => s.segment_id)));
    setExpanded(true);
  };

  const toggle = (segmentId: string) => {
    setSelected((prev) => {
      const next = new Set(prev);
      if (next.has(segmentId)) next.delete(segmentId);
      else next.add(segmentId);
      return next;
    });
  };

  const handleQueue = async () => {
    const generation = ++interactionGeneration.current;
    const result = await requestRework(
      card.id,
      [...selected],
      note.trim() || undefined,
      projectId
    );
    if (interactionGeneration.current !== generation) return;
    if (result !== null) setQueued(result);
  };

  const handleDismiss = () => {
    interactionGeneration.current += 1;
    dismissStalePrompt();
  };

  if (queued !== null) {
    return (
      <div
        style={{
          marginBottom: '16px',
          padding: '12px 14px',
          borderRadius: '4px',
          fontSize: '13px',
          border: '1px solid var(--hc-border)',
          backgroundColor: 'var(--hc-bg-hover)',
          color: 'var(--hc-text)',
        }}
      >
        Queued {queued} line{queued === 1 ? '' : 's'} for rework. The translations are
        unchanged — pick the queue up from the Rework tab when you decide who
        handles it.
      </div>
    );
  }

  return (
    <div
      style={{
        marginBottom: '16px',
        padding: '14px',
        borderRadius: '4px',
        border: '1px solid var(--hc-warning, var(--hc-border))',
        backgroundColor: 'var(--hc-warning-subtle, var(--hc-bg-hover))',
      }}
    >
      <div style={{ fontSize: '13px', color: 'var(--hc-text)', marginBottom: '4px' }}>
        <strong>
          {count} line{count === 1 ? '' : 's'} use an older character-card revision.
        </strong>
      </div>
      <div style={{ fontSize: '12px', color: 'var(--hc-text-subtle)', marginBottom: '10px' }}>
        Nothing has been changed. You can queue those lines for rework, or leave
        them as they are.
      </div>

      {!expanded ? (
        <div style={{ display: 'flex', gap: '8px' }}>
          <button onClick={handleReview} className="btn btn-primary">
            Review affected lines
          </button>
          <button onClick={handleDismiss} className="btn btn-secondary">
            Leave them alone
          </button>
        </div>
      ) : (
        <>
          <div
            style={{
              maxHeight: '220px',
              overflowY: 'auto',
              border: '1px solid var(--hc-border)',
              borderRadius: '4px',
              backgroundColor: 'var(--hc-bg-card)',
              marginBottom: '10px',
            }}
          >
            {staleSegments.length === 0 ? (
              <div
                style={{
                  padding: '16px',
                  fontSize: '12px',
                  color: 'var(--hc-text-subtle)',
                  textAlign: 'center',
                }}
              >
                No affected lines found.
              </div>
            ) : (
              staleSegments.map((segment) => (
                <label
                  key={segment.segment_id}
                  style={{
                    display: 'flex',
                    gap: '10px',
                    alignItems: 'flex-start',
                    padding: '8px 10px',
                    borderBottom: '1px solid var(--hc-border)',
                    fontSize: '12px',
                    color: 'var(--hc-text)',
                    cursor: 'pointer',
                  }}
                >
                  <input
                    type="checkbox"
                    checked={selected.has(segment.segment_id)}
                    onChange={() => toggle(segment.segment_id)}
                    style={{ marginTop: '2px' }}
                  />
                  <span style={{ minWidth: '40px', color: 'var(--hc-text-subtle)' }}>
                    #{segment.index + 1}
                  </span>
                  <span style={{ flex: 1 }}>
                    <div style={{ color: 'var(--hc-text-subtle)' }}>{segment.source}</div>
                    <div>{segment.target}</div>
                  </span>
                </label>
              ))
            )}
          </div>

          <input
            type="text"
            value={note}
            onChange={(e) => setNote(e.target.value)}
            placeholder="Why this rework is needed (optional)"
            style={{
              width: '100%',
              padding: '8px 10px',
              marginBottom: '10px',
              backgroundColor: 'var(--hc-bg-input)',
              border: '1px solid var(--hc-border)',
              borderRadius: '4px',
              fontSize: '13px',
              color: 'var(--hc-text)',
              outline: 'none',
            }}
          />

          <div style={{ display: 'flex', gap: '8px', alignItems: 'center' }}>
            <button
              onClick={handleQueue}
              disabled={selected.size === 0}
              className="btn btn-primary"
              style={{ opacity: selected.size === 0 ? 0.5 : 1 }}
            >
              Request rework for {selected.size} line{selected.size === 1 ? '' : 's'}
            </button>
            <button onClick={handleDismiss} className="btn btn-secondary">
              Cancel
            </button>
          </div>
        </>
      )}
    </div>
  );
}
