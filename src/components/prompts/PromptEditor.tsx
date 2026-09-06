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

import React, { useState, useMemo, useCallback, useEffect, useId } from 'react';
import { usePromptStore } from '../../stores/promptStore';
import { useProjectStore } from '../../stores/projectStore';
import type { TranslationPrompt, ModelTarget } from '../../types/prompt';
import { TEMPLATE_PLACEHOLDERS, MODEL_TARGET_LABELS } from '../../types/prompt';
import { characterCardApi } from '../../lib/characterCardApi';
import { Modal } from '../ui/Modal';
import { Button } from '../ui/Button';
import { Input, Textarea } from '../ui/Input';
import { Select } from '../ui/Select';
import type { CharacterCard } from '../../types/characterCard';
import {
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

  const fieldId = useId();
  const [saveError, setSaveError] = useState<string | null>(null);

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
    if (!isValid || isSaving) return;
    setSaveError(null);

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
      setSaveError(error instanceof Error ? error.message : 'Failed to save prompt');
    }
  }, [
    isValid,
    isSaving,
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
    <Modal isOpen onClose={() => { if (!isSaving) onClose(); }} title={prompt ? 'Edit Prompt' : 'Create New Prompt'} size="4xl"
      closeOnEscape={!isSaving} closeOnOverlayClick={!isSaving}
      footer={<><Button variant="secondary" onClick={onClose} disabled={isSaving}>Cancel</Button>
        <Button onClick={handleSave} disabled={!isValid || isSaving} loading={isSaving}>
          {prompt ? 'Save New Version' : 'Create Prompt'}
        </Button></>}>
      {saveError && <p role="alert" style={{ color: 'var(--hc-danger)', marginBottom: 12 }}>{saveError}</p>}
      {prompt && <Button size="sm" variant="ghost" onClick={() => setShowHistory(!showHistory)} aria-pressed={showHistory}>
        <HistoryIcon aria-hidden="true" size={16} /> History
      </Button>}
        {/* Content */}
        <div style={{ display: 'flex', flexWrap: 'wrap', gap: 16, alignItems: 'flex-start' }}>
          {/* Main Editor */}
          <div
            style={{
              flex: 1,
              minWidth: 'min(100%, 320px)',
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
              <Button size="sm" variant={activeTab === 'edit' ? 'secondary' : 'ghost'} aria-pressed={activeTab === 'edit'} onClick={() => setActiveTab('edit')}
              >
                Edit
              </Button>
              <Button size="sm" variant={activeTab === 'preview' ? 'secondary' : 'ghost'} aria-pressed={activeTab === 'preview'} onClick={() => setActiveTab('preview')}
              >
                Preview
              </Button>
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
                  <div style={{ display: 'grid', gridTemplateColumns: 'repeat(auto-fit, minmax(min(100%, 220px), 1fr))', gap: '16px' }}>
                    {/* Name */}
                    <div>

                      <Input
                        label="Prompt Name" fullWidth autoFocus
                        disabled={isSaving}
                        type="text"
                        value={name}
                        onChange={(e) => setName(e.target.value)}
                        placeholder="e.g., Creative Translation"
                      />
                    </div>

                    {/* Model Target */}
                    <div>
                      <Select label="Target Model" fullWidth value={modelTarget}
                        disabled={isSaving}
                        onChange={value => setModelTarget(value as ModelTarget)}
                        options={Object.entries(MODEL_TARGET_LABELS).map(([value, label]) => ({ value, label }))} />
                    </div>
                  </div>

                  {/* System Prompt */}
                  <div>
                    <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
                      <label htmlFor={`${fieldId}-system`} style={labelStyle}>System Prompt (Optional)</label>
                      <Button size="sm" variant="ghost"
                        onClick={() => setShowPlaceholders(!showPlaceholders)}
                      >
                        <InfoOutlinedIcon aria-hidden="true" size={14} style={{ flexShrink: 0 }} />
                        {showPlaceholders ? 'Hide' : 'Show'} Placeholders
                      </Button>
                    </div>
                    <Textarea id={`${fieldId}-system`} fullWidth
                      disabled={isSaving}
                      value={systemPrompt}
                      onChange={(e) => setSystemPrompt(e.target.value)}
                      placeholder="Instructions for the AI model..."
                      style={{
                        fontFamily: 'var(--hc-font-mono)',
                        height: '100px',
                      }}
                    />
                  </div>

                  {/* User Template */}
                  <div>

                    <Textarea label="User Template" fullWidth
                      disabled={isSaving}
                      value={userTemplate}
                      onChange={(e) => setUserTemplate(e.target.value)}
                      placeholder="Template with {placeholders}..."
                      style={{
                        fontFamily: 'var(--hc-font-mono)',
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
                          gridTemplateColumns: 'repeat(auto-fit, minmax(min(100%, 240px), 1fr))',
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
                            <Button size="sm" variant="ghost" disabled={isSaving}
                              onClick={() => insertPlaceholder(ph.key, 'user')}
                            >
                              {ph.key}
                            </Button>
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
                            <Button size="sm" variant={isSelected ? 'secondary' : 'ghost'} disabled={isSaving} aria-pressed={isSelected} key={card.id}
                              onClick={() => toggleCharacterCard(card.id)}
                            >
                              {card.name}
                            </Button>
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
                maxWidth: '100%',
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

    </Modal>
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
