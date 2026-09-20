/**
 * SillyTavern-style card preview
 *
 * Renders a card the way a chat frontend would present it, so a translator can
 * sanity-check the voice they are writing to at a glance.
 */

import { useEffect, useState } from 'react';
import type { CharacterCard } from '../../types';
import { characterApi } from '../../lib/api';

interface Props {
  card: CharacterCard;
}

const SECTION_GAP = '16px';

function Section({ title, body }: { title: string; body: string }) {
  if (!body.trim()) return null;
  return (
    <div style={{ marginBottom: SECTION_GAP }}>
      <div
        style={{
          fontSize: '11px',
          fontWeight: 600,
          letterSpacing: '0.06em',
          textTransform: 'uppercase',
          color: 'var(--hc-text-subtle)',
          marginBottom: '4px',
        }}
      >
        {title}
      </div>
      <div
        style={{
          fontSize: '13px',
          lineHeight: 1.6,
          color: 'var(--hc-text)',
          whiteSpace: 'pre-wrap',
        }}
      >
        {body}
      </div>
    </div>
  );
}

/** Render `{{char}}` / `{{user}}` the way a chat frontend would. */
function substitute(text: string, charName: string): string {
  return text
    .replace(/\{\{char\}\}/gi, charName || 'Character')
    .replace(/\{\{user\}\}/gi, 'You');
}

export function CharacterCardPreview({ card }: Props) {
  const { data } = card;
  const [avatarSrc, setAvatarSrc] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    if (!card.avatar_path) {
      setAvatarSrc(null);
      return;
    }
    characterApi
      .readAvatar(card.id, {
        notification: 'silent',
        operation: 'character-avatar-lookup',
        context: { cardId: card.id },
      })
      .then((src) => {
        if (!cancelled) setAvatarSrc(src);
      })
      .catch(() => {
        if (!cancelled) setAvatarSrc(null);
      });
    return () => {
      cancelled = true;
    };
  }, [card.id, card.avatar_path]);

  const initials = (data.name || '?')
    .split(/\s+/)
    .slice(0, 2)
    .map((part) => part.charAt(0).toUpperCase())
    .join('');

  const greeting = substitute(data.first_mes, data.name);

  return (
    <div
      style={{
        maxWidth: '640px',
        margin: '0 auto',
        padding: '24px',
      }}
    >
      <div
        style={{
          borderRadius: '10px',
          border: '1px solid var(--hc-border)',
          backgroundColor: 'var(--hc-bg-card)',
          overflow: 'hidden',
        }}
      >
        <div
          style={{
            display: 'flex',
            gap: '16px',
            alignItems: 'center',
            padding: '20px',
            borderBottom: '1px solid var(--hc-border)',
          }}
        >
          <div
            style={{
              width: '88px',
              height: '88px',
              borderRadius: '8px',
              flexShrink: 0,
              overflow: 'hidden',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              backgroundColor: 'var(--hc-bg-hover)',
              color: 'var(--hc-text-subtle)',
              fontSize: '28px',
              fontWeight: 600,
            }}
          >
            {avatarSrc ? (
              <img
                src={avatarSrc}
                alt={data.name}
                style={{ width: '100%', height: '100%', objectFit: 'cover' }}
              />
            ) : (
              initials
            )}
          </div>
          <div style={{ minWidth: 0 }}>
            <div
              style={{
                fontSize: '20px',
                fontWeight: 600,
                color: 'var(--hc-text)',
                overflowWrap: 'anywhere',
              }}
            >
              {data.name || 'Unnamed character'}
            </div>
            <div style={{ fontSize: '12px', color: 'var(--hc-text-subtle)', marginTop: '2px' }}>
              Revision {card.revision}
              {data.character_version ? ` · v${data.character_version}` : ''}
              {data.creator ? ` · by ${data.creator}` : ''}
            </div>
            {data.tags.length > 0 && (
              <div style={{ display: 'flex', flexWrap: 'wrap', gap: '6px', marginTop: '8px' }}>
                {data.tags.map((tag) => (
                  <span
                    key={tag}
                    style={{
                      fontSize: '11px',
                      padding: '2px 8px',
                      borderRadius: '999px',
                      backgroundColor: 'var(--hc-bg-hover)',
                      color: 'var(--hc-text-subtle)',
                    }}
                  >
                    {tag}
                  </span>
                ))}
              </div>
            )}
          </div>
        </div>

        {greeting.trim() && (
          <div
            style={{
              padding: '16px 20px',
              borderBottom: '1px solid var(--hc-border)',
              backgroundColor: 'var(--hc-bg-page)',
            }}
          >
            <div
              style={{
                fontSize: '11px',
                fontWeight: 600,
                letterSpacing: '0.06em',
                textTransform: 'uppercase',
                color: 'var(--hc-text-subtle)',
                marginBottom: '6px',
              }}
            >
              First message
            </div>
            <div
              style={{
                fontSize: '13px',
                lineHeight: 1.7,
                color: 'var(--hc-text)',
                whiteSpace: 'pre-wrap',
              }}
            >
              {greeting}
            </div>
          </div>
        )}

        <div style={{ padding: '20px' }}>
          <Section title="Description" body={data.description} />
          <Section title="Personality" body={data.personality} />
          <Section title="Scenario" body={data.scenario} />
          <Section
            title="Example dialogue"
            body={substitute(data.mes_example, data.name)}
          />
          {data.alternate_greetings.length > 0 && (
            <Section
              title={`Alternate greetings (${data.alternate_greetings.length})`}
              body={data.alternate_greetings
                .map((greet, idx) => `${idx + 1}. ${substitute(greet, data.name)}`)
                .join('\n\n')}
            />
          )}
          <Section title="Translator notes" body={data.creator_notes} />
          {data.character_book?.entries?.length ? (
            <div style={{ marginTop: SECTION_GAP }}>
              <div style={{ fontSize: '11px', fontWeight: 600, letterSpacing: '0.06em', textTransform: 'uppercase', color: 'var(--hc-text-subtle)', marginBottom: '8px' }}>
                Lorebook ({data.character_book.entries.length})
              </div>
              {data.character_book.entries.map((entry, index) => (
                <details key={index} style={{ marginBottom: '8px' }}>
                  <summary
                    title={`Insertion order: ${entry.insertion_order}`}
                    style={{ cursor: 'pointer', fontSize: '13px', color: 'var(--hc-text)' }}
                  >
                    {entry.keys.join(', ') || `Entry ${index + 1}`} {entry.enabled ? '' : '(disabled)'}
                  </summary>
                  <div style={{ padding: '8px 0 4px', fontSize: '13px', lineHeight: 1.6, whiteSpace: 'pre-wrap', color: 'var(--hc-text)' }}>{entry.content}</div>
                </details>
              ))}
            </div>
          ) : null}
          {!data.description.trim() &&
            !data.personality.trim() &&
            !data.scenario.trim() &&
            !data.mes_example.trim() && (
              <div
                style={{
                  fontSize: '13px',
                  color: 'var(--hc-text-subtle)',
                  textAlign: 'center',
                  padding: '24px 0',
                }}
              >
                This card has no voice information yet. Fill in description,
                personality or example dialogue so AI translation and proofreading
                have something to work with.
              </div>
            )}
        </div>
      </div>
    </div>
  );
}
