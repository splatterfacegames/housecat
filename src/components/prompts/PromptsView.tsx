/**
 * Prompts View
 *
 * Full-page view for managing translation prompts.
 * Lists prompts with filtering, search, and actions.
 */

import { useEffect, useState, useCallback } from 'react';
import { usePromptStore } from '../../stores/promptStore';
import type { TranslationPrompt, ModelTarget } from '../../types/prompt';
import { MODEL_TARGET_LABELS } from '../../types/prompt';
import { PromptEditor } from './PromptEditor';

import {
  Plus as PlusIcon,
  Trash2 as TrashIcon,
  Copy as DocumentDuplicateIcon,
  Search as MagnifyingGlassIcon,
  Clock as ClockIcon,
} from 'lucide-react';

export function PromptsView() {
  const {
    selectedPrompt,
    promptVersions,
    isLoading,
    loadPrompts,
    selectPrompt,
    deletePrompt,
    duplicatePrompt,
    searchQuery,
    setSearchQuery,
    modelTargetFilter,
    setModelTargetFilter,
    getFilteredPrompts,
  } = usePromptStore();

  const [editorOpen, setEditorOpen] = useState(false);
  const [editingPrompt, setEditingPrompt] = useState<TranslationPrompt | null>(null);
  const [duplicateModalOpen, setDuplicateModalOpen] = useState(false);
  const [duplicateName, setDuplicateName] = useState('');

  useEffect(() => {
    loadPrompts();
  }, [loadPrompts]);

  const handleCreateNew = useCallback(() => {
    setEditingPrompt(null);
    setEditorOpen(true);
  }, []);

  const handleEdit = useCallback((prompt: TranslationPrompt) => {
    setEditingPrompt(prompt);
    setEditorOpen(true);
  }, []);

  const handleCloseEditor = useCallback(() => {
    setEditorOpen(false);
    setEditingPrompt(null);
  }, []);

  const handleDelete = useCallback(async (id: string) => {
    if (confirm('Are you sure you want to delete this prompt and all its versions?')) {
      await deletePrompt(id);
    }
  }, [deletePrompt]);

  const handleDuplicate = useCallback((prompt: TranslationPrompt) => {
    selectPrompt(prompt);
    setDuplicateName(`${prompt.name} (Copy)`);
    setDuplicateModalOpen(true);
  }, [selectPrompt]);

  const confirmDuplicate = useCallback(async () => {
    if (selectedPrompt && duplicateName.trim()) {
      await duplicatePrompt(selectedPrompt.id, duplicateName.trim());
      setDuplicateModalOpen(false);
      setDuplicateName('');
    }
  }, [selectedPrompt, duplicateName, duplicatePrompt]);

  const handleSelectPrompt = useCallback((prompt: TranslationPrompt) => {
    selectPrompt(selectedPrompt?.id === prompt.id ? null : prompt);
  }, [selectedPrompt, selectPrompt]);

  const filteredPrompts = getFilteredPrompts();

  const modelTargetOptions: Array<{ value: ModelTarget | 'all'; label: string }> = [
    { value: 'all', label: 'All Models' },
    { value: 'any', label: MODEL_TARGET_LABELS.any },
    { value: 'translategemma', label: MODEL_TARGET_LABELS.translategemma },
    { value: 'gemma4', label: MODEL_TARGET_LABELS.gemma4 },
  ];

  return (
    <div style={{ height: '100%', display: 'flex' }}>
      {/* Prompt List */}
      <div
        style={{
          width: '360px',
          borderRight: '1px solid var(--hc-border)',
          display: 'flex',
          flexDirection: 'column',
        }}
      >
        {/* Header */}
        <div
          style={{
            padding: '16px',
            borderBottom: '1px solid var(--hc-border)',
          }}
        >
          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              marginBottom: '12px',
            }}
          >
            <h2
              style={{
                fontSize: '18px',
                fontWeight: 500,
                color: 'var(--hc-text)',
              }}
            >
              Translation Prompts
            </h2>
            <button
              onClick={handleCreateNew}
              style={{
                padding: '8px',
                borderRadius: '4px',
                backgroundColor: 'transparent',
                border: 'none',
                cursor: 'pointer',
                color: 'var(--hc-primary)',
              }}
              title="Create new prompt"
              onMouseEnter={(e) => (e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)')}
              onMouseLeave={(e) => (e.currentTarget.style.backgroundColor = 'transparent')}
            >
              <PlusIcon aria-hidden="true" style={{ width: '20px', height: '20px' }} />
            </button>
          </div>

          {/* Search */}
          <div style={{ position: 'relative', marginBottom: '12px' }}>
            <MagnifyingGlassIcon aria-hidden="true"
              style={{
                position: 'absolute',
                left: '12px',
                top: '50%',
                transform: 'translateY(-50%)',
                width: '16px',
                height: '16px',
                color: 'var(--hc-text-subtle)',
              }}
            />
            <input
              type="text"
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              placeholder="Search prompts..."
              style={{
                width: '100%',
                paddingLeft: '36px',
                paddingRight: '12px',
                paddingTop: '8px',
                paddingBottom: '8px',
                backgroundColor: 'var(--hc-bg-input)',
                border: '1px solid var(--hc-border)',
                borderRadius: '4px',
                fontSize: '14px',
                color: 'var(--hc-text)',
                outline: 'none',
              }}
            />
          </div>

          {/* Model Target Filter */}
          <select
            value={modelTargetFilter}
            onChange={(e) => setModelTargetFilter(e.target.value as ModelTarget | 'all')}
            style={{
              width: '100%',
              padding: '8px 12px',
              backgroundColor: 'var(--hc-bg-input)',
              border: '1px solid var(--hc-border)',
              borderRadius: '4px',
              fontSize: '14px',
              color: 'var(--hc-text)',
              cursor: 'pointer',
              outline: 'none',
            }}
          >
            {modelTargetOptions.map((opt) => (
              <option key={opt.value} value={opt.value}>
                {opt.label}
              </option>
            ))}
          </select>
        </div>

        {/* Prompt List */}
        <div
          style={{
            flex: 1,
            overflowY: 'auto',
            padding: '8px',
          }}
        >
          {isLoading ? (
            <div
              style={{
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                height: '128px',
                color: 'var(--hc-text-subtle)',
              }}
            >
              Loading...
            </div>
          ) : filteredPrompts.length === 0 ? (
            <div
              style={{
                textAlign: 'center',
                color: 'var(--hc-text-subtle)',
                padding: '32px 0',
              }}
            >
              <p>No prompts found</p>
              <button
                onClick={handleCreateNew}
                style={{
                  marginTop: '8px',
                  color: 'var(--hc-primary)',
                  backgroundColor: 'transparent',
                  border: 'none',
                  cursor: 'pointer',
                  fontSize: '14px',
                  textDecoration: 'underline',
                }}
              >
                Create one
              </button>
            </div>
          ) : (
            <div style={{ display: 'flex', flexDirection: 'column', gap: '4px' }}>
              {filteredPrompts.map((prompt) => (
                <PromptListItem
                  key={prompt.id}
                  prompt={prompt}
                  isSelected={selectedPrompt?.id === prompt.id}
                  onSelect={() => handleSelectPrompt(prompt)}
                  onEdit={() => handleEdit(prompt)}
                  onDuplicate={() => handleDuplicate(prompt)}
                  onDelete={() => handleDelete(prompt.id)}
                />
              ))}
            </div>
          )}
        </div>
      </div>

      {/* Prompt Details */}
      <div style={{ flex: 1, padding: '24px', overflowY: 'auto' }}>
        {selectedPrompt ? (
          <PromptDetails
            prompt={selectedPrompt}
            versions={promptVersions}
            onEdit={() => handleEdit(selectedPrompt)}
            onDuplicate={() => handleDuplicate(selectedPrompt)}
            onDelete={() => handleDelete(selectedPrompt.id)}
            onSelectVersion={(version) => selectPrompt(version)}
          />
        ) : (
          <div
            style={{
              height: '100%',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              color: 'var(--hc-text-subtle)',
            }}
          >
            Select a prompt to view details
          </div>
        )}
      </div>

      {/* Prompt Editor Modal */}
      {editorOpen && (
        <PromptEditor
          prompt={editingPrompt}
          onClose={handleCloseEditor}
          onSave={() => {
            handleCloseEditor();
            loadPrompts();
          }}
        />
      )}

      {/* Duplicate Modal */}
      {duplicateModalOpen && (
        <>
          <div
            onClick={() => setDuplicateModalOpen(false)}
            style={{
              position: 'fixed',
              inset: 0,
              backgroundColor: 'rgba(9, 30, 66, 0.54)',
              zIndex: 100,
            }}
          />
          <div
            style={{
              position: 'fixed',
              top: '50%',
              left: '50%',
              transform: 'translate(-50%, -50%)',
              width: '400px',
              backgroundColor: 'var(--hc-bg-card)',
              borderRadius: '8px',
              boxShadow: '0 8px 16px rgba(9, 30, 66, 0.25)',
              zIndex: 101,
              padding: '24px',
            }}
          >
            <h3 style={{ fontSize: '18px', fontWeight: 500, marginBottom: '16px', color: 'var(--hc-text)' }}>
              Duplicate Prompt
            </h3>
            <input
              type="text"
              value={duplicateName}
              onChange={(e) => setDuplicateName(e.target.value)}
              placeholder="New prompt name"
              style={{
                width: '100%',
                padding: '10px 12px',
                backgroundColor: 'var(--hc-bg-input)',
                border: '1px solid var(--hc-border)',
                borderRadius: '4px',
                fontSize: '14px',
                color: 'var(--hc-text)',
                marginBottom: '16px',
              }}
              autoFocus
            />
            <div style={{ display: 'flex', justifyContent: 'flex-end', gap: '8px' }}>
              <button
                onClick={() => setDuplicateModalOpen(false)}
                className="btn btn-secondary"
              >
                Cancel
              </button>
              <button
                onClick={confirmDuplicate}
                disabled={!duplicateName.trim()}
                className="btn btn-primary"
              >
                Duplicate
              </button>
            </div>
          </div>
        </>
      )}
    </div>
  );
}

// =============================================================================
// Prompt List Item
// =============================================================================

interface PromptListItemProps {
  prompt: TranslationPrompt;
  isSelected: boolean;
  onSelect: () => void;
  onEdit: () => void;
  onDuplicate: () => void;
  onDelete: () => void;
}

function PromptListItem({
  prompt,
  isSelected,
  onSelect,
  onEdit,
  onDuplicate,
  onDelete,
}: PromptListItemProps) {
  const [showActions, setShowActions] = useState(false);
  const isBuiltin = prompt.is_builtin === true;

  return (
    <div
      onClick={onSelect}
      onMouseEnter={() => setShowActions(true)}
      onMouseLeave={() => setShowActions(false)}
      style={{
        width: '100%',
        textAlign: 'left',
        padding: '12px',
        borderRadius: '4px',
        border: isSelected ? '1px solid var(--hc-primary)' : '1px solid transparent',
        backgroundColor: isSelected ? 'var(--hc-primary-subtle)' : 'transparent',
        cursor: 'pointer',
        transition: 'background-color 0.15s',
      }}
      onMouseOver={(e) => {
        if (!isSelected) e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)';
      }}
      onMouseOut={(e) => {
        if (!isSelected) e.currentTarget.style.backgroundColor = 'transparent';
      }}
    >
      <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
        <span style={{ fontWeight: 500, color: 'var(--hc-text)' }}>{prompt.name}</span>
        <div style={{ display: 'flex', alignItems: 'center', gap: '4px' }}>
          <span
            style={{
              fontSize: '12px',
              padding: '2px 8px',
              borderRadius: '4px',
              backgroundColor: getModelTargetColor(prompt.model_target).bg,
              color: getModelTargetColor(prompt.model_target).text,
            }}
          >
            {MODEL_TARGET_LABELS[prompt.model_target]}
          </span>
          <span
            style={{
              fontSize: '11px',
              padding: '2px 6px',
              borderRadius: '4px',
              backgroundColor: 'var(--hc-n40)',
              color: 'var(--hc-n500)',
            }}
          >
            v{prompt.version}
          </span>
        </div>
      </div>

      <div
        style={{
          fontSize: '13px',
          color: 'var(--hc-text-subtle)',
          marginTop: '4px',
          overflow: 'hidden',
          textOverflow: 'ellipsis',
          whiteSpace: 'nowrap',
        }}
      >
        {prompt.system_prompt || prompt.user_template.substring(0, 80)}...
      </div>

      {/* Action buttons (on hover) */}
      {showActions && (
        <div
          style={{
            display: 'flex',
            gap: '4px',
            marginTop: '8px',
          }}
          onClick={(e) => e.stopPropagation()}
        >
          {isBuiltin ? (
            // Built-in prompts: Only show Duplicate button
            <button
              onClick={onDuplicate}
              style={{
                padding: '4px 8px',
                fontSize: '12px',
                backgroundColor: 'var(--hc-primary)',
                color: 'white',
                border: 'none',
                borderRadius: '3px',
                cursor: 'pointer',
                display: 'flex',
                alignItems: 'center',
                gap: '4px',
              }}
            >
              <DocumentDuplicateIcon aria-hidden="true" style={{ width: '12px', height: '12px' }} />
              Duplicate to Edit
            </button>
          ) : (
            // User prompts: Show Edit, Duplicate, Delete
            <>
              <button
                onClick={onEdit}
                style={{
                  padding: '4px 8px',
                  fontSize: '12px',
                  backgroundColor: 'var(--hc-primary)',
                  color: 'white',
                  border: 'none',
                  borderRadius: '3px',
                  cursor: 'pointer',
                }}
              >
                Edit
              </button>
              <button
                onClick={onDuplicate}
                style={{
                  padding: '4px 8px',
                  fontSize: '12px',
                  backgroundColor: 'var(--hc-n30)',
                  color: 'var(--hc-text)',
                  border: 'none',
                  borderRadius: '3px',
                  cursor: 'pointer',
                  display: 'flex',
                  alignItems: 'center',
                  gap: '4px',
                }}
              >
                <DocumentDuplicateIcon aria-hidden="true" style={{ width: '12px', height: '12px' }} />
              </button>
              <button
                onClick={onDelete}
                style={{
                  padding: '4px 8px',
                  fontSize: '12px',
                  backgroundColor: 'transparent',
                  color: 'var(--hc-danger)',
                  border: '1px solid var(--hc-danger)',
                  borderRadius: '3px',
                  cursor: 'pointer',
                  display: 'flex',
                  alignItems: 'center',
                  gap: '4px',
                }}
              >
                <TrashIcon aria-hidden="true" style={{ width: '12px', height: '12px' }} />
              </button>
            </>
          )}
        </div>
      )}
    </div>
  );
}

// =============================================================================
// Prompt Details Panel
// =============================================================================

interface PromptDetailsProps {
  prompt: TranslationPrompt;
  versions: TranslationPrompt[];
  onEdit: () => void;
  onDuplicate: () => void;
  onDelete: () => void;
  onSelectVersion: (version: TranslationPrompt) => void;
}

function PromptDetails({
  prompt,
  versions,
  onEdit,
  onDuplicate,
  onDelete,
  onSelectVersion,
}: PromptDetailsProps) {
  const isBuiltin = prompt.is_builtin === true;

  return (
    <div style={{ maxWidth: '800px' }}>
      {/* Header */}
      <div
        style={{
          display: 'flex',
          alignItems: 'flex-start',
          justifyContent: 'space-between',
          marginBottom: '24px',
        }}
      >
        <div>
          <h1
            style={{
              fontSize: '24px',
              fontWeight: 700,
              color: 'var(--hc-text)',
              marginBottom: '4px',
            }}
          >
            {prompt.name}
          </h1>
          <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
            <span
              style={{
                fontSize: '12px',
                padding: '2px 8px',
                borderRadius: '4px',
                backgroundColor: getModelTargetColor(prompt.model_target).bg,
                color: getModelTargetColor(prompt.model_target).text,
              }}
            >
              {MODEL_TARGET_LABELS[prompt.model_target]}
            </span>
            <span style={{ color: 'var(--hc-text-subtle)', fontSize: '14px' }}>
              Version {prompt.version}
            </span>
            {isBuiltin && (
              <span
                style={{
                  fontSize: '11px',
                  padding: '2px 8px',
                  borderRadius: '4px',
                  backgroundColor: 'var(--hc-n100)',
                  color: 'var(--hc-n600)',
                }}
              >
                Built-in
              </span>
            )}
          </div>
        </div>

        <div style={{ display: 'flex', gap: '8px' }}>
          {isBuiltin ? (
            // Built-in prompts: Only show Duplicate button
            <button
              onClick={onDuplicate}
              style={{
                display: 'flex',
                alignItems: 'center',
                gap: '6px',
                padding: '6px 12px',
                fontSize: '14px',
                backgroundColor: 'var(--hc-primary)',
                color: 'white',
                border: 'none',
                borderRadius: '4px',
                cursor: 'pointer',
              }}
            >
              <DocumentDuplicateIcon aria-hidden="true" style={{ width: '16px', height: '16px' }} />
              Duplicate to Edit
            </button>
          ) : (
            // User prompts: Show Edit, Duplicate, Delete
            <>
              <button
                onClick={onEdit}
                className="btn btn-primary"
              >
                Edit
              </button>
              <button
                onClick={onDuplicate}
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: '6px',
                  padding: '6px 12px',
                  fontSize: '14px',
                  border: '1px solid var(--hc-border)',
                  borderRadius: '4px',
                  backgroundColor: 'transparent',
                  color: 'var(--hc-text)',
                  cursor: 'pointer',
                }}
              >
                <DocumentDuplicateIcon aria-hidden="true" style={{ width: '16px', height: '16px' }} />
                Duplicate
              </button>
              <button
                onClick={onDelete}
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: '6px',
                  padding: '6px 12px',
                  fontSize: '14px',
                  border: '1px solid var(--hc-danger)',
                  borderRadius: '4px',
                  backgroundColor: 'transparent',
                  color: 'var(--hc-danger)',
                  cursor: 'pointer',
                }}
              >
                <TrashIcon aria-hidden="true" style={{ width: '16px', height: '16px' }} />
                Delete
              </button>
            </>
          )}
        </div>
      </div>

      {/* System Prompt */}
      {prompt.system_prompt && (
        <div style={{ marginBottom: '24px' }}>
          <h3
            style={{
              fontSize: '12px',
              fontWeight: 600,
              color: 'var(--hc-text-subtle)',
              textTransform: 'uppercase',
              letterSpacing: '0.04em',
              marginBottom: '8px',
            }}
          >
            System Prompt
          </h3>
          <div
            style={{
              padding: '16px',
              backgroundColor: 'var(--hc-bg-card)',
              border: '1px solid var(--hc-border)',
              borderRadius: '8px',
              fontFamily: 'var(--hc-font-mono)',
              fontSize: '13px',
              lineHeight: '1.6',
              color: 'var(--hc-text)',
              whiteSpace: 'pre-wrap',
            }}
          >
            {prompt.system_prompt}
          </div>
        </div>
      )}

      {/* User Template */}
      <div style={{ marginBottom: '24px' }}>
        <h3
          style={{
            fontSize: '12px',
            fontWeight: 600,
            color: 'var(--hc-text-subtle)',
            textTransform: 'uppercase',
            letterSpacing: '0.04em',
            marginBottom: '8px',
          }}
        >
          User Template
        </h3>
        <div
          style={{
            padding: '16px',
            backgroundColor: 'var(--hc-bg-card)',
            border: '1px solid var(--hc-border)',
            borderRadius: '8px',
            fontFamily: 'var(--hc-font-mono)',
            fontSize: '13px',
            lineHeight: '1.6',
            color: 'var(--hc-text)',
            whiteSpace: 'pre-wrap',
          }}
        >
          <HighlightedTemplate template={prompt.user_template} />
        </div>
      </div>

      {/* Character Cards */}
      {prompt.character_card_ids.length > 0 && (
        <div style={{ marginBottom: '24px' }}>
          <h3
            style={{
              fontSize: '12px',
              fontWeight: 600,
              color: 'var(--hc-text-subtle)',
              textTransform: 'uppercase',
              letterSpacing: '0.04em',
              marginBottom: '8px',
            }}
          >
            Character Cards
          </h3>
          <div style={{ display: 'flex', gap: '8px', flexWrap: 'wrap' }}>
            {prompt.character_card_ids.map((id) => (
              <span
                key={id}
                style={{
                  padding: '6px 12px',
                  backgroundColor: 'var(--hc-purple-100)',
                  color: 'var(--hc-purple-700)',
                  borderRadius: '4px',
                  fontSize: '13px',
                }}
              >
                {id}
              </span>
            ))}
          </div>
        </div>
      )}

      {/* Version History */}
      {versions.length > 1 && (
        <div>
          <h3
            style={{
              fontSize: '12px',
              fontWeight: 600,
              color: 'var(--hc-text-subtle)',
              textTransform: 'uppercase',
              letterSpacing: '0.04em',
              marginBottom: '8px',
              display: 'flex',
              alignItems: 'center',
              gap: '6px',
            }}
          >
            <ClockIcon aria-hidden="true" style={{ width: '14px', height: '14px' }} />
            Version History
          </h3>
          <div
            style={{
              backgroundColor: 'var(--hc-bg-card)',
              border: '1px solid var(--hc-border)',
              borderRadius: '8px',
              overflow: 'hidden',
            }}
          >
            {versions.map((version, index) => (
              <div
                key={version.id}
                onClick={() => onSelectVersion(version)}
                style={{
                  padding: '12px 16px',
                  borderBottom: index < versions.length - 1 ? '1px solid var(--hc-border)' : 'none',
                  cursor: 'pointer',
                  backgroundColor: version.id === prompt.id ? 'var(--hc-primary-subtle)' : 'transparent',
                }}
                onMouseEnter={(e) => {
                  if (version.id !== prompt.id) {
                    e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)';
                  }
                }}
                onMouseLeave={(e) => {
                  if (version.id !== prompt.id) {
                    e.currentTarget.style.backgroundColor = 'transparent';
                  }
                }}
              >
                <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
                  <span style={{ fontWeight: 500, color: 'var(--hc-text)' }}>
                    Version {version.version}
                    {version.id === prompt.id && (
                      <span
                        style={{
                          marginLeft: '8px',
                          fontSize: '11px',
                          padding: '2px 6px',
                          backgroundColor: 'var(--hc-primary)',
                          color: 'white',
                          borderRadius: '3px',
                        }}
                      >
                        Current
                      </span>
                    )}
                  </span>
                  <span style={{ fontSize: '12px', color: 'var(--hc-text-subtle)' }}>
                    {new Date(version.updated_at).toLocaleDateString()}
                  </span>
                </div>
              </div>
            ))}
          </div>
        </div>
      )}

      {/* Metadata */}
      <div
        style={{
          marginTop: '24px',
          padding: '16px',
          backgroundColor: 'var(--hc-n10)',
          borderRadius: '8px',
          fontSize: '12px',
          color: 'var(--hc-text-subtle)',
        }}
      >
        <div style={{ display: 'flex', gap: '24px' }}>
          <div>
            <strong>Created:</strong> {new Date(prompt.created_at).toLocaleString()}
          </div>
          <div>
            <strong>Updated:</strong> {new Date(prompt.updated_at).toLocaleString()}
          </div>
        </div>
      </div>
    </div>
  );
}

// =============================================================================
// Highlighted Template
// =============================================================================

function HighlightedTemplate({ template }: { template: string }) {
  // Highlight placeholders in the template
  const parts = template.split(/(\{[^}]+\})/g);

  return (
    <>
      {parts.map((part, index) => {
        if (part.startsWith('{') && part.endsWith('}')) {
          return (
            <span
              key={index}
              style={{
                backgroundColor: 'var(--hc-primary-subtle)',
                color: 'var(--hc-primary)',
                padding: '2px 4px',
                borderRadius: '3px',
                fontWeight: 500,
              }}
            >
              {part}
            </span>
          );
        }
        return <span key={index}>{part}</span>;
      })}
    </>
  );
}

// =============================================================================
// Utility Functions
// =============================================================================

function getModelTargetColor(target: ModelTarget): { bg: string; text: string } {
  switch (target) {
    case 'translategemma':
      return { bg: 'var(--hc-green-100)', text: 'var(--hc-green-700)' };
    case 'gemma4':
      return { bg: 'var(--hc-purple-100)', text: 'var(--hc-purple-700)' };
    case 'any':
    default:
      return { bg: 'var(--hc-blue-100)', text: 'var(--hc-blue-900)' };
  }
}
