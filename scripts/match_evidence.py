"""Validate complete, artifact-bound acceptance receipts, failing closed.

This checks evidence custody/completeness. It cannot establish whether a human
assessment is truthful or an external validator covers a requirement. Independent
review of the artifacts and the full MATCH_PLAN audit remain mandatory.
"""

from __future__ import annotations

import hashlib
import json
from pathlib import Path

from scripts.match_ledger import ROOT, build_ledger


def evidence_problems(records: list[dict], *, root: Path = ROOT) -> list[str]:
    root = Path(root).resolve()
    registry = build_ledger(root)
    expected = {r['requirement_id']: r for r in registry['requirements']}
    problems = []
    seen = set()
    for record in records:
        if not isinstance(record, dict):
            problems.append('receipt must be an object')
            continue
        key = record.get('requirement_id')
        if not isinstance(key, str) or key not in expected:
            problems.append('unknown requirement ID')
            continue
        if key in seen:
            problems.append(f'{key}: duplicate requirement')
        seen.add(key)
        if record.get('evidence_state') != 'observed-pass':
            problems.append(f'{key}: not observed-pass')
        if record.get('source_sha256') != expected[key]['source']['sha256']:
            problems.append(f'{key}: requirement source changed or unbound')
        identity_hash = expected[key]['source'].get('capability_identity_sha256')
        if identity_hash and record.get('capability_identity_sha256') != identity_hash:
            problems.append(f'{key}: capability identity changed or unbound')
        run = record.get('run')
        if not isinstance(run, dict) or any(not run.get(field) for field in (
            'housecat_commit', 'fixture_sha256', 'environment', 'settings',
            'rival_version_edition', 'started_at', 'validator', 'operator',
        )):
            problems.append(f'{key}: missing reproducible run metadata')
        review = record.get('review')
        if not isinstance(review, dict) or not review.get('reviewer') or not review.get('rationale'):
            problems.append(f'{key}: missing independent review')
        elif review.get('scope_coverage') != 'complete' or review.get('verdict') != 'accepted':
            problems.append(f'{key}: scope/quality review not accepted')
        elif isinstance(run, dict) and review['reviewer'] == run.get('operator'):
            problems.append(f'{key}: self-review does not establish independent acceptance')
        observations = record.get('observations')
        if not isinstance(observations, list) or not observations:
            problems.append(f'{key}: missing observations')
        elif any(not isinstance(o, dict) or o.get('result') != 'pass' or not o.get('check') for o in observations):
            problems.append(f'{key}: failed or invalid observations')
        if expected[key]['kind'] == 'metric':
            comparisons = record.get('comparison')
            if not isinstance(comparisons, dict) or any(not comparisons.get(f) for f in (
                'raw_measurements_artifact', 'protocol_artifact', 'analysis_artifact',
                'strongest_applicable_rivals',
            )) or comparisons.get('verdict') != 'exceed':
                problems.append(f'{key}: missing predeclared comparative metric evidence')
        artifacts = record.get('artifacts')
        if not isinstance(artifacts, list) or not artifacts:
            problems.append(f'{key}: missing artifacts')
            continue
        validated_paths = set()
        for artifact in artifacts:
            if not isinstance(artifact, dict) or not isinstance(artifact.get('path'), str):
                problems.append(f'{key}: invalid artifact descriptor')
                continue
            relative = Path(artifact['path'])
            path = (root / relative).resolve()
            if relative.is_absolute() or not path.is_relative_to(root):
                problems.append(f'{key}: artifact escapes workspace')
                continue
            try:
                actual = hashlib.sha256(path.read_bytes()).hexdigest()
            except OSError:
                problems.append(f'{key}: artifact unavailable: {relative}')
                continue
            if actual != artifact.get('sha256'):
                problems.append(f'{key}: artifact hash mismatch: {relative}')
            else:
                validated_paths.add(relative.as_posix())
        if expected[key]['kind'] == 'metric' and isinstance(record.get('comparison'), dict):
            for field in ('raw_measurements_artifact', 'protocol_artifact', 'analysis_artifact'):
                if record['comparison'].get(field) not in validated_paths:
                    problems.append(f'{key}: comparative {field} not artifact-bound')
    if set(expected) - seen:
        problems.append(f'missing requirements: {len(set(expected) - seen)}')
    return problems


def certification_problems(records: list[dict], *, root: Path = ROOT) -> list[str]:
    """Fail closed until scientific and full-scope certification is implemented."""
    problems = evidence_problems(records, root=root)
    problems.append('Certification unavailable: comparative/statistical and full-scope audit gates are not implemented')
    return problems


def is_certified(records: list[dict]) -> bool:
    """Custody alone cannot certify competitive performance."""
    try:
        return not certification_problems(records)
    except (OSError, ValueError, TypeError, KeyError):
        return False


if __name__ == '__main__':
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('receipts', type=Path)
    args = parser.parse_args()
    problems = certification_problems(json.loads(args.receipts.read_text(encoding='utf-8')))
    for problem in problems:
        print(problem)
    raise SystemExit(1 if problems else 0)
