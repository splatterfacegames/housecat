import { describe, expect, it } from 'vitest';
import type { Segment } from './segment';

describe('Rust segment serialization contract', () => {
  it('accepts the exact serialized shape emitted by models::Segment', () => {
    const payload = {
      id: 'segment-id', file_id: 'file-id', project_id: 'project-id', segment_number: 1,
      source: 'Hello', target: 'Bonjour', status: 'translated' as const,
      locked: false, staged: false,
      match_info: { match_type: 'exact' as const, match_percentage: 100, tu_id: 'tu-id', tm_id: 'tm-id', from_client_tm: false, original_source: null },
      metadata: { original_id: 'unit-1', context_group: null, resname: null, max_length: null, size_unit: null, state_qualifier: null, properties: {} },
      notes: [{ id: 'note-id', segment_id: 'segment-id', content: 'note', author: null, created_at: '', note_type: 'context' as const }],
      created_at: '', modified_at: '', modified_by: null,
    } satisfies Segment;
    expect(payload.match_info?.from_client_tm).toBe(false);
    expect(payload.notes[0]?.note_type).toBe('context');
  });
});
