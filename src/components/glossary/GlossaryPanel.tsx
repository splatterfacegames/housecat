/**
 * Glossary Panel Component
 *
 * Google Blue styled terminology management.
 * Supports both light and dark modes.
 */

import { useState, useEffect, useRef } from 'react';
import { useEditorStore } from '../../stores/editorStore';
import { useProjectStore } from '../../stores/projectStore';
import { useUIStore } from '../../stores/uiStore';
import { glossaryApi } from '../../lib/api';
import { forbiddenTermUsedInText } from '../../lib/glossaryMatching';
import type { GlossaryEntry } from '../../types';
import { Ban as ProhibitedIcon, Plus as AddOutlinedIcon, BookOpen as MenuBookOutlinedIcon, Search as SearchOutlinedIcon } from 'lucide-react';

// MUI Icons

export function GlossaryPanel() {
  const { currentSegment, editingTarget, selectionGeneration, selectionToken, requestTargetInsert } = useEditorStore();
  const { currentProject } = useProjectStore();
  const { openAddGlossaryTermModal, setCurrentView } = useUIStore();
  const [matchingTerms, setMatchingTerms] = useState<GlossaryEntry[]>([]);
  const [isLoading, setIsLoading] = useState(false);
  const [searchQuery, setSearchQuery] = useState('');
  const [searchResults, setSearchResults] = useState<GlossaryEntry[]>([]);
  const matchRequestRef = useRef(0);
  const searchRequestRef = useRef(0);
  // A search is owned by the project and the exact glossary configuration
  // that initiated it.  Keep this identity in refs so a settings change
  // invalidates an in-flight result during the render that observes it.
  const glossarySettingsKey = (currentProject?.settings.glossary_ids ?? []).join('\u001f');
  const searchOwnerKey = `${currentProject?.id ?? ''}:${glossarySettingsKey}`;
  const searchOwnerKeyRef = useRef(searchOwnerKey);
  const searchResultsOwnerKeyRef = useRef<string | null>(null);
  const searchQueryOwnerKeyRef = useRef<string | null>(searchOwnerKey);
  const matchingOwnerKeyRef = useRef<string | null>(null);
  if (searchOwnerKeyRef.current !== searchOwnerKey) {
    searchOwnerKeyRef.current = searchOwnerKey;
    searchRequestRef.current += 1;
    searchResultsOwnerKeyRef.current = null;
    searchQueryOwnerKeyRef.current = null;
    matchingOwnerKeyRef.current = null;
  }

  const matchingOwnerKey = currentSegment
    ? `${searchOwnerKey}:${currentSegment.project_id}:${currentSegment.file_id}:${currentSegment.id}:${selectionGeneration}:${selectionToken}`
    : null;
  const visibleSearchQuery = searchQueryOwnerKeyRef.current === searchOwnerKey ? searchQuery : '';

  useEffect(() => {
    const requestId = ++matchRequestRef.current;
    setMatchingTerms([]);
    matchingOwnerKeyRef.current = null;
    setIsLoading(false);
    if (currentSegment && currentProject?.settings.glossary_ids?.length) {
      const projectId = currentProject.id;
      const fileId = currentSegment.file_id;
      const segmentId = currentSegment.id;
      setIsLoading(true);
      glossaryApi.findMatchingTerms(currentSegment.source, currentProject.settings.glossary_ids)
        .then(terms => {
          const latest = useEditorStore.getState();
          if (requestId === matchRequestRef.current &&
            latest.selectionGeneration === selectionGeneration && latest.selectionToken === selectionToken &&
            latest.currentSegment?.project_id === projectId && latest.currentSegment.file_id === fileId && latest.currentSegment.id === segmentId &&
            useProjectStore.getState().currentProject?.id === projectId) {
            matchingOwnerKeyRef.current = `${searchOwnerKey}:${projectId}:${fileId}:${segmentId}:${selectionGeneration}:${selectionToken}`;
            setMatchingTerms(terms);
          }
        })
        .catch(() => { /* stale/failed panel refresh is non-critical */ })
        .finally(() => { if (requestId === matchRequestRef.current) setIsLoading(false); });
    }
  }, [currentSegment, currentSegment?.id, currentSegment?.file_id, currentSegment?.project_id, currentSegment?.source, currentProject?.id, currentProject?.settings?.glossary_ids, searchOwnerKey, selectionGeneration, selectionToken]);

  const handleSearch = async () => {
    const requestId = ++searchRequestRef.current;
    const ownerKey = searchOwnerKeyRef.current;
    setSearchResults([]);
    searchResultsOwnerKeyRef.current = null;
    if (searchQueryOwnerKeyRef.current !== ownerKey || !searchQuery.trim() || !currentProject?.settings.glossary_ids?.length) {
      return;
    }

    try {
      const projectId = currentProject.id;
      const terms = await glossaryApi.findMatchingTerms(
        searchQuery,
        currentProject.settings.glossary_ids
      );
      const latestProject = useProjectStore.getState().currentProject;
      const latestSettingsKey = (latestProject?.settings.glossary_ids ?? []).join('\u001f');
      if (requestId === searchRequestRef.current &&
        ownerKey === searchOwnerKeyRef.current &&
        latestProject?.id === projectId &&
        `${latestProject.id}:${latestSettingsKey}` === ownerKey) {
        searchResultsOwnerKeyRef.current = ownerKey;
        setSearchResults(terms);
      }
    } catch (error) {
      if (requestId === searchRequestRef.current && ownerKey === searchOwnerKeyRef.current) console.error('Search failed:', error);
    }
  };

  return (
    <div style={{
      height: '100%',
      display: 'flex',
      flexDirection: 'column',
      backgroundColor: 'var(--hc-bg-card)',
    }}>
      {/* Header */}
      <div style={{
        padding: '16px',
        borderBottom: '1px solid var(--hc-border)',
        backgroundColor: 'var(--hc-bg-subtle)',
      }}>
        <div style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'space-between',
          marginBottom: '12px',
        }}>
          <span style={{
            fontSize: '12px',
            fontWeight: 600,
            color: 'var(--hc-text)',
            textTransform: 'uppercase',
            letterSpacing: '0.05em',
          }}>
            Glossary
          </span>
          <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
            {matchingTerms.length > 0 && (
              <span style={{
                padding: '2px 8px',
                fontSize: '10px',
                backgroundColor: 'var(--hc-primary)',
                color: 'white',
                borderRadius: '9999px',
                fontWeight: 600,
              }}>
                {matchingTerms.length}
              </span>
            )}
            <button
              onClick={openAddGlossaryTermModal}
              style={{
                padding: '6px',
                borderRadius: '50%',
                color: 'var(--hc-text-subtle)',
                backgroundColor: 'transparent',
                border: 'none',
                cursor: 'pointer',
                transition: 'all 0.15s ease',
              }}
              title="Add new term (Ctrl+Shift+G)"
            >
              <AddOutlinedIcon size={18} />
            </button>
          </div>
        </div>

        {/* Search */}
        <div style={{ position: 'relative' }}>
          <SearchOutlinedIcon
            size={18}
            style={{
              position: 'absolute',
              left: '12px',
              top: '50%',
              transform: 'translateY(-50%)',
              color: 'var(--hc-text-subtle)',
            }}
          />
          <input
            type="text"
            value={visibleSearchQuery}
            onChange={(e) => { searchQueryOwnerKeyRef.current = searchOwnerKey; searchRequestRef.current += 1; setSearchResults([]); searchResultsOwnerKeyRef.current = null; setSearchQuery(e.target.value); }}
            onKeyDown={(e) => e.key === 'Enter' && handleSearch()}
            placeholder="Search terms..."
            style={{
              width: '100%',
              paddingLeft: '40px',
              paddingRight: '16px',
              paddingTop: '10px',
              paddingBottom: '10px',
              backgroundColor: 'var(--hc-bg-card)',
              border: '1px solid var(--hc-border)',
              borderRadius: '9999px',
              fontSize: '12px',
              color: 'var(--hc-text)',
              outline: 'none',
            }}
          />
        </div>
      </div>

      {/* Content */}
      <div style={{ flex: 1, overflowY: 'auto' }}>
        {isLoading ? (
          <div style={{
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            height: '128px',
            color: 'var(--hc-text-subtle)',
            fontSize: '12px',
          }}>
            Loading...
          </div>
        ) : searchResultsOwnerKeyRef.current === searchOwnerKey && visibleSearchQuery && searchResults.length > 0 ? (
          <TermList terms={searchResults} title="Search Results" draftTarget={editingTarget} onInsert={requestTargetInsert} />
        ) : matchingOwnerKeyRef.current === matchingOwnerKey && matchingTerms.length > 0 ? (
          <TermList terms={matchingTerms} title="Matched Terms" draftTarget={editingTarget} onInsert={requestTargetInsert} />
        ) : currentProject && !currentProject.settings.glossary_ids?.length ? (
          <div style={{
            display: 'flex',
            flexDirection: 'column',
            alignItems: 'center',
            justifyContent: 'center',
            height: '192px',
            gap: '12px',
            color: 'var(--hc-text-subtle)',
            padding: '0 16px',
            textAlign: 'center',
          }}>
            <MenuBookOutlinedIcon size={40} style={{ opacity: 0.3 }} />
            <span style={{ fontSize: '14px' }}>No glossary selected for this project</span>
            <button
              onClick={() => setCurrentView('project-settings')}
              style={{
                padding: '6px 12px',
                borderRadius: '8px',
                border: '1px solid var(--hc-border)',
                backgroundColor: 'var(--hc-bg-subtle)',
                color: 'var(--hc-text)',
                fontSize: '12px',
                cursor: 'pointer',
              }}
            >
              Select glossaries in Project Settings
            </button>
          </div>
        ) : (
          <div style={{
            display: 'flex',
            flexDirection: 'column',
            alignItems: 'center',
            justifyContent: 'center',
            height: '192px',
            color: 'var(--hc-text-subtle)',
          }}>
            <MenuBookOutlinedIcon size={40} style={{ opacity: 0.3, marginBottom: '12px' }} />
            <span style={{ fontSize: '14px' }}>No terms found</span>
          </div>
        )}
      </div>
    </div>
  );
}

interface TermListProps {
  terms: GlossaryEntry[];
  title: string;
  /** Live draft target — forbidden/missing hints track it while typing. */
  draftTarget: string;
  onInsert: (text: string) => void;
}

function TermList({ terms, title, draftTarget, onInsert }: TermListProps) {
  return (
    <div>
      <div style={{
        padding: '10px 16px',
        fontSize: '10px',
        fontWeight: 700,
        color: 'var(--hc-text-subtle)',
        textTransform: 'uppercase',
        letterSpacing: '0.05em',
        backgroundColor: 'var(--hc-bg-subtle)',
      }}>
        {title}
      </div>
      <div>
        {terms.map((term) => (
          <TermItem key={term.id} term={term} draftTarget={draftTarget} onInsert={onInsert} />
        ))}
      </div>
    </div>
  );
}

function TermItem({ term, draftTarget, onInsert }: {
  term: GlossaryEntry;
  draftTarget: string;
  onInsert: (text: string) => void;
}) {
  const [isHovered, setIsHovered] = useState(false);
  const forbiddenUsed = forbiddenTermUsedInText(term, draftTarget);

  const getStatusStyle = () => {
    if (term.status === 'approved') {
      return {
        backgroundColor: 'var(--hc-success-container)',
        color: 'var(--hc-success)',
      };
    }
    if (term.status === 'pending') {
      return {
        backgroundColor: 'var(--hc-warning-container)',
        color: 'var(--hc-warning)',
      };
    }
    return {
      backgroundColor: 'var(--hc-bg-subtle)',
      color: 'var(--hc-text-subtle)',
    };
  };

  return (
    <div
      style={{
        padding: '16px',
        borderBottom: '1px solid var(--hc-border)',
        backgroundColor: isHovered ? 'var(--hc-bg-hover)' : 'transparent',
        transition: 'background-color 0.15s ease',
      }}
      onMouseEnter={() => setIsHovered(true)}
      onMouseLeave={() => setIsHovered(false)}
    >
      <div style={{
        display: 'flex',
        alignItems: 'baseline',
        justifyContent: 'space-between',
        marginBottom: '8px',
      }}>
        <span style={{
          fontSize: '14px',
          fontWeight: 500,
          color: 'var(--hc-text)',
        }}>
          {term.source_term}
        </span>
        <span style={{
          fontSize: '10px',
          padding: '2px 10px',
          borderRadius: '9999px',
          textTransform: 'uppercase',
          letterSpacing: '0.05em',
          fontWeight: 600,
          ...getStatusStyle(),
        }}>
          {term.status}
        </span>
      </div>

      <div style={{
        display: 'flex',
        alignItems: 'center',
        gap: '8px',
        fontSize: '14px',
        color: 'var(--hc-primary)',
        fontWeight: 500,
        paddingLeft: '12px',
        borderLeft: '2px solid var(--hc-primary)',
        marginBottom: '6px',
      }}>
        <button
          onClick={() => onInsert(term.target_term)}
          title="Insert into translation"
          style={{
            padding: 0,
            backgroundColor: 'transparent',
            border: 'none',
            color: 'inherit',
            font: 'inherit',
            cursor: 'pointer',
            textAlign: 'left',
          }}
        >
          {term.target_term}
        </button>
        {(term.target_synonyms ?? []).length > 0 && (
          <span style={{ fontSize: '11px', color: 'var(--hc-text-subtle)', fontWeight: 400 }}>
            also: {(term.target_synonyms ?? []).join(', ')}
          </span>
        )}
      </div>

      {forbiddenUsed && (
        <div
          role="alert"
          style={{
            display: 'flex',
            alignItems: 'center',
            gap: '6px',
            fontSize: '12px',
            fontWeight: 600,
            color: 'var(--hc-error)',
            backgroundColor: 'var(--hc-error-container)',
            borderRadius: '8px',
            padding: '6px 10px',
            marginBottom: '6px',
          }}
        >
          <ProhibitedIcon size={14} />
          Forbidden term in translation: “{forbiddenUsed}” — use “{term.target_term}”
        </div>
      )}

      {(term.forbidden_terms ?? []).length > 0 && (
        <div style={{ display: 'flex', alignItems: 'center', gap: '4px', flexWrap: 'wrap', marginBottom: '6px' }}>
          <span style={{ fontSize: '10px', color: 'var(--hc-text-subtle)', textTransform: 'uppercase', fontWeight: 600 }}>
            do not use:
          </span>
          {(term.forbidden_terms ?? []).map((forbidden) => (
            <span
              key={forbidden}
              style={{
                fontSize: '11px',
                padding: '1px 8px',
                borderRadius: '9999px',
                backgroundColor: forbidden === forbiddenUsed ? 'var(--hc-error)' : 'var(--hc-error-container)',
                color: forbidden === forbiddenUsed ? 'white' : 'var(--hc-error)',
                textDecoration: 'line-through',
              }}
            >
              {forbidden}
            </span>
          ))}
        </div>
      )}

      {term.definition && (
        <div style={{
          fontSize: '12px',
          color: 'var(--hc-text-subtle)',
          marginTop: '8px',
          lineHeight: 1.5,
        }}>
          {term.definition}
        </div>
      )}

      {term.notes && (
        <div style={{
          fontSize: '10px',
          color: 'var(--hc-text-subtlest)',
          marginTop: '8px',
          fontStyle: 'italic',
          borderTop: '1px solid var(--hc-border)',
          paddingTop: '8px',
        }}>
          Note: {term.notes}
        </div>
      )}
    </div>
  );
}
