/**
 * Glossary Management View
 *
 * Full-page view for managing glossaries.
 */

import { useState } from 'react';
import { useUIStore } from '../../stores/uiStore';
import {
  PlusIcon,
  MagnifyingGlassIcon,
} from '@heroicons/react/24/outline';

export function GlossaryView() {
  const { openNewGlossaryModal } = useUIStore();
  const [searchQuery, setSearchQuery] = useState('');

  // TODO: Implement glossary store and load glossaries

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
          <div
            style={{
              textAlign: 'center',
              color: 'var(--hc-text-subtle)',
              padding: '32px 0',
            }}
          >
            <p>No glossaries</p>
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
          </div>
        </div>
      </div>

      {/* Glossary Details */}
      <div
        style={{
          flex: 1,
          padding: '24px',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          color: 'var(--hc-text-subtle)',
        }}
      >
        Select a glossary to view and edit entries
      </div>
    </div>
  );
}
