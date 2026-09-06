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
import { Modal, ConfirmModal } from '../ui/Modal';
import { Button } from '../ui/Button';
import { Input } from '../ui/Input';
import { Select } from '../ui/Select';
import { toast } from '../ui/Toast';

import {
  Plus as PlusIcon,
  Trash2 as TrashIcon,
  Copy as DocumentDuplicateIcon,
  Clock as ClockIcon,
} from 'lucide-react';

export function PromptsView() {
  const {
    selectedPrompt,
    promptVersions,
    isLoading,
    isSaving,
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
  const [duplicateError, setDuplicateError] = useState<string | null>(null);
  const [deleteId, setDeleteId] = useState<string | null>(null);
  const [deleting, setDeleting] = useState(false);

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

  const handleDelete = useCallback((id: string) => setDeleteId(id), []);
  const confirmDelete = useCallback(async () => {
    if (!deleteId || deleting) return;
    setDeleting(true);
    try { await deletePrompt(deleteId); setDeleteId(null); }
    catch (error) { toast.error(error instanceof Error ? error.message : 'Failed to delete prompt'); }
    finally { setDeleting(false); }
  }, [deleteId, deleting, deletePrompt]);

  const handleDuplicate = useCallback((prompt: TranslationPrompt) => {
    selectPrompt(prompt);
    setDuplicateName(`${prompt.name} (Copy)`);
    setDuplicateError(null);
    setDuplicateModalOpen(true);
  }, [selectPrompt]);

  const confirmDuplicate = useCallback(async () => {
    if (!selectedPrompt || !duplicateName.trim() || isSaving) return;
    setDuplicateError(null);
    try {
      await duplicatePrompt(selectedPrompt.id, duplicateName.trim());
      setDuplicateModalOpen(false);
      setDuplicateName('');
    } catch (error) { setDuplicateError(error instanceof Error ? error.message : 'Failed to duplicate prompt'); }
  }, [selectedPrompt, duplicateName, duplicatePrompt, isSaving]);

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
            <Button size="sm" variant="ghost"
              onClick={handleCreateNew}
              title="Create new prompt"
            >
              <PlusIcon aria-hidden="true" style={{ width: '20px', height: '20px' }} />
            </Button>
          </div>

          <Input aria-label="Search prompts" fullWidth value={searchQuery}
            onChange={event => setSearchQuery(event.target.value)} placeholder="Search prompts..." />
          <Select aria-label="Filter by target model" fullWidth value={modelTargetFilter}
            onChange={value => setModelTargetFilter(value as ModelTarget | 'all')} options={modelTargetOptions} />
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
              <Button size="sm" variant="ghost"
                onClick={handleCreateNew}
              >
                Create one
              </Button>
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

      <Modal isOpen={duplicateModalOpen} onClose={() => { if (!isSaving) setDuplicateModalOpen(false); }}
        title="Duplicate Prompt" size="md" closeOnEscape={!isSaving} closeOnOverlayClick={!isSaving}
        footer={<><Button variant="secondary" onClick={() => setDuplicateModalOpen(false)} disabled={isSaving}>Cancel</Button>
          <Button onClick={confirmDuplicate} disabled={!duplicateName.trim() || isSaving} loading={isSaving}>Duplicate</Button></>}>
        {duplicateError && <p role="alert" style={{ color: 'var(--hc-danger)' }}>{duplicateError}</p>}
        <Input label="New prompt name" fullWidth autoFocus disabled={isSaving} value={duplicateName}
          onChange={event => setDuplicateName(event.target.value)} placeholder="New prompt name" />
      </Modal>
      <ConfirmModal isOpen={deleteId !== null} onClose={() => { if (!deleting) setDeleteId(null); }}
        onConfirm={confirmDelete} title="Delete prompt" message="Delete this prompt and all its versions?"
        confirmText="Delete" variant="danger" loading={deleting} />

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
            <Button size="sm" variant="ghost"
              onClick={onDuplicate}
            >
              <DocumentDuplicateIcon aria-hidden="true" style={{ width: '12px', height: '12px' }} />
              Duplicate to Edit
            </Button>
          ) : (
            // User prompts: Show Edit, Duplicate, Delete
            <>
              <Button size="sm" variant="ghost"
                onClick={onEdit}
              >
                Edit
              </Button>
              <Button size="sm" variant="ghost"
                onClick={onDuplicate}
              >
                <DocumentDuplicateIcon aria-hidden="true" style={{ width: '12px', height: '12px' }} />
              </Button>
              <Button size="sm" variant="ghost"
                onClick={onDelete}
              >
                <TrashIcon aria-hidden="true" style={{ width: '12px', height: '12px' }} />
              </Button>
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
            <Button size="sm" variant="ghost"
              onClick={onDuplicate}
            >
              <DocumentDuplicateIcon aria-hidden="true" style={{ width: '16px', height: '16px' }} />
              Duplicate to Edit
            </Button>
          ) : (
            // User prompts: Show Edit, Duplicate, Delete
            <>
              <Button
                onClick={onEdit}
              >
                Edit
              </Button>
              <Button size="sm" variant="ghost"
                onClick={onDuplicate}
              >
                <DocumentDuplicateIcon aria-hidden="true" style={{ width: '16px', height: '16px' }} />
                Duplicate
              </Button>
              <Button size="sm" variant="ghost"
                onClick={onDelete}
              >
                <TrashIcon aria-hidden="true" style={{ width: '16px', height: '16px' }} />
                Delete
              </Button>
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
