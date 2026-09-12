/**
 * Glossary Management View
 *
 * Full-page view for managing glossaries.
 */

import { useEffect, useState } from 'react';
import { useUIStore } from '../../stores/uiStore';
import { useGlossaryStore } from '../../stores/glossaryStore';
import { GlossaryEntryEditDialog } from '../glossary/GlossaryEntryEditDialog';
import { openDialog, saveDialog } from '../../lib/tauri';
import type { GlossaryEntry } from '../../types';
import { Search as MagnifyingGlassIcon, Plus as PlusIcon, Pencil as PencilIcon, Trash2 as TrashIcon, Upload as UploadIcon, Download as DownloadIcon } from 'lucide-react';
export function GlossaryView() {
  const { openNewGlossaryModal } = useUIStore();
  const {
    glossaries,
    entries,
    selectedGlossaryId,
    error,
    loadGlossaries,
    selectGlossary,
    deleteGlossary,
    addEntry,
    updateEntry,
    deleteEntry,
    importTbx,
    exportTbx,
  } = useGlossaryStore();
  const [searchQuery, setSearchQuery] = useState('');
  const [sourceTerm, setSourceTerm] = useState('');
  const [targetTerm, setTargetTerm] = useState('');
  const [editingEntry, setEditingEntry] = useState<GlossaryEntry | null>(null);
  const [isImporting, setIsImporting] = useState(false);
  const [isExporting, setIsExporting] = useState(false);

  useEffect(() => {
    loadGlossaries();
  }, [loadGlossaries]);

  const selectedGlossary =
    glossaries.find((g) => g.id === selectedGlossaryId) ?? null;

  const visibleGlossaries = glossaries.filter((g) =>
    g.name.toLowerCase().includes(searchQuery.trim().toLowerCase())
  );

  const handleAddEntry = async () => {
    if (!sourceTerm.trim() || !targetTerm.trim()) return;
    await addEntry(sourceTerm.trim(), targetTerm.trim());
    setSourceTerm('');
    setTargetTerm('');
  };

  const handleImportTbx = async () => {
    if (!selectedGlossary || isImporting) return;
    const selected = await openDialog({
      multiple: false,
      filters: [
        { name: 'TBX Termbase', extensions: ['tbx'] },
        { name: 'All Files', extensions: ['*'] },
      ],
    });
    if (typeof selected !== 'string' || !selected) return;
    setIsImporting(true);
    try {
      await importTbx(selectedGlossary.id, selected);
    } catch {
      // The store records the failure for display.
    } finally {
      setIsImporting(false);
    }
  };

  const handleExportTbx = async () => {
    if (!selectedGlossary || isExporting) return;
    const selected = await saveDialog({
      title: 'Export glossary as TBX',
      defaultPath: `${selectedGlossary.name || 'glossary'}.tbx`,
      filters: [
        { name: 'TBX Termbase', extensions: ['tbx'] },
        { name: 'All Files', extensions: ['*'] },
      ],
    });
    if (!selected) return;
    setIsExporting(true);
    try {
      await exportTbx(selectedGlossary.id, selected);
    } catch {
      // The store records the failure for display.
    } finally {
      setIsExporting(false);
    }
  };

  return (
    <div style={{ height: '100%', display: 'flex' }}>
      {/* Glossary List */}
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
              Glossaries
            </h2>
            <button
              onClick={openNewGlossaryModal}
              style={{
                padding: '8px',
                borderRadius: '4px',
                backgroundColor: 'transparent',
                border: 'none',
                cursor: 'pointer',
                color: 'var(--hc-primary)',
              }}
              title="Create new glossary"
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
              placeholder="Search glossaries..."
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

        {/* Glossary List */}
        <div
          style={{
            flex: 1,
            overflowY: 'auto',
            padding: '8px',
          }}
        >
          {visibleGlossaries.length === 0 ? (
            <div
              style={{
                textAlign: 'center',
                color: 'var(--hc-text-subtle)',
                padding: '32px 0',
              }}
            >
              <p>{glossaries.length === 0 ? 'No glossaries' : 'No matches'}</p>
              {glossaries.length === 0 && (
                <button
                  onClick={openNewGlossaryModal}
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
              )}
            </div>
          ) : (
            visibleGlossaries.map((glossary) => (
              <div
                key={glossary.id}
                onClick={() => selectGlossary(glossary.id)}
                style={{
                  padding: '12px',
                  borderRadius: '4px',
                  cursor: 'pointer',
                  marginBottom: '4px',
                  backgroundColor:
                    glossary.id === selectedGlossaryId
                      ? 'var(--hc-bg-hover)'
                      : 'transparent',
                  border: `1px solid ${
                    glossary.id === selectedGlossaryId
                      ? 'var(--hc-primary)'
                      : 'transparent'
                  }`,
                }}
              >
                <div
                  style={{
                    fontSize: '14px',
                    fontWeight: 500,
                    color: 'var(--hc-text)',
                  }}
                >
                  {glossary.name}
                </div>
                <div style={{ fontSize: '12px', color: 'var(--hc-text-subtle)' }}>
                  {glossary.source_lang} → {glossary.target_lang} ·{' '}
                  {glossary.entry_count} terms
                </div>
              </div>
            ))
          )}
        </div>
      </div>

      {/* Glossary Details */}
      <div style={{ flex: 1, display: 'flex', flexDirection: 'column' }}>
        {error && (
          <div
            style={{
              margin: '16px 24px 0',
              padding: '12px',
              borderRadius: '3px',
              fontSize: '14px',
              backgroundColor: 'var(--hc-danger-subtle)',
              color: 'var(--hc-red-700)',
              border: '1px solid var(--hc-red-400)',
            }}
          >
            {error}
          </div>
        )}

        {!selectedGlossary ? (
          <div
            style={{
              flex: 1,
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              color: 'var(--hc-text-subtle)',
            }}
          >
            Select a glossary to view and edit entries
          </div>
        ) : (
          <>
            <div
              style={{
                padding: '16px 24px',
                borderBottom: '1px solid var(--hc-border)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'space-between',
              }}
            >
              <div>
                <div
                  style={{
                    fontSize: '16px',
                    fontWeight: 600,
                    color: 'var(--hc-text)',
                  }}
                >
                  {selectedGlossary.name}
                </div>
                <div style={{ fontSize: '12px', color: 'var(--hc-text-subtle)' }}>
                  {selectedGlossary.source_lang} → {selectedGlossary.target_lang}
                </div>
              </div>
              <div style={{ display: 'flex', gap: '8px' }}>
                <button
                  onClick={handleImportTbx}
                  disabled={isImporting}
                  className="btn btn-secondary"
                  title="Import a TBX termbase file"
                  style={{ opacity: isImporting ? 0.5 : 1 }}
                >
                  <UploadIcon style={{ width: '14px', height: '14px', verticalAlign: '-2px', marginRight: '4px' }} />
                  {isImporting ? 'Importing…' : 'Import TBX'}
                </button>
                <button
                  onClick={handleExportTbx}
                  disabled={isExporting}
                  className="btn btn-secondary"
                  title="Export this glossary as TBX"
                  style={{ opacity: isExporting ? 0.5 : 1 }}
                >
                  <DownloadIcon style={{ width: '14px', height: '14px', verticalAlign: '-2px', marginRight: '4px' }} />
                  {isExporting ? 'Exporting…' : 'Export TBX'}
                </button>
                <button
                  onClick={() => deleteGlossary(selectedGlossary.id)}
                  className="btn btn-secondary"
                >
                  Delete glossary
                </button>
              </div>
            </div>

            <div
              style={{
                padding: '16px 24px',
                display: 'flex',
                gap: '8px',
                borderBottom: '1px solid var(--hc-border)',
              }}
            >
              <input
                type="text"
                value={sourceTerm}
                onChange={(e) => setSourceTerm(e.target.value)}
                placeholder="Source term"
                style={{
                  flex: 1,
                  padding: '8px 12px',
                  backgroundColor: 'var(--hc-bg-input)',
                  border: '1px solid var(--hc-border)',
                  borderRadius: '4px',
                  fontSize: '14px',
                  color: 'var(--hc-text)',
                  outline: 'none',
                }}
              />
              <input
                type="text"
                value={targetTerm}
                onChange={(e) => setTargetTerm(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') handleAddEntry();
                }}
                placeholder="Target term"
                style={{
                  flex: 1,
                  padding: '8px 12px',
                  backgroundColor: 'var(--hc-bg-input)',
                  border: '1px solid var(--hc-border)',
                  borderRadius: '4px',
                  fontSize: '14px',
                  color: 'var(--hc-text)',
                  outline: 'none',
                }}
              />
              <button
                onClick={handleAddEntry}
                disabled={!sourceTerm.trim() || !targetTerm.trim()}
                className="btn btn-primary"
                style={{
                  opacity: !sourceTerm.trim() || !targetTerm.trim() ? 0.5 : 1,
                }}
              >
                Add term
              </button>
            </div>

            <div style={{ flex: 1, overflowY: 'auto', padding: '8px 24px' }}>
              {entries.length === 0 ? (
                <div
                  style={{
                    textAlign: 'center',
                    color: 'var(--hc-text-subtle)',
                    padding: '32px 0',
                  }}
                >
                  No terms yet
                </div>
              ) : (
                entries.map((entry) => (
                  <div
                    key={entry.id}
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      gap: '12px',
                      padding: '10px 0',
                      borderBottom: '1px solid var(--hc-border)',
                      fontSize: '14px',
                      color: 'var(--hc-text)',
                    }}
                  >
                    <div style={{ flex: 1, minWidth: 0 }}>
                      {entry.source_term}
                      {(entry.source_synonyms ?? []).length > 0 && (
                        <span style={{ fontSize: '12px', color: 'var(--hc-text-subtle)' }}>
                          {' '}({(entry.source_synonyms ?? []).join(', ')})
                        </span>
                      )}
                    </div>
                    <div style={{ flex: 1, minWidth: 0 }}>
                      {entry.target_term}
                      {(entry.forbidden_terms ?? []).length > 0 && (
                        <span
                          style={{
                            marginLeft: '8px',
                            fontSize: '11px',
                            color: 'var(--hc-error)',
                            textDecoration: 'line-through',
                          }}
                          title="Forbidden target terms"
                        >
                          {(entry.forbidden_terms ?? []).join(', ')}
                        </span>
                      )}
                    </div>
                    {entry.status !== 'approved' && (
                      <span
                        style={{
                          fontSize: '10px',
                          padding: '2px 8px',
                          borderRadius: '9999px',
                          textTransform: 'uppercase',
                          fontWeight: 600,
                          backgroundColor:
                            entry.status === 'forbidden' || entry.status === 'deprecated'
                              ? 'var(--hc-error-container)'
                              : 'var(--hc-warning-container)',
                          color:
                            entry.status === 'forbidden' || entry.status === 'deprecated'
                              ? 'var(--hc-error)'
                              : 'var(--hc-warning)',
                        }}
                      >
                        {entry.status}
                      </span>
                    )}
                    <button
                      onClick={() => setEditingEntry(entry)}
                      title="Edit term"
                      style={{
                        background: 'transparent',
                        border: 'none',
                        cursor: 'pointer',
                        color: 'var(--hc-text-subtle)',
                      }}
                    >
                      <PencilIcon style={{ width: '16px', height: '16px' }} />
                    </button>
                    <button
                      onClick={() => deleteEntry(entry.id)}
                      title="Delete term"
                      style={{
                        background: 'transparent',
                        border: 'none',
                        cursor: 'pointer',
                        color: 'var(--hc-text-subtle)',
                      }}
                    >
                      <TrashIcon style={{ width: '16px', height: '16px' }} />
                    </button>
                  </div>
                ))
              )}
            </div>
          </>
        )}
      </div>
      <GlossaryEntryEditDialog
        entry={editingEntry}
        onSave={updateEntry}
        onClose={() => setEditingEntry(null)}
      />
    </div>
  );
}
