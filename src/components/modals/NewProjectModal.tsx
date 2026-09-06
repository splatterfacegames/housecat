/**
 * New Project Modal
 *
 * Clean Atlassian-style dialog for creating a new translation project.
 */

import { Button, Input, Select } from '../ui';
import { useState, useMemo } from 'react';
import { useProjectStore } from '../../stores/projectStore';
import { useUIStore } from '../../stores/uiStore';
import { useSettingsStore } from '../../stores/settingsStore';
import { ALL_LANGUAGES } from '../../types/settings';
import { Modal } from '../ui/Modal';
import {
  Folder as FolderOutlinedIcon,
} from 'lucide-react';
import { openDialog } from '../../lib/tauri';

// Shared styles
const labelStyle: React.CSSProperties = {
  display: 'block',
  fontSize: '12px',
  fontWeight: 600,
  color: 'var(--hc-text-subtle)',
  marginBottom: '8px',
  textTransform: 'uppercase',
  letterSpacing: '0.04em',
};

export function NewProjectModal() {
  const { createProject, isLoading, isTransitioning, error } = useProjectStore();
  const isBusy = isLoading || isTransitioning;
  const { closeNewProjectModal } = useUIStore();
  const { settings } = useSettingsStore();

  // Get preferred languages, sorted by the order user selected them
  const preferredLanguages = useMemo(() => {
    const preferred = settings.preferred_languages || [];
    return ALL_LANGUAGES.filter((lang) => preferred.includes(lang.code))
      .sort((a, b) => preferred.indexOf(a.code) - preferred.indexOf(b.code));
  }, [settings.preferred_languages]);

  // Default to first two preferred languages, or fallback to en/de
  const defaultSource = preferredLanguages[0]?.code || 'en';
  const defaultTarget = preferredLanguages[1]?.code || preferredLanguages[0]?.code || 'de';

  const [name, setName] = useState('');
  const [sourceLang, setSourceLang] = useState(defaultSource);
  const [targetLang, setTargetLang] = useState(defaultTarget !== defaultSource ? defaultTarget : 'en');
  const [path, setPath] = useState('');

  const handleSelectPath = async () => {
    try {
      const selected = await openDialog({
        directory: true,
        title: 'Select project folder',
      });
      if (selected) {
        setPath(selected as string);
      }
    } catch (error) {
      console.error('Failed to open folder dialog:', error);
    }
  };

  const handleCreate = async () => {
    if (!name.trim() || !path) return;

    try {
      await createProject(name, sourceLang, targetLang, path);
      closeNewProjectModal();
    } catch {
      // Error is handled by the store
    }
  };

  const isValid = name.trim() && path && sourceLang !== targetLang;

  return (
    <Modal
      isOpen
      title="Create project"
      size="md"
      onClose={closeNewProjectModal}
      footer={
        <>
          <Button
            onClick={closeNewProjectModal}
            variant="secondary"
          >
            Cancel
          </Button>
          <Button
            onClick={handleCreate}
            disabled={!isValid || isBusy}
            variant="primary"
            loading={isBusy}
          >
            {isBusy ? 'Creating...' : 'Create project'}
          </Button>
        </>
      }
    >
        {/* Content */}
        <div
          style={{
            padding: '8px 0',
            display: 'flex',
            flexDirection: 'column',
            gap: '20px',
          }}
        >
          {/* Error message */}
          {error && (
            <div
              style={{
                padding: '12px',
                borderRadius: '3px',
                fontSize: '14px',
                backgroundColor: 'var(--hc-danger-subtle)',
                color: 'var(--hc-red-700)',
                border: '1px solid var(--hc-red-400)',
              }}
            >
              {error}
            </div>
          )}

          {/* Project name */}
          <div>
            <label htmlFor="project-name" style={labelStyle}>Project Name</label>
            <Input
              id="project-name"
              type="text"
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="My Translation Project"
              fullWidth
              autoFocus
            />
          </div>

          {/* Language pair */}
          <div
            style={{
              display: 'grid',
              gridTemplateColumns: '1fr 1fr',
              gap: '16px',
            }}
          >
            <div>
              <label htmlFor="project-source" style={labelStyle}>Source Language</label>
              <Select id="project-source" value={sourceLang} onChange={(value) => setSourceLang(String(value))} options={preferredLanguages.map((lang) => ({ value: lang.code, label: `${lang.name} (${lang.code})` }))} fullWidth />
            </div>
            <div>
              <label htmlFor="project-target" style={labelStyle}>Target Language</label>
              <Select id="project-target" value={targetLang} onChange={(value) => setTargetLang(String(value))} options={preferredLanguages.map((lang) => ({ value: lang.code, label: `${lang.name} (${lang.code})` }))} fullWidth />
            </div>
          </div>

          {sourceLang === targetLang && (
            <p
              style={{
                fontSize: '12px',
                color: 'var(--hc-warning)',
                margin: 0,
              }}
            >
              Source and target language must be different
            </p>
          )}

          {/* Project folder */}
          <div>
            <label htmlFor="project-folder" style={labelStyle}>Project Folder</label>
            <div style={{ display: 'flex', gap: '8px' }}>
              <Input
                type="text"
                id="project-folder"
                value={path}
                placeholder="Select a folder..."
                containerClassName="flex-1"
                readOnly
              />
              <Button
                onClick={handleSelectPath}
                variant="secondary"
                title="Browse folders"
                aria-label="Browse folders"
                iconOnly
              >
                <FolderOutlinedIcon aria-hidden="true" size={20} style={{ flexShrink: 0 }} />
              </Button>
            </div>
          </div>
        </div>

    </Modal>
  );
}
