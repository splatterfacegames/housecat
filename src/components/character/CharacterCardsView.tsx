/**
 * Character Cards View
 *
 * Main view for managing character cards and groups.
 * Features a left sidebar with collapsible groups and
 * a main area showing cards in a grid layout.
 */

import { useEffect, useState } from 'react';
import { useCharacterCardStore } from '../../stores/characterCardStore';
import { useProjectStore } from '../../stores/projectStore';
import type { CharacterCard, CharacterCardGroup } from '../../types/characterCard';
import { CharacterCardEditor } from './CharacterCardEditor';

// Icons
import {
  UserRound as PersonOutlineIcon,
  Plus as AddIcon,
  Pencil as EditOutlinedIcon,
  Trash2 as DeleteOutlineIcon,
  Folder as FolderOutlinedIcon,
  ChevronDown as KeyboardArrowDownIcon,
  ChevronRight as KeyboardArrowRightIcon,
  Search as SearchIcon,
} from 'lucide-react';

export function CharacterCardsView() {
  const { currentProject } = useProjectStore();
  const {
    groups,
    cards,
    selectedGroupId,
    isLoading,
    setProjectId,
    selectGroup,
    deleteGroup,
    deleteCard,
    openEditor,
    editorOpen,
    closeEditor,
    editingCard,
  } = useCharacterCardStore();

  const [searchQuery, setSearchQuery] = useState('');
  const [collapsedGroups, setCollapsedGroups] = useState<Set<string>>(new Set());
  const [showNewGroupModal, setShowNewGroupModal] = useState(false);
  const [newGroupName, setNewGroupName] = useState('');
  const [newGroupDescription, setNewGroupDescription] = useState('');

  // Set project ID when project changes - this triggers loading groups and cards
  useEffect(() => {
    setProjectId(currentProject?.id || null);
  }, [currentProject?.id, setProjectId]);

  const toggleGroupCollapse = (groupId: string) => {
    setCollapsedGroups((prev) => {
      const next = new Set(prev);
      if (next.has(groupId)) {
        next.delete(groupId);
      } else {
        next.add(groupId);
      }
      return next;
    });
  };

  const handleDeleteGroup = async (group: CharacterCardGroup) => {
    if (confirm(`Delete group "${group.name}" and all its character cards?`)) {
      await deleteGroup(group.id);
    }
  };

  const handleDeleteCard = async (card: CharacterCard) => {
    if (confirm(`Delete character card "${card.name}"?`)) {
      await deleteCard(card.id);
    }
  };

  const handleCreateGroup = async () => {
    if (!newGroupName.trim()) return;
    const { createGroup } = useCharacterCardStore.getState();
    await createGroup(newGroupName.trim(), newGroupDescription.trim());
    setNewGroupName('');
    setNewGroupDescription('');
    setShowNewGroupModal(false);
  };

  // Filter cards based on search and selected group
  const filteredCards = cards.filter((card) => {
    const matchesSearch =
      searchQuery === '' ||
      card.name.toLowerCase().includes(searchQuery.toLowerCase()) ||
      card.voiceProfile.notes.toLowerCase().includes(searchQuery.toLowerCase());
    const matchesGroup = !selectedGroupId || card.groupId === selectedGroupId;
    return matchesSearch && matchesGroup;
  });

  const getFormalityBadge = (formality: string) => {
    const styles: Record<string, { bg: string; color: string; label: string }> = {
      formal: { bg: 'var(--hc-primary-subtle)', color: 'var(--hc-primary)', label: 'Formal' },
      neutral: { bg: 'var(--hc-n30)', color: 'var(--hc-n500)', label: 'Neutral' },
      informal: { bg: 'var(--hc-warning-subtle)', color: 'var(--hc-yellow-700)', label: 'Informal' },
      very_informal: { bg: 'var(--hc-danger-subtle)', color: 'var(--hc-danger)', label: 'Very Informal' },
    };
    const style = styles[formality] || styles.neutral;
    return (
      <span
        style={{
          fontSize: '11px',
          padding: '2px 8px',
          borderRadius: '10px',
          backgroundColor: style!.bg,
          color: style!.color,
          fontWeight: 500,
        }}
      >
        {style!.label}
      </span>
    );
  };

  return (
    <div style={{ height: '100%', display: 'flex' }}>
      {/* Left Sidebar - Groups */}
      <div
        style={{
          width: '280px',
          borderRight: '1px solid var(--hc-border)',
          display: 'flex',
          flexDirection: 'column',
          backgroundColor: 'var(--hc-bg-sidebar)',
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
                margin: 0,
              }}
            >
              Character Cards
            </h2>
            <button
              onClick={() => setShowNewGroupModal(true)}
              style={{
                padding: '6px',
                borderRadius: '4px',
                backgroundColor: 'transparent',
                border: 'none',
                cursor: 'pointer',
                color: 'var(--hc-primary)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
              }}
              title="Create new group"
              onMouseEnter={(e) => (e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)')}
              onMouseLeave={(e) => (e.currentTarget.style.backgroundColor = 'transparent')}
            >
              <AddIcon aria-hidden="true" size={20} style={{ flexShrink: 0 }} />
            </button>
          </div>

          {/* Search */}
          <div style={{ position: 'relative' }}>
            <SearchIcon aria-hidden="true"
              size={16} style={{ flexShrink: 0, position: 'absolute',
                left: '10px',
                top: '50%',
                transform: 'translateY(-50%)',
                color: 'var(--hc-text-subtle)', }}
            />
            <input
              type="text"
              value={searchQuery}
              onChange={(e) => setSearchQuery(e.target.value)}
              placeholder="Search characters..."
              style={{
                width: '100%',
                paddingLeft: '32px',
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

        {/* Groups List */}
        <div
          style={{
            flex: 1,
            overflowY: 'auto',
            padding: '8px',
          }}
        >
          {/* All Characters option */}
          <button
            onClick={() => selectGroup(null)}
            style={{
              width: '100%',
              display: 'flex',
              alignItems: 'center',
              gap: '8px',
              padding: '10px 12px',
              borderRadius: '4px',
              border: 'none',
              backgroundColor: selectedGroupId === null ? 'var(--hc-bg-selected)' : 'transparent',
              color: selectedGroupId === null ? 'var(--hc-primary)' : 'var(--hc-text)',
              cursor: 'pointer',
              textAlign: 'left',
              fontSize: '14px',
              fontWeight: 500,
              marginBottom: '4px',
            }}
            onMouseEnter={(e) => {
              if (selectedGroupId !== null) {
                e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)';
              }
            }}
            onMouseLeave={(e) => {
              if (selectedGroupId !== null) {
                e.currentTarget.style.backgroundColor = 'transparent';
              }
            }}
          >
            <PersonOutlineIcon aria-hidden="true" size={18} style={{ flexShrink: 0 }} />
            <span>All Characters</span>
            <span
              style={{
                marginLeft: 'auto',
                fontSize: '12px',
                color: 'var(--hc-text-subtle)',
              }}
            >
              {cards.length}
            </span>
          </button>

          {/* Groups */}
          {isLoading ? (
            <div
              style={{
                padding: '24px',
                textAlign: 'center',
                color: 'var(--hc-text-subtle)',
              }}
            >
              Loading...
            </div>
          ) : groups.length === 0 ? (
            <div
              style={{
                padding: '24px',
                textAlign: 'center',
                color: 'var(--hc-text-subtle)',
              }}
            >
              <FolderOutlinedIcon aria-hidden="true" size={32} style={{ flexShrink: 0, marginBottom: '8px', opacity: 0.5 }} />
              <p style={{ margin: 0, fontSize: '14px' }}>No groups yet</p>
              <button
                onClick={() => setShowNewGroupModal(true)}
                style={{
                  marginTop: '8px',
                  color: 'var(--hc-primary)',
                  backgroundColor: 'transparent',
                  border: 'none',
                  cursor: 'pointer',
                  fontSize: '14px',
                }}
              >
                Create a group
              </button>
            </div>
          ) : (
            groups.map((group) => {
              const isCollapsed = collapsedGroups.has(group.id);
              const groupCards = cards.filter((c) => c.groupId === group.id);
              const isSelected = selectedGroupId === group.id;

              return (
                <div key={group.id} style={{ marginBottom: '2px' }}>
                  <div
                    style={{
                      display: 'flex',
                      alignItems: 'center',
                      borderRadius: '4px',
                      backgroundColor: isSelected ? 'var(--hc-bg-selected)' : 'transparent',
                    }}
                    onMouseEnter={(e) => {
                      if (!isSelected) {
                        e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)';
                      }
                    }}
                    onMouseLeave={(e) => {
                      if (!isSelected) {
                        e.currentTarget.style.backgroundColor = 'transparent';
                      }
                    }}
                  >
                    <button
                      onClick={() => toggleGroupCollapse(group.id)}
                      style={{
                        padding: '8px 4px 8px 8px',
                        backgroundColor: 'transparent',
                        border: 'none',
                        cursor: 'pointer',
                        color: 'var(--hc-text-subtle)',
                        display: 'flex',
                        alignItems: 'center',
                      }}
                    >
                      {isCollapsed ? (
                        <KeyboardArrowRightIcon aria-hidden="true" size={18} style={{ flexShrink: 0 }} />
                      ) : (
                        <KeyboardArrowDownIcon aria-hidden="true" size={18} style={{ flexShrink: 0 }} />
                      )}
                    </button>
                    <button
                      onClick={() => selectGroup(group.id)}
                      style={{
                        flex: 1,
                        display: 'flex',
                        alignItems: 'center',
                        gap: '8px',
                        padding: '8px 8px 8px 0',
                        backgroundColor: 'transparent',
                        border: 'none',
                        cursor: 'pointer',
                        color: isSelected ? 'var(--hc-primary)' : 'var(--hc-text)',
                        textAlign: 'left',
                        fontSize: '14px',
                        fontWeight: 500,
                      }}
                    >
                      <FolderOutlinedIcon aria-hidden="true" size={16} style={{ flexShrink: 0 }} />
                      <span
                        style={{
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                          whiteSpace: 'nowrap',
                        }}
                      >
                        {group.name}
                      </span>
                      <span
                        style={{
                          marginLeft: 'auto',
                          fontSize: '12px',
                          color: 'var(--hc-text-subtle)',
                          flexShrink: 0,
                        }}
                      >
                        {groupCards.length}
                      </span>
                    </button>
                    <button
                      onClick={() => handleDeleteGroup(group)}
                      style={{
                        padding: '6px',
                        backgroundColor: 'transparent',
                        border: 'none',
                        cursor: 'pointer',
                        color: 'var(--hc-text-subtle)',
                        display: 'flex',
                        alignItems: 'center',
                        opacity: 0.6,
                      }}
                      onMouseEnter={(e) => {
                        e.currentTarget.style.color = 'var(--hc-danger)';
                        e.currentTarget.style.opacity = '1';
                      }}
                      onMouseLeave={(e) => {
                        e.currentTarget.style.color = 'var(--hc-text-subtle)';
                        e.currentTarget.style.opacity = '0.6';
                      }}
                      title="Delete group"
                    >
                      <DeleteOutlineIcon aria-hidden="true" size={16} style={{ flexShrink: 0 }} />
                    </button>
                  </div>

                  {/* Collapsed card previews */}
                  {!isCollapsed && groupCards.length > 0 && (
                    <div style={{ paddingLeft: '28px', paddingRight: '8px' }}>
                      {groupCards.slice(0, 5).map((card) => (
                        <div
                          key={card.id}
                          onClick={() => openEditor(card)}
                          style={{
                            padding: '6px 8px',
                            fontSize: '13px',
                            color: 'var(--hc-text-subtle)',
                            cursor: 'pointer',
                            borderRadius: '3px',
                            display: 'flex',
                            alignItems: 'center',
                            gap: '6px',
                          }}
                          onMouseEnter={(e) => {
                            e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)';
                            e.currentTarget.style.color = 'var(--hc-text)';
                          }}
                          onMouseLeave={(e) => {
                            e.currentTarget.style.backgroundColor = 'transparent';
                            e.currentTarget.style.color = 'var(--hc-text-subtle)';
                          }}
                        >
                          <PersonOutlineIcon aria-hidden="true" size={14} style={{ flexShrink: 0 }} />
                          {card.name}
                        </div>
                      ))}
                      {groupCards.length > 5 && (
                        <div
                          style={{
                            padding: '4px 8px',
                            fontSize: '12px',
                            color: 'var(--hc-text-subtlest)',
                          }}
                        >
                          +{groupCards.length - 5} more
                        </div>
                      )}
                    </div>
                  )}
                </div>
              );
            })
          )}
        </div>
      </div>

      {/* Main Content - Cards Grid */}
      <div style={{ flex: 1, display: 'flex', flexDirection: 'column', overflow: 'hidden' }}>
        {/* Toolbar */}
        <div
          style={{
            padding: '12px 24px',
            borderBottom: '1px solid var(--hc-border)',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'space-between',
          }}
        >
          <div>
            <h3 style={{ margin: 0, fontSize: '16px', fontWeight: 500, color: 'var(--hc-text)' }}>
              {selectedGroupId
                ? groups.find((g) => g.id === selectedGroupId)?.name || 'Group'
                : 'All Characters'}
            </h3>
            <p style={{ margin: '4px 0 0', fontSize: '13px', color: 'var(--hc-text-subtle)' }}>
              {filteredCards.length} character{filteredCards.length !== 1 ? 's' : ''}
            </p>
          </div>
          <button
            onClick={() => openEditor()}
            className="btn btn-primary"
            style={{ display: 'flex', alignItems: 'center', gap: '6px' }}
          >
            <AddIcon aria-hidden="true" size={18} style={{ flexShrink: 0 }} />
            New Character
          </button>
        </div>

        {/* Cards Grid */}
        <div
          style={{
            flex: 1,
            overflowY: 'auto',
            padding: '24px',
          }}
        >
          {filteredCards.length === 0 ? (
            <div
              style={{
                display: 'flex',
                flexDirection: 'column',
                alignItems: 'center',
                justifyContent: 'center',
                height: '100%',
                color: 'var(--hc-text-subtle)',
              }}
            >
              <PersonOutlineIcon aria-hidden="true" size={48} style={{ flexShrink: 0, marginBottom: '16px', opacity: 0.5 }} />
              <p style={{ fontSize: '16px', margin: 0 }}>No character cards yet</p>
              <p style={{ fontSize: '14px', margin: '8px 0 16px' }}>
                Create character cards to maintain consistent voices in your translations.
              </p>
              <button onClick={() => openEditor()} className="btn btn-primary">
                Create your first character
              </button>
            </div>
          ) : (
            <div
              style={{
                display: 'grid',
                gridTemplateColumns: 'repeat(auto-fill, minmax(300px, 1fr))',
                gap: '16px',
              }}
            >
              {filteredCards.map((card) => (
                <div
                  key={card.id}
                  onClick={() => openEditor(card)}
                  style={{
                    padding: '16px',
                    backgroundColor: 'var(--hc-bg-card)',
                    border: '1px solid var(--hc-border)',
                    borderRadius: '8px',
                    cursor: 'pointer',
                    transition: 'box-shadow 0.15s, border-color 0.15s',
                  }}
                  onMouseEnter={(e) => {
                    e.currentTarget.style.borderColor = 'var(--hc-primary)';
                    e.currentTarget.style.boxShadow = 'var(--hc-shadow-md)';
                  }}
                  onMouseLeave={(e) => {
                    e.currentTarget.style.borderColor = 'var(--hc-border)';
                    e.currentTarget.style.boxShadow = 'none';
                  }}
                >
                  {/* Card Header */}
                  <div
                    style={{
                      display: 'flex',
                      alignItems: 'flex-start',
                      justifyContent: 'space-between',
                      marginBottom: '12px',
                    }}
                  >
                    <div style={{ display: 'flex', alignItems: 'center', gap: '10px' }}>
                      <div
                        style={{
                          width: '36px',
                          height: '36px',
                          borderRadius: '50%',
                          backgroundColor: 'var(--hc-primary-subtle)',
                          color: 'var(--hc-primary)',
                          display: 'flex',
                          alignItems: 'center',
                          justifyContent: 'center',
                          fontWeight: 600,
                          fontSize: '14px',
                        }}
                      >
                        {card.name.charAt(0).toUpperCase()}
                      </div>
                      <div>
                        <h4
                          style={{
                            margin: 0,
                            fontSize: '15px',
                            fontWeight: 600,
                            color: 'var(--hc-text)',
                          }}
                        >
                          {card.name}
                        </h4>
                        <div style={{ marginTop: '4px' }}>
                          {getFormalityBadge(card.voiceProfile.formality)}
                        </div>
                      </div>
                    </div>
                    <div style={{ display: 'flex', gap: '4px' }}>
                      <button
                        onClick={(e) => {
                          e.stopPropagation();
                          openEditor(card);
                        }}
                        style={{
                          padding: '6px',
                          backgroundColor: 'transparent',
                          border: 'none',
                          cursor: 'pointer',
                          color: 'var(--hc-text-subtle)',
                          borderRadius: '4px',
                        }}
                        onMouseEnter={(e) => {
                          e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)';
                        }}
                        onMouseLeave={(e) => {
                          e.currentTarget.style.backgroundColor = 'transparent';
                        }}
                        title="Edit"
                      >
                        <EditOutlinedIcon aria-hidden="true" size={16} style={{ flexShrink: 0 }} />
                      </button>
                      <button
                        onClick={(e) => {
                          e.stopPropagation();
                          handleDeleteCard(card);
                        }}
                        style={{
                          padding: '6px',
                          backgroundColor: 'transparent',
                          border: 'none',
                          cursor: 'pointer',
                          color: 'var(--hc-text-subtle)',
                          borderRadius: '4px',
                        }}
                        onMouseEnter={(e) => {
                          e.currentTarget.style.backgroundColor = 'var(--hc-danger-subtle)';
                          e.currentTarget.style.color = 'var(--hc-danger)';
                        }}
                        onMouseLeave={(e) => {
                          e.currentTarget.style.backgroundColor = 'transparent';
                          e.currentTarget.style.color = 'var(--hc-text-subtle)';
                        }}
                        title="Delete"
                      >
                        <DeleteOutlineIcon aria-hidden="true" size={16} style={{ flexShrink: 0 }} />
                      </button>
                    </div>
                  </div>

                  {/* Card Preview */}
                  {card.voiceProfile.speechPatterns && (
                    <p
                      style={{
                        margin: '0 0 8px',
                        fontSize: '13px',
                        color: 'var(--hc-text-subtle)',
                        lineHeight: 1.4,
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                        display: '-webkit-box',
                        WebkitLineClamp: 2,
                        WebkitBoxOrient: 'vertical',
                      }}
                    >
                      {card.voiceProfile.speechPatterns}
                    </p>
                  )}

                  {card.voiceProfile.notes && (
                    <p
                      style={{
                        margin: 0,
                        fontSize: '12px',
                        color: 'var(--hc-text-subtlest)',
                        fontStyle: 'italic',
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                        whiteSpace: 'nowrap',
                      }}
                    >
                      {card.voiceProfile.notes}
                    </p>
                  )}

                  {/* Group indicator */}
                  {!selectedGroupId && (
                    <div
                      style={{
                        marginTop: '12px',
                        paddingTop: '12px',
                        borderTop: '1px solid var(--hc-border)',
                        fontSize: '12px',
                        color: 'var(--hc-text-subtlest)',
                        display: 'flex',
                        alignItems: 'center',
                        gap: '4px',
                      }}
                    >
                      <FolderOutlinedIcon aria-hidden="true" size={14} style={{ flexShrink: 0 }} />
                      {groups.find((g) => g.id === card.groupId)?.name || 'Unknown Group'}
                    </div>
                  )}
                </div>
              ))}
            </div>
          )}
        </div>
      </div>

      {/* Editor Modal */}
      {editorOpen && (
        <CharacterCardEditor
          card={editingCard}
          groups={groups}
          selectedGroupId={selectedGroupId}
          onClose={closeEditor}
        />
      )}

      {/* New Group Modal */}
      {showNewGroupModal && (
        <>
          <div
            onClick={() => setShowNewGroupModal(false)}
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
              width: '100%',
              maxWidth: '400px',
              backgroundColor: 'var(--hc-bg-card)',
              borderRadius: '8px',
              boxShadow: 'var(--hc-shadow-xl)',
              zIndex: 101,
              padding: '24px',
            }}
          >
            <h3 style={{ margin: '0 0 16px', fontSize: '18px', fontWeight: 500, color: 'var(--hc-text)' }}>
              Create New Group
            </h3>
            <div style={{ marginBottom: '16px' }}>
              <label
                style={{
                  display: 'block',
                  fontSize: '12px',
                  fontWeight: 600,
                  color: 'var(--hc-text-subtle)',
                  marginBottom: '6px',
                  textTransform: 'uppercase',
                  letterSpacing: '0.04em',
                }}
              >
                Group Name
              </label>
              <input
                type="text"
                value={newGroupName}
                onChange={(e) => setNewGroupName(e.target.value)}
                placeholder="e.g., Fantasy RPG Project"
                className="input"
                autoFocus
              />
            </div>
            <div style={{ marginBottom: '24px' }}>
              <label
                style={{
                  display: 'block',
                  fontSize: '12px',
                  fontWeight: 600,
                  color: 'var(--hc-text-subtle)',
                  marginBottom: '6px',
                  textTransform: 'uppercase',
                  letterSpacing: '0.04em',
                }}
              >
                Description
              </label>
              <textarea
                value={newGroupDescription}
                onChange={(e) => setNewGroupDescription(e.target.value)}
                placeholder="Optional description for this group..."
                className="input"
                rows={3}
                style={{ resize: 'vertical' }}
              />
            </div>
            <div style={{ display: 'flex', justifyContent: 'flex-end', gap: '8px' }}>
              <button onClick={() => setShowNewGroupModal(false)} className="btn btn-secondary">
                Cancel
              </button>
              <button onClick={handleCreateGroup} className="btn btn-primary" disabled={!newGroupName.trim()}>
                Create Group
              </button>
            </div>
          </div>
        </>
      )}
    </div>
  );
}
