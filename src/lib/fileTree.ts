import type { ProjectFile } from '../types';

export interface FileTreeNode {
  type: 'file';
  file: ProjectFile;
  name: string;
  tooltip?: string;
}

export interface FolderTreeNode {
  type: 'folder';
  name: string;
  path: string;
  children: TreeNode[];
}

export type TreeNode = FileTreeNode | FolderTreeNode;

export const EXTERNAL_FILES_PATH = '__housecat_external_files__';

export function isAbsoluteSourcePath(sourcePath: string): boolean {
  return (
    sourcePath.startsWith('/') ||
    sourcePath.startsWith('\\') ||
    /^[A-Za-z]:[\\/]/.test(sourcePath)
  );
}

export function isFileInTreeFolder(file: ProjectFile, folderPath: string): boolean {
  const storedPath = file.relative_path || file.filename;
  if (folderPath === EXTERNAL_FILES_PATH) return isAbsoluteSourcePath(storedPath);
  const normalizedPath = storedPath.replace(/\\/g, '/');
  return normalizedPath.startsWith(`${folderPath}/`);
}

function basename(sourcePath: string, fallback: string): string {
  const normalized = sourcePath.replace(/\\/g, '/').replace(/\/+$/, '');
  return normalized.split('/').pop() || fallback;
}

function compareNodes(a: TreeNode, b: TreeNode): number {
  if (a.type !== b.type) return a.type === 'folder' ? -1 : 1;
  const nameComparison = a.name.localeCompare(b.name);
  if (nameComparison !== 0) return nameComparison;
  if (a.type === 'file' && b.type === 'file') {
    return a.file.id.localeCompare(b.file.id);
  }
  return a.type === 'folder' && b.type === 'folder'
    ? a.path.localeCompare(b.path)
    : 0;
}

function sortTree(nodes: TreeNode[]): TreeNode[] {
  for (const node of nodes) {
    if (node.type === 'folder') node.children = sortTree(node.children);
  }
  return nodes.sort(compareNodes);
}

/** Build the sidebar hierarchy without treating an external locator as folders. */
export function buildFileTree(files: ProjectFile[]): TreeNode[] {
  const root: TreeNode[] = [];
  const folderMap = new Map<string, FolderTreeNode>();
  const externalChildren: FileTreeNode[] = [];

  for (const file of files) {
    const storedPath = file.relative_path || file.filename;
    if (isAbsoluteSourcePath(storedPath)) {
      externalChildren.push({
        type: 'file',
        file,
        name: basename(storedPath, file.filename),
        tooltip: storedPath,
      });
      continue;
    }

    const parts = storedPath.replace(/\\/g, '/').split('/');
    if (parts.length === 1) {
      root.push({ type: 'file', file, name: file.filename });
      continue;
    }

    let currentPath = '';
    let currentChildren = root;
    for (const folderName of parts.slice(0, -1)) {
      currentPath = currentPath ? `${currentPath}/${folderName}` : folderName;
      let folder = folderMap.get(currentPath);
      if (!folder) {
        folder = {
          type: 'folder',
          name: folderName,
          path: currentPath,
          children: [],
        };
        folderMap.set(currentPath, folder);
        currentChildren.push(folder);
      }
      currentChildren = folder.children;
    }
    currentChildren.push({ type: 'file', file, name: file.filename });
  }

  if (externalChildren.length > 0) {
    root.push({
      type: 'folder',
      name: 'External files',
      path: EXTERNAL_FILES_PATH,
      children: externalChildren,
    });
  }

  return sortTree(root);
}
