-- A draft persisted before the draft-context cutover (packet L14-06): an
-- edit_drafts row with no draft_source_contexts row. Backup must refuse it by
-- name; nothing may infer a legacy_unbound binding for it.
--
-- @PROJECT@ and @SEGMENT@ are substituted by the test with a live project and
-- one of its segments.
INSERT INTO edit_drafts (
    client_id, project_id, segment_id, base_revision, generation,
    latest_target, latest_target_present, pending_operation_id,
    pending_generation, pending_request_json, state, error_code, updated_at
) VALUES (
    'pre-cutover-client', '@PROJECT@', '@SEGMENT@', 0, 5,
    'typed before the cutover', 1, NULL,
    NULL, NULL, 'dirty', NULL, '2026-09-01T00:00:00Z'
);
