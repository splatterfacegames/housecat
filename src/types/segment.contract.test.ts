import { describe, expect, it } from 'vitest';
import fixture from './segment.contract.json';
import type { Segment } from './segment';

describe('Rust segment serialization contract', () => {
  it('consumes the shared fixture emitted by the Rust compatibility test', () => {
    const payload = parseSegment(fixture);
    expect(payload.match_info?.from_client_tm).toBe(false);
    expect(payload.match_info?.original_source).toBe('Hello');
    expect(payload.modified_by).toBeNull();
    expect(payload.notes[0]?.note_type).toBe('context');
    // Every segment is unattributed until a speaker resolves, and the Rust
    // model always emits these rather than omitting them.
    expect(payload.target_present).toBe(true);
    expect(payload.revision).toBe(0);
    expect(payload.speaker_raw).toBeNull();
    expect(payload.speaker_id).toBeNull();
    expect(payload.speaker_source).toBeNull();
    expect(payload.phase_id).toBeNull();
    expect(payload.phase_source).toBeNull();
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
  if (!hasKeys(value, ['id', 'file_id', 'project_id', 'segment_number', 'source', 'target', 'target_present', 'status', 'locked', 'staged', 'match_info', 'metadata', 'notes', 'created_at', 'modified_at', 'modified_by', 'revision', 'speaker_raw', 'speaker_id', 'speaker_source', 'phase_id', 'phase_source'])) return false;
  if (typeof value.id !== 'string' || typeof value.segment_number !== 'number' || typeof value.source !== 'string' || typeof value.target !== 'string' || typeof value.target_present !== 'boolean' || typeof value.locked !== 'boolean' || typeof value.staged !== 'boolean') return false;
  if (!hasKeys(value.metadata, ['original_id', 'context_group', 'resname', 'max_length', 'size_unit', 'state_qualifier', 'properties'])) return false;
  if (value.match_info !== null && (!hasKeys(value.match_info, ['match_type', 'match_percentage', 'tu_id', 'tm_id', 'from_client_tm', 'original_source']) || typeof value.match_info.from_client_tm !== 'boolean' || typeof value.match_info.match_percentage !== 'number' || (value.match_info.original_source !== null && typeof value.match_info.original_source !== 'string'))) return false;
  return Array.isArray(value.notes) && value.notes.length === 2 && value.notes.every(note => hasKeys(note, ['id', 'content', 'author', 'created_at', 'note_type']) && (note.author === null || typeof note.author === 'string'));
};
