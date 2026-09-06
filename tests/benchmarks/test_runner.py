import hashlib
import json
from pathlib import Path
import sys

import pytest

from scripts.run_match_benchmarks import run_manifest


def make_manifest(root, *, code='print("fixture-run")', expected_hash=None):
    fixture = root / 'fixture.txt'
    fixture.write_text('controlled fixture', encoding='utf-8')
    manifest = root / 'manifest.json'
    manifest.write_text(json.dumps({
        'schema_version': 1,
        'cases': [{
            'id': 'test-case', 'kind': 'engineering', 'samples': 1,
            'command': [sys.executable, '-c', code], 'timeout_seconds': 5,
            'fixtures': [{'path': 'fixture.txt', 'sha256': expected_hash or hashlib.sha256(fixture.read_bytes()).hexdigest()}],
        }],
    }), encoding='utf-8')
    return manifest


def test_records_actual_success_and_failure_without_claiming_rival_parity(tmp_path):
    manifest = make_manifest(tmp_path, code='print("observed output"); raise SystemExit(7)')
    report_path = run_manifest(manifest, tmp_path / 'results', root=tmp_path)
    report = json.loads(report_path.read_text(encoding='utf-8'))
    sample = report['cases'][0]['samples'][0]
    assert sample['exit_code'] == 7
    assert sample['elapsed_seconds'] > 0
    assert report['status'] == 'failed'
    assert report['competitive_verdict'] == 'unverified'
    assert 'observed output' in (report_path.parent / sample['stdout']).read_text(encoding='utf-8')


def test_changed_fixture_prevents_command_execution(tmp_path):
    manifest = make_manifest(tmp_path, code='open("should-not-exist", "w").write("ran")', expected_hash='0' * 64)
    with pytest.raises(ValueError, match='fixture hash'):
        run_manifest(manifest, tmp_path / 'results', root=tmp_path)
    assert not (tmp_path / 'should-not-exist').exists()


def test_manifest_cannot_write_sample_logs_outside_run_directory(tmp_path):
    manifest = make_manifest(tmp_path)
    data = json.loads(manifest.read_text())
    data['cases'][0]['id'] = '../escape'
    manifest.write_text(json.dumps(data))
    with pytest.raises(ValueError, match='case ID'):
        run_manifest(manifest, tmp_path / 'results', root=tmp_path)


def test_repeated_runs_preserve_old_artifacts(tmp_path):
    manifest = make_manifest(tmp_path)
    first = run_manifest(manifest, tmp_path / 'results', root=tmp_path)
    original = first.read_bytes()
    second = run_manifest(manifest, tmp_path / 'results', root=tmp_path)
    assert first != second
    assert first.read_bytes() == original


def test_performance_claim_requires_at_least_thirty_samples(tmp_path):
    manifest = make_manifest(tmp_path)
    data = json.loads(manifest.read_text())
    data['cases'][0]['kind'] = 'performance'
    manifest.write_text(json.dumps(data))
    with pytest.raises(ValueError, match='30 samples'):
        run_manifest(manifest, tmp_path / 'results', root=tmp_path)


def test_input_drift_fails_first_sample_and_stops_later_samples(tmp_path):
    manifest = make_manifest(tmp_path, code='open("fixture.txt", "w").write("changed")')
    data = json.loads(manifest.read_text())
    data['cases'][0]['samples'] = 2
    manifest.write_text(json.dumps(data))
    path = run_manifest(manifest, tmp_path / 'results', root=tmp_path)
    report = json.loads(path.read_text())
    assert report['status'] == 'failed'
    assert len(report['cases'][0]['samples']) == 1
    assert report['cases'][0]['samples'][0]['input_drift'] is True


def test_records_child_interpreter_identity(tmp_path):
    path = run_manifest(make_manifest(tmp_path), tmp_path / 'results', root=tmp_path)
    report = json.loads(path.read_text())
    tool = report['cases'][0]['tool']
    assert Path(tool['resolved_executable']).samefile(sys.executable)
    assert len(tool['executable_sha256']) == 64
    assert tool['python_inventory']['version']
    assert isinstance(tool['python_inventory']['packages'], list)


def test_case_input_changed_by_prior_case_is_not_executed(tmp_path):
    manifest = make_manifest(tmp_path, code='open("later.txt", "w").write("changed")')
    later = tmp_path / 'later.txt'
    later.write_text('original')
    data = json.loads(manifest.read_text())
    data['cases'].append({**data['cases'][0], 'id': 'later-case',
                          'command': [sys.executable, '-c', 'open("must-not-run", "w").write("ran")'],
                          'fixtures': [{'path': 'later.txt', 'sha256': hashlib.sha256(later.read_bytes()).hexdigest()}]})
    manifest.write_text(json.dumps(data))
    report = json.loads(run_manifest(manifest, tmp_path / 'results', root=tmp_path).read_text())
    assert report['status'] == 'failed'
    assert report['cases'][1]['samples'][0]['input_drift']
    assert report['cases'][1]['samples'][0]['exit_code'] is None
    assert not (tmp_path / 'must-not-run').exists()
