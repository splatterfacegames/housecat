import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { resolve } from 'node:path';
import { spawnSync } from 'node:child_process';

interface ProjectOutput {
  id: string;
}

interface ImportOutput {
  file_id: string;
  segment_count: number;
}

interface SegmentOutput {
  id: string;
  revision: number;
  source: string;
  target: string;
}

const executableName = process.platform === 'win32'
  ? 'housecat-headless.exe'
  : 'housecat-headless';

const targetDirectory = process.env.CARGO_TARGET_DIR
  ? resolve(process.env.CARGO_TARGET_DIR)
  : resolve(process.cwd(), 'target');

const headlessBinary = process.env.HOUSECAT_HEADLESS_BIN
  ? resolve(process.env.HOUSECAT_HEADLESS_BIN)
  : resolve(targetDirectory, 'debug', executableName);

describe('native core workflow', () => {
  let fixtureRoot: string;
  let databasePath: string;
  let projectPath: string;

  beforeAll(() => {
    if (!existsSync(headlessBinary)) {
      throw new Error(
        `Headless binary not found at ${headlessBinary}. ` +
        `Build it with cargo build --locked -p housecat-headless or set HOUSECAT_HEADLESS_BIN.`
      );
    }

    fixtureRoot = mkdtempSync(resolve(tmpdir(), 'housecat-core-workflow-'));
    databasePath = resolve(fixtureRoot, 'workflow.db');
    projectPath = resolve(fixtureRoot, 'project');
    mkdirSync(projectPath);
  });

  afterAll(() => {
    if (fixtureRoot) rmSync(fixtureRoot, { recursive: true, force: true });
  });

  function runJson<T>(...args: string[]): T {
    const result = spawnSync(headlessBinary, ['--db', databasePath, ...args], {
      cwd: projectPath,
      encoding: 'utf8',
      env: process.env,
      timeout: 30_000,
    });

    if (result.status !== 0) {
      throw new Error(
        `housecat-headless ${args.join(' ')} failed with exit ${result.status}\n` +
        `stdout:\n${result.stdout}\nstderr:\n${result.stderr}`
      );
    }

    return JSON.parse(result.stdout) as T;
  }

  it('creates, imports, edits, restarts, and exports through an isolated database', () => {
    const sourcePath = resolve(projectPath, 'messages.xlf');
    const exportPath = resolve(fixtureRoot, 'exported.xlf');
    writeFileSync(sourcePath, `<?xml version="1.0" encoding="UTF-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2">
  <file source-language="en" target-language="fr" datatype="plaintext" original="messages.txt">
    <body>
      <trans-unit id="greeting"><source>Hello, world!</source><target></target></trans-unit>
    </body>
  </file>
</xliff>`);

    const project = runJson<ProjectOutput>(
      'project', 'create', 'Workflow fixture', 'en', 'fr', projectPath
    );
    const imported = runJson<ImportOutput>('file', 'import', project.id, sourcePath);
    expect(imported.segment_count).toBe(1);

    const [segment] = runJson<SegmentOutput[]>('segment', 'list', project.id);
    expect(segment?.source).toBe('Hello, world!');
    const updated = runJson<{ operation_id: string; outcome: { applied: { value: { segment: { revision: number } } } } }>(
      'segment', 'update-target', segment!.id, 'Bonjour le monde !', '--status', 'translated',
      '--expected-revision', String(segment!.revision)
    );
    expect(updated.outcome.applied.value.segment.revision).toBe(segment!.revision + 1);
    expect(updated.operation_id).toMatch(/^[0-9a-f-]{36}$/);

    // Every command starts a fresh process. This read proves the edit survived
    // closing and reopening the core against the same explicit fixture DB.
    const [reopened] = runJson<SegmentOutput[]>('segment', 'list', project.id);
    expect(reopened?.target).toBe('Bonjour le monde !');
    expect(reopened?.revision).toBe(segment!.revision + 1);
    expect(existsSync(databasePath)).toBe(true);

    runJson<Record<string, never>>(
      'file', 'export', imported.file_id, exportPath, '--format', 'xliff'
    );
    const exported = readFileSync(exportPath, 'utf8');
    expect(exported).toContain('<source>Hello, world!</source>');
    expect(exported).toContain('<target>Bonjour le monde !</target>');
  });
});
