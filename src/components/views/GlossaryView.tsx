/**
 * Glossary Management View
 *
 * Full-page view for managing glossaries: create/delete glossaries,
 * browse, add, and remove term entries.
 */

import { useEffect, useState, useCallback } from 'react';
import { glossaryApi } from '../../lib/api';
import type { Glossary, GlossaryEntry } from '../../types';
import {
  Plus as PlusIcon,
  Trash2 as TrashIcon,
  Search as MagnifyingGlassIcon,
  BookOpen as BookOpenIcon,
} from 'lucide-react';

const inputStyle: React.CSSProperties = {
  width: '100%',
  padding: '8px 12px',
  backgroundColor: 'var(--hc-bg-input)',
  border: '1px solid var(--hc-border)',
  borderRadius: '4px',
  fontSize: '14px',
  color: 'var(--hc-text)',
  outline: 'none',
};

export function GlossaryView() {
  const [glossaries, setGlossaries] = useState<Glossary[]>([]);
  const [isLoading, setIsLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [searchQuery, setSearchQuery] = useState('');
  const [selected, setSelected] = useState<Glossary | null>(null);

  // Entries for the selected glossary
  const [entries, setEntries] = useState<GlossaryEntry[]>([]);
  const [entriesLoading, setEntriesLoading] = useState(false);
  const [entrySearch, setEntrySearch] = useState('');

  // Create-glossary form
  const [createOpen, setCreateOpen] = useState(false);
  const [newName, setNewName] = useState('');
  const [newSourceLang, setNewSourceLang] = useState('en');
  const [newTargetLang, setNewTargetLang] = useState('');
  const [isCreating, setIsCreating] = useState(false);

  // Add-entry form
  const [newSourceTerm, setNewSourceTerm] = useState('');
  const [newTargetTerm, setNewTargetTerm] = useState('');
  const [isAddingEntry, setIsAddingEntry] = useState(false);

  const loadGlossaries = useCallback(async () => {
    setIsLoading(true);
    setError(null);
    try {
      const list = await glossaryApi.list();
      setGlossaries(list);
    } catch (err) {
      setError(`Failed to load glossaries: ${err}`);
    } finally {
      setIsLoading(false);
    }
  }, []);

  useEffect(() => {
    loadGlossaries();
  }, [loadGlossaries]);

  // Load entries when selection changes
  useEffect(() => {
    if (!selected) {
      setEntries([]);
      return;
    }
    let cancelled = false;
    setEntriesLoading(true);
    glossaryApi
      .listEntries(selected.id)
      .then((list) => {
        if (!cancelled) setEntries(list);
      })
      .catch((err) => {
        if (!cancelled) setError(`Failed to load entries: ${err}`);
      })
      .finally(() => {
        if (!cancelled) setEntriesLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [selected]);

  const handleCreate = async () => {
    if (!newName.trim() || !newTargetLang.trim()) return;
    setIsCreating(true);
    setError(null);
    try {
      const glossary = await glossaryApi.create(
        newName.trim(),
        newSourceLang.trim(),
        newTargetLang.trim()
      );
      setCreateOpen(false);
      setNewName('');
      setNewTargetLang('');
      await loadGlossaries();
      setSelected(glossary);
    } catch (err) {
      setError(`Failed to create glossary: ${err}`);
    } finally {
      setIsCreating(false);
    }
  };

  const handleDeleteGlossary = async (glossary: Glossary) => {
    if (!confirm(`Delete glossary "${glossary.name}" and all its entries?`)) return;
    try {
      await glossaryApi.delete(glossary.id);
      if (selected?.id === glossary.id) setSelected(null);
      await loadGlossaries();
    } catch (err) {
      setError(`Failed to delete glossary: ${err}`);
    }
  };

  const handleAddEntry = async () => {
    if (!selected || !newSourceTerm.trim() || !newTargetTerm.trim()) return;
    setIsAddingEntry(true);
    setError(null);
    try {
      const entry = await glossaryApi.addEntry(
        selected.id,
        newSourceTerm.trim(),
        newTargetTerm.trim()
      );
      setEntries((prev) => [...prev, entry]);
      setNewSourceTerm('');
      setNewTargetTerm('');
    } catch (err) {
      setError(`Failed to add entry: ${err}`);
    } finally {
      setIsAddingEntry(false);
    }
  };

  const handleDeleteEntry = async (entry: GlossaryEntry) => {
    try {
      await glossaryApi.deleteEntry(entry.id);
      setEntries((prev) => prev.filter((e) => e.id !== entry.id));
    } catch (err) {
      setError(`Failed to delete entry: ${err}`);
    }
  };

  const filteredGlossaries = glossaries.filter(
    (g) =>
      g.name.toLowerCase().includes(searchQuery.toLowerCase()) ||
      g.source_lang.toLowerCase().includes(searchQuery.toLowerCase()) ||
      g.target_lang.toLowerCase().includes(searchQuery.toLowerCase())
  );

  const filteredEntries = entries.filter(
    (e) =>
      e.source_term.toLowerCase().includes(entrySearch.toLowerCase()) ||
      e.target_term.toLowerCase().includes(entrySearch.toLowerCase())
  );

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
        <div style={{ padding: '16px', borderBottom: '1px solid var(--hc-border)' }}>
          <div
            style={{
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              marginBottom: '12px',
            }}
          >
            <h2 style={{ fontSize: '18px', fontWeight: 500, color: 'var(--hc-text)' }}>
              Glossaries
            </h2>
            <button
              onClick={() => setCreateOpen(true)}
              style={{
                padding: '8px',
                borderRadius: '4px',
                backgroundColor: 'transparent',
                border: 'none',
                cursor: 'pointer',
                color: 'var(--hc-primary)',
              }}
              title="Create new glossary"
              onMouseEnter={(e) => (e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)')}
              onMouseLeave={(e) => (e.currentTarget.style.backgroundColor = 'transparent')}
            >
              <PlusIcon aria-hidden="true" style={{ width: '20px', height: '20px' }} />
            </button>
          </div>

          {/* Search */}
          <div style={{ position: 'relative' }}>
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
              placeholder="Search glossaries..."
              style={{ ...inputStyle, paddingLeft: '36px' }}
            />
          </div>
        </div>

        {/* Glossary List */}
        <div style={{ flex: 1, overflowY: 'auto', padding: '8px' }}>
          {isLoading ? (
            <div style={{ textAlign: 'center', color: 'var(--hc-text-subtle)', padding: '32px 0' }}>
              Loading...
            </div>
          ) : filteredGlossaries.length === 0 ? (
            <div style={{ textAlign: 'center', color: 'var(--hc-text-subtle)', padding: '32px 0' }}>
              <p>{searchQuery ? 'No glossaries match your search' : 'No glossaries'}</p>
              {!searchQuery && (
                <button
                  onClick={() => setCreateOpen(true)}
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
            filteredGlossaries.map((glossary) => (
              <div
                key={glossary.id}
                onClick={() => setSelected(glossary)}
                style={{
                  padding: '12px',
                  borderRadius: '8px',
                  cursor: 'pointer',
                  marginBottom: '4px',
                  backgroundColor:
                    selected?.id === glossary.id ? 'var(--hc-bg-selected)' : 'transparent',
                  display: 'flex',
                  alignItems: 'center',
                  justifyContent: 'space-between',
                  gap: '8px',
                }}
                onMouseEnter={(e) => {
                  if (selected?.id !== glossary.id)
                    e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)';
                }}
                onMouseLeave={(e) => {
                  if (selected?.id !== glossary.id)
                    e.currentTarget.style.backgroundColor = 'transparent';
                }}
              >
                <div style={{ minWidth: 0 }}>
                  <div
                    style={{
                      fontSize: '14px',
                      fontWeight: 500,
                      color: 'var(--hc-text)',
                      overflow: 'hidden',
                      textOverflow: 'ellipsis',
                      whiteSpace: 'nowrap',
                    }}
                  >
                    {glossary.name}
                  </div>
                  <div style={{ fontSize: '12px', color: 'var(--hc-text-subtle)', marginTop: '2px' }}>
                    {glossary.source_lang} → {glossary.target_lang} · {glossary.entry_count}{' '}
                    {glossary.entry_count === 1 ? 'term' : 'terms'}
                  </div>
                </div>
                <button
                  onClick={(e) => {
                    e.stopPropagation();
                    handleDeleteGlossary(glossary);
                  }}
                  style={{
                    padding: '6px',
                    borderRadius: '4px',
                    backgroundColor: 'transparent',
                    border: 'none',
                    cursor: 'pointer',
                    color: 'var(--hc-text-subtle)',
                    flexShrink: 0,
                  }}
                  title="Delete glossary"
                  onMouseEnter={(e) => (e.currentTarget.style.color = 'var(--hc-red-600, #dc2626)')}
                  onMouseLeave={(e) => (e.currentTarget.style.color = 'var(--hc-text-subtle)')}
                >
                  <TrashIcon aria-hidden="true" style={{ width: '16px', height: '16px' }} />
                </button>
              </div>
            ))
          )}
        </div>
      </div>

      {/* Glossary Details */}
      {selected ? (
        <div style={{ flex: 1, display: 'flex', flexDirection: 'column', minWidth: 0 }}>
          {/* Detail header */}
          <div
            style={{
              padding: '16px 24px',
              borderBottom: '1px solid var(--hc-border)',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
              gap: '16px',
            }}
          >
            <div>
              <h2 style={{ fontSize: '18px', fontWeight: 500, color: 'var(--hc-text)' }}>
                {selected.name}
              </h2>
              <div style={{ fontSize: '13px', color: 'var(--hc-text-subtle)', marginTop: '2px' }}>
                {selected.source_lang} → {selected.target_lang} · {filteredEntries.length}{' '}
                {filteredEntries.length === 1 ? 'term' : 'terms'}
                {entrySearch ? ' (filtered)' : ''}
              </div>
            </div>
            <div style={{ position: 'relative', width: '240px', flexShrink: 0 }}>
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
                value={entrySearch}
                onChange={(e) => setEntrySearch(e.target.value)}
                placeholder="Search terms..."
                style={{ ...inputStyle, paddingLeft: '36px' }}
              />
            </div>
          </div>

          {/* Add entry row */}
          <div
            style={{
              padding: '12px 24px',
              borderBottom: '1px solid var(--hc-border)',
              display: 'flex',
              gap: '8px',
              alignItems: 'center',
            }}
          >
            <input
              type="text"
              value={newSourceTerm}
              onChange={(e) => setNewSourceTerm(e.target.value)}
              placeholder={`Source term (${selected.source_lang})`}
              style={{ ...inputStyle, flex: 1 }}
              onKeyDown={(e) => e.key === 'Enter' && handleAddEntry()}
            />
            <input
              type="text"
              value={newTargetTerm}
              onChange={(e) => setNewTargetTerm(e.target.value)}
              placeholder={`Target term (${selected.target_lang})`}
              style={{ ...inputStyle, flex: 1 }}
              onKeyDown={(e) => e.key === 'Enter' && handleAddEntry()}
            />
            <button
              onClick={handleAddEntry}
              disabled={isAddingEntry || !newSourceTerm.trim() || !newTargetTerm.trim()}
              style={{
                padding: '8px 16px',
                fontSize: '14px',
                fontWeight: 500,
                backgroundColor: 'var(--hc-primary)',
                color: 'white',
                border: 'none',
                borderRadius: '4px',
                cursor:
                  isAddingEntry || !newSourceTerm.trim() || !newTargetTerm.trim()
                    ? 'not-allowed'
                    : 'pointer',
                opacity:
                  isAddingEntry || !newSourceTerm.trim() || !newTargetTerm.trim() ? 0.5 : 1,
                whiteSpace: 'nowrap',
                flexShrink: 0,
              }}
            >
              {isAddingEntry ? 'Adding...' : 'Add term'}
            </button>
          </div>

          {/* Entries table */}
          <div style={{ flex: 1, overflowY: 'auto' }}>
            {entriesLoading ? (
              <div style={{ textAlign: 'center', color: 'var(--hc-text-subtle)', padding: '48px 0' }}>
                Loading terms...
              </div>
            ) : filteredEntries.length === 0 ? (
              <div style={{ textAlign: 'center', color: 'var(--hc-text-subtle)', padding: '48px 0' }}>
                {entrySearch ? 'No terms match your search' : 'No terms yet — add one above'}
              </div>
            ) : (
              <table style={{ width: '100%', borderCollapse: 'collapse', fontSize: '14px' }}>
                <thead>
                  <tr
                    style={{
                      fontSize: '11px',
                      fontWeight: 600,
                      color: 'var(--hc-text-subtle)',
                      textTransform: 'uppercase',
                      letterSpacing: '0.05em',
                      textAlign: 'left',
                    }}
                  >
                    <th style={{ padding: '10px 24px', borderBottom: '1px solid var(--hc-border)' }}>
                      Source ({selected.source_lang})
                    </th>
                    <th style={{ padding: '10px 24px', borderBottom: '1px solid var(--hc-border)' }}>
                      Target ({selected.target_lang})
                    </th>
                    <th
                      style={{
                        padding: '10px 24px',
                        borderBottom: '1px solid var(--hc-border)',
                        width: '60px',
                      }}
                    />
                  </tr>
                </thead>
                <tbody>
                  {filteredEntries.map((entry) => (
                    <tr
                      key={entry.id}
                      onMouseEnter={(e) =>
                        (e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)')
                      }
                      onMouseLeave={(e) =>
                        (e.currentTarget.style.backgroundColor = 'transparent')
                      }
                    >
                      <td
                        style={{
                          padding: '10px 24px',
                          borderBottom: '1px solid var(--hc-border)',
                          color: 'var(--hc-text)',
                        }}
                      >
                        {entry.source_term}
                      </td>
                      <td
                        style={{
                          padding: '10px 24px',
                          borderBottom: '1px solid var(--hc-border)',
                          color: 'var(--hc-text)',
                        }}
                      >
                        {entry.target_term}
                      </td>
                      <td
                        style={{
                          padding: '10px 24px',
                          borderBottom: '1px solid var(--hc-border)',
                          textAlign: 'right',
                        }}
                      >
                        <button
                          onClick={() => handleDeleteEntry(entry)}
                          style={{
                            padding: '4px',
                            borderRadius: '4px',
                            backgroundColor: 'transparent',
                            border: 'none',
                            cursor: 'pointer',
                            color: 'var(--hc-text-subtle)',
                          }}
                          title="Delete term"
                          onMouseEnter={(e) =>
                            (e.currentTarget.style.color = 'var(--hc-red-600, #dc2626)')
                          }
                          onMouseLeave={(e) =>
                            (e.currentTarget.style.color = 'var(--hc-text-subtle)')
                          }
                        >
                          <TrashIcon aria-hidden="true" style={{ width: '16px', height: '16px' }} />
                        </button>
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </div>
        </div>
      ) : (
        <div
          style={{
            flex: 1,
            padding: '24px',
            display: 'flex',
            flexDirection: 'column',
            alignItems: 'center',
            justifyContent: 'center',
            color: 'var(--hc-text-subtle)',
            gap: '12px',
          }}
        >
          <BookOpenIcon aria-hidden="true" style={{ width: '48px', height: '48px', opacity: 0.3 }} />
          Select a glossary to view and edit entries
        </div>
      )}

      {/* Error toast strip */}
      {error && (
        <div
          style={{
            position: 'fixed',
            bottom: '48px',
            left: '50%',
            transform: 'translateX(-50%)',
            padding: '10px 16px',
            backgroundColor: 'var(--hc-error-bg, #fef2f2)',
            color: 'var(--hc-error, #dc2626)',
            border: '1px solid var(--hc-error, #dc2626)',
            borderRadius: '8px',
            fontSize: '13px',
            zIndex: 1000,
            cursor: 'pointer',
          }}
          onClick={() => setError(null)}
          title="Dismiss"
        >
          {error}
        </div>
      )}

      {/* Create Glossary Dialog */}
      {createOpen && (
        <div
          style={{
            position: 'fixed',
            inset: 0,
            backgroundColor: 'rgba(0, 0, 0, 0.5)',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            zIndex: 1000,
          }}
          onClick={(e) => e.target === e.currentTarget && setCreateOpen(false)}
        >
          <div
            style={{
              backgroundColor: 'var(--hc-bg-card)',
              borderRadius: '12px',
              width: '400px',
              padding: '20px',
              boxShadow: '0 20px 40px rgba(0, 0, 0, 0.2)',
            }}
          >
            <h3 style={{ margin: '0 0 16px', fontSize: '16px', fontWeight: 600, color: 'var(--hc-text)' }}>
              New Glossary
            </h3>
            <div style={{ display: 'flex', flexDirection: 'column', gap: '12px' }}>
              <input
                type="text"
                value={newName}
                onChange={(e) => setNewName(e.target.value)}
                placeholder="Glossary name"
                style={inputStyle}
                autoFocus
                onKeyDown={(e) => e.key === 'Enter' && handleCreate()}
              />
              <div style={{ display: 'flex', gap: '8px', alignItems: 'center' }}>
                <input
                  type="text"
                  value={newSourceLang}
                  onChange={(e) => setNewSourceLang(e.target.value)}
                  placeholder="Source (en)"
                  style={{ ...inputStyle, flex: 1 }}
                />
                <span style={{ color: 'var(--hc-text-subtle)' }}>→</span>
                <input
                  type="text"
                  value={newTargetLang}
                  onChange={(e) => setNewTargetLang(e.target.value)}
                  placeholder="Target (ja)"
                  style={{ ...inputStyle, flex: 1 }}
                  onKeyDown={(e) => e.key === 'Enter' && handleCreate()}
                />
              </div>
            </div>
            <div style={{ display: 'flex', justifyContent: 'flex-end', gap: '8px', marginTop: '20px' }}>
              <button
                onClick={() => setCreateOpen(false)}
                style={{
                  padding: '8px 16px',
                  fontSize: '14px',
                  fontWeight: 500,
                  backgroundColor: 'transparent',
                  color: 'var(--hc-text)',
                  border: '1px solid var(--hc-border)',
                  borderRadius: '4px',
                  cursor: 'pointer',
                }}
              >
                Cancel
              </button>
              <button
                onClick={handleCreate}
                disabled={isCreating || !newName.trim() || !newTargetLang.trim()}
                style={{
                  padding: '8px 16px',
                  fontSize: '14px',
                  fontWeight: 500,
                  backgroundColor: 'var(--hc-primary)',
                  color: 'white',
                  border: 'none',
                  borderRadius: '4px',
                  cursor:
                    isCreating || !newName.trim() || !newTargetLang.trim()
                      ? 'not-allowed'
                      : 'pointer',
                  opacity: isCreating || !newName.trim() || !newTargetLang.trim() ? 0.5 : 1,
                }}
              >
                {isCreating ? 'Creating...' : 'Create'}
              </button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
