/**
 * Header Component
 *
 * Google Blue themed top app bar.
 */

import { useState } from 'react';
import { useProjectStore } from '../../stores/projectStore';
import { useUIStore } from '../../stores/uiStore';
import { useAuthStore } from '../../stores/authStore';

// MUI Icons
import AddOutlinedIcon from '@mui/icons-material/AddOutlined';
import SettingsOutlinedIcon from '@mui/icons-material/SettingsOutlined';
import LogoutOutlinedIcon from '@mui/icons-material/LogoutOutlined';
import PersonOutlinedIcon from '@mui/icons-material/PersonOutlined';

export function Header() {
  const { currentProject, closeProject } = useProjectStore();
  const { openNewProjectModal, openSettingsModal } = useUIStore();
  const { user, logout } = useAuthStore();
  const [showUserMenu, setShowUserMenu] = useState(false);

  const handleLogout = () => {
    closeProject();
    logout();
    setShowUserMenu(false);
  };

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

        {/* User Menu */}
        <div className="relative ml-2">
          <button
            onClick={() => setShowUserMenu(!showUserMenu)}
            className="flex items-center gap-2 px-3 py-1.5 rounded-full hover:bg-[#F1F3F4] transition-colors"
          >
            <div className="w-8 h-8 rounded-full bg-[#E8EAED] flex items-center justify-center text-[#5F6368]">
              <PersonOutlinedIcon sx={{ fontSize: 20 }} />
            </div>
            <span className="text-sm text-[#5F6368] hidden sm:inline">
              {user?.name || user?.email?.split('@')[0] || 'User'}
            </span>
          </button>

          {showUserMenu && (
            <>
              <div
                className="fixed inset-0 z-40"
                onClick={() => setShowUserMenu(false)}
              />
              <div className="absolute right-0 top-full mt-2 w-56 bg-white rounded-xl shadow-lg border border-[#E8EAED] py-2 z-50">
                <div className="px-4 py-2 border-b border-[#E8EAED]">
                  <p className="text-sm font-medium text-[#202124]">
                    {user?.name || 'User'}
                  </p>
                  <p className="text-xs text-[#5F6368] truncate">
                    {user?.email}
                  </p>
                </div>
                <button
                  onClick={handleLogout}
                  className="w-full px-4 py-2.5 text-left text-sm text-[#5F6368] hover:bg-[#F1F3F4] flex items-center gap-3 transition-colors"
                >
                  <LogoutOutlinedIcon sx={{ fontSize: 18 }} />
                  Sign out
                </button>
              </div>
            </>
          )}
        </div>
      </div>
    </header>
  );
}
