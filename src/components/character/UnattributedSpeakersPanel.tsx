/**
 * Unattributed Speakers — the work queue
 *
 * Every raw speaker tag in the project that no alias resolves, with how often
 * it occurs. Mapping a tag writes a `character_aliases` row and re-runs
 * resolution, which stamps `speaker_id` onto every segment carrying that tag.
 *
 * The rule this panel enforces by omission: **a character is never created from
 * a tag.** There is no "create character from tag" button, because the tag
 * `???` is not a character and `Voice 2` is not a character, and a library full
 * of auto-created ghosts is worse than a work queue. Pick an existing
 * character, or go and make the right one first.
 */

import { useEffect, useMemo, useState } from 'react';
import { useVoiceStore } from '../../stores/voiceStore';
import { toast } from '../ui/Toast';
import { Button } from '../ui/Button';
import { Select } from '../ui/Select';
import { Checkbox } from '../ui/Checkbox';

import {
  UserRoundSearch as PersonSearchOutlinedIcon,
  RefreshCw as RefreshOutlinedIcon,
  Check as CheckOutlinedIcon,
} from 'lucide-react';

export function UnattributedSpeakersPanel() {
  const unattributed = useVoiceStore((s) => s.unattributed);
  const characters = useVoiceStore((s) => s.characters);
  const isLoading = useVoiceStore((s) => s.isLoading);
  const loadUnattributed = useVoiceStore((s) => s.loadUnattributed);
  const mapSpeakerToCharacter = useVoiceStore((s) => s.mapSpeakerToCharacter);

  /** Which character each pending tag will be mapped to. */
  const [selection, setSelection] = useState<Record<string, string>>({});
  const [projectOnly, setProjectOnly] = useState(true);
  const [busyTag, setBusyTag] = useState<string | null>(null);

  useEffect(() => {
    void loadUnattributed();
  }, [loadUnattributed]);

  // Loudest tags first: mapping the 400-line speaker is worth more than the
  // one-off.
  const queue = useMemo(
    () =>
      [...unattributed].sort(
        (a, b) => b.count - a.count || a.speaker_raw.localeCompare(b.speaker_raw)
      ),
    [unattributed]
  );

  const totalSegments = queue.reduce((sum, item) => sum + item.count, 0);

  const handleMap = async (alias: string) => {
    const characterId = selection[alias];
    if (!characterId) return;

    setBusyTag(alias);
    try {
      const result = await mapSpeakerToCharacter({ alias, characterId, projectOnly });
      setSelection((prev) => {
        const next = { ...prev };
        delete next[alias];
        return next;
      });
      toast.success(
        `${result.segments_resolved} segment${result.segments_resolved === 1 ? '' : 's'} attributed; ` +
          `${result.unresolved.length} tag${result.unresolved.length === 1 ? '' : 's'} still unmapped.`,
        { title: `Mapped “${alias}”` }
      );
    } catch (err) {
      toast.error(err instanceof Error ? err.message : 'Failed to map speaker tag');
    } finally {
      setBusyTag(null);
    }
  };

  return (
    <div style={{ display: 'flex', flexDirection: 'column', height: '100%' }}>
      {/* Header */}
      <div
        style={{
          display: 'flex',
          alignItems: 'center',
          gap: '12px',
          padding: '12px 16px',
          borderBottom: '1px solid var(--hc-border)',
        }}
      >
        <PersonSearchOutlinedIcon aria-hidden="true" size={20} style={{ flexShrink: 0, color: 'var(--hc-primary)' }} />
        <div style={{ flex: 1, minWidth: 0 }}>
          <div style={{ fontSize: '14px', fontWeight: 600, color: 'var(--hc-text)' }}>
            {queue.length} unattributed speaker tag{queue.length === 1 ? '' : 's'}
          </div>
          <div style={{ fontSize: '12px', color: 'var(--hc-text-subtle)' }}>
            across {totalSegments} segment{totalSegments === 1 ? '' : 's'}
          </div>
        </div>
        <Button
          type="button"
          variant="ghost"
          onClick={() => void loadUnattributed()}
          disabled={isLoading}
          title="Re-read the work queue"
        >
          <RefreshOutlinedIcon aria-hidden="true" size={16} style={{ flexShrink: 0 }} />
          Refresh
        </Button>
      </div>

      {/* Alias scope */}
      <label
        style={{
          display: 'flex',
          alignItems: 'center',
          gap: '8px',
          padding: '10px 16px',
          fontSize: '12px',
          color: 'var(--hc-text-subtle)',
          borderBottom: '1px solid var(--hc-border)',
          cursor: 'pointer',
        }}
      >
        <Checkbox
          checked={projectOnly}
          onChange={(e) => setProjectOnly(e.target.checked)}
        />
        Scope new aliases to this project only. Uncheck to make them apply in every
        project — useful for a series where the same tag always means the same character.
      </label>

      {/* Queue */}
      <div style={{ flex: 1, overflowY: 'auto' }}>
        {queue.length === 0 ? (
          <div
            style={{
              display: 'flex',
              flexDirection: 'column',
              alignItems: 'center',
              justifyContent: 'center',
              padding: '48px 24px',
              color: 'var(--hc-text-subtle)',
              textAlign: 'center',
            }}
          >
            <CheckOutlinedIcon aria-hidden="true" size={40} style={{ flexShrink: 0, opacity: 0.4, marginBottom: '12px' }} />
            <p style={{ margin: 0, fontSize: '14px' }}>Every speaker tag resolves to a character.</p>
            <p style={{ margin: '6px 0 0', fontSize: '12px' }}>
              Files with no speaker convention produce no tags at all — an empty queue is
              the normal state for them.
            </p>
          </div>
        ) : (
          queue.map((item) => {
            const chosen = selection[item.speaker_raw] ?? '';
            const busy = busyTag === item.speaker_raw;

            return (
              <div
                key={item.speaker_raw}
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: '12px',
                  padding: '10px 16px',
                  borderBottom: '1px solid var(--hc-border)',
                  flexWrap: 'wrap',
                }}
              >
                {/* The tag, verbatim — original script, original casing */}
                <span
                  style={{
                    fontFamily: 'var(--hc-font-mono)',
                    fontSize: '13px',
                    color: 'var(--hc-text)',
                    padding: '2px 8px',
                    border: '1px dashed var(--hc-border-bold)',
                    borderRadius: 'var(--hc-radius-full)',
                    maxWidth: '220px',
                    overflow: 'hidden',
                    textOverflow: 'ellipsis',
                    whiteSpace: 'nowrap',
                  }}
                  title={item.speaker_raw}
                >
                  {item.speaker_raw}
                </span>

                <span
                  style={{
                    fontSize: '12px',
                    color: 'var(--hc-text-subtle)',
                    minWidth: '80px',
                  }}
                >
                  {item.count} segment{item.count === 1 ? '' : 's'}
                </span>

                <div style={{ flex: 1, minWidth: '180px', maxWidth: '320px' }}>
                <Select
                  fullWidth
                  aria-label={`Character for ${item.speaker_raw}`}
                  placeholder="Map to character…"
                  options={characters.map(c => ({ value: c.id, label: `${c.name}${c.is_placeholder ? ' (placeholder)' : ''}` }))}
                  value={chosen}
                  onChange={(value) =>
                    setSelection((prev) => ({ ...prev, [item.speaker_raw]: String(value) }))
                  }
                  disabled={busy}
                />
                </div>

                <Button
                  type="button"
                  variant="primary"
                  disabled={!chosen || busy}
                  onClick={() => void handleMap(item.speaker_raw)}
                  title={
                    chosen
                      ? `Add the alias and re-resolve every segment carrying this tag`
                      : 'Choose a character first'
                  }
                >
                  {busy ? 'Mapping…' : `Map ${item.count}`}
                </Button>
              </div>
            );
          })
        )}
      </div>

      {characters.length === 0 && queue.length > 0 && (
        <div
          style={{
            padding: '12px 16px',
            fontSize: '12px',
            color: 'var(--hc-text-subtle)',
            borderTop: '1px solid var(--hc-border)',
          }}
        >
          No characters in this project yet. Create the characters these tags belong to
          first — tags never become characters on their own.
        </div>
      )}
    </div>
  );
}

export default UnattributedSpeakersPanel;
