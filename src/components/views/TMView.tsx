/**
 * TM Management View
 *
 * Full-page view for managing translation memories.
 */

import { useEffect, useState } from 'react';
import { useTmStore } from '../../stores/tmStore';
import { useUIStore } from '../../stores/uiStore';
import type { TranslationMemory } from '../../types';
import { TMImportModal } from '../tm/TMImportModal';
import { Download as ArrowDownTrayIcon, Upload as ArrowUpTrayIcon, Search as MagnifyingGlassIcon, Plus as PlusIcon, Trash2 as TrashIcon } from 'lucide-react';

export function TMView() {
  const { tms, loadTms, deleteTm, isLoading } = useTmStore();
  const { openNewTmModal } = useUIStore();
  const [selectedTmId, setSelectedTmId] = useState<string | null>(null);
  // Derived from the store so counts stay live after an import
  const selectedTm: TranslationMemory | null =
    tms.find((tm) => tm.id === selectedTmId) ?? null;
  const [searchQuery, setSearchQuery] = useState('');
  const [importModalOpen, setImportModalOpen] = useState(false);

  useEffect(() => {
    loadTms();
  }, [loadTms]);

  const filteredTms = tms.filter(
    (tm) =>
      tm.name.toLowerCase().includes(searchQuery.toLowerCase()) ||
      tm.source_lang.toLowerCase().includes(searchQuery.toLowerCase()) ||
      tm.target_lang.toLowerCase().includes(searchQuery.toLowerCase())
  );

  const handleDelete = async (id: string) => {
    if (confirm('Are you sure you want to delete this translation memory?')) {
      await deleteTm(id);
      if (selectedTmId === id) {
        setSelectedTmId(null);
      }
    }
  };

  return (
    <div style={{ height: '100%', display: 'flex' }}>
      {/* TM List */}
      <div
        style={{
          width: '320px',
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
              Translation Memories
            </h2>
            <button
              onClick={() => openNewTmModal()}
              style={{
                padding: '8px',
                borderRadius: '4px',
                backgroundColor: 'transparent',
                border: 'none',
                cursor: 'pointer',
                color: 'var(--hc-primary)',
              }}
              title="Create new TM"
              onMouseEnter={(e) => e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)'}
              onMouseLeave={(e) => e.currentTarget.style.backgroundColor = 'transparent'}
            >
              <PlusIcon style={{ width: '20px', height: '20px' }} />
            </button>
          </div>

          {/* Search */}
          <div style={{ position: 'relative' }}>
            <MagnifyingGlassIcon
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
              placeholder="Search TMs..."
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
        </div>

        {/* TM List */}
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
          ) : filteredTms.length === 0 ? (
            <div
              style={{
                textAlign: 'center',
                color: 'var(--hc-text-subtle)',
                padding: '32px 0',
              }}
            >
              <p>No translation memories</p>
              <button
                onClick={() => openNewTmModal()}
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
              {filteredTms.map((tm) => (
                <button
                  key={tm.id}
                  onClick={() => setSelectedTmId(tm.id)}
                  style={{
                    width: '100%',
                    textAlign: 'left',
                    padding: '12px',
                    borderRadius: '4px',
                    border: selectedTm?.id === tm.id
                      ? '1px solid var(--hc-primary)'
                      : '1px solid transparent',
                    backgroundColor: selectedTm?.id === tm.id
                      ? 'var(--hc-primary-subtle)'
                      : 'transparent',
                    cursor: 'pointer',
                    transition: 'background-color 0.15s',
                  }}
                  onMouseEnter={(e) => {
                    if (selectedTm?.id !== tm.id) {
                      e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)';
                    }
                  }}
                  onMouseLeave={(e) => {
                    if (selectedTm?.id !== tm.id) {
                      e.currentTarget.style.backgroundColor = 'transparent';
                    }
                  }}
                >
                  <div
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'space-between',
                    }}
                  >
                    <span
                      style={{
                        fontWeight: 500,
                        color: 'var(--hc-text)',
                      }}
                    >
                      {tm.name}
                    </span>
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
                  </div>
                  <div
                    style={{
                      fontSize: '14px',
                      color: 'var(--hc-text-subtle)',
                      marginTop: '4px',
                    }}
                  >
                    {tm.source_lang} → {tm.target_lang}
                  </div>
                  <div
                    style={{
                      fontSize: '12px',
                      color: 'var(--hc-text-subtlest)',
                      marginTop: '4px',
                    }}
                  >
                    {tm.entry_count.toLocaleString()} entries
                  </div>
                </button>
              ))}
            </div>
          )}
        </div>
      </div>

      {/* TM Details */}
      <div style={{ flex: 1, padding: '24px' }}>
        {selectedTm ? (
          <div style={{ maxWidth: '672px' }}>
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
                  }}
                >
                  {selectedTm.name}
                </h1>
                <p
                  style={{
                    color: 'var(--hc-text-subtle)',
                    marginTop: '4px',
                  }}
                >
                  {selectedTm.source_lang} → {selectedTm.target_lang}
                </p>
              </div>

              <div style={{ display: 'flex', gap: '8px' }}>
                <button
                  onClick={() => setImportModalOpen(true)}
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
                  title="Import TMX"
                  onMouseEnter={(e) => e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)'}
                  onMouseLeave={(e) => e.currentTarget.style.backgroundColor = 'transparent'}
                >
                  <ArrowDownTrayIcon style={{ width: '16px', height: '16px' }} />
                  Import
                </button>
                <button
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
                  title="Export TMX"
                  onMouseEnter={(e) => e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)'}
                  onMouseLeave={(e) => e.currentTarget.style.backgroundColor = 'transparent'}
                >
                  <ArrowUpTrayIcon style={{ width: '16px', height: '16px' }} />
                  Export
                </button>
                <button
                  onClick={() => handleDelete(selectedTm.id)}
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
                  onMouseEnter={(e) => e.currentTarget.style.backgroundColor = 'var(--hc-danger-subtle)'}
                  onMouseLeave={(e) => e.currentTarget.style.backgroundColor = 'transparent'}
                >
                  <TrashIcon style={{ width: '16px', height: '16px' }} />
                  Delete
                </button>
              </div>
            </div>

            {/* Stats */}
            <div
              style={{
                display: 'grid',
                gridTemplateColumns: 'repeat(3, 1fr)',
                gap: '16px',
                marginBottom: '32px',
              }}
            >
              <div
                style={{
                  padding: '16px',
                  backgroundColor: 'var(--hc-bg-card)',
                  borderRadius: '8px',
                }}
              >
                <div
                  style={{
                    fontSize: '24px',
                    fontWeight: 700,
                    color: 'var(--hc-text)',
                  }}
                >
                  {selectedTm.entry_count.toLocaleString()}
                </div>
                <div
                  style={{
                    fontSize: '14px',
                    color: 'var(--hc-text-subtle)',
                  }}
                >
                  Translation Units
                </div>
              </div>
              <div
                style={{
                  padding: '16px',
                  backgroundColor: 'var(--hc-bg-card)',
                  borderRadius: '8px',
                }}
              >
                <div
                  style={{
                    fontSize: '24px',
                    fontWeight: 700,
                    color: 'var(--hc-text)',
                    textTransform: 'capitalize',
                  }}
                >
                  {selectedTm.tm_type}
                </div>
                <div
                  style={{
                    fontSize: '14px',
                    color: 'var(--hc-text-subtle)',
                  }}
                >
                  TM Type
                </div>
              </div>
              <div
                style={{
                  padding: '16px',
                  backgroundColor: 'var(--hc-bg-card)',
                  borderRadius: '8px',
                }}
              >
                <div
                  style={{
                    fontSize: '24px',
                    fontWeight: 700,
                    color: 'var(--hc-text)',
                  }}
                >
                  {new Date(selectedTm.created_at).toLocaleDateString()}
                </div>
                <div
                  style={{
                    fontSize: '14px',
                    color: 'var(--hc-text-subtle)',
                  }}
                >
                  Created
                </div>
              </div>
            </div>

            {/* Info */}
            <div
              style={{
                backgroundColor: 'var(--hc-bg-card)',
                borderRadius: '8px',
                padding: '16px',
              }}
            >
              <h3
                style={{
                  fontWeight: 500,
                  color: 'var(--hc-text)',
                  marginBottom: '8px',
                }}
              >
                About {selectedTm.tm_type === 'master' ? 'Master' : 'Project'} TMs
              </h3>
              {selectedTm.tm_type === 'master' ? (
                <p
                  style={{
                    fontSize: '14px',
                    color: 'var(--hc-text-subtle)',
                  }}
                >
                  Master TMs are your personal translation memories that are never shared with clients.
                  They accumulate your translations over time and help maintain consistency across all projects.
                </p>
              ) : (
                <p
                  style={{
                    fontSize: '14px',
                    color: 'var(--hc-text-subtle)',
                  }}
                >
                  Project TMs are client-specific and can be exported when delivering work.
                  They only contain translations from the associated project or client.
                </p>
              )}
            </div>
          </div>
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
            Select a translation memory to view details
          </div>
        )}
      </div>

      {/* Import Modal */}
      {selectedTm && (
        <TMImportModal
          isOpen={importModalOpen}
          onClose={() => setImportModalOpen(false)}
          tmId={selectedTm.id}
          tmName={selectedTm.name}
          onImportComplete={() => {
            loadTms(); // Refresh the TM list to show updated count
          }}
        />
      )}
    </div>
  );
}
