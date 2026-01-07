/**
 * Project Settings View
 * 
 * Configure project-specific settings.
 */

import { useState } from 'react';
import { useProjectStore } from '../../stores/projectStore';
import { useTmStore } from '../../stores/tmStore';

export function ProjectSettingsView() {
  const { currentProject, updateProject } = useProjectStore();
  const { tms } = useTmStore();

  const [name, setName] = useState(currentProject?.name || '');
  const [selectedTms, setSelectedTms] = useState<string[]>(
    currentProject?.settings.tm_ids || []
  );
  const [matchThreshold, setMatchThreshold] = useState(
    currentProject?.settings.match_threshold || 75
  );
  const [autoPropagate, setAutoPropagate] = useState(
    currentProject?.settings.auto_propagate || false
  );

  if (!currentProject) {
    return (
      <div className="h-full flex items-center justify-center text-[var(--text-muted)]">
        No project open
      </div>
    );
  }

  const handleSave = async () => {
    if (!currentProject) return;
    
    await updateProject({
      ...currentProject,
      name,
      settings: {
        ...currentProject.settings,
        tm_ids: selectedTms,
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

  return (
    <div className="h-full overflow-y-auto p-6">
      <div className="max-w-2xl mx-auto space-y-8">
        <h1 className="text-2xl font-bold text-[var(--text-primary)]">
          Project Settings
        </h1>

        {/* General settings */}
        <section>
          <h2 className="text-lg font-medium text-[var(--text-primary)] mb-4">
            General
          </h2>
          <div className="space-y-4">
            <div>
              <label className="block text-sm font-medium text-[var(--text-secondary)] mb-1">
                Project Name
              </label>
              <input
                type="text"
                value={name}
                onChange={(e) => setName(e.target.value)}
                className="w-full px-3 py-2 bg-[var(--bg-tertiary)] border border-[var(--border-color)] rounded focus:outline-none focus:border-[var(--accent-primary)]"
              />
            </div>

            <div className="grid grid-cols-2 gap-4">
              <div>
                <label className="block text-sm font-medium text-[var(--text-secondary)] mb-1">
                  Source Language
                </label>
                <input
                  type="text"
                  value={currentProject.source_lang}
                  disabled
                  className="w-full px-3 py-2 bg-[var(--bg-tertiary)] border border-[var(--border-color)] rounded opacity-50"
                />
              </div>
              <div>
                <label className="block text-sm font-medium text-[var(--text-secondary)] mb-1">
                  Target Language
                </label>
                <input
                  type="text"
                  value={currentProject.target_lang}
                  disabled
                  className="w-full px-3 py-2 bg-[var(--bg-tertiary)] border border-[var(--border-color)] rounded opacity-50"
                />
              </div>
            </div>
          </div>
        </section>

        {/* TM settings */}
        <section>
          <h2 className="text-lg font-medium text-[var(--text-primary)] mb-4">
            Translation Memory
          </h2>
          <div className="space-y-4">
            <div>
              <label className="block text-sm font-medium text-[var(--text-secondary)] mb-2">
                Active TMs
              </label>
              <div className="space-y-2">
                {tms.length === 0 ? (
                  <p className="text-sm text-[var(--text-muted)]">
                    No translation memories available
                  </p>
                ) : (
                  tms.map((tm) => (
                    <label
                      key={tm.id}
                      className="flex items-center gap-3 p-3 bg-[var(--bg-tertiary)] rounded cursor-pointer hover:bg-[var(--bg-hover)]"
                    >
                      <input
                        type="checkbox"
                        checked={selectedTms.includes(tm.id)}
                        onChange={() => toggleTm(tm.id)}
                        className="w-4 h-4"
                      />
                      <div className="flex-1">
                        <div className="font-medium text-[var(--text-primary)]">
                          {tm.name}
                        </div>
                        <div className="text-sm text-[var(--text-secondary)]">
                          {tm.source_lang} → {tm.target_lang} · {tm.entry_count} entries
                        </div>
                      </div>
                      <span className={`text-xs px-2 py-0.5 rounded ${
                        tm.tm_type === 'master'
                          ? 'bg-[var(--accent-primary)] bg-opacity-20 text-[var(--accent-primary)]'
                          : 'bg-[var(--accent-success)] bg-opacity-20 text-[var(--accent-success)]'
                      }`}>
                        {tm.tm_type}
                      </span>
                    </label>
                  ))
                )}
              </div>
            </div>

            <div>
              <label className="block text-sm font-medium text-[var(--text-secondary)] mb-1">
                Fuzzy Match Threshold: {matchThreshold}%
              </label>
              <input
                type="range"
                min="50"
                max="99"
                value={matchThreshold}
                onChange={(e) => setMatchThreshold(Number(e.target.value))}
                className="w-full"
              />
            </div>

            <label className="flex items-center gap-3">
              <input
                type="checkbox"
                checked={autoPropagate}
                onChange={(e) => setAutoPropagate(e.target.checked)}
                className="w-4 h-4"
              />
              <span className="text-sm text-[var(--text-primary)]">
                Auto-propagate 100% matches
              </span>
            </label>
          </div>
        </section>

        {/* Save button */}
        <div className="flex justify-end">
          <button
            onClick={handleSave}
            className="px-4 py-2 bg-[var(--accent-primary)] text-white rounded hover:opacity-90 transition-opacity"
          >
            Save Changes
          </button>
        </div>
      </div>
    </div>
  );
}
