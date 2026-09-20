/**
 * Revision History Panel
 *
 * Each row is a pre-edit snapshot stored in `character_card_revisions`. Rows
 * expand to the full card content at that revision, with fields that differ
 * from the current card marked. Restoring is just a save of the snapshot, so
 * it lands as a new revision — history itself is never rewritten.
 */

import { useState } from 'react';
import type { CharacterCard, CharacterCardData, CharacterCardRevision } from '../../types';
import { useCharacterStore } from '../../stores/characterStore';

interface Props {
  card: CharacterCard;
  revisions: CharacterCardRevision[];
  projectId: string;
}

const FIELD_LABELS: Array<{ key: keyof CharacterCardData; label: string }> = [
  { key: 'name', label: 'Name' },
  { key: 'character_version', label: 'Version' },
  { key: 'creator', label: 'Creator' },
  { key: 'description', label: 'Description' },
  { key: 'personality', label: 'Personality' },
  { key: 'scenario', label: 'Scenario' },
  { key: 'first_mes', label: 'First message' },
  { key: 'mes_example', label: 'Example dialogue' },
  { key: 'system_prompt', label: 'System prompt' },
  { key: 'post_history_instructions', label: 'Post-history instructions' },
  { key: 'creator_notes', label: 'Translator notes' },
  { key: 'tags', label: 'Tags' },
  { key: 'alternate_greetings', label: 'Alternate greetings' },
];

const fieldText = (data: CharacterCardData, key: keyof CharacterCardData): string => {
  const value = data[key];
  if (Array.isArray(value)) return value.join('\n');
  return typeof value === 'string' ? value : '';
};

const changedFieldCount = (snapshot: CharacterCardData, current: CharacterCardData) =>
  FIELD_LABELS.filter(({ key }) => fieldText(snapshot, key) !== fieldText(current, key)).length;

function RevisionSnapshotFields({
  snapshot,
  current,
}: {
  snapshot: CharacterCardData;
  current: CharacterCardData;
}) {
  const rows = FIELD_LABELS.map(({ key, label }) => {
    const snapshotText = fieldText(snapshot, key);
    const currentText = fieldText(current, key);
    const differs = snapshotText !== currentText;
    return { key, label, snapshotText, currentText, differs };
  }).filter(({ snapshotText, differs }) => snapshotText !== '' || differs);

  if (rows.length === 0) {
    return (
      <div style={{ padding: '8px 0', fontSize: '12px', color: 'var(--hc-text-subtle)' }}>
        This snapshot has the same fields as the current card.
      </div>
    );
  }

  return (
    <div style={{ marginTop: '8px', borderTop: '1px solid var(--hc-border)' }}>
      {rows.map(({ key, label, snapshotText, currentText, differs }) => (
        <div
          key={key}
          style={{
            padding: '8px 0',
            borderBottom: '1px solid var(--hc-border)',
            fontSize: '12px',
          }}
        >
          <div style={{ display: 'flex', gap: '8px', alignItems: 'baseline' }}>
            <span
              style={{
                fontSize: '10px',
                fontWeight: 600,
                letterSpacing: '0.05em',
                textTransform: 'uppercase',
                color: 'var(--hc-text-subtle)',
              }}
            >
              {label}
            </span>
            {differs && (
              <span
                style={{
                  fontSize: '10px',
                  padding: '1px 6px',
                  borderRadius: '999px',
                  border: '1px solid var(--hc-warning, var(--hc-border))',
                  color: 'var(--hc-warning, var(--hc-text-subtle))',
                }}
              >
                differs from current
              </span>
            )}
          </div>
          <div
            style={{
              marginTop: '4px',
              whiteSpace: 'pre-wrap',
              overflowWrap: 'anywhere',
              color: 'var(--hc-text)',
            }}
          >
            {snapshotText === '' ? '(empty)' : snapshotText}
          </div>
          {differs && currentText !== '' && (
            <div
              style={{
                marginTop: '4px',
                whiteSpace: 'pre-wrap',
                overflowWrap: 'anywhere',
                color: 'var(--hc-text-subtle)',
              }}
            >
              Currently: {currentText}
            </div>
          )}
        </div>
      ))}
    </div>
  );
}

export function RevisionHistoryPanel({ card, revisions, projectId }: Props) {
  const saveCard = useCharacterStore((state) => state.saveCard);
  const [restoringRevision, setRestoringRevision] = useState<number | null>(null);
  const [restoreError, setRestoreError] = useState<string | null>(null);

  const handleRestore = async (revision: CharacterCardRevision) => {
    if (!window.confirm(
      `Restore revision ${revision.revision}? The card's current content is replaced by this snapshot and saved as a new revision — nothing in the history is deleted.`
    )) {
      return;
    }
    setRestoreError(null);
    setRestoringRevision(revision.revision);
    try {
      const result = await saveCard(
        card.id,
        revision.data,
        card.avatar_path ?? null,
        `Restored revision ${revision.revision}`,
        projectId
      );
      if (result === null) setRestoreError('Restore failed — the card was not changed.');
    } finally {
      setRestoringRevision(null);
    }
  };

  if (revisions.length === 0) {
    return (
      <div
        style={{
          padding: '32px 0',
          textAlign: 'center',
          color: 'var(--hc-text-subtle)',
          fontSize: '13px',
        }}
      >
        No revisions recorded yet.
      </div>
    );
  }

  return (
    <div>
      {restoreError && (
        <div
          role="alert"
          style={{
            marginBottom: '12px',
            padding: '8px 10px',
            fontSize: '12px',
            color: 'var(--hc-red-700)',
            border: '1px solid var(--hc-red-400)',
            borderRadius: '4px',
          }}
        >
          {restoreError}
        </div>
      )}
      {revisions.map((revision) => {
        const isCurrent = revision.revision === card.revision;
        const differsBy = changedFieldCount(revision.data, card.data);
        return (
          <div
            key={revision.revision}
            style={{
              padding: '12px 0',
              borderBottom: '1px solid var(--hc-border)',
            }}
          >
            <div style={{ fontSize: '13px', color: 'var(--hc-text)', fontWeight: 500 }}>
              Revision {revision.revision}
              {isCurrent ? ' (current)' : ''}
            </div>
            <div style={{ fontSize: '12px', color: 'var(--hc-text-subtle)' }}>
              {new Date(revision.created_at).toLocaleString()}
              {revision.note ? ` · ${revision.note}` : ''}
              {!isCurrent && differsBy > 0
                ? ` · differs in ${differsBy} field${differsBy === 1 ? '' : 's'}`
                : ''}
            </div>
            <details style={{ marginTop: '8px' }}>
              <summary
                style={{ fontSize: '12px', color: 'var(--hc-primary)', cursor: 'pointer' }}
              >
                View snapshot
              </summary>
              <RevisionSnapshotFields snapshot={revision.data} current={card.data} />
            </details>
            {!isCurrent && (
              <button
                className="btn btn-secondary"
                style={{ marginTop: '8px', fontSize: '12px' }}
                disabled={restoringRevision !== null}
                onClick={() => void handleRestore(revision)}
              >
                {restoringRevision === revision.revision
                  ? 'Restoring…'
                  : `Restore revision ${revision.revision}`}
              </button>
            )}
          </div>
        );
      })}
    </div>
  );
}
