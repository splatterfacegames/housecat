from scripts.match_evidence import is_certified, evidence_problems, certification_problems


def test_missing_evidence_cannot_become_a_win():
    record = {
        'requirement_id': 'crowdin.scenario.1',
        'evidence_state': 'unverified',
        'observations': [],
        'artifact_paths': [],
    }
    assert is_certified([record]) is False
    assert is_certified([]) is False


def test_a_pass_label_and_documentation_are_not_execution_evidence():
    records = [{'requirement_id': 'crowdin.scenario.1', 'evidence_state': 'observed-pass'}]
    problems = evidence_problems(records)
    assert any('missing requirements' in p for p in problems)
    assert any('run' in p for p in problems)
    assert is_certified(records) is False


def test_duplicate_ids_are_not_additional_evidence():
    record = {'requirement_id': 'crowdin.scenario.1', 'evidence_state': 'observed-pass'}
    assert any('duplicate' in p for p in evidence_problems([record, record]))


def complete_receipts(tmp_path):
    import hashlib
    import shutil
    from scripts.match_ledger import ROOT, build_ledger

    shutil.copytree(ROOT / 'docs/competitive', tmp_path / 'docs/competitive')
    shutil.copy(ROOT / 'MATCH_PLAN.md', tmp_path / 'MATCH_PLAN.md')
    (tmp_path / 'benchmarks').mkdir()
    shutil.copy(ROOT / 'benchmarks/capability-identities.json', tmp_path / 'benchmarks/capability-identities.json')
    artifact = tmp_path / 'observation.txt'
    artifact.write_text('Synthetic test receipt only; not product acceptance.', encoding='utf-8')
    receipts = []
    for requirement in build_ledger(tmp_path)['requirements']:
        receipts.append({
            'requirement_id': requirement['requirement_id'], 'evidence_state': 'observed-pass',
            'source_sha256': requirement['source']['sha256'],
            'capability_identity_sha256': requirement['source'].get('capability_identity_sha256'),
            'run': {'housecat_commit': 'a' * 40, 'fixture_sha256': 'b' * 64,
                    'environment': {'os': 'test'}, 'settings': {'mode': 'test'},
                    'rival_version_edition': 'synthetic', 'started_at': '2026-09-06T00:00:00Z',
                    'validator': 'synthetic unit test', 'operator': 'implementer'},
            'review': {'reviewer': 'reviewer', 'rationale': 'synthetic',
                       'scope_coverage': 'complete', 'verdict': 'accepted'},
            'observations': [{'check': 'synthetic', 'result': 'pass'}],
            'artifacts': [{'path': 'observation.txt', 'sha256': hashlib.sha256(artifact.read_bytes()).hexdigest()}],
            'comparison': {'raw_measurements_artifact': 'observation.txt',
                           'protocol_artifact': 'observation.txt', 'analysis_artifact': 'observation.txt',
                           'strongest_applicable_rivals': ['synthetic'], 'verdict': 'exceed'},
        })
    return receipts, artifact


def test_receipt_validation_accepts_complete_structure_but_detects_artifact_tampering(tmp_path):
    records, artifact = complete_receipts(tmp_path)
    assert evidence_problems(records, root=tmp_path) == []
    assert certification_problems(records, root=tmp_path)
    artifact.write_text('changed', encoding='utf-8')
    assert any('hash mismatch' in p for p in evidence_problems(records, root=tmp_path))


def test_incomparable_and_insufficient_metrics_cannot_be_certified(tmp_path):
    records, _ = complete_receipts(tmp_path)
    records[-1]['comparison']['candidate_settings'] = {'build': 'release'}
    records[-1]['comparison']['rival_settings'] = {'build': 'debug'}
    records[-1]['comparison']['sample_count'] = 1
    assert certification_problems(records, root=tmp_path)


def test_self_review_and_metric_results_unbound_to_artifacts_are_rejected(tmp_path):
    records, _ = complete_receipts(tmp_path)
    records[0]['review']['reviewer'] = records[0]['run']['operator']
    records[-1]['comparison']['analysis_artifact'] = 'unattached-analysis.txt'
    problems = evidence_problems(records, root=tmp_path)
    assert any('self-review' in p for p in problems)
    assert any('not artifact-bound' in p for p in problems)


def test_artifact_paths_cannot_escape_the_workspace(tmp_path):
    records, _ = complete_receipts(tmp_path)
    records[0]['artifacts'][0]['path'] = '../outside.txt'
    assert any('escapes workspace' in p for p in evidence_problems(records, root=tmp_path))


def test_receipt_must_bind_to_durable_capability_identity(tmp_path):
    records, _ = complete_receipts(tmp_path)
    capability = next(r for r in records if r.get('capability_identity_sha256'))
    capability['capability_identity_sha256'] = '0' * 64
    assert any('identity changed or unbound' in p for p in evidence_problems(records, root=tmp_path))
