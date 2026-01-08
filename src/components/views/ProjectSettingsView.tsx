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
      <div className="h-full flex items-center justify-center text-surface-500 dark:text-surface-500">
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
        <h1 className="text-2xl font-bold text-surface-900 dark:text-surface-100">
          Project Settings
        </h1>

        {/* General settings */}
        <section>
          <h2 className="text-lg font-medium text-surface-900 dark:text-surface-100 mb-4">
            General
          </h2>
          <div className="space-y-4">
            <div>
              <label className="block text-sm font-medium text-surface-700 dark:text-surface-300 mb-1">
                Project Name
              </label>
              <input
                type="text"
                value={name}
                onChange={(e) => setName(e.target.value)}
                className="w-full px-3 py-2 bg-surface-200 dark:bg-surface-800 border border-surface-300 dark:border-surface-600 rounded focus:outline-none focus:border-primary dark:focus:border-primary-300"
              />
            </div>

            <div className="grid grid-cols-2 gap-4">
              <div>
                <label className="block text-sm font-medium text-surface-700 dark:text-surface-300 mb-1">
                  Source Language
                </label>
                <input
                  type="text"
                  value={currentProject.source_lang}
                  disabled
                  className="w-full px-3 py-2 bg-surface-200 dark:bg-surface-800 border border-surface-300 dark:border-surface-600 rounded opacity-50"
                />
              </div>
              <div>
                <label className="block text-sm font-medium text-surface-700 dark:text-surface-300 mb-1">
                  Target Language
                </label>
                <input
                  type="text"
                  value={currentProject.target_lang}
                  disabled
                  className="w-full px-3 py-2 bg-surface-200 dark:bg-surface-800 border border-surface-300 dark:border-surface-600 rounded opacity-50"
                />
              </div>
            </div>
          </div>
        </section>

        {/* TM settings */}
        <section>
          <h2 className="text-lg font-medium text-surface-900 dark:text-surface-100 mb-4">
            Translation Memory
          </h2>
          <div className="space-y-4">
            <div>
              <label className="block text-sm font-medium text-surface-700 dark:text-surface-300 mb-2">
                Active TMs
              </label>
              <div className="space-y-2">
                {tms.length === 0 ? (
                  <p className="text-sm text-surface-500 dark:text-surface-500">
                    No translation memories available
                  </p>
                ) : (
                  tms.map((tm) => (
                    <label
                      key={tm.id}
                      className="flex items-center gap-3 p-3 bg-surface-200 dark:bg-surface-800 rounded cursor-pointer hover:bg-surface-300 dark:hover:bg-surface-700"
                    >
                      <input
                        type="checkbox"
                        checked={selectedTms.includes(tm.id)}
                        onChange={() => toggleTm(tm.id)}
                        className="w-4 h-4"
                      />
                      <div className="flex-1">
                        <div className="font-medium text-surface-900 dark:text-surface-100">
                          {tm.name}
                        </div>
                        <div className="text-sm text-surface-700 dark:text-surface-300">
                          {tm.source_lang} → {tm.target_lang} · {tm.entry_count} entries
                        </div>
                      </div>
                      <span className={`text-xs px-2 py-0.5 rounded ${
                        tm.tm_type === 'master'
                          ? 'bg-primary/20 dark:bg-primary-300/20 text-primary dark:text-primary-300'
                          : 'bg-green-500/20 dark:bg-green-400/20 text-green-600 dark:text-green-400'
                      }`}>
                        {tm.tm_type}
                      </span>
                    </label>
                  ))
                )}
              </div>
            </div>

            <div>
              <label className="block text-sm font-medium text-surface-700 dark:text-surface-300 mb-1">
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
              <span className="text-sm text-surface-900 dark:text-surface-100">
                Auto-propagate 100% matches
              </span>
            </label>
          </div>
        </section>

        {/* Save button */}
        <div className="flex justify-end">
          <button
            onClick={handleSave}
            className="px-4 py-2 bg-primary dark:bg-primary-300 text-white rounded hover:opacity-90 transition-opacity"
          >
            Save Changes
          </button>
        </div>
      </div>
    </div>
  );
}
