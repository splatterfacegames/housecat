import { describe, expect, it } from 'vitest';
import fixture from './segment.contract.json';
import type { Segment } from './segment';

describe('Rust segment serialization contract', () => {
  it('consumes the shared fixture emitted by the Rust compatibility test', () => {
    const payload: Segment = fixture;
    expect(payload.match_info?.from_client_tm).toBe(false);
    expect(payload.match_info?.original_source).toBeNull();
    expect(payload.modified_by).toBeNull();
    expect(payload.notes[0]?.note_type).toBe('context');
  });
});
