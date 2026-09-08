"""Read-only oracle for the native fixture's completed recovery, before Undo."""
import argparse
from contextlib import closing
from datetime import datetime
import hashlib
import json
from pathlib import Path
import sqlite3


def connect(path):
    db = sqlite3.connect(path.resolve().as_uri() + '?mode=ro', uri=True)
    db.row_factory = sqlite3.Row
    return db


def verify(manifest_path, fixture_id, actual_path):
    manifest = json.loads(manifest_path.read_text(encoding='utf-8'))
    fixture = next(f for f in manifest['fixtures'] if f['id'] == fixture_id)
    baseline_path = manifest_path.parent / fixture['database']['file']
    assert baseline_path.resolve() != actual_path.resolve(), 'Use a separate native working copy'
    assert hashlib.sha256(baseline_path.read_bytes()).hexdigest() == fixture['database']['sha256']
    expected = fixture['expected_after_acknowledgement']['state']['rows']
    with closing(connect(actual_path)) as actual, closing(connect(baseline_path)) as baseline:
        assert actual.execute('PRAGMA integrity_check').fetchone()[0] == 'ok'
        for table, key in [('operation_dispatches', 'operation_id'), ('operations', 'id'), ('operation_changes', 'ordinal')]:
            rows = [dict(r) for r in actual.execute('SELECT * FROM ' + table)]
            wanted = expected[table]
            assert len(rows) == len(wanted), (table, 'unexpected row count')
            indexed = {r[key]: r for r in rows}
            assert len(indexed) == len(rows), (table, 'duplicate key')
            for want in wanted:
                got = indexed[want[key]]
                old = next((r for r in fixture['prelaunch_rows'][table] if r[key] == want[key]), {})
                for column, value in want.items():
                    observed = got[column]
                    if column in ('created_at', 'completed_at', 'committed_at', 'acknowledged_at') and value is not None and old.get(column) != value:
                        assert isinstance(observed, str), (table, column, 'timestamp missing')
                        assert datetime.fromisoformat(observed).tzinfo is not None, (table, column, 'timestamp lacks timezone')
                    else:
                        assert observed == value, (table, column, observed, value)
        baseline_rows = {r['id']: dict(r) for r in baseline.execute('SELECT * FROM segments')}
        actual_rows = {r['id']: dict(r) for r in actual.execute('SELECT * FROM segments')}
        assert actual_rows.keys() == baseline_rows.keys(), 'Segment identity set changed'
        snapshots = {r['entity_id']: json.loads(r['after_json']) for r in expected['operation_changes']}
        for identity, before in baseline_rows.items():
            want = dict(before)
            snapshot = snapshots.get(identity)
            if snapshot:
                for field in ('target', 'status', 'modified_by'):
                    want[field] = snapshot[field]
                for field in ('locked', 'staged'):
                    want[field] = int(snapshot[field])
                want['edit_revision'] = snapshot['revision']
                want.update(snapshot['voice'])
                want['notes'] = snapshot['notes']
                want['match_info'] = snapshot['match_info']
            got = dict(actual_rows[identity])
            for field in ('notes', 'match_info'):
                if isinstance(want[field], str): want[field] = json.loads(want[field])
                if isinstance(got[field], str): got[field] = json.loads(got[field])
            if snapshot and snapshot['revision'] != before['edit_revision']:
                assert isinstance(got['modified_at'], str), 'Changed segment has no timestamp'
                datetime.fromisoformat(got['modified_at'])
                want.pop('modified_at'); got.pop('modified_at')
            assert got == want, ('segment snapshot mismatch', identity, got, want)
    return {'fixture': fixture_id, 'operation_id': fixture['operation_id'], 'result': 'passed',
            'scope': 'exact recovery ledger and committed rows before native Undo; timestamps validated without copying core fixture clocks'}


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('manifest', type=Path)
    parser.add_argument('fixture_id')
    parser.add_argument('actual_database', type=Path)
    args = parser.parse_args()
    print(json.dumps(verify(args.manifest, args.fixture_id, args.actual_database), indent=2))
