"""Execute locally configured benchmark cases and retain raw observations.

Case commands are trusted operator-authored argv arrays, never downloaded from
vendor pages or generated from report text. Results are engineering evidence;
this runner does not assign competitive pass labels.
"""

from __future__ import annotations

import argparse
from datetime import datetime, timezone
import hashlib
import json
import math
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess
import sys
import time
import uuid

ROOT = Path(__file__).resolve().parents[1]


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def validate_manifest(data: dict, root: Path) -> None:
    if data.get('schema_version') != 1 or not isinstance(data.get('cases'), list) or not data['cases']:
        raise ValueError('manifest requires schema_version 1 and nonempty cases')
    seen = set()
    for case in data['cases']:
        case_id = case.get('id', '')
        if not isinstance(case_id, str) or not re.fullmatch(r'[a-z0-9][a-z0-9_-]*', case_id) or case_id in seen:
            raise ValueError('invalid or duplicate case ID')
        seen.add(case_id)
        command = case.get('command')
        if not isinstance(command, list) or not command or any(not isinstance(arg, str) for arg in command):
            raise ValueError(f'{case_id}: command must be an argv array')
        if case.get('kind') not in ('engineering', 'performance'):
            raise ValueError(f'{case_id}: case kind must be engineering or performance')
        samples = case.get('samples')
        if type(samples) is not int or not 1 <= samples <= 10000:
            raise ValueError(f'{case_id}: invalid samples')
        if case['kind'] == 'performance' and samples < 30:
            raise ValueError(f'{case_id}: performance requires at least 30 samples')
        timeout = case.get('timeout_seconds')
        if type(timeout) not in (float, int) or not math.isfinite(timeout) or not 0 < timeout <= 3600:
            raise ValueError(f'{case_id}: timeout_seconds must be between 0 and 3600')
        fixtures = case.get('fixtures')
        if not isinstance(fixtures, list) or not fixtures:
            raise ValueError(f'{case_id}: hashed fixture/input list required')
        for fixture in fixtures:
            relative = Path(fixture['path'])
            path = (root / relative).resolve()
            if relative.is_absolute() or not path.is_relative_to(root) or not path.is_file():
                raise ValueError(f'{case_id}: invalid fixture path')
            if sha256(path) != fixture.get('sha256'):
                raise ValueError(f'{case_id}: fixture hash mismatch: {relative}')


def git_metadata(root: Path) -> dict:
    try:
        commit = subprocess.run(['git', 'rev-parse', 'HEAD'], cwd=root, capture_output=True,
                                text=True, check=True, timeout=5).stdout.strip()
        status = subprocess.run(['git', 'status', '--porcelain'], cwd=root, capture_output=True,
                                check=True, timeout=5).stdout
        diff = subprocess.run(['git', 'diff', '--binary', 'HEAD'], cwd=root, capture_output=True,
                              check=True, timeout=5).stdout
        return {'commit': commit, 'dirty': bool(status),
                'tracked_diff_sha256': hashlib.sha256(diff).hexdigest()}
    except (OSError, subprocess.SubprocessError):
        return {'commit': None, 'dirty': None, 'tracked_diff_sha256': None}


def input_observations(fixtures: list[dict], root: Path) -> list[dict]:
    observations = []
    for fixture in fixtures:
        path = (root / fixture['path']).resolve()
        try:
            actual = sha256(path) if path.is_relative_to(root) else None
        except OSError:
            actual = None
        observations.append({'path': fixture['path'], 'sha256': actual,
                             'matches': actual == fixture['sha256']})
    return observations


def tool_identity(command: list[str], root: Path) -> dict:
    executable = command[0]
    if Path(executable).is_absolute() or '/' in executable or '\\' in executable:
        resolved = str((root / executable).resolve())
    else:
        resolved = shutil.which(executable)
    result = {'resolved_executable': resolved, 'executable_sha256': None,
              'environment': {key: os.environ.get(key) for key in (
                  'PYTHONPATH', 'PYTHONHOME', 'PYTHONHASHSEED', 'PYTHONOPTIMIZE',
                  'PYTEST_ADDOPTS', 'PYTEST_DISABLE_PLUGIN_AUTOLOAD', 'VIRTUAL_ENV')},
              'python_inventory': None}
    if resolved:
        try:
            result['executable_sha256'] = sha256(Path(resolved))
        except OSError as error:
            result['identity_error'] = str(error)
        if re.fullmatch(r'python(?:\d+(?:\.\d+)*)?(?:\.exe)?', Path(resolved).name, re.IGNORECASE):
            probe = ('import json,sys,importlib.metadata as m; '
                     'print(json.dumps({"version":sys.version,"packages":sorted('
                     '[(d.metadata.get("Name",""),d.version) for d in m.distributions()])}))')
            try:
                inventory = subprocess.run([resolved, '-c', probe], cwd=root,
                                           capture_output=True, text=True, check=True, timeout=15)
                result['python_inventory'] = json.loads(inventory.stdout)
            except (OSError, subprocess.SubprocessError, ValueError) as error:
                result['inventory_error'] = str(error)
    return result


def run_manifest(manifest: Path, output: Path, *, root: Path = ROOT) -> Path:
    root = Path(root).resolve()
    manifest = Path(manifest).resolve()
    data = json.loads(manifest.read_text(encoding='utf-8'))
    validate_manifest(data, root)  # Validate every case before running any command.
    started = datetime.now(timezone.utc)
    run_dir = Path(output).resolve() / (started.strftime('%Y%m%dT%H%M%SZ') + '-' + uuid.uuid4().hex[:12])
    run_dir.mkdir(parents=True, exist_ok=False)
    shutil.copyfile(manifest, run_dir / 'manifest.json')
    report = {
        'schema_version': 1, 'started_at': started.isoformat(),
        'manifest_sha256': sha256(manifest), 'source': git_metadata(root),
        'environment': {'os': platform.platform(), 'machine': platform.machine(),
                        'python': platform.python_version(), 'processor': platform.processor()},
        'status': 'passed', 'competitive_verdict': 'unverified',
        'limitations': ['No peak-memory or CPU sampler yet.',
                        'Timing is whole process wall time, not editor or lookup latency.',
                        'Fixture/input hashes must include any uncommitted source under evaluation.',
                        'Commands must be bounded leaf processes; service lifecycle is not managed.'],
        'cases': [],
    }
    report_path = run_dir / 'report.json'
    for case in data['cases']:
        result = {'id': case['id'], 'kind': case['kind'], 'command': case['command'],
                  'fixtures': case['fixtures'], 'tool': tool_identity(case['command'], root), 'samples': []}
        report['cases'].append(result)
        for index in range(case['samples']):
            stdout_path = run_dir / f"{case['id']}-{index}.stdout.log"
            stderr_path = run_dir / f"{case['id']}-{index}.stderr.log"
            sample = {'stdout': stdout_path.name, 'stderr': stderr_path.name,
                      'exit_code': None, 'timed_out': False, 'error': None,
                      'inputs_before': input_observations(case['fixtures'], root)}
            sample['input_drift'] = any(not item['matches'] for item in sample['inputs_before'])
            tick = time.perf_counter()
            with stdout_path.open('wb') as stdout, stderr_path.open('wb') as stderr:
                try:
                    if not sample['input_drift']:
                        command = [result['tool']['resolved_executable'] or case['command'][0], *case['command'][1:]]
                        completed = subprocess.run(command, cwd=root, stdout=stdout, stderr=stderr,
                                                   timeout=case['timeout_seconds'], check=False, shell=False)
                        sample['exit_code'] = completed.returncode
                except subprocess.TimeoutExpired:
                    sample['timed_out'] = True
                except OSError as error:
                    sample['error'] = str(error)
            sample['elapsed_seconds'] = time.perf_counter() - tick
            sample['inputs_after'] = input_observations(case['fixtures'], root)
            sample['input_drift'] |= any(not item['matches'] for item in sample['inputs_after'])
            sample['stdout_sha256'] = sha256(stdout_path)
            sample['stderr_sha256'] = sha256(stderr_path)
            if sample['exit_code'] != 0 or sample['input_drift']:
                report['status'] = 'failed'
            result['samples'].append(sample)
            report_path.write_text(json.dumps(report, indent=2) + '\n', encoding='utf-8')
            if sample['input_drift']:
                break
        if result['samples'][-1]['input_drift']:
            break
    report['finished_at'] = datetime.now(timezone.utc).isoformat()
    report_path.write_text(json.dumps(report, indent=2) + '\n', encoding='utf-8')
    return report_path


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--manifest', type=Path, default=ROOT / 'benchmarks/manifest.json')
    parser.add_argument('--output', type=Path, default=ROOT / 'benchmarks/results/current')
    args = parser.parse_args()
    try:
        path = run_manifest(args.manifest, args.output)
    except (ValueError, OSError, KeyError, TypeError) as error:
        print(f'Benchmark preflight failed: {error}', file=sys.stderr)
        return 2
    print(path)
    return 0 if json.loads(path.read_text(encoding='utf-8'))['status'] == 'passed' else 1


if __name__ == '__main__':
    raise SystemExit(main())
