/**
 * Prompt Editor Modal
 *
 * Modal for creating and editing translation prompts.
 * Features:
 * - Name and model target fields
 * - System prompt and user template textareas
 * - Placeholder reference panel
 * - Character card picker (multi-select)
 * - Live preview with sample data
 * - Version history sidebar when editing
 */

import React, { useState, useMemo, useCallback, useEffect } from 'react';
import { usePromptStore } from '../../stores/promptStore';
import { useProjectStore } from '../../stores/projectStore';
import type { TranslationPrompt, ModelTarget } from '../../types/prompt';
import { TEMPLATE_PLACEHOLDERS, MODEL_TARGET_LABELS } from '../../types/prompt';
import { characterCardApi } from '../../lib/characterCardApi';
import type { CharacterCard } from '../../types/characterCard';
import {
  X as CloseIcon,
  Info as InfoOutlinedIcon,
  History as HistoryIcon,
} from 'lucide-react';

interface PromptEditorProps {
  prompt: TranslationPrompt | null;
  onClose: () => void;
  onSave: () => void;
}

// Sample data for preview
const SAMPLE_DATA = {
  source: 'Hello, how are you today?',
  target: 'Bonjour, comment allez-vous?',
  character: 'A cheerful young woman named Marie who loves helping others.',
  context_before: 'Welcome to our application.',
  context_after: 'We hope you enjoy your experience.',
  source_lang: 'English',
  target_lang: 'French',
  glossary: 'Hello = Bonjour (formal)\nApplication = Application',
};

export function PromptEditor({ prompt, onClose, onSave }: PromptEditorProps) {
  const { createPrompt, updatePrompt, promptVersions, isSaving } = usePromptStore();
  const { currentProject } = useProjectStore();

  // Form state
  const [name, setName] = useState(prompt?.name || '');
  const [modelTarget, setModelTarget] = useState<ModelTarget>(prompt?.model_target || 'any');
  const [systemPrompt, setSystemPrompt] = useState(prompt?.system_prompt || '');
  const [userTemplate, setUserTemplate] = useState(prompt?.user_template || '');
  const [characterCardIds, setCharacterCardIds] = useState<string[]>(
    prompt?.character_card_ids || []
  );

  // UI state
  const [activeTab, setActiveTab] = useState<'edit' | 'preview'>('edit');
  const [showPlaceholders, setShowPlaceholders] = useState(true);
  const [showHistory, setShowHistory] = useState(false);

  // Character cards from database
  const [availableCharacterCards, setAvailableCharacterCards] = useState<CharacterCard[]>([]);
  const [loadingCards, setLoadingCards] = useState(true);

  // Load character cards from database
  useEffect(() => {
    if (!currentProject?.id) {
      setLoadingCards(false);
      return;
    }

    let mounted = true;

    const loadCards = async () => {
      try {
        const cards = await characterCardApi.listCards(currentProject.id);
        if (mounted) {
          setAvailableCharacterCards(cards);
        }
      } catch (error) {
        console.error('Failed to load character cards:', error);
      } finally {
        if (mounted) {
          setLoadingCards(false);
        }
      }
    };

    loadCards();
    return () => { mounted = false; };
  }, [currentProject?.id]);

  // Validation
  const isValid = useMemo(() => {
    return name.trim().length > 0 && userTemplate.trim().length > 0;
  }, [name, userTemplate]);

  // Generate preview
  const preview = useMemo(() => {
    let result = userTemplate;
    for (const [key, value] of Object.entries(SAMPLE_DATA)) {
      result = result.replace(new RegExp(`\\{${key}\\}`, 'g'), value);
    }
    return result;
  }, [userTemplate]);

  // Handle save
  const handleSave = useCallback(async () => {
    if (!isValid) return;

    try {
      if (prompt) {
        // Update existing prompt (creates new version)
        await updatePrompt(
          prompt.id,
          name,
          modelTarget,
          systemPrompt,
          userTemplate,
          characterCardIds
        );
      } else {
        // Create new prompt
        await createPrompt(name, modelTarget, systemPrompt, userTemplate, characterCardIds);
      }
      onSave();
    } catch (error) {
      console.error('Failed to save prompt:', error);
    }
  }, [
    isValid,
    prompt,
    name,
    modelTarget,
    systemPrompt,
    userTemplate,
    characterCardIds,
    createPrompt,
    updatePrompt,
    onSave,
  ]);

  // Insert placeholder at cursor position
  const insertPlaceholder = useCallback((placeholder: string, target: 'system' | 'user') => {
    if (target === 'system') {
      setSystemPrompt((prev) => prev + placeholder);
    } else {
      setUserTemplate((prev) => prev + placeholder);
    }
  }, []);

  const toggleCharacterCard = (cardId: string) => {
    setCharacterCardIds((prev) =>
      prev.includes(cardId) ? prev.filter((id) => id !== cardId) : [...prev, cardId]
    );
  };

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
          maxWidth: '1000px',
          maxHeight: '90vh',
          backgroundColor: 'var(--hc-bg-card)',
          borderRadius: '8px',
          boxShadow: '0 8px 16px -4px rgba(9, 30, 66, 0.25)',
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
          <h2
            style={{
              fontSize: '20px',
              fontWeight: 500,
              color: 'var(--hc-text)',
              margin: 0,
            }}
          >
            {prompt ? 'Edit Prompt' : 'Create New Prompt'}
          </h2>
          <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
            {prompt && (
              <button
                onClick={() => setShowHistory(!showHistory)}
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: '4px',
                  padding: '6px 12px',
                  fontSize: '13px',
                  backgroundColor: showHistory ? 'var(--hc-primary-subtle)' : 'transparent',
                  color: showHistory ? 'var(--hc-primary)' : 'var(--hc-text-subtle)',
                  border: '1px solid var(--hc-border)',
                  borderRadius: '4px',
                  cursor: 'pointer',
                }}
              >
                <HistoryIcon aria-hidden="true" size={16} style={{ flexShrink: 0 }} />
                History
              </button>
            )}
            <button
              onClick={onClose}
              className="icon-btn"
              style={{ width: '32px', height: '32px' }}
            >
              <CloseIcon aria-hidden="true" size={20} style={{ flexShrink: 0 }} />
            </button>
          </div>
        </div>

        {/* Content */}
        <div style={{ display: 'flex', flex: 1, overflow: 'hidden' }}>
          {/* Main Editor */}
          <div
            style={{
              flex: 1,
              display: 'flex',
              flexDirection: 'column',
              overflow: 'hidden',
            }}
          >
            {/* Tabs */}
            <div
              style={{
                display: 'flex',
                borderBottom: '1px solid var(--hc-border)',
                padding: '0 24px',
              }}
            >
              <button
                onClick={() => setActiveTab('edit')}
                style={{
                  padding: '12px 16px',
                  fontSize: '14px',
                  fontWeight: 500,
                  color: activeTab === 'edit' ? 'var(--hc-primary)' : 'var(--hc-text-subtle)',
                  backgroundColor: 'transparent',
                  border: 'none',
                  borderBottom:
                    activeTab === 'edit' ? '2px solid var(--hc-primary)' : '2px solid transparent',
                  marginBottom: '-1px',
                  cursor: 'pointer',
                }}
              >
                Edit
              </button>
              <button
                onClick={() => setActiveTab('preview')}
                style={{
                  padding: '12px 16px',
                  fontSize: '14px',
                  fontWeight: 500,
                  color: activeTab === 'preview' ? 'var(--hc-primary)' : 'var(--hc-text-subtle)',
                  backgroundColor: 'transparent',
                  border: 'none',
                  borderBottom:
                    activeTab === 'preview'
                      ? '2px solid var(--hc-primary)'
                      : '2px solid transparent',
                  marginBottom: '-1px',
                  cursor: 'pointer',
                }}
              >
                Preview
              </button>
            </div>

            {/* Tab Content */}
            <div
              style={{
                flex: 1,
                padding: '24px',
                overflowY: 'auto',
              }}
            >
              {activeTab === 'edit' ? (
                <div style={{ display: 'flex', flexDirection: 'column', gap: '20px' }}>
                  {/* Name and Model Target Row */}
                  <div style={{ display: 'grid', gridTemplateColumns: '2fr 1fr', gap: '16px' }}>
                    {/* Name */}
                    <div>
                      <label style={labelStyle}>Prompt Name</label>
                      <input
                        type="text"
                        value={name}
                        onChange={(e) => setName(e.target.value)}
                        placeholder="e.g., Creative Translation"
                        style={inputStyle}
                      />
                    </div>

                    {/* Model Target */}
                    <div>
                      <label style={labelStyle}>Target Model</label>
                      <select
                        value={modelTarget}
                        onChange={(e) => setModelTarget(e.target.value as ModelTarget)}
                        style={inputStyle}
                      >
                        <option value="any">{MODEL_TARGET_LABELS.any}</option>
                        <option value="translategemma">{MODEL_TARGET_LABELS.translategemma}</option>
                        <option value="gemma4">{MODEL_TARGET_LABELS.gemma4}</option>
                      </select>
                    </div>
                  </div>

                  {/* System Prompt */}
                  <div>
                    <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
                      <label style={labelStyle}>System Prompt (Optional)</label>
                      <button
                        onClick={() => setShowPlaceholders(!showPlaceholders)}
                        style={{
                          fontSize: '12px',
                          color: 'var(--hc-text-link)',
                          backgroundColor: 'transparent',
                          border: 'none',
                          cursor: 'pointer',
                          display: 'flex',
                          alignItems: 'center',
                          gap: '4px',
                        }}
                      >
                        <InfoOutlinedIcon aria-hidden="true" size={14} style={{ flexShrink: 0 }} />
                        {showPlaceholders ? 'Hide' : 'Show'} Placeholders
                      </button>
                    </div>
                    <textarea
                      value={systemPrompt}
                      onChange={(e) => setSystemPrompt(e.target.value)}
                      placeholder="Instructions for the AI model..."
                      style={{
                        ...textareaStyle,
                        height: '100px',
                      }}
                    />
                  </div>

                  {/* User Template */}
                  <div>
                    <label style={labelStyle}>User Template</label>
                    <textarea
                      value={userTemplate}
                      onChange={(e) => setUserTemplate(e.target.value)}
                      placeholder="Template with {placeholders}..."
                      style={{
                        ...textareaStyle,
                        height: '200px',
                      }}
                    />
                  </div>

                  {/* Placeholder Reference */}
                  {showPlaceholders && (
                    <div
                      style={{
                        padding: '16px',
                        backgroundColor: 'var(--hc-n10)',
                        borderRadius: '8px',
                        border: '1px solid var(--hc-border)',
                      }}
                    >
                      <h4
                        style={{
                          fontSize: '12px',
                          fontWeight: 600,
                          color: 'var(--hc-text-subtle)',
                          textTransform: 'uppercase',
                          letterSpacing: '0.04em',
                          marginBottom: '12px',
                        }}
                      >
                        Available Placeholders
                      </h4>
                      <div
                        style={{
                          display: 'grid',
                          gridTemplateColumns: 'repeat(2, 1fr)',
                          gap: '8px',
                        }}
                      >
                        {TEMPLATE_PLACEHOLDERS.map((ph) => (
                          <div
                            key={ph.key}
                            style={{
                              display: 'flex',
                              alignItems: 'center',
                              gap: '8px',
                            }}
                          >
                            <button
                              onClick={() => insertPlaceholder(ph.key, 'user')}
                              style={{
                                padding: '4px 8px',
                                fontSize: '12px',
                                fontFamily: 'var(--hc-font-mono)',
                                backgroundColor: 'var(--hc-primary-subtle)',
                                color: 'var(--hc-primary)',
                                border: 'none',
                                borderRadius: '4px',
                                cursor: 'pointer',
                                fontWeight: 500,
                              }}
                            >
                              {ph.key}
                            </button>
                            <span style={{ fontSize: '12px', color: 'var(--hc-text-subtle)' }}>
                              {ph.description}
                            </span>
                          </div>
                        ))}
                      </div>
                    </div>
                  )}

                  {/* Character Cards */}
                  <div>
                    <label style={labelStyle}>Character Cards (Optional)</label>
                    {loadingCards ? (
                      <p style={{ fontSize: '14px', color: 'var(--hc-text-subtle)' }}>
                        Loading character cards...
                      </p>
                    ) : availableCharacterCards.length === 0 ? (
                      <p style={{ fontSize: '14px', color: 'var(--hc-text-subtle)' }}>
                        No character cards found. Create cards in the Character Cards section.
                      </p>
                    ) : (
                      <div style={{ display: 'flex', flexWrap: 'wrap', gap: '8px' }}>
                        {availableCharacterCards.map((card) => {
                          const isSelected = characterCardIds.includes(card.id);
                          return (
                            <button
                              key={card.id}
                              onClick={() => toggleCharacterCard(card.id)}
                              style={{
                                padding: '8px 16px',
                                fontSize: '14px',
                                backgroundColor: isSelected
                                  ? 'var(--hc-purple-100)'
                                  : 'var(--hc-n20)',
                                color: isSelected ? 'var(--hc-purple-700)' : 'var(--hc-text)',
                                border: isSelected
                                  ? '2px solid var(--hc-purple-400)'
                                  : '1px solid var(--hc-border)',
                                borderRadius: '4px',
                                cursor: 'pointer',
                                fontWeight: isSelected ? 500 : 400,
                              }}
                            >
                              {card.name}
                            </button>
                          );
                        })}
                      </div>
                    )}
                    <p
                      style={{
                        marginTop: '8px',
                        fontSize: '12px',
                        color: 'var(--hc-text-subtlest)',
                      }}
                    >
                      Selected character cards will be used to populate the {'{character}'} placeholder.
                    </p>
                  </div>
                </div>
              ) : (
                // Preview Tab
                <div>
                  <div style={{ marginBottom: '16px' }}>
                    <p style={{ fontSize: '14px', color: 'var(--hc-text-subtle)', marginBottom: '8px' }}>
                      Preview shows how your prompt will look with sample data:
                    </p>
                  </div>

                  {/* System Prompt Preview */}
                  {systemPrompt && (
                    <div style={{ marginBottom: '24px' }}>
                      <h4 style={previewLabelStyle}>System Prompt</h4>
                      <div style={previewBoxStyle}>
                        {systemPrompt}
                      </div>
                    </div>
                  )}

                  {/* User Message Preview */}
                  <div style={{ marginBottom: '24px' }}>
                    <h4 style={previewLabelStyle}>User Message</h4>
                    <div style={previewBoxStyle}>
                      {preview || '(Empty template)'}
                    </div>
                  </div>

                  {/* Sample Data Reference */}
                  <div
                    style={{
                      padding: '16px',
                      backgroundColor: 'var(--hc-n10)',
                      borderRadius: '8px',
                      border: '1px solid var(--hc-border)',
                    }}
                  >
                    <h4
                      style={{
                        fontSize: '12px',
                        fontWeight: 600,
                        color: 'var(--hc-text-subtle)',
                        textTransform: 'uppercase',
                        letterSpacing: '0.04em',
                        marginBottom: '12px',
                      }}
                    >
                      Sample Data Used
                    </h4>
                    <div
                      style={{
                        display: 'grid',
                        gridTemplateColumns: '1fr 2fr',
                        gap: '8px',
                        fontSize: '12px',
                      }}
                    >
                      {Object.entries(SAMPLE_DATA).map(([key, value]) => (
                        <React.Fragment key={key}>
                          <span
                            style={{
                              fontFamily: 'var(--hc-font-mono)',
                              color: 'var(--hc-primary)',
                              fontWeight: 500,
                            }}
                          >
                            {`{${key}}`}
                          </span>
                          <span style={{ color: 'var(--hc-text-subtle)' }}>
                            {value.substring(0, 50)}
                            {value.length > 50 ? '...' : ''}
                          </span>
                        </React.Fragment>
                      ))}
                    </div>
                  </div>
                </div>
              )}
            </div>
          </div>

          {/* Version History Sidebar */}
          {showHistory && prompt && promptVersions.length > 0 && (
            <div
              style={{
                width: '280px',
                borderLeft: '1px solid var(--hc-border)',
                backgroundColor: 'var(--hc-n10)',
                display: 'flex',
                flexDirection: 'column',
                overflow: 'hidden',
              }}
            >
              <div
                style={{
                  padding: '16px',
                  borderBottom: '1px solid var(--hc-border)',
                }}
              >
                <h3
                  style={{
                    fontSize: '14px',
                    fontWeight: 600,
                    color: 'var(--hc-text)',
                    margin: 0,
                  }}
                >
                  Version History
                </h3>
              </div>
              <div style={{ flex: 1, overflowY: 'auto', padding: '8px' }}>
                {promptVersions.map((version) => (
                  <div
                    key={version.id}
                    style={{
                      padding: '12px',
                      marginBottom: '4px',
                      backgroundColor:
                        version.id === prompt.id ? 'var(--hc-primary-subtle)' : 'var(--hc-bg-card)',
                      borderRadius: '6px',
                      border: version.id === prompt.id ? '1px solid var(--hc-primary)' : '1px solid var(--hc-border)',
                    }}
                  >
                    <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
                      <span style={{ fontWeight: 500, fontSize: '14px', color: 'var(--hc-text)' }}>
                        Version {version.version}
                      </span>
                      {version.id === prompt.id && (
                        <span
                          style={{
                            fontSize: '10px',
                            padding: '2px 6px',
                            backgroundColor: 'var(--hc-primary)',
                            color: 'white',
                            borderRadius: '3px',
                          }}
                        >
                          Editing
                        </span>
                      )}
                    </div>
                    <div style={{ fontSize: '11px', color: 'var(--hc-text-subtle)', marginTop: '4px' }}>
                      {new Date(version.updated_at).toLocaleString()}
                    </div>
                  </div>
                ))}
              </div>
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
            disabled={!isValid || isSaving}
            className="btn btn-primary"
            style={{ opacity: !isValid || isSaving ? 0.5 : 1 }}
          >
            {isSaving ? 'Saving...' : prompt ? 'Save New Version' : 'Create Prompt'}
          </button>
        </div>
      </div>
    </>
  );
}

// Shared styles
const labelStyle: React.CSSProperties = {
  display: 'block',
  fontSize: '12px',
  fontWeight: 600,
  color: 'var(--hc-text-subtle)',
  marginBottom: '8px',
  textTransform: 'uppercase',
  letterSpacing: '0.04em',
};

const inputStyle: React.CSSProperties = {
  width: '100%',
  padding: '10px 12px',
  fontSize: '14px',
  backgroundColor: 'var(--hc-bg-input)',
  border: '1px solid var(--hc-border)',
  borderRadius: '4px',
  color: 'var(--hc-text)',
  outline: 'none',
};

const textareaStyle: React.CSSProperties = {
  width: '100%',
  padding: '12px',
  fontSize: '14px',
  fontFamily: 'var(--hc-font-mono)',
  backgroundColor: 'var(--hc-bg-input)',
  border: '1px solid var(--hc-border)',
  borderRadius: '4px',
  color: 'var(--hc-text)',
  outline: 'none',
  resize: 'vertical',
  lineHeight: '1.6',
};

const previewLabelStyle: React.CSSProperties = {
  fontSize: '12px',
  fontWeight: 600,
  color: 'var(--hc-text-subtle)',
  textTransform: 'uppercase',
  letterSpacing: '0.04em',
  marginBottom: '8px',
};

const previewBoxStyle: React.CSSProperties = {
  padding: '16px',
  backgroundColor: 'var(--hc-bg-card)',
  border: '1px solid var(--hc-border)',
  borderRadius: '8px',
  fontFamily: 'var(--hc-font-mono)',
  fontSize: '13px',
  lineHeight: '1.6',
  color: 'var(--hc-text)',
  whiteSpace: 'pre-wrap',
};
