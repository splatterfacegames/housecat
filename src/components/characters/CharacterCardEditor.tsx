/**
 * Character Card Editor
 *
 * Edits the SillyTavern fields of a card. Saving records a revision and, when
 * the character already has translated lines older than it, surfaces an opt-in
 * rework prompt — it never rewrites or retranslates anything by itself.
 */

import { useEffect, useMemo, useRef, useState } from 'react';
import type { CharacterCard, CharacterCardData } from '../../types';
import { useCharacterStore } from '../../stores/characterStore';
import { openDialog, saveDialog } from '../../lib/tauri';
import { StaleLinesPrompt } from './StaleLinesPrompt';

interface Props {
  card: CharacterCard;
  projectId: string;
}

type SaveToken = symbol;

const inputStyle: React.CSSProperties = {
  width: '100%',
  padding: '8px 10px',
  backgroundColor: 'var(--hc-bg-input)',
  border: '1px solid var(--hc-border)',
  borderRadius: '4px',
  fontSize: '13px',
  color: 'var(--hc-text)',
  outline: 'none',
  fontFamily: 'inherit',
};

const labelStyle: React.CSSProperties = {
  display: 'block',
  fontSize: '11px',
  fontWeight: 600,
  letterSpacing: '0.05em',
  textTransform: 'uppercase',
  color: 'var(--hc-text-subtle)',
  marginBottom: '4px',
};

function Field({
  label,
  hint,
  children,
}: {
  label: string;
  hint?: string;
  children: React.ReactNode;
}) {
  return (
    <div style={{ marginBottom: '16px' }}>
      <label style={labelStyle}>{label}</label>
      {children}
      {hint && (
        <div style={{ fontSize: '11px', color: 'var(--hc-text-subtle)', marginTop: '4px' }}>
          {hint}
        </div>
      )}
    </div>
  );
}

export function CharacterCardEditor({ card, projectId }: Props) {
  const {
    saveCard,
    deleteCard,
    exportCard,
    isSaving,
    revisions,
    pendingStaleCount,
    queuedReworkCount,
    dismissStalePrompt,
  } = useCharacterStore();

  const [draft, setDraft] = useState<CharacterCardData>(card.data);
  const [avatarPath, setAvatarPath] = useState<string | null>(card.avatar_path ?? null);
  const [tagsText, setTagsText] = useState(card.data.tags.join(', '));
  const [note, setNote] = useState('');
  const [status, setStatus] = useState<string | null>(null);
  const saveOperation = useRef<SaveToken>(Symbol('character-card-editor'));
  const inputGeneration = useRef(0);
  const pendingSave = useRef<{
    operation: SaveToken;
    cardId: string;
    projectId: string;
  } | null>(null);
  const committedSave = useRef<{
    operation: SaveToken;
    cardId: string;
    projectId: string;
    revision: number;
    inputGeneration: number;
  } | null>(null);
  const editorIdentity = `${projectId}:${card.id}`;
  const cardSnapshotIdentity = `${projectId}:${card.id}:${card.revision}`;
  const previousEditorIdentity = useRef(editorIdentity);
  const previousCardSnapshotIdentity = useRef(cardSnapshotIdentity);
  if (previousEditorIdentity.current !== editorIdentity) {
    previousEditorIdentity.current = editorIdentity;
    saveOperation.current = Symbol('character-card-editor-replaced');
    inputGeneration.current += 1;
    pendingSave.current = null;
    committedSave.current = null;
  }
  const isOwnerCard = card.project_id === projectId;

  useEffect(() => {
    // Deserialization can replace the card object without changing the
    // logical snapshot. Only a project/card/revision change is authoritative
    // enough to reset local inputs; matching save ownership and newer input
    // are handled below when a genuinely newer revision arrives.
    if (previousCardSnapshotIdentity.current === cardSnapshotIdentity) return;
    previousCardSnapshotIdentity.current = cardSnapshotIdentity;
    const pending = pendingSave.current;
    if (
      pending?.operation === saveOperation.current &&
      pending.cardId === card.id &&
      pending.projectId === projectId
    ) {
      return;
    }
    const commit = committedSave.current;
    const isOwnCommit =
      commit?.operation === saveOperation.current &&
      commit.cardId === card.id &&
      commit.projectId === projectId &&
      commit.revision === card.revision;
    const hasNewInput = isOwnCommit && inputGeneration.current !== commit.inputGeneration;
    if (!hasNewInput) {
      setDraft(card.data);
      setAvatarPath(card.avatar_path ?? null);
      setTagsText(card.data.tags.join(', '));
    }
    if (!isOwnCommit) {
      setNote('');
      setStatus(null);
    }
    if (isOwnCommit) committedSave.current = null;
  }, [projectId, cardSnapshotIdentity, card.id, card.revision, card.data, card.avatar_path]);

  const tags = useMemo(
    () =>
      tagsText
        .split(',')
        .map((tag) => tag.trim())
        .filter(Boolean),
    [tagsText]
  );

  const nextData: CharacterCardData = useMemo(
    () => ({ ...draft, tags }),
    [draft, tags]
  );

  const isDirty =
    JSON.stringify(nextData) !== JSON.stringify(card.data) ||
    (avatarPath ?? null) !== (card.avatar_path ?? null);

  const canSave = draft.name.trim().length > 0 && isDirty && !isSaving;

  const markInputChanged = () => {
    inputGeneration.current += 1;
  };

  const set = <K extends keyof CharacterCardData>(key: K, value: CharacterCardData[K]) => {
    markInputChanged();
    setDraft((prev) => ({ ...prev, [key]: value }));
  };

  const handleSave = async () => {
    if (!canSave) return;
    const operation = Symbol('character-card-save');
    saveOperation.current = operation;
    const inputAtStart = inputGeneration.current;
    pendingSave.current = {
      operation,
      cardId: card.id,
      projectId,
    };
    committedSave.current = null;
    setStatus(null);
    const result = await saveCard(
      card.id,
      nextData,
      avatarPath,
      note.trim() || undefined,
      projectId
    );
    if (pendingSave.current?.operation === operation) pendingSave.current = null;
    if (operation !== saveOperation.current) return;
    const currentState = useCharacterStore.getState();
    const currentCard = currentState.cards.find((value) => value.id === card.id);
    const currentProjectMatches =
      currentState.activeProjectId === null || currentState.activeProjectId === projectId;
    const currentSelectionMatches =
      currentState.selectedCardId === null || currentState.selectedCardId === card.id;
    if (result === null) {
      if (!currentProjectMatches || !currentSelectionMatches || !currentCard) {
        committedSave.current = null;
        return;
      }
      committedSave.current = null;
      setStatus('Save failed. Your changes are still here.');
      return;
    }

    if (
      !currentProjectMatches ||
      !currentSelectionMatches ||
      !currentCard ||
      currentCard.revision !== result.card.revision
    ) {
      committedSave.current = null;
      return;
    }

    committedSave.current = {
      operation,
      cardId: result.card.id,
      projectId,
      revision: result.card.revision,
      inputGeneration: inputAtStart,
    };
    if (inputGeneration.current !== inputAtStart) {
      return;
    }
    const stale = result.stale_segment_count;
    setNote('');
    setStatus(
      stale === null
        ? 'Saved. Existing lines could not be checked.'
        : stale === 0
        ? 'Saved. No existing lines predate this revision.'
        : `Saved as revision ${result.card.revision}.`
    );
  };

  const handlePickAvatar = async () => {
    const selected = await openDialog({
      multiple: false,
      title: 'Choose an avatar image',
      filters: [{ name: 'Images', extensions: ['png', 'jpg', 'jpeg', 'webp', 'gif'] }],
    });
    if (typeof selected === 'string') {
      markInputChanged();
      setAvatarPath(selected);
    }
  };

  const handleExport = async (extension: 'json' | 'png') => {
    const selected = await saveDialog({
      title: 'Export character card',
      defaultPath: `${draft.name || 'character'}.${extension}`,
      filters: [{ name: extension.toUpperCase(), extensions: [extension] }],
    });
    if (!selected) return;
    const written = await exportCard(card.id, selected, 'v3');
    if (written) setStatus(`Exported to ${written}`);
  };

  const handleDelete = async () => {
    const confirmation = isOwnerCard
      ? `Delete the card for ${card.data.name} globally? The card, revisions, rework requests, speaker mappings, and links in every project will be deleted.`
      : `Remove the card for ${card.data.name} from this project? The shared card will remain available in its owning project and other linked projects.`;
    if (!window.confirm(confirmation)) {
      return;
    }
    await deleteCard(card.id, projectId, isOwnerCard ? 'global' : 'unlink');
  };

  const greetingCount = draft.alternate_greetings.length;
  const avatarIsPng = !avatarPath || /\.png$/i.test(avatarPath);

  return (
    <div style={{ flex: 1, overflowY: 'auto', padding: '20px 24px' }}>
      {pendingStaleCount !== null && (
        <StaleLinesPrompt card={card} count={pendingStaleCount} projectId={projectId} />
      )}
      {pendingStaleCount === null && queuedReworkCount !== null && (
        <div style={{ marginBottom: '16px', padding: '12px 14px', borderRadius: '4px', fontSize: '13px', border: '1px solid var(--hc-border)', backgroundColor: 'var(--hc-bg-hover)', color: 'var(--hc-text)' }}>
          Queued {queuedReworkCount} line{queuedReworkCount === 1 ? '' : 's'} for rework. The translations are unchanged.
          <button onClick={dismissStalePrompt} className="btn btn-secondary" style={{ marginLeft: '12px' }}>Dismiss</button>
        </div>
      )}

      {status && (
        <div
          style={{
            marginBottom: '16px',
            padding: '10px 12px',
            borderRadius: '4px',
            fontSize: '13px',
            backgroundColor: 'var(--hc-bg-hover)',
            color: 'var(--hc-text)',
            border: '1px solid var(--hc-border)',
          }}
        >
          {status}
        </div>
      )}

      <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: '0 16px' }}>
        <Field label="Name">
          <input
            type="text"
            value={draft.name}
            onChange={(e) => set('name', e.target.value)}
            style={inputStyle}
            placeholder="INES"
          />
        </Field>
        <Field label="Character version">
          <input
            type="text"
            value={draft.character_version}
            onChange={(e) => set('character_version', e.target.value)}
            style={inputStyle}
            placeholder="1.0"
          />
        </Field>
        <Field label="Creator">
          <input
            type="text"
            value={draft.creator}
            onChange={(e) => set('creator', e.target.value)}
            style={inputStyle}
          />
        </Field>
        <Field label="Tags" hint="Comma separated">
          <input
            type="text"
            value={tagsText}
            onChange={(e) => {
              markInputChanged();
              setTagsText(e.target.value);
            }}
            style={inputStyle}
            placeholder="protagonist, deadpan"
          />
        </Field>
      </div>

      <Field label="Avatar" hint="Used for the card preview and for PNG export">
        <div style={{ display: 'flex', gap: '8px', alignItems: 'center' }}>
          <input type="text" value={avatarPath ?? ''} readOnly style={inputStyle} />
          <button onClick={handlePickAvatar} className="btn btn-secondary">
            Choose…
          </button>
            {avatarPath && (
              <button
                onClick={() => {
                  markInputChanged();
                  setAvatarPath(null);
                }}
                className="btn btn-secondary"
              >
                Clear
              </button>
            )}
        </div>
      </Field>

      <Field label="Description" hint="Who they are — the core of the voice reference">
        <textarea
          value={draft.description}
          onChange={(e) => set('description', e.target.value)}
          rows={5}
          style={{ ...inputStyle, resize: 'vertical', lineHeight: 1.5 }}
        />
      </Field>

      <Field label="Personality">
        <textarea
          value={draft.personality}
          onChange={(e) => set('personality', e.target.value)}
          rows={3}
          style={{ ...inputStyle, resize: 'vertical', lineHeight: 1.5 }}
        />
      </Field>

      <Field label="Scenario">
        <textarea
          value={draft.scenario}
          onChange={(e) => set('scenario', e.target.value)}
          rows={3}
          style={{ ...inputStyle, resize: 'vertical', lineHeight: 1.5 }}
        />
      </Field>

      <Field label="First message">
        <textarea
          value={draft.first_mes}
          onChange={(e) => set('first_mes', e.target.value)}
          rows={3}
          style={{ ...inputStyle, resize: 'vertical', lineHeight: 1.5 }}
        />
      </Field>

      <Field
        label={`Alternate greetings (${greetingCount})`}
        hint="Extra openers carried through SillyTavern import/export"
      >
        {draft.alternate_greetings.map((greeting, idx) => (
          <div key={idx} style={{ display: 'flex', gap: '8px', marginBottom: '8px' }}>
            <textarea
              value={greeting}
              onChange={(e) =>
                set(
                  'alternate_greetings',
                  draft.alternate_greetings.map((g, i) => (i === idx ? e.target.value : g))
                )
              }
              rows={2}
              style={{ ...inputStyle, resize: 'vertical', lineHeight: 1.5 }}
            />
            <button
              className="btn btn-secondary"
              onClick={() =>
                set(
                  'alternate_greetings',
                  draft.alternate_greetings.filter((_, i) => i !== idx)
                )
              }
            >
              Remove
            </button>
          </div>
        ))}
        <button
          className="btn btn-secondary"
          onClick={() => set('alternate_greetings', [...draft.alternate_greetings, ''])}
        >
          Add greeting
        </button>
      </Field>

      <Field
        label="Example dialogue"
        hint="Lines in the character's voice; {{char}} and {{user}} are substituted in the preview"
      >
        <textarea
          value={draft.mes_example}
          onChange={(e) => set('mes_example', e.target.value)}
          rows={6}
          style={{ ...inputStyle, resize: 'vertical', lineHeight: 1.5, fontFamily: 'var(--hc-font-mono, monospace)' }}
        />
      </Field>

      <Field label="System prompt" hint="Prepended when this character's lines go to an AI">
        <textarea
          value={draft.system_prompt}
          onChange={(e) => set('system_prompt', e.target.value)}
          rows={3}
          style={{ ...inputStyle, resize: 'vertical', lineHeight: 1.5 }}
        />
      </Field>

      <Field label="Post-history instructions">
        <textarea
          value={draft.post_history_instructions}
          onChange={(e) => set('post_history_instructions', e.target.value)}
          rows={2}
          style={{ ...inputStyle, resize: 'vertical', lineHeight: 1.5 }}
        />
      </Field>

      <Field label="Translator notes" hint="Kept in the card's creator_notes field">
        <textarea
          value={draft.creator_notes}
          onChange={(e) => set('creator_notes', e.target.value)}
          rows={3}
          style={{ ...inputStyle, resize: 'vertical', lineHeight: 1.5 }}
        />
      </Field>

      {draft.character_book?.entries?.length ? (
        <Field
          label={`Lorebook (${draft.character_book.entries.length})`}
          hint="Read-only here — the entries travel with the card through save and SillyTavern export unchanged"
        >
          <div
            style={{
              border: '1px solid var(--hc-border)',
              borderRadius: '4px',
              backgroundColor: 'var(--hc-bg-input)',
              padding: '2px 10px',
            }}
          >
            {draft.character_book.entries.map((entry, index) => (
              <details key={index} style={{ padding: '6px 0' }}>
                <summary
                  title={`Insertion order: ${entry.insertion_order}`}
                  style={{ cursor: 'pointer', fontSize: '13px', color: 'var(--hc-text)' }}
                >
                  {entry.keys.join(', ') || `Entry ${index + 1}`}
                  {entry.enabled ? '' : ' (disabled)'}
                </summary>
                <div
                  style={{
                    padding: '6px 0 2px',
                    fontSize: '13px',
                    lineHeight: 1.6,
                    whiteSpace: 'pre-wrap',
                    color: 'var(--hc-text)',
                  }}
                >
                  {entry.content}
                </div>
              </details>
            ))}
          </div>
        </Field>
      ) : null}

      <Field label="Revision note" hint="Optional; stored with the revision snapshot">
        <input
          type="text"
          value={note}
          onChange={(e) => {
            markInputChanged();
            setNote(e.target.value);
          }}
          style={inputStyle}
          placeholder="Softened her formality"
        />
      </Field>

      <div
        style={{
          display: 'flex',
          gap: '8px',
          alignItems: 'center',
          padding: '16px 0',
          borderTop: '1px solid var(--hc-border)',
          position: 'sticky',
          bottom: 0,
          backgroundColor: 'var(--hc-bg-page)',
        }}
      >
        <button
          onClick={handleSave}
          disabled={!canSave}
          className="btn btn-primary"
          style={{ opacity: canSave ? 1 : 0.5 }}
        >
          {isSaving ? 'Saving…' : 'Save card'}
        </button>
        <span style={{ fontSize: '12px', color: 'var(--hc-text-subtle)' }}>
          {isDirty ? 'Unsaved changes' : `Revision ${card.revision}`}
          {revisions.length > 0 && ` · ${revisions.length} snapshot${revisions.length === 1 ? '' : 's'}`}
        </span>
        <div style={{ flex: 1 }} />
        <button onClick={() => handleExport('json')} className="btn btn-secondary">
          Export JSON
        </button>
        <button
          onClick={() => handleExport('png')}
          className="btn btn-secondary"
          disabled={!avatarPath || !avatarIsPng}
          title={!avatarPath ? 'A PNG card needs an avatar image' : avatarIsPng ? 'Embed the card in its avatar PNG' : 'PNG export requires a PNG avatar'}
          style={{ opacity: avatarPath && avatarIsPng ? 1 : 0.5 }}
        >
          Export PNG
        </button>
        <button onClick={handleDelete} className="btn btn-secondary">
          {isOwnerCard ? 'Delete globally' : 'Remove from this project'}
        </button>
      </div>
    </div>
  );
}
