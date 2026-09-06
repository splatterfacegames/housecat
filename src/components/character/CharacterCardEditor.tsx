/**
 * Character Card Editor
 *
 * Modal for creating and editing character cards.
 * Includes fields for name, group, voice profile, and example segments.
 */

import { useState, useEffect } from 'react';
import { useCharacterCardStore } from '../../stores/characterCardStore';
import type { CharacterCard, CharacterCardGroup, VoiceProfile } from '../../types/characterCard';

// Icons
import {
  X as CloseIcon,
  UserRound as PersonOutlineIcon,
} from 'lucide-react';

interface CharacterCardEditorProps {
  card: CharacterCard | null;
  groups: CharacterCardGroup[];
  selectedGroupId: string | null;
  onClose: () => void;
}

export function CharacterCardEditor({
  card,
  groups,
  selectedGroupId,
  onClose,
}: CharacterCardEditorProps) {
  const { createCard, updateCard, isLoading } = useCharacterCardStore();

  const [name, setName] = useState('');
  const [groupId, setGroupId] = useState('');
  const [formality, setFormality] = useState<VoiceProfile['formality']>('neutral');
  const [speechPatterns, setSpeechPatterns] = useState('');
  const [pronouns, setPronouns] = useState('');
  const [sentenceEndings, setSentenceEndings] = useState('');
  const [notes, setNotes] = useState('');
  const [vocabularyNotes, setVocabularyNotes] = useState('');
  const [exampleSegmentIds, setExampleSegmentIds] = useState<string[]>([]);
  const [activeTab, setActiveTab] = useState<'voice' | 'vocabulary' | 'examples'>('voice');

  const isEditing = card !== null;

  useEffect(() => {
    if (card) {
      setName(card.name);
      setGroupId(card.groupId);
      setFormality(card.voiceProfile.formality);
      setSpeechPatterns(card.voiceProfile.speechPatterns);
      setPronouns(card.voiceProfile.pronouns);
      setSentenceEndings(card.voiceProfile.sentenceEndings);
      setNotes(card.voiceProfile.notes);
      setVocabularyNotes(card.vocabularyNotes);
      setExampleSegmentIds(card.exampleSegmentIds);
    } else {
      // Default to selected group if creating
      setGroupId(selectedGroupId || (groups.length > 0 ? groups[0]!.id : ''));
    }
  }, [card, selectedGroupId, groups]);

  const handleSave = async () => {
    if (!name.trim() || !groupId) return;

    const voiceProfile: VoiceProfile = {
      formality,
      speechPatterns: speechPatterns.trim(),
      pronouns: pronouns.trim(),
      sentenceEndings: sentenceEndings.trim(),
      notes: notes.trim(),
    };

    try {
      if (isEditing) {
        await updateCard(
          card.id,
          groupId,
          name.trim(),
          voiceProfile,
          vocabularyNotes.trim(),
          exampleSegmentIds
        );
      } else {
        await createCard(
          groupId,
          name.trim(),
          voiceProfile,
          vocabularyNotes.trim(),
          exampleSegmentIds
        );
      }
      onClose();
    } catch (error) {
      console.error('Failed to save character card:', error);
    }
  };

  const labelStyle: React.CSSProperties = {
    display: 'block',
    fontSize: '12px',
    fontWeight: 600,
    color: 'var(--hc-text-subtle)',
    marginBottom: '6px',
    textTransform: 'uppercase',
    letterSpacing: '0.04em',
  };

  const inputStyle: React.CSSProperties = {
    width: '100%',
    padding: '8px 12px',
    fontSize: '14px',
    backgroundColor: 'var(--hc-bg-input)',
    border: '1px solid var(--hc-border)',
    borderRadius: '4px',
    color: 'var(--hc-text)',
    outline: 'none',
  };

  const textareaStyle: React.CSSProperties = {
    ...inputStyle,
    resize: 'vertical',
    minHeight: '80px',
  };

  const tabs = [
    { id: 'voice', label: 'Voice Profile' },
    { id: 'vocabulary', label: 'Vocabulary' },
    { id: 'examples', label: 'Examples' },
  ] as const;

  return (
    <>
      {/* Backdrop */}
      <div
        onClick={onClose}
        style={{
          position: 'fixed',
          inset: 0,
          backgroundColor: 'rgba(9, 30, 66, 0.54)',
          zIndex: 100,
        }}
      />

      {/* Modal */}
      <div
        style={{
          position: 'fixed',
          top: '50%',
          left: '50%',
          transform: 'translate(-50%, -50%)',
          width: '100%',
          maxWidth: '640px',
          maxHeight: '90vh',
          backgroundColor: 'var(--hc-bg-card)',
          borderRadius: '8px',
          boxShadow: 'var(--hc-shadow-xl)',
          zIndex: 101,
          display: 'flex',
          flexDirection: 'column',
          overflow: 'hidden',
        }}
      >
        {/* Header */}
        <div
          style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
            padding: '20px 24px 16px',
            borderBottom: '1px solid var(--hc-border)',
          }}
        >
          <div style={{ display: 'flex', alignItems: 'center', gap: '12px' }}>
            <div
              style={{
                width: '40px',
                height: '40px',
                borderRadius: '50%',
                backgroundColor: 'var(--hc-primary-subtle)',
                color: 'var(--hc-primary)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
              }}
            >
              {name ? (
                <span style={{ fontSize: '18px', fontWeight: 600 }}>
                  {name.charAt(0).toUpperCase()}
                </span>
              ) : (
                <PersonOutlineIcon aria-hidden="true" size={24} style={{ flexShrink: 0 }} />
              )}
            </div>
            <div>
              <h2
                style={{
                  fontSize: '18px',
                  fontWeight: 500,
                  color: 'var(--hc-text)',
                  margin: 0,
                }}
              >
                {isEditing ? 'Edit Character' : 'New Character'}
              </h2>
              {name && (
                <p style={{ margin: '2px 0 0', fontSize: '14px', color: 'var(--hc-text-subtle)' }}>
                  {name}
                </p>
              )}
            </div>
          </div>
          <button
            onClick={onClose}
            className="icon-btn"
            style={{ width: '32px', height: '32px' }}
          >
            <CloseIcon aria-hidden="true" size={20} style={{ flexShrink: 0 }} />
          </button>
        </div>

        {/* Basic Info */}
        <div style={{ padding: '16px 24px', borderBottom: '1px solid var(--hc-border)' }}>
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: '16px' }}>
            <div>
              <label style={labelStyle}>
                Character Name <span style={{ color: 'var(--hc-red-500)' }}>*</span>
              </label>
              <input
                type="text"
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder="e.g., Sir Reginald"
                style={inputStyle}
                autoFocus
              />
            </div>
            <div>
              <label style={labelStyle}>
                Group <span style={{ color: 'var(--hc-red-500)' }}>*</span>
              </label>
              <select
                value={groupId}
                onChange={(e) => setGroupId(e.target.value)}
                style={{ ...inputStyle, cursor: 'pointer' }}
              >
                <option value="">Select a group...</option>
                {groups.map((group) => (
                  <option key={group.id} value={group.id}>
                    {group.name}
                  </option>
                ))}
              </select>
            </div>
          </div>
        </div>

        {/* Tabs */}
        <div
          style={{
            display: 'flex',
            borderBottom: '1px solid var(--hc-border)',
            padding: '0 24px',
          }}
        >
          {tabs.map((tab) => (
            <button
              key={tab.id}
              onClick={() => setActiveTab(tab.id)}
              style={{
                padding: '12px 16px',
                fontSize: '14px',
                fontWeight: 500,
                color: activeTab === tab.id ? 'var(--hc-primary)' : 'var(--hc-text-subtle)',
                backgroundColor: 'transparent',
                border: 'none',
                borderBottom:
                  activeTab === tab.id ? '2px solid var(--hc-primary)' : '2px solid transparent',
                marginBottom: '-1px',
                cursor: 'pointer',
                transition: 'color 0.15s',
              }}
              onMouseEnter={(e) => {
                if (activeTab !== tab.id) {
                  e.currentTarget.style.color = 'var(--hc-text)';
                }
              }}
              onMouseLeave={(e) => {
                if (activeTab !== tab.id) {
                  e.currentTarget.style.color = 'var(--hc-text-subtle)';
                }
              }}
            >
              {tab.label}
            </button>
          ))}
        </div>

        {/* Tab Content */}
        <div
          style={{
            flex: 1,
            overflowY: 'auto',
            padding: '24px',
          }}
        >
          {activeTab === 'voice' && (
            <div style={{ display: 'flex', flexDirection: 'column', gap: '16px' }}>
              {/* Formality */}
              <div>
                <label style={labelStyle}>Formality Level</label>
                <div style={{ display: 'flex', gap: '8px', flexWrap: 'wrap' }}>
                  {(
                    [
                      { value: 'formal', label: 'Formal' },
                      { value: 'neutral', label: 'Neutral' },
                      { value: 'informal', label: 'Informal' },
                      { value: 'very_informal', label: 'Very Informal' },
                    ] as const
                  ).map((option) => (
                    <button
                      key={option.value}
                      onClick={() => setFormality(option.value)}
                      style={{
                        padding: '8px 16px',
                        fontSize: '14px',
                        fontWeight: 500,
                        borderRadius: '4px',
                        border:
                          formality === option.value
                            ? '2px solid var(--hc-primary)'
                            : '1px solid var(--hc-border)',
                        backgroundColor:
                          formality === option.value ? 'var(--hc-primary-subtle)' : 'var(--hc-bg-input)',
                        color: formality === option.value ? 'var(--hc-primary)' : 'var(--hc-text)',
                        cursor: 'pointer',
                        transition: 'all 0.15s',
                      }}
                    >
                      {option.label}
                    </button>
                  ))}
                </div>
              </div>

              {/* Pronouns */}
              <div>
                <label style={labelStyle}>Pronouns</label>
                <input
                  type="text"
                  value={pronouns}
                  onChange={(e) => setPronouns(e.target.value)}
                  placeholder="e.g., he/him, she/her, they/them"
                  style={inputStyle}
                />
              </div>

              {/* Speech Patterns */}
              <div>
                <label style={labelStyle}>Speech Patterns</label>
                <textarea
                  value={speechPatterns}
                  onChange={(e) => setSpeechPatterns(e.target.value)}
                  placeholder="Describe how this character speaks. E.g., 'Uses archaic language, speaks in third person occasionally, formal tone'"
                  style={textareaStyle}
                  rows={3}
                />
              </div>

              {/* Sentence Endings */}
              <div>
                <label style={labelStyle}>Sentence Endings / Particles</label>
                <input
                  type="text"
                  value={sentenceEndings}
                  onChange={(e) => setSentenceEndings(e.target.value)}
                  placeholder="e.g., 'Often ends with indeed or verily' or specific particles for Japanese"
                  style={inputStyle}
                />
                <p
                  style={{
                    margin: '4px 0 0',
                    fontSize: '12px',
                    color: 'var(--hc-text-subtlest)',
                  }}
                >
                  Useful for languages with distinct sentence-ending particles like Japanese.
                </p>
              </div>

              {/* Notes */}
              <div>
                <label style={labelStyle}>Additional Notes</label>
                <textarea
                  value={notes}
                  onChange={(e) => setNotes(e.target.value)}
                  placeholder="Any other notes about this character's voice, personality, or speech style..."
                  style={textareaStyle}
                  rows={3}
                />
              </div>
            </div>
          )}

          {activeTab === 'vocabulary' && (
            <div>
              <label style={labelStyle}>Vocabulary Notes</label>
              <textarea
                value={vocabularyNotes}
                onChange={(e) => setVocabularyNotes(e.target.value)}
                placeholder="Notes about specific vocabulary for this character. E.g., 'Avoid modern slang. Use archaic terms like thee/thou sparingly for emphasis. Prefers formal greetings.'"
                style={{ ...textareaStyle, minHeight: '200px' }}
                rows={8}
              />
              <p
                style={{
                  margin: '12px 0 0',
                  fontSize: '13px',
                  color: 'var(--hc-text-subtle)',
                  lineHeight: 1.5,
                }}
              >
                Document vocabulary preferences, terms to avoid, and specific word choices that
                define this character&apos;s voice. This helps maintain consistency across translations.
              </p>
            </div>
          )}

          {activeTab === 'examples' && (
            <div>
              <label style={labelStyle}>Example Segments</label>
              <p
                style={{
                  margin: '0 0 16px',
                  fontSize: '13px',
                  color: 'var(--hc-text-subtle)',
                }}
              >
                Link example segments that showcase this character&apos;s voice. These can be used as
                reference when translating.
              </p>

              {exampleSegmentIds.length === 0 ? (
                <div
                  style={{
                    padding: '32px',
                    textAlign: 'center',
                    backgroundColor: 'var(--hc-bg-page)',
                    borderRadius: '8px',
                    border: '1px dashed var(--hc-border)',
                  }}
                >
                  <p
                    style={{
                      margin: 0,
                      fontSize: '14px',
                      color: 'var(--hc-text-subtle)',
                    }}
                  >
                    No example segments linked yet.
                  </p>
                  <p
                    style={{
                      margin: '8px 0 0',
                      fontSize: '13px',
                      color: 'var(--hc-text-subtlest)',
                    }}
                  >
                    You can link segments from the editor by right-clicking on a segment.
                  </p>
                </div>
              ) : (
                <div style={{ display: 'flex', flexDirection: 'column', gap: '8px' }}>
                  {exampleSegmentIds.map((segId) => (
                    <div
                      key={segId}
                      style={{
                        padding: '12px',
                        backgroundColor: 'var(--hc-bg-page)',
                        borderRadius: '4px',
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'space-between',
                      }}
                    >
                      <span style={{ fontSize: '13px', color: 'var(--hc-text-subtle)' }}>
                        Segment: {segId}
                      </span>
                      <button
                        onClick={() =>
                          setExampleSegmentIds((prev) => prev.filter((id) => id !== segId))
                        }
                        style={{
                          padding: '4px 8px',
                          fontSize: '12px',
                          backgroundColor: 'transparent',
                          border: '1px solid var(--hc-border)',
                          borderRadius: '4px',
                          cursor: 'pointer',
                          color: 'var(--hc-text-subtle)',
                        }}
                      >
                        Remove
                      </button>
                    </div>
                  ))}
                </div>
              )}
            </div>
          )}
        </div>

        {/* Footer */}
        <div
          style={{
            display: 'flex',
            justifyContent: 'flex-end',
            gap: '8px',
            padding: '16px 24px',
            borderTop: '1px solid var(--hc-border)',
          }}
        >
          <button onClick={onClose} className="btn btn-secondary">
            Cancel
          </button>
          <button
            onClick={handleSave}
            disabled={isLoading || !name.trim() || !groupId}
            className="btn btn-primary"
            style={{ opacity: isLoading || !name.trim() || !groupId ? 0.5 : 1 }}
          >
            {isLoading ? 'Saving...' : isEditing ? 'Save Changes' : 'Create Character'}
          </button>
        </div>
      </div>
    </>
  );
}
