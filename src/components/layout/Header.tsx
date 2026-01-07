/**
 * Header Component
 * 
 * Google Blue themed top app bar.
 */

import { useProjectStore } from '../../stores/projectStore';
import { useUIStore } from '../../stores/uiStore';

// MUI Icons
import AddOutlinedIcon from '@mui/icons-material/AddOutlined';
import SettingsOutlinedIcon from '@mui/icons-material/SettingsOutlined';

export function Header() {
  const { currentProject } = useProjectStore();
  const { openNewProjectModal, openSettingsModal } = useUIStore();

  return (
    <header className="h-16 px-8 flex items-center justify-between bg-white border-b border-[#DADCE0] select-none shrink-0 shadow-sm">
      {/* Left: Logo/Brand */}
      <div className="flex items-center gap-4">
        <div className="w-9 h-9 rounded-lg bg-[#1A73E8] flex items-center justify-center text-white font-bold text-sm">
          HC
        </div>
        <span className="text-[#202124] font-semibold text-base">
          {currentProject ? currentProject.name : 'HouseCat'}
        </span>
      </div>

      {/* Right: Actions */}
      <div className="flex items-center gap-2">
        <button
          onClick={openNewProjectModal}
          className="flex items-center gap-2 px-4 py-2 bg-[#1A73E8] text-white rounded-full text-sm font-medium hover:bg-[#1557B0] transition-colors shadow-sm"
        >
          <AddOutlinedIcon sx={{ fontSize: 18, color: 'white' }} />
          <span>New Project</span>
        </button>
        
        <button
          onClick={openSettingsModal}
          className="p-2 rounded-full text-[#5F6368] hover:bg-[#F1F3F4] transition-colors"
          title="Settings"
        >
          <SettingsOutlinedIcon sx={{ fontSize: 22 }} />
        </button>
      </div>
    </header>
  );
}
