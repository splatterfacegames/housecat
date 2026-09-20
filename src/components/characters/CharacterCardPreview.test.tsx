import { cleanup, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { emptyCardData, type CharacterCard } from '../../types';
import { characterApi } from '../../lib/api';
import { CharacterCardPreview } from './CharacterCardPreview';

const baseCard: CharacterCard = {
  id: 'card-preview',
  project_id: 'project',
  data: emptyCardData('Ines'),
  avatar_path: null,
  revision: 3,
  created_at: '2026-01-01T00:00:00Z',
  modified_at: '2026-01-01T00:00:00Z',
};

function cardWith(data: Partial<CharacterCard['data']>): CharacterCard {
  return { ...baseCard, data: { ...baseCard.data, ...data } };
}

describe('CharacterCardPreview lorebook', () => {
  beforeEach(() => {
    vi.spyOn(characterApi, 'readAvatar').mockResolvedValue(null);
  });

  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it('lists each character_book entry with keys, enabled state, and content', () => {
    render(
      <CharacterCardPreview
        card={cardWith({
          character_book: {
            name: 'Town lore',
            entries: [
              { keys: ['tavern', 'inn'], content: 'The tavern keeper waters the ale.', insertion_order: 4, enabled: true },
              { keys: ['dock'], content: 'Smugglers land at midnight.', insertion_order: 7, enabled: false },
            ],
          },
        })}
      />
    );

    expect(screen.getByText('Lorebook (2)')).toBeTruthy();
    const tavernSummary = screen.getByText('tavern, inn', { exact: false });
    expect(tavernSummary.closest('summary')?.title).toBe('Insertion order: 4');
    expect(tavernSummary.textContent).not.toContain('disabled');
    expect(screen.getByText('The tavern keeper waters the ale.')).toBeTruthy();

    const dockSummary = screen.getByText('dock', { exact: false });
    expect(dockSummary.textContent).toContain('(disabled)');
    expect(dockSummary.closest('summary')?.title).toBe('Insertion order: 7');
    expect(screen.getByText('Smugglers land at midnight.')).toBeTruthy();
  });

  it('falls back to an entry label when a book entry has no keys', () => {
    render(
      <CharacterCardPreview
        card={cardWith({
          character_book: {
            entries: [{ keys: [], content: 'Hidden note.', insertion_order: 1, enabled: true }],
          },
        })}
      />
    );

    expect(screen.getByText('Entry 1')).toBeTruthy();
  });

  it('omits the lorebook section when the card has no book or an empty one', () => {
    const { rerender } = render(<CharacterCardPreview card={baseCard} />);
    expect(screen.queryByText(/^Lorebook/)).toBeNull();

    rerender(<CharacterCardPreview card={cardWith({ character_book: { entries: [] } })} />);
    expect(screen.queryByText(/^Lorebook/)).toBeNull();
  });
});
