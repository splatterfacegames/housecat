/**
 * Project Settings View
 *
 * Configure project-specific settings.
 */

import { useEffect, useRef, useState } from 'react';
import { useProjectStore } from '../../stores/projectStore';
import { useTmStore } from '../../stores/tmStore';
import { useGlossaryStore } from '../../stores/glossaryStore';
import type { Glossary } from '../../types';
import { openDialog, pathExists, saveDialog } from '../../lib/tauri';

/** Derive a safe child directory name from an archive filename. */
export function restoreChildName(archive: string): string {
  const leaf = archive.replace(/[\\/]+$/, '').split(/[\\/]/).pop() || 'restored-project';
  // A dotfile named exactly `.housecat` is a valid basename, not an archive
  // with an empty stem. Only remove the suffix when a stem precedes it.
  const withoutExtension = leaf.replace(/^(.+)\.housecat$/i, '$1');
  const safe = [...withoutExtension]
    .map((character) => {
      const code = character.charCodeAt(0);
      return code <= 0x1f || '<>:"/\\|?*'.includes(character) ? '-' : character;
    })
    .join('')
    .replace(/[. ]+$/g, '')
    .trim();
  return `${safe || 'restored-project'}-restored`;
}

function childPath(parent: string, child: string): string {
  const separator = parent.includes('\\') ? '\\' : '/';
  return `${parent.replace(/[\\/]+$/, '')}${separator}${child}`;
}

export function ProjectSettingsView() {
  const { currentProject, updateProject, backupProject, restoreProject } = useProjectStore();
  const { tms } = useTmStore();
  const { glossaries, loadGlossaries, isLoading: glossariesLoading } = useGlossaryStore();

  const [name, setName] = useState(currentProject?.name || '');
  const [selectedTms, setSelectedTms] = useState<string[]>(
    currentProject?.settings.tm_ids || []
  );
  const [selectedGlossaries, setSelectedGlossaries] = useState<string[]>(
    currentProject?.settings.glossary_ids || []
  );
  const [matchThreshold, setMatchThreshold] = useState(
    currentProject?.settings.match_threshold || 75
  );
  const [autoPropagate, setAutoPropagate] = useState(
    currentProject?.settings.auto_propagate || false
  );
  const [archiveBusy, setArchiveBusy] = useState(false);
  const archiveGeneration = useRef(0);
  const archiveBusyRef = useRef(false);

  useEffect(() => {
    void loadGlossaries();
  }, [loadGlossaries]);

  if (!currentProject) {
    return (
      <div
        style={{
          height: '100%',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          color: 'var(--hc-text-subtle)',
        }}
      >
        No project open
      </div>
    );
  }

  // Terminology QA and glossary panels only run against glossaries whose
  // language pair matches the project; the backend rejects anything else.
  const isGlossaryCompatible = (glossary: Glossary) =>
    glossary.source_lang.toLowerCase() === currentProject.source_lang.toLowerCase() &&
    glossary.target_lang.toLowerCase() === currentProject.target_lang.toLowerCase();
  const staleGlossaryCount = selectedGlossaries.filter((id) => {
    const glossary = glossaries.find((candidate) => candidate.id === id);
    return !glossary || !isGlossaryCompatible(glossary);
  }).length;

  const handleSave = async () => {
    if (!currentProject) return;

    await updateProject({
      ...currentProject,
      name,
      settings: {
        ...currentProject.settings,
        tm_ids: selectedTms,
        // Persist only selections that still resolve to a compatible glossary;
        // dangling or mismatched ids would fail every terminology QA run. While
        // the glossary list is still loading, keep the selection verbatim.
        glossary_ids: glossariesLoading
          ? selectedGlossaries
          : selectedGlossaries.filter((id) => {
              const glossary = glossaries.find((candidate) => candidate.id === id);
              return glossary !== undefined && isGlossaryCompatible(glossary);
            }),
        match_threshold: matchThreshold,
        auto_propagate: autoPropagate,
      },
    });
  };

  const toggleTm = (tmId: string) => {
    setSelectedTms((prev) =>
      prev.includes(tmId)
        ? prev.filter((id) => id !== tmId)
        : [...prev, tmId]
    );
  };

  const toggleGlossary = (glossaryId: string) => {
    setSelectedGlossaries((prev) =>
      prev.includes(glossaryId)
        ? prev.filter((id) => id !== glossaryId)
        : [...prev, glossaryId]
    );
  };

  const handleBackup = async () => {
    const project = currentProject;
    if (!project || archiveBusyRef.current) return;
    const generation = ++archiveGeneration.current;
    archiveBusyRef.current = true;
    setArchiveBusy(true);
    try {
      const selected = await saveDialog({
        title: 'Back up project',
        defaultPath: `${project.name}.housecat`,
        filters: [{ name: 'HouseCat backup', extensions: ['housecat'] }],
      });
      if (generation !== archiveGeneration.current || !selected || useProjectStore.getState().currentProject?.id !== project.id) return;
      await backupProject(project.id, selected);
    } finally {
      archiveBusyRef.current = false;
      setArchiveBusy(false);
    }
  };

  const handleRestore = async () => {
    if (archiveBusyRef.current) return;
    const ownerProjectId = currentProject?.id;
    if (!ownerProjectId) return;
    const generation = ++archiveGeneration.current;
    archiveBusyRef.current = true;
    setArchiveBusy(true);
    try {
      const archive = await openDialog({
        multiple: false,
        title: 'Restore HouseCat project backup',
        filters: [{ name: 'HouseCat backup', extensions: ['housecat'] }],
      });
      if (
        generation !== archiveGeneration.current ||
        typeof archive !== 'string' ||
        useProjectStore.getState().currentProject?.id !== ownerProjectId
      ) return;
      const parent = await openDialog({ directory: true, title: 'Choose a parent folder for the restored project' });
      if (
        generation !== archiveGeneration.current ||
        typeof parent !== 'string' ||
        useProjectStore.getState().currentProject?.id !== ownerProjectId
      ) return;
      const baseName = restoreChildName(archive);
      let destination = childPath(parent, baseName);
      let suffix = 2;
      while (await pathExists(destination)) {
        if (suffix > 1000) throw new Error('Could not find an unused restore destination');
        destination = childPath(parent, `${baseName}-${suffix++}`);
      }
      if (
        generation !== archiveGeneration.current ||
        useProjectStore.getState().currentProject?.id !== ownerProjectId
      ) return;
      await restoreProject(archive, destination);
    } finally {
      archiveBusyRef.current = false;
      setArchiveBusy(false);
    }
  };

  return (
    <div
      style={{
        height: '100%',
        overflowY: 'auto',
        padding: '24px',
      }}
    >
      <div
        style={{
          maxWidth: '672px',
          margin: '0 auto',
          display: 'flex',
          flexDirection: 'column',
          gap: '32px',
        }}
      >
        <h1
          style={{
            fontSize: '24px',
            fontWeight: 700,
            color: 'var(--hc-text)',
          }}
        >
          Project Settings
        </h1>

        {/* General settings */}
        <section>
          <h2
            style={{
              fontSize: '18px',
              fontWeight: 500,
              color: 'var(--hc-text)',
              marginBottom: '16px',
            }}
          >
            General
          </h2>
          <div style={{ display: 'flex', flexDirection: 'column', gap: '16px' }}>
            <div>
              <label
                style={{
                  display: 'block',
                  fontSize: '14px',
                  fontWeight: 500,
                  color: 'var(--hc-text-subtle)',
                  marginBottom: '4px',
                }}
              >
                Project Name
              </label>
              <input
                type="text"
                value={name}
                onChange={(e) => setName(e.target.value)}
                style={{
                  width: '100%',
                  padding: '8px 12px',
                  backgroundColor: 'var(--hc-bg-input)',
                  border: '1px solid var(--hc-border)',
                  borderRadius: '4px',
                  fontSize: '14px',
                  color: 'var(--hc-text)',
                  outline: 'none',
                }}
              />
            </div>

            <div
              style={{
                display: 'grid',
                gridTemplateColumns: 'repeat(2, 1fr)',
                gap: '16px',
              }}
            >
              <div>
                <label
                  style={{
                    display: 'block',
                    fontSize: '14px',
                    fontWeight: 500,
                    color: 'var(--hc-text-subtle)',
                    marginBottom: '4px',
                  }}
                >
                  Source Language
                </label>
                <input
                  type="text"
                  value={currentProject.source_lang}
                  disabled
                  style={{
                    width: '100%',
                    padding: '8px 12px',
                    backgroundColor: 'var(--hc-bg-input)',
                    border: '1px solid var(--hc-border)',
                    borderRadius: '4px',
                    fontSize: '14px',
                    color: 'var(--hc-text)',
                    opacity: 0.5,
                    cursor: 'not-allowed',
                  }}
                />
              </div>
              <div>
                <label
                  style={{
                    display: 'block',
                    fontSize: '14px',
                    fontWeight: 500,
                    color: 'var(--hc-text-subtle)',
                    marginBottom: '4px',
                  }}
                >
                  Target Language
                </label>
                <input
                  type="text"
                  value={currentProject.target_lang}
                  disabled
                  style={{
                    width: '100%',
                    padding: '8px 12px',
                    backgroundColor: 'var(--hc-bg-input)',
                    border: '1px solid var(--hc-border)',
                    borderRadius: '4px',
                    fontSize: '14px',
                    color: 'var(--hc-text)',
                    opacity: 0.5,
                    cursor: 'not-allowed',
                  }}
                />
              </div>
            </div>
          </div>
        </section>

        <section>
          <h2 style={{ fontSize: '18px', fontWeight: 500, color: 'var(--hc-text)', marginBottom: '8px' }}>
            Backup and restore
          </h2>
          <p style={{ color: 'var(--hc-text-subtle)', fontSize: '13px', marginBottom: '12px' }}>
            Backups include project data while keeping proprietary Master TMs out of the archive.
          </p>
          <div style={{ display: 'flex', gap: '8px' }}>
            <button type="button" disabled={archiveBusy} onClick={() => { void handleBackup(); }}>Back up project</button>
            <button type="button" disabled={archiveBusy} onClick={() => { void handleRestore(); }}>Restore project</button>
          </div>
        </section>

        {/* TM settings */}
        <section>
          <h2
            style={{
              fontSize: '18px',
              fontWeight: 500,
              color: 'var(--hc-text)',
              marginBottom: '16px',
            }}
          >
            Translation Memory
          </h2>
          <div style={{ display: 'flex', flexDirection: 'column', gap: '16px' }}>
            <div>
              <label
                style={{
                  display: 'block',
                  fontSize: '14px',
                  fontWeight: 500,
                  color: 'var(--hc-text-subtle)',
                  marginBottom: '8px',
                }}
              >
                Active TMs
              </label>
              <div style={{ display: 'flex', flexDirection: 'column', gap: '8px' }}>
                {tms.length === 0 ? (
                  <p
                    style={{
                      fontSize: '14px',
                      color: 'var(--hc-text-subtle)',
                    }}
                  >
                    No translation memories available
                  </p>
                ) : (
                  tms.map((tm) => (
                    <label
                      key={tm.id}
                      style={{
                        display: 'flex',
                        alignItems: 'center',
                        gap: '12px',
                        padding: '12px',
                        backgroundColor: 'var(--hc-bg-card)',
                        borderRadius: '4px',
                        cursor: 'pointer',
                      }}
                      onMouseEnter={(e) => e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)'}
                      onMouseLeave={(e) => e.currentTarget.style.backgroundColor = 'var(--hc-bg-card)'}
                    >
                      <input
                        type="checkbox"
                        checked={selectedTms.includes(tm.id)}
                        onChange={() => toggleTm(tm.id)}
                        style={{
                          width: '16px',
                          height: '16px',
                          cursor: 'pointer',
                        }}
                      />
                      <div style={{ flex: 1 }}>
                        <div
                          style={{
                            fontWeight: 500,
                            color: 'var(--hc-text)',
                          }}
                        >
                          {tm.name}
                        </div>
                        <div
                          style={{
                            fontSize: '14px',
                            color: 'var(--hc-text-subtle)',
                          }}
                        >
                          {tm.source_lang} → {tm.target_lang} · {tm.entry_count} entries
                        </div>
                      </div>
                      <span
                        style={{
                          fontSize: '12px',
                          padding: '2px 8px',
                          borderRadius: '4px',
                          backgroundColor: tm.tm_type === 'master'
                            ? 'var(--hc-primary-subtle)'
                            : 'var(--hc-success-subtle)',
                          color: tm.tm_type === 'master'
                            ? 'var(--hc-primary)'
                            : 'var(--hc-success)',
                        }}
                      >
                        {tm.tm_type}
                      </span>
                    </label>
                  ))
                )}
              </div>
            </div>

            <div>
              <label
                style={{
                  display: 'block',
                  fontSize: '14px',
                  fontWeight: 500,
                  color: 'var(--hc-text-subtle)',
                  marginBottom: '4px',
                }}
              >
                Fuzzy Match Threshold: {matchThreshold}%
              </label>
              <input
                type="range"
                min="50"
                max="99"
                value={matchThreshold}
                onChange={(e) => setMatchThreshold(Number(e.target.value))}
                style={{
                  width: '100%',
                  cursor: 'pointer',
                }}
              />
            </div>

            <label
              style={{
                display: 'flex',
                alignItems: 'center',
                gap: '12px',
                cursor: 'pointer',
              }}
            >
              <input
                type="checkbox"
                checked={autoPropagate}
                onChange={(e) => setAutoPropagate(e.target.checked)}
                style={{
                  width: '16px',
                  height: '16px',
                  cursor: 'pointer',
                }}
              />
              <span
                style={{
                  fontSize: '14px',
                  color: 'var(--hc-text)',
                }}
              >
                Auto-propagate 100% matches
              </span>
            </label>
          </div>
        </section>

        {/* Terminology settings */}
        <section>
          <h2
            style={{
              fontSize: '18px',
              fontWeight: 500,
              color: 'var(--hc-text)',
              marginBottom: '16px',
            }}
          >
            Terminology
          </h2>
          <div style={{ display: 'flex', flexDirection: 'column', gap: '16px' }}>
            <div>
              <label
                style={{
                  display: 'block',
                  fontSize: '14px',
                  fontWeight: 500,
                  color: 'var(--hc-text-subtle)',
                  marginBottom: '8px',
                }}
              >
                Active Glossaries
              </label>
              <p
                style={{
                  fontSize: '13px',
                  color: 'var(--hc-text-subtle)',
                  marginTop: 0,
                  marginBottom: '8px',
                }}
              >
                Selected glossaries drive term matching, missing-terminology and
                forbidden-term QA checks. Only glossaries matching the project
                language pair ({currentProject.source_lang} → {currentProject.target_lang})
                can be enabled.
              </p>
              <div style={{ display: 'flex', flexDirection: 'column', gap: '8px' }}>
                {glossaries.length === 0 ? (
                  <p
                    style={{
                      fontSize: '14px',
                      color: 'var(--hc-text-subtle)',
                    }}
                  >
                    {glossariesLoading
                      ? 'Loading glossaries…'
                      : 'No glossaries available'}
                  </p>
                ) : (
                  glossaries.map((glossary) => {
                    const compatible = isGlossaryCompatible(glossary);
                    const selected = selectedGlossaries.includes(glossary.id);
                    return (
                      <label
                        key={glossary.id}
                        style={{
                          display: 'flex',
                          alignItems: 'center',
                          gap: '12px',
                          padding: '12px',
                          backgroundColor: 'var(--hc-bg-card)',
                          borderRadius: '4px',
                          cursor: compatible ? 'pointer' : 'not-allowed',
                          opacity: compatible ? 1 : 0.5,
                        }}
                        onMouseEnter={(e) => {
                          if (compatible) e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)';
                        }}
                        onMouseLeave={(e) => e.currentTarget.style.backgroundColor = 'var(--hc-bg-card)'}
                      >
                        <input
                          type="checkbox"
                          checked={selected}
                          disabled={!compatible}
                          onChange={() => toggleGlossary(glossary.id)}
                          style={{
                            width: '16px',
                            height: '16px',
                            cursor: compatible ? 'pointer' : 'not-allowed',
                          }}
                        />
                        <div style={{ flex: 1 }}>
                          <div
                            style={{
                              fontWeight: 500,
                              color: 'var(--hc-text)',
                            }}
                          >
                            {glossary.name}
                          </div>
                          <div
                            style={{
                              fontSize: '14px',
                              color: 'var(--hc-text-subtle)',
                            }}
                          >
                            {glossary.source_lang} → {glossary.target_lang} · {glossary.entry_count} entries
                            {!compatible && ' · language pair mismatch'}
                          </div>
                        </div>
                      </label>
                    );
                  })
                )}
              </div>
              {staleGlossaryCount > 0 && (
                <p
                  role="status"
                  style={{
                    fontSize: '12px',
                    color: 'var(--hc-warning)',
                    marginTop: '8px',
                    marginBottom: 0,
                  }}
                >
                  {staleGlossaryCount} selected {staleGlossaryCount === 1 ? 'glossary is' : 'glossaries are'}{' '}
                  missing or incompatible and will be removed on save.
                </p>
              )}
            </div>
          </div>
        </section>

        {/* Save button */}
        <div style={{ display: 'flex', justifyContent: 'flex-end' }}>
          <button
            onClick={handleSave}
            style={{
              padding: '8px 16px',
              backgroundColor: 'var(--hc-primary)',
              color: 'white',
              border: 'none',
              borderRadius: '4px',
              fontSize: '14px',
              fontWeight: 500,
              cursor: 'pointer',
              transition: 'opacity 0.15s',
            }}
            onMouseEnter={(e) => e.currentTarget.style.opacity = '0.9'}
            onMouseLeave={(e) => e.currentTarget.style.opacity = '1'}
          >
            Save Changes
          </button>
        </div>
      </div>
    </div>
  );
}
