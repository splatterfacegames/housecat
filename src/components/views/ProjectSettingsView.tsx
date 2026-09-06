/**
 * Project Settings View
 *
 * Configure project-specific settings.
 */

import { useState } from 'react';
import { useProjectStore } from '../../stores/projectStore';
import { useTmStore } from '../../stores/tmStore';
import { useUIStore } from '../../stores/uiStore';
import {
  Trash2 as DeleteOutlineIcon,
  TriangleAlert as WarningAmberIcon,
} from 'lucide-react';

export function ProjectSettingsView() {
  const { currentProject, updateProject, deleteProject } = useProjectStore();
  const { tms } = useTmStore();
  const { setCurrentView } = useUIStore();

  const [name, setName] = useState(currentProject?.name || '');
  const [selectedTms, setSelectedTms] = useState<string[]>(
    currentProject?.settings.tm_ids || []
  );
  const [matchThreshold, setMatchThreshold] = useState(
    currentProject?.settings.match_threshold || 75
  );
  const [autoPropagate, setAutoPropagate] = useState(
    currentProject?.settings.auto_propagate || false
  );

  // Delete confirmation state
  const [showDeleteConfirm, setShowDeleteConfirm] = useState(false);
  const [deleteConfirmText, setDeleteConfirmText] = useState('');
  const [isDeleting, setIsDeleting] = useState(false);

  if (!currentProject) {
    return (
      <div
        style={{
          height: '100%',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          color: 'var(--hc-text-subtle)',
        }}
      >
        No project open
      </div>
    );
  }

  const handleSave = async () => {
    if (!currentProject) return;

    await updateProject({
      ...currentProject,
      name,
      settings: {
        ...currentProject.settings,
        tm_ids: selectedTms,
        match_threshold: matchThreshold,
        auto_propagate: autoPropagate,
      },
    });
  };

  const toggleTm = (tmId: string) => {
    setSelectedTms((prev) =>
      prev.includes(tmId)
        ? prev.filter((id) => id !== tmId)
        : [...prev, tmId]
    );
  };

  return (
    <div
      style={{
        height: '100%',
        overflowY: 'auto',
        padding: '24px',
      }}
    >
      <div
        style={{
          maxWidth: '672px',
          margin: '0 auto',
          display: 'flex',
          flexDirection: 'column',
          gap: '32px',
        }}
      >
        <h1
          style={{
            fontSize: '24px',
            fontWeight: 700,
            color: 'var(--hc-text)',
          }}
        >
          Project Settings
        </h1>

        {/* General settings */}
        <section>
          <h2
            style={{
              fontSize: '18px',
              fontWeight: 500,
              color: 'var(--hc-text)',
              marginBottom: '16px',
            }}
          >
            General
          </h2>
          <div style={{ display: 'flex', flexDirection: 'column', gap: '16px' }}>
            <div>
              <label
                style={{
                  display: 'block',
                  fontSize: '14px',
                  fontWeight: 500,
                  color: 'var(--hc-text-subtle)',
                  marginBottom: '4px',
                }}
              >
                Project Name
              </label>
              <input
                type="text"
                value={name}
                onChange={(e) => setName(e.target.value)}
                style={{
                  width: '100%',
                  padding: '8px 12px',
                  backgroundColor: 'var(--hc-bg-input)',
                  border: '1px solid var(--hc-border)',
                  borderRadius: '4px',
                  fontSize: '14px',
                  color: 'var(--hc-text)',
                  outline: 'none',
                }}
              />
            </div>

            <div
              style={{
                display: 'grid',
                gridTemplateColumns: 'repeat(2, 1fr)',
                gap: '16px',
              }}
            >
              <div>
                <label
                  style={{
                    display: 'block',
                    fontSize: '14px',
                    fontWeight: 500,
                    color: 'var(--hc-text-subtle)',
                    marginBottom: '4px',
                  }}
                >
                  Source Language
                </label>
                <input
                  type="text"
                  value={currentProject.source_lang}
                  disabled
                  style={{
                    width: '100%',
                    padding: '8px 12px',
                    backgroundColor: 'var(--hc-bg-input)',
                    border: '1px solid var(--hc-border)',
                    borderRadius: '4px',
                    fontSize: '14px',
                    color: 'var(--hc-text)',
                    opacity: 0.5,
                    cursor: 'not-allowed',
                  }}
                />
              </div>
              <div>
                <label
                  style={{
                    display: 'block',
                    fontSize: '14px',
                    fontWeight: 500,
                    color: 'var(--hc-text-subtle)',
                    marginBottom: '4px',
                  }}
                >
                  Target Language
                </label>
                <input
                  type="text"
                  value={currentProject.target_lang}
                  disabled
                  style={{
                    width: '100%',
                    padding: '8px 12px',
                    backgroundColor: 'var(--hc-bg-input)',
                    border: '1px solid var(--hc-border)',
                    borderRadius: '4px',
                    fontSize: '14px',
                    color: 'var(--hc-text)',
                    opacity: 0.5,
                    cursor: 'not-allowed',
                  }}
                />
              </div>
            </div>
          </div>
        </section>

        {/* TM settings */}
        <section>
          <h2
            style={{
              fontSize: '18px',
              fontWeight: 500,
              color: 'var(--hc-text)',
              marginBottom: '16px',
            }}
          >
            Translation Memory
          </h2>
          <div style={{ display: 'flex', flexDirection: 'column', gap: '16px' }}>
            <div>
              <label
                style={{
                  display: 'block',
                  fontSize: '14px',
                  fontWeight: 500,
                  color: 'var(--hc-text-subtle)',
                  marginBottom: '8px',
                }}
              >
                Active TMs
              </label>
              <div style={{ display: 'flex', flexDirection: 'column', gap: '8px' }}>
                {tms.length === 0 ? (
                  <p
                    style={{
                      fontSize: '14px',
                      color: 'var(--hc-text-subtle)',
                    }}
                  >
                    No translation memories available
                  </p>
                ) : (
                  tms.map((tm) => (
                    <label
                      key={tm.id}
                      style={{
                        display: 'flex',
                        alignItems: 'center',
                        gap: '12px',
                        padding: '12px',
                        backgroundColor: 'var(--hc-bg-card)',
                        borderRadius: '4px',
                        cursor: 'pointer',
                      }}
                      onMouseEnter={(e) => e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)'}
                      onMouseLeave={(e) => e.currentTarget.style.backgroundColor = 'var(--hc-bg-card)'}
                    >
                      <input
                        type="checkbox"
                        checked={selectedTms.includes(tm.id)}
                        onChange={() => toggleTm(tm.id)}
                        style={{
                          width: '16px',
                          height: '16px',
                          cursor: 'pointer',
                        }}
                      />
                      <div style={{ flex: 1 }}>
                        <div
                          style={{
                            fontWeight: 500,
                            color: 'var(--hc-text)',
                          }}
                        >
                          {tm.name}
                        </div>
                        <div
                          style={{
                            fontSize: '14px',
                            color: 'var(--hc-text-subtle)',
                          }}
                        >
                          {tm.source_lang} → {tm.target_lang} · {tm.entry_count} entries
                        </div>
                      </div>
                      <span
                        style={{
                          fontSize: '12px',
                          padding: '2px 8px',
                          borderRadius: '4px',
                          backgroundColor: tm.tm_type === 'master'
                            ? 'var(--hc-primary-subtle)'
                            : 'var(--hc-success-subtle)',
                          color: tm.tm_type === 'master'
                            ? 'var(--hc-primary)'
                            : 'var(--hc-success)',
                        }}
                      >
                        {tm.tm_type}
                      </span>
                    </label>
                  ))
                )}
              </div>
            </div>

            <div>
              <label
                style={{
                  display: 'block',
                  fontSize: '14px',
                  fontWeight: 500,
                  color: 'var(--hc-text-subtle)',
                  marginBottom: '4px',
                }}
              >
                Fuzzy Match Threshold: {matchThreshold}%
              </label>
              <input
                type="range"
                min="50"
                max="99"
                value={matchThreshold}
                onChange={(e) => setMatchThreshold(Number(e.target.value))}
                style={{
                  width: '100%',
                  cursor: 'pointer',
                }}
              />
            </div>

            <label
              style={{
                display: 'flex',
                alignItems: 'center',
                gap: '12px',
                cursor: 'pointer',
              }}
            >
              <input
                type="checkbox"
                checked={autoPropagate}
                onChange={(e) => setAutoPropagate(e.target.checked)}
                style={{
                  width: '16px',
                  height: '16px',
                  cursor: 'pointer',
                }}
              />
              <span
                style={{
                  fontSize: '14px',
                  color: 'var(--hc-text)',
                }}
              >
                Auto-propagate 100% matches
              </span>
            </label>
          </div>
        </section>

        {/* Save button */}
        <div style={{ display: 'flex', justifyContent: 'flex-end' }}>
          <button
            onClick={handleSave}
            style={{
              padding: '8px 16px',
              backgroundColor: 'var(--hc-primary)',
              color: 'white',
              border: 'none',
              borderRadius: '4px',
              fontSize: '14px',
              fontWeight: 500,
              cursor: 'pointer',
              transition: 'opacity 0.15s',
            }}
            onMouseEnter={(e) => e.currentTarget.style.opacity = '0.9'}
            onMouseLeave={(e) => e.currentTarget.style.opacity = '1'}
          >
            Save Changes
          </button>
        </div>

        {/* Danger Zone */}
        <section
          style={{
            marginTop: '32px',
            padding: '24px',
            backgroundColor: 'var(--hc-red-50)',
            border: '1px solid var(--hc-red-200)',
            borderRadius: '8px',
          }}
        >
          <h2
            style={{
              fontSize: '18px',
              fontWeight: 500,
              color: 'var(--hc-red-700)',
              marginBottom: '8px',
              display: 'flex',
              alignItems: 'center',
              gap: '8px',
            }}
          >
            <WarningAmberIcon aria-hidden="true" size={20} style={{ flexShrink: 0 }} />
            Danger Zone
          </h2>
          <p
            style={{
              fontSize: '14px',
              color: 'var(--hc-red-600)',
              marginBottom: '16px',
            }}
          >
            Deleting a project is permanent and cannot be undone. All project files and segments will be removed from the database.
          </p>

          {!showDeleteConfirm ? (
            <button
              onClick={() => setShowDeleteConfirm(true)}
              style={{
                display: 'flex',
                alignItems: 'center',
                gap: '8px',
                padding: '8px 16px',
                backgroundColor: 'transparent',
                color: 'var(--hc-red-600)',
                border: '1px solid var(--hc-red-300)',
                borderRadius: '4px',
                fontSize: '14px',
                fontWeight: 500,
                cursor: 'pointer',
                transition: 'all 0.15s',
              }}
              onMouseEnter={(e) => {
                e.currentTarget.style.backgroundColor = 'var(--hc-red-100)';
                e.currentTarget.style.borderColor = 'var(--hc-red-400)';
              }}
              onMouseLeave={(e) => {
                e.currentTarget.style.backgroundColor = 'transparent';
                e.currentTarget.style.borderColor = 'var(--hc-red-300)';
              }}
            >
              <DeleteOutlineIcon aria-hidden="true" size={18} style={{ flexShrink: 0 }} />
              Delete Project
            </button>
          ) : (
            <div
              style={{
                padding: '16px',
                backgroundColor: 'var(--hc-bg-card)',
                borderRadius: '6px',
                border: '1px solid var(--hc-red-300)',
              }}
            >
              <p
                style={{
                  fontSize: '14px',
                  color: 'var(--hc-text)',
                  marginBottom: '12px',
                }}
              >
                To confirm deletion, type <strong>{currentProject.name}</strong> below:
              </p>
              <input
                type="text"
                value={deleteConfirmText}
                onChange={(e) => setDeleteConfirmText(e.target.value)}
                placeholder="Type project name to confirm"
                style={{
                  width: '100%',
                  padding: '8px 12px',
                  backgroundColor: 'var(--hc-bg-input)',
                  border: '1px solid var(--hc-border)',
                  borderRadius: '4px',
                  fontSize: '14px',
                  color: 'var(--hc-text)',
                  outline: 'none',
                  marginBottom: '12px',
                }}
                autoFocus
              />
              <div style={{ display: 'flex', gap: '8px', justifyContent: 'flex-end' }}>
                <button
                  onClick={() => {
                    setShowDeleteConfirm(false);
                    setDeleteConfirmText('');
                  }}
                  style={{
                    padding: '8px 16px',
                    backgroundColor: 'transparent',
                    color: 'var(--hc-text)',
                    border: '1px solid var(--hc-border)',
                    borderRadius: '4px',
                    fontSize: '14px',
                    cursor: 'pointer',
                  }}
                >
                  Cancel
                </button>
                <button
                  onClick={async () => {
                    if (deleteConfirmText !== currentProject.name) return;
                    setIsDeleting(true);
                    try {
                      await deleteProject(currentProject.id);
                      if (useProjectStore.getState().error) return;
                      setCurrentView('editor');
                    } catch (error) {
                      console.error('Failed to delete project:', error);
                      alert(`Failed to delete project: ${error}`);
                    } finally {
                      setIsDeleting(false);
                    }
                  }}
                  disabled={deleteConfirmText !== currentProject.name || isDeleting}
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    gap: '8px',
                    padding: '8px 16px',
                    backgroundColor: deleteConfirmText === currentProject.name
                      ? 'var(--hc-red-500)'
                      : 'var(--hc-red-200)',
                    color: 'white',
                    border: 'none',
                    borderRadius: '4px',
                    fontSize: '14px',
                    fontWeight: 500,
                    cursor: deleteConfirmText === currentProject.name ? 'pointer' : 'not-allowed',
                    opacity: isDeleting ? 0.7 : 1,
                  }}
                >
                  <DeleteOutlineIcon aria-hidden="true" size={18} style={{ flexShrink: 0 }} />
                  {isDeleting ? 'Deleting...' : 'Delete Project'}
                </button>
              </div>
            </div>
          )}
        </section>
      </div>
    </div>
  );
}
