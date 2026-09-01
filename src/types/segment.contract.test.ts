import { describe, expect, it } from 'vitest';
import fixture from './segment.contract.json';
import type { Segment } from './segment';

describe('Rust segment serialization contract', () => {
  it('consumes the shared fixture emitted by the Rust compatibility test', () => {
    const payload = parseSegment(fixture);
    expect(payload.match_info?.from_client_tm).toBe(false);
    expect(payload.match_info?.original_source).toBeNull();
    expect(payload.modified_by).toBeNull();
    expect(payload.notes[0]?.note_type).toBe('context');
  });
});

const hasKeys = (value: unknown, keys: string[]): value is Record<string, unknown> => {
  if (!value || typeof value !== 'object' || Array.isArray(value)) return false;
  const actual = Object.keys(value);
  return actual.length === keys.length && keys.every(key => actual.includes(key));
};

const parseSegment = (value: unknown): Segment => {
  if (!isSegment(value)) throw new Error('Rust Segment shape drifted');
  return value;
};

const isSegment = (value: unknown): value is Segment => {
  if (!hasKeys(value, ['id', 'file_id', 'project_id', 'segment_number', 'source', 'target', 'status', 'locked', 'staged', 'match_info', 'metadata', 'notes', 'created_at', 'modified_at', 'modified_by'])) return false;
  if (!hasKeys(value.metadata, ['original_id', 'context_group', 'resname', 'max_length', 'size_unit', 'state_qualifier', 'properties'])) return false;
  return Array.isArray(value.notes) && value.notes.every(note => hasKeys(note, ['id', 'content', 'author', 'created_at', 'note_type']));
};
