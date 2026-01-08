/**
 * Sidebar Component
 * 
 * Google Blue themed navigation sidebar.
 */

import { useProjectStore } from '../../stores/projectStore';
import { useUIStore } from '../../stores/uiStore';

// MUI Icons
import DescriptionOutlinedIcon from '@mui/icons-material/DescriptionOutlined';
import TranslateOutlinedIcon from '@mui/icons-material/TranslateOutlined';
import MenuBookOutlinedIcon from '@mui/icons-material/MenuBookOutlined';
import HistoryOutlinedIcon from '@mui/icons-material/HistoryOutlined';
import SettingsOutlinedIcon from '@mui/icons-material/SettingsOutlined';
import AddOutlinedIcon from '@mui/icons-material/AddOutlined';
import InsertDriveFileOutlinedIcon from '@mui/icons-material/InsertDriveFileOutlined';
import FileDownloadOutlinedIcon from '@mui/icons-material/FileDownloadOutlined';

export function Sidebar() {
  const { currentProject, files, currentFile, selectFile } = useProjectStore();
  const { 
    currentView, 
    setCurrentView, 
    leftPanelWidth,
    openImportFileModal,
    openExportFileModal,
  } = useUIStore();

  if (!currentProject) return null;

  const navItems = [
    { id: 'editor', label: 'Editor', Icon: DescriptionOutlinedIcon },
    { id: 'tm', label: 'Translation Memory', Icon: TranslateOutlinedIcon },
    { id: 'glossary', label: 'Glossary', Icon: MenuBookOutlinedIcon },
    { id: 'git', label: 'History', Icon: HistoryOutlinedIcon },
    { id: 'project-settings', label: 'Settings', Icon: SettingsOutlinedIcon },
  ] as const;

  const progressPercent = currentProject.stats.total_segments > 0 
    ? (currentProject.stats.translated_segments / currentProject.stats.total_segments) * 100 
    : 0;

  return (
    <aside 
      className="h-full bg-white border-r border-[#DADCE0] flex flex-col text-sm"
      style={{ width: leftPanelWidth }}
    >
      {/* Navigation Links */}
      <nav className="p-3 space-y-1">
        {navItems.map((item) => {
          const isActive = currentView === item.id;
          return (
            <button
              key={item.id}
              onClick={() => setCurrentView(item.id)}
              className={`w-full flex items-center gap-3 px-4 py-2.5 rounded-full transition-all ${
                isActive
                  ? 'bg-[#D2E3FC] text-[#1A73E8]'
                  : 'text-[#5F6368] hover:bg-[#F1F3F4]'
              }`}
            >
              <item.Icon sx={{ fontSize: 20 }} className={isActive ? 'text-[#1A73E8]' : 'text-[#5F6368]'} />
              <span className={`font-medium ${isActive ? 'text-[#1A73E8]' : ''}`}>{item.label}</span>
            </button>
          );
        })}
      </nav>

      {/* Divider */}
      <div className="mx-4 border-t border-[#DADCE0]" />

      {/* Files List */}
      <div className="flex-1 overflow-hidden flex flex-col min-h-0 pt-2">
        <div className="flex items-center justify-between px-4 py-2">
          <span className="text-xs font-semibold text-[#5F6368] uppercase tracking-wider">
            Project Files
          </span>
          <button
            onClick={openImportFileModal}
            className="p-1.5 rounded-full hover:bg-[#D2E3FC] text-[#1A73E8] transition-colors"
            title="Add File"
          >
            <AddOutlinedIcon sx={{ fontSize: 20 }} />
          </button>
        </div>

        <div className="flex-1 overflow-y-auto px-3 pb-4">
          {files.length === 0 ? (
            <div className="text-center text-[#80868B] text-sm py-8">
              <InsertDriveFileOutlinedIcon sx={{ fontSize: 40, opacity: 0.3 }} className="mb-2" />
              <p>No files yet</p>
            </div>
          ) : (
            <ul className="space-y-0.5">
              {files.map((file) => {
                const isSelected = currentFile?.id === file.id;
                return (
                  <li key={file.id} className="group">
                    <div className="flex items-center gap-1">
                      <button
                        onClick={() => selectFile(file)}
                        className={`flex-1 flex items-center gap-3 px-3 py-2 rounded-lg text-sm transition-all ${
                          isSelected
                            ? 'bg-[#D2E3FC] text-[#1A73E8]'
                            : 'text-[#5F6368] hover:bg-[#F1F3F4]'
                        }`}
                      >
                        <InsertDriveFileOutlinedIcon 
                          sx={{ fontSize: 18 }} 
                          className={isSelected ? 'text-[#1A73E8]' : 'text-[#80868B]'} 
                        />
                        <span className="truncate font-medium">{file.filename}</span>
                      </button>
                      {/* Export button */}
                      <button
                        onClick={(e) => {
                          e.stopPropagation();
                          openExportFileModal(file.id, file.filename);
                        }}
                        className="p-1.5 rounded-lg hover:bg-[#F1F3F4] text-[#5F6368] hover:text-[#1A73E8] transition-colors opacity-0 group-hover:opacity-100"
                        title="Export file"
                      >
                        <FileDownloadOutlinedIcon sx={{ fontSize: 16 }} />
                      </button>
                    </div>
                  </li>
                );
              })}
            </ul>
          )}
        </div>
      </div>

      {/* Bottom Stats */}
      <div className="p-4 border-t border-[#DADCE0] bg-[#F8F9FA]">
        <div className="flex justify-between items-center mb-2">
          <span className="text-[#5F6368] font-medium text-sm">Progress</span>
          <span className="text-[#202124] font-semibold text-sm">
            {currentProject.stats.translated_segments}/{currentProject.stats.total_segments}
          </span>
        </div>
        <div className="w-full h-2 bg-[#E8EAED] rounded-full overflow-hidden">
          <div 
            className="h-full bg-[#1A73E8] rounded-full transition-all duration-300"
            style={{ width: `${progressPercent}%` }}
          />
        </div>
        <div className="text-right mt-1">
          <span className="text-xs text-[#80868B]">{progressPercent.toFixed(0)}%</span>
        </div>
      </div>
    </aside>
  );
}
