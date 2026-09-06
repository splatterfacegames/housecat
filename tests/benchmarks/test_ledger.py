import json
from pathlib import Path
import shutil

import pytest

from scripts.match_ledger import build_ledger


ROOT = Path(__file__).resolve().parents[2]


def copy_ledger_sources(destination):
    shutil.copytree(ROOT / 'docs/competitive', destination / 'docs/competitive')
    shutil.copy(ROOT / 'MATCH_PLAN.md', destination / 'MATCH_PLAN.md')
    (destination / 'benchmarks').mkdir()
    shutil.copy(
        ROOT / 'benchmarks/capability-identities.json',
        destination / 'benchmarks/capability-identities.json',
    )


def test_all_rival_scenarios_and_capabilities_remain_unverified():
    ledger = build_ledger(ROOT)
    requirements = ledger['requirements']
    scenarios = [r for r in requirements if r['kind'] == 'scenario']
    capabilities = [r for r in requirements if r['kind'] == 'capability']
    assert len(scenarios) == 55
    assert len(capabilities) == 123
    assert len({r['requirement_id'] for r in requirements}) == len(requirements)
    assert len(ledger['metrics']) == 18
    assert {r['evidence_state'] for r in requirements} == {'unverified'}
    assert all(r['source']['sha256'] and r['source']['line'] > 0 for r in requirements)
    assert all(r['acceptance'] and r['source']['path'] for r in requirements)
    assert all(r['tasks'] for r in scenarios)
    assert all(
        r['source'].get('capability_identity_sha256') == ledger['capability_identity_sha256']
        for r in capabilities
    )


def test_a_changed_report_cannot_silently_drop_a_requirement(tmp_path):
    copy_ledger_sources(tmp_path)
    report = tmp_path / 'docs/competitive/crowdin.md'
    report.write_text(report.read_text(encoding='utf-8').replace('5. **P1: Review', '6. **P1: Review'), encoding='utf-8')
    with pytest.raises(ValueError, match='crowdin.*five'):
        build_ledger(tmp_path)


def test_capability_ids_survive_source_row_reordering(tmp_path):
    copy_ledger_sources(tmp_path)
    report = tmp_path / 'docs/competitive/crowdin.md'
    lines = report.read_text(encoding='utf-8').splitlines()
    first = next(i for i, line in enumerate(lines) if line.startswith('| Software/game file exchange |'))
    second = next(i for i, line in enumerate(lines) if line.startswith('| Plural editing and ICU |'))
    lines[first], lines[second] = lines[second], lines[first]
    report.write_text('\n'.join(lines) + '\n', encoding='utf-8')

    capabilities = {
        requirement['title']: requirement['requirement_id']
        for requirement in build_ledger(tmp_path)['requirements']
        if requirement.get('rival') == 'crowdin' and requirement['kind'] == 'capability'
    }

    assert capabilities['Software/game file exchange'] == 'crowdin.capability.1'
    assert capabilities['Plural editing and ICU'] == 'crowdin.capability.2'


def test_deleted_capability_is_rejected_by_identity_map(tmp_path):
    copy_ledger_sources(tmp_path)
    report = tmp_path / 'docs/competitive/crowdin.md'
    lines = report.read_text(encoding='utf-8').splitlines()
    lines = [line for line in lines if not line.startswith('| Per-string UI length constraints |')]
    report.write_text('\n'.join(lines) + '\n', encoding='utf-8')

    with pytest.raises(ValueError, match='crowdin.*identity.*source'):
        build_ledger(tmp_path)


def test_unmapped_capability_is_rejected(tmp_path):
    copy_ledger_sources(tmp_path)
    identity_path = tmp_path / 'benchmarks/capability-identities.json'
    identities = json.loads(identity_path.read_text(encoding='utf-8'))
    identities['identities'] = [
        identity for identity in identities['identities']
        if identity['requirement_id'] != 'crowdin.capability.10'
    ]
    identity_path.write_text(json.dumps(identities), encoding='utf-8')

    with pytest.raises(ValueError, match='crowdin.*identity.*source'):
        build_ledger(tmp_path)
