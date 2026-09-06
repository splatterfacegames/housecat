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
import type { GlossaryEntry } from '../../types';

// Icons
import {
  BookOpen as MenuBookOutlinedIcon,
  Search as SearchOutlinedIcon,
  Plus as AddOutlinedIcon,
} from 'lucide-react';

export function GlossaryPanel() {
  const { currentSegment } = useEditorStore();
  const { currentProject } = useProjectStore();
  const { openAddGlossaryTermModal } = useUIStore();
  const [matchingTerms, setMatchingTerms] = useState<GlossaryEntry[]>([]);
  const [isLoading, setIsLoading] = useState(false);
  const [searchQuery, setSearchQuery] = useState('');
  const [searchResults, setSearchResults] = useState<GlossaryEntry[]>([]);
  const projectId = currentProject?.id;
  const segmentId = currentSegment?.id;
  const source = currentSegment?.source;
  const glossaryKey = JSON.stringify(currentProject?.settings.glossary_ids ?? []);
  const searchRequest = useRef({ sequence: 0 });

  useEffect(() => {
    let cancelled = false;
    const glossaryIds: string[] = JSON.parse(glossaryKey);
    setMatchingTerms([]);
    if (!projectId || !segmentId || source === undefined || !glossaryIds.length) { setIsLoading(false); return; }
    setIsLoading(true);
    void glossaryApi.findMatchingTerms(source, glossaryIds).then(terms => {
      if (!cancelled) setMatchingTerms(terms);
    }).catch(error => {
      if (!cancelled) console.error('Failed to find matching terms:', error);
    }).finally(() => { if (!cancelled) setIsLoading(false); });
    return () => { cancelled = true; };
  }, [projectId, segmentId, source, glossaryKey]);

  useEffect(() => {
    const requests = searchRequest.current;
    requests.sequence++;
    setSearchResults([]);
    return () => { requests.sequence++; };
  }, [projectId, glossaryKey, searchQuery]);

  const handleSearch = async () => {
    const request = ++searchRequest.current.sequence;
    const glossaryIds: string[] = JSON.parse(glossaryKey);
    if (!searchQuery.trim() || !projectId || !glossaryIds.length) {
      setSearchResults([]);
      return;
    }

    try {
      const terms = await glossaryApi.findMatchingTerms(
        searchQuery,
        glossaryIds
      );
      if (request === searchRequest.current.sequence) setSearchResults(terms);
    } catch (error) {
      if (request === searchRequest.current.sequence) console.error('Search failed:', error);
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
              <AddOutlinedIcon aria-hidden="true" size={18} style={{ flexShrink: 0 }} />
            </button>
          </div>
        </div>

        {/* Search */}
        <div style={{ position: 'relative' }}>
          <SearchOutlinedIcon aria-hidden="true"
            size={18} style={{ flexShrink: 0, position: 'absolute',
              left: '12px',
              top: '50%',
              transform: 'translateY(-50%)',
              color: 'var(--hc-text-subtle)', }}
          />
          <input
            type="text"
            value={searchQuery}
            onChange={(e) => setSearchQuery(e.target.value)}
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
        ) : searchQuery && searchResults.length > 0 ? (
          <TermList terms={searchResults} title="Search Results" />
        ) : matchingTerms.length > 0 ? (
          <TermList terms={matchingTerms} title="Matched Terms" />
        ) : (
          <div style={{
            display: 'flex',
            flexDirection: 'column',
            alignItems: 'center',
            justifyContent: 'center',
            height: '192px',
            color: 'var(--hc-text-subtle)',
          }}>
            <MenuBookOutlinedIcon aria-hidden="true" size={40} style={{ flexShrink: 0, opacity: 0.3, marginBottom: '12px' }} />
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
}

function TermList({ terms, title }: TermListProps) {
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
          <TermItem key={term.id} term={term} />
        ))}
      </div>
    </div>
  );
}

function TermItem({ term }: { term: GlossaryEntry }) {
  const [isHovered, setIsHovered] = useState(false);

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
        {term.target_term}
      </div>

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
