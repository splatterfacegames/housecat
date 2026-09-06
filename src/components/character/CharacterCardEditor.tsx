/**
 * Character Card Editor
 *
 * Modal for creating and editing character cards.
 * Includes fields for name, group, voice profile, and example segments.
 */

import { useState, useEffect, useRef } from 'react';
import { useCharacterCardStore } from '../../stores/characterCardStore';
import type { CharacterCard, CharacterCardGroup, VoiceProfile } from '../../types/characterCard';

import { Modal } from '../ui/Modal';
import { Button } from '../ui/Button';
import { Input, Textarea } from '../ui/Input';
import { Select } from '../ui/Select';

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

  const [saving, setSaving] = useState(false);
  const savingRef = useRef(false);
  const [saveError, setSaveError] = useState('');
  const busy = saving || isLoading;
  const close = () => { if (!savingRef.current) onClose(); };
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
    if (savingRef.current || isLoading || !name.trim() || !groupId) return;
    savingRef.current = true;
    setSaving(true);
    setSaveError('');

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
    } catch {
      setSaveError('Could not save character. Your changes are still here. Try again.');
    } finally {
      savingRef.current = false;
      setSaving(false);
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

  const textareaStyle: React.CSSProperties = { resize: 'vertical', minHeight: '80px' };

  const tabs = [
    { id: 'voice', label: 'Voice Profile' },
    { id: 'vocabulary', label: 'Vocabulary' },
    { id: 'examples', label: 'Examples' },
  ] as const;

  return (
    <Modal isOpen onClose={close} closeOnEscape={!saving} closeOnOverlayClick={!saving} showCloseButton={!saving} title={isEditing ? 'Edit Character' : 'New Character'} size="lg"
      footer={<>
        <Button variant="secondary" onClick={close} disabled={saving}>Cancel</Button>
        <Button onClick={handleSave} disabled={busy || !name.trim() || !groupId} loading={saving}>
          {saving ? 'Saving...' : isEditing ? 'Save Changes' : 'Create Character'}
        </Button>
      </>}>
        {saveError && <p role="alert">{saveError}</p>}
        <fieldset disabled={busy} style={{ border: 0, padding: 0, margin: 0, minWidth: 0 }}>
        {/* Basic Info */}
        <div style={{ padding: '16px 24px', borderBottom: '1px solid var(--hc-border)' }}>
          <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: '16px' }}>
            <div>
              <label style={labelStyle}>
                Character Name <span style={{ color: 'var(--hc-red-500)' }}>*</span>
              </label>
              <Input fullWidth
                type="text"
                aria-label="Character Name" value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder="e.g., Sir Reginald"
                autoFocus
              />
            </div>
            <div>
              <label style={labelStyle}>
                Group <span style={{ color: 'var(--hc-red-500)' }}>*</span>
              </label>
              <Select fullWidth aria-label="Group" value={groupId} onChange={value => setGroupId(String(value))}
                options={[{ value: '', label: 'Select a group...' }, ...groups.map(group => ({ value: group.id, label: group.name }))]} />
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
            <Button variant="ghost"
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
            </Button>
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
                    <Button variant="ghost"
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
                    </Button>
                  ))}
                </div>
              </div>

              {/* Pronouns */}
              <div>
                <label style={labelStyle}>Pronouns</label>
                <Input fullWidth
                  type="text"
                  aria-label="Pronouns" value={pronouns}
                  onChange={(e) => setPronouns(e.target.value)}
                  placeholder="e.g., he/him, she/her, they/them"
                  />
              </div>

              {/* Speech Patterns */}
              <div>
                <label style={labelStyle}>Speech Patterns</label>
                <Textarea fullWidth
                  aria-label="Speech Patterns" value={speechPatterns}
                  onChange={(e) => setSpeechPatterns(e.target.value)}
                  placeholder="Describe how this character speaks. E.g., 'Uses archaic language, speaks in third person occasionally, formal tone'"
                  style={textareaStyle}
                  rows={3}
                />
              </div>

              {/* Sentence Endings */}
              <div>
                <label style={labelStyle}>Sentence Endings / Particles</label>
                <Input fullWidth
                  type="text"
                  aria-label="Sentence Endings / Particles" value={sentenceEndings}
                  onChange={(e) => setSentenceEndings(e.target.value)}
                  placeholder="e.g., 'Often ends with indeed or verily' or specific particles for Japanese"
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
                <Textarea fullWidth
                  aria-label="Additional Notes" value={notes}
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
              <Textarea fullWidth
                aria-label="Vocabulary Notes" value={vocabularyNotes}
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
                      <Button variant="ghost"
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
                      </Button>
                    </div>
                  ))}
                </div>
              )}
            </div>
          )}
        </div>

        </fieldset>
    </Modal>
  );
}
