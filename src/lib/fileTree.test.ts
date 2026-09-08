import { describe, expect, it } from 'vitest';
import type { ProjectFile } from '../types';
import { EXTERNAL_FILES_PATH, buildFileTree, isFileInTreeFolder } from './fileTree';

const file = (id: string, relativePath: string, filename = 'input.xlf'): ProjectFile => ({
  id,
  project_id: 'project-1',
  filename,
  format: 'xliff',
  relative_path: relativePath,
  imported_at: '',
  modified_at: '',
  stats: { total_segments: 2, translated_segments: 0, total_words: 4, translated_words: 0 },
});

describe('sidebar file tree', () => {
  it('groups Windows extended, drive, UNC, and POSIX absolute locators as external files', () => {
    const files = [
      file('extended', '\\\\?\\B:\\housecat\\jobs\\input.xlf'),
      file('drive', 'C:\\fixtures\\same.xlf', 'same.xlf'),
      file('unc', '\\\\server\\share\\same.xlf', 'same.xlf'),
      file('posix', '/opt/jobs/messages.po', 'messages.po'),
    ];

    const tree = buildFileTree(files);
    expect(tree).toHaveLength(1);
    const external = tree[0]!;
    expect(external).toMatchObject({ type: 'folder', name: 'External files', path: EXTERNAL_FILES_PATH });
    if (external.type !== 'folder') throw new Error('Expected external folder');
    expect(external.children.map((node) => node.type === 'file' && ({
      id: node.file.id,
      name: node.name,
      tooltip: node.tooltip,
    }))).toEqual([
      { id: 'extended', name: 'input.xlf', tooltip: files[0]!.relative_path },
      { id: 'posix', name: 'messages.po', tooltip: files[3]!.relative_path },
      { id: 'drive', name: 'same.xlf', tooltip: files[1]!.relative_path },
      { id: 'unc', name: 'same.xlf', tooltip: files[2]!.relative_path },
    ]);
  });

  it('preserves genuine relative folders and keeps same-name external leaves distinct by file ID', () => {
    const relative = file('relative', 'locales\\fr\\messages.xlf', 'messages.xlf');
    const externalA = file('external-a', 'D:\\one\\messages.xlf', 'messages.xlf');
    const externalB = file('external-b', '/two/messages.xlf', 'messages.xlf');
    const tree = buildFileTree([relative, externalA, externalB]);

    const locales = tree.find((node) => node.type === 'folder' && node.name === 'locales');
    expect(locales).toMatchObject({
      type: 'folder',
      path: 'locales',
      children: [{
        type: 'folder',
        name: 'fr',
        path: 'locales/fr',
        children: [{ type: 'file', name: 'messages.xlf', file: { id: 'relative' } }],
      }],
    });

    const external = tree.find((node) => node.type === 'folder' && node.path === EXTERNAL_FILES_PATH);
    if (!external || external.type !== 'folder') throw new Error('Expected external folder');
    expect(external.children.map((node) => node.type === 'file' && node.file.id)).toEqual([
      'external-a',
      'external-b',
    ]);
    expect(isFileInTreeFolder(externalA, EXTERNAL_FILES_PATH)).toBe(true);
    expect(isFileInTreeFolder(externalB, EXTERNAL_FILES_PATH)).toBe(true);
    expect(isFileInTreeFolder(relative, EXTERNAL_FILES_PATH)).toBe(false);
    expect(isFileInTreeFolder(relative, 'locales')).toBe(true);
  });
});
