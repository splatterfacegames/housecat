"""Build the evidence ledger from the full plan and original rival reports.

Generation never promotes a requirement to passed. Receipt files are separate
from this source-derived registry so regenerating cannot invent observations.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
RIVALS = ('memoq', 'trados', 'cafetran', 'omegat', 'wordfast', 'transit',
          'swordfish', 'weblate', 'phrase', 'smartcat', 'crowdin')


def digest(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def task_ids(text: str) -> list[str]:
    expanded = re.sub(
        r'([A-H])(\d+)–(?:\1)?(\d+)',
        lambda m: ','.join(f'{m[1]}{n}' for n in range(int(m[2]), int(m[3]) + 1)),
        text,
    )
    return sorted(set(re.findall(r'\b[A-H][1-9]\d*\b', expanded)))


def load_capability_identities(root: Path) -> tuple[dict[str, dict[str, str]], str]:
    path = root / 'benchmarks/capability-identities.json'
    data = json.loads(path.read_text(encoding='utf-8'))
    if data.get('schema_version') != 1 or not isinstance(data.get('identities'), list):
        raise ValueError('capability identity map requires schema_version 1 and identities')
    identities = {rival: {} for rival in RIVALS}
    seen_ids = set()
    for entry in data['identities']:
        if not isinstance(entry, dict):
            raise ValueError('capability identity must be an object')
        rival = entry.get('rival')
        title = entry.get('title')
        requirement_id = entry.get('requirement_id')
        if rival not in identities or not isinstance(title, str) or not title:
            raise ValueError('capability identity has invalid rival or title')
        if not isinstance(requirement_id, str) or not re.fullmatch(
            rf'{re.escape(rival)}\.capability\.[a-z0-9][a-z0-9_-]*', requirement_id
        ):
            raise ValueError(f'{rival}: invalid capability requirement ID')
        if title in identities[rival] or requirement_id in seen_ids:
            raise ValueError(f'{rival}: duplicate capability identity')
        identities[rival][title] = requirement_id
        seen_ids.add(requirement_id)
    return identities, digest(path)


def build_ledger(root: Path = ROOT) -> dict:
    root = Path(root)
    plan_path = root / 'MATCH_PLAN.md'
    plan = plan_path.read_text(encoding='utf-8')
    capability_identities, capability_identity_sha256 = load_capability_identities(root)
    requirements: list[dict] = []
    metrics = []
    mapping: dict[str, list[list[str]]] = {}
    for line in plan.splitlines():
        match = re.match(r'^\| \[.*?\]\(docs/competitive/(\w+)\.md\) \|', line)
        if match:
            columns = line.split('|')[2:-1]
            if len(columns) != 5:
                raise ValueError(f'{match[1]} must map five scenarios')
            mapping[match[1]] = [task_ids(c) for c in columns]
        if re.match(r'^\| M\d\d \|', line):
            metric_id, title, floor, target = [c.strip() for c in line.split('|')[1:-1]]
            metrics.append({'metric_id': metric_id, 'title': title,
                            'match_floor': floor, 'exceed_target': target})
    if {m['metric_id'] for m in metrics} != {f'M{n:02}' for n in range(1, 19)}:
        raise ValueError('plan must retain all 18 metric families')

    for rival in RIVALS:
        path = root / f'docs/competitive/{rival}.md'
        lines = path.read_text(encoding='utf-8').splitlines()
        source = {'path': path.relative_to(root).as_posix(), 'sha256': digest(path)}
        in_capabilities = False
        seen_capabilities = set()
        scenario_numbers = []
        for number, line in enumerate(lines, 1):
            if line.startswith('| Capability |'):
                in_capabilities = True
                continue
            if in_capabilities and not line.startswith('|'):
                in_capabilities = False
            if in_capabilities and not re.match(r'^\|\s*:?-', line):
                title = line.split('|', 2)[1].strip()
                requirement_id = capability_identities[rival].get(title)
                if requirement_id is None or title in seen_capabilities:
                    raise ValueError(f'{rival}: capability identity map does not match source: {title}')
                seen_capabilities.add(title)
                requirements.append({
                    'requirement_id': requirement_id,
                    'kind': 'capability', 'rival': rival,
                    'title': title,
                    'acceptance': line, 'tasks': [], 'evidence_state': 'unverified',
                    'source': {**source, 'line': number,
                               'capability_identity_sha256': capability_identity_sha256},
                })
            match = re.match(r'^([1-5])\. (.+)', line)
            if match:
                index = int(match[1])
                scenario_numbers.append(index)
                requirements.append({
                    'requirement_id': f'{rival}.scenario.{index}',
                    'kind': 'scenario', 'rival': rival,
                    'title': match[2].split('**')[1] if '**' in match[2] else match[2],
                    'acceptance': match[2], 'tasks': mapping[rival][index - 1],
                    'evidence_state': 'unverified', 'source': {**source, 'line': number},
                })
        if scenario_numbers != [1, 2, 3, 4, 5]:
            raise ValueError(f'{rival} must retain five ordered acceptance scenarios')
        if seen_capabilities != set(capability_identities[rival]):
            raise ValueError(f'{rival}: capability identity map does not match source')

    for number, line in enumerate(plan.splitlines(), 1):
        match = re.match(r'^\| (M\d\d) \|', line)
        if match:
            metric = next(m for m in metrics if m['metric_id'] == match[1])
            requirements.append({
                'requirement_id': f'metric.{match[1]}', 'kind': 'metric',
                'title': metric['title'], 'acceptance': line, 'tasks': [],
                'evidence_state': 'unverified',
                'source': {'path': 'MATCH_PLAN.md', 'line': number, 'sha256': digest(plan_path)},
            })
    return {'schema_version': 1, 'requirements': requirements, 'metrics': metrics,
            'source_plan_sha256': digest(plan_path),
            'capability_identity_sha256': capability_identity_sha256,
            'rivals': list(RIVALS)}


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--output', type=Path, default=ROOT / 'benchmarks/ledger.json')
    args = parser.parse_args()
    ledger = build_ledger()
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(ledger, ensure_ascii=False, indent=2) + '\n', encoding='utf-8', newline='\n')
    print(f"Registered {len(ledger['requirements'])} unverified requirements; no results inferred.")


if __name__ == '__main__':
    main()
