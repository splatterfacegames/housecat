/**
 * Header Component
 *
 * Clean Atlassian-style top navigation bar.
 */

import { useState } from 'react';
import { useProjectStore } from '../../stores/projectStore';
import { useUIStore } from '../../stores/uiStore';
import { useAuthStore } from '../../stores/authStore';

// MUI Icons
import SearchIcon from '@mui/icons-material/Search';
import AddIcon from '@mui/icons-material/Add';
import NotificationsNoneOutlinedIcon from '@mui/icons-material/NotificationsNoneOutlined';
import HelpOutlineOutlinedIcon from '@mui/icons-material/HelpOutlineOutlined';
import SettingsOutlinedIcon from '@mui/icons-material/SettingsOutlined';

export function Header() {
  const { currentProject, closeProject } = useProjectStore();
  const { openNewProjectModal, openSettingsModal, openCommandPalette, openKeyboardShortcutsModal } =
    useUIStore();
  const modKey = navigator.platform.toLowerCase().includes('mac') ? '⌘' : 'Ctrl';
  const { user, logout } = useAuthStore();
  const [showUserMenu, setShowUserMenu] = useState(false);

  return (
    <header
      style={{
        height: '56px',
        padding: '0 16px',
        display: 'flex',
        alignItems: 'center',
        backgroundColor: 'var(--hc-bg-header)',
        borderBottom: '1px solid var(--hc-border)',
        boxShadow: '0 1px 3px rgba(9, 30, 66, 0.08)',
        userSelect: 'none',
        flexShrink: 0,
        position: 'relative',
        zIndex: 10,
      }}
    >
      {/* Left section - fixed width */}
      <div className="flex items-center gap-2 shrink-0">
        {/* Logo — doubles as "back to all projects" while a project is open */}
        <button
          type="button"
          className="flex items-center gap-2 px-2"
          onClick={currentProject ? closeProject : undefined}
          title={currentProject ? 'Back to all projects' : 'HouseCat'}
          style={{
            background: 'none',
            border: 'none',
            cursor: currentProject ? 'pointer' : 'default',
          }}
        >
          <div
            className="w-6 h-6 rounded flex items-center justify-center"
            style={{ backgroundColor: 'var(--hc-primary)' }}
          >
            <svg className="w-4 h-4 text-white" fill="currentColor" viewBox="0 0 24 24">
              <path d="M12 2L2 7l10 5 10-5-10-5zM2 17l10 5 10-5M2 12l10 5 10-5"/>
            </svg>
          </div>
          <span
            className="font-semibold text-base"
            style={{ color: 'var(--hc-text)' }}
          >
            HouseCat
          </span>
        </button>

        {/* Current project breadcrumb (when in a project) */}
        {currentProject && (
          <div className="flex items-center gap-1 ml-2" style={{ minWidth: 0, maxWidth: '200px' }}>
            <span style={{ color: 'var(--hc-text-subtle)', flexShrink: 0 }}>/</span>
            <span
              className="text-sm font-medium"
              style={{
                color: 'var(--hc-text)',
                overflow: 'hidden',
                textOverflow: 'ellipsis',
                whiteSpace: 'nowrap',
              }}
            >
              {currentProject.name}
            </span>
          </div>
        )}
      </div>

      {/* Center section - command palette trigger */}
      <div style={{ flex: 1, display: 'flex', justifyContent: 'center', padding: '0 32px' }}>
        <button
          type="button"
          onClick={openCommandPalette}
          title={`Command palette (${modKey}K)`}
          style={{
            display: 'flex',
            alignItems: 'center',
            gap: '8px',
            width: '100%',
            maxWidth: '400px',
            padding: '8px 12px',
            fontSize: '14px',
            textAlign: 'left',
            backgroundColor: 'var(--hc-n0)',
            border: '1px solid var(--hc-n40)',
            borderRadius: '4px',
            color: 'var(--hc-text-subtle)',
            cursor: 'pointer',
          }}
          onMouseEnter={(e) => {
            e.currentTarget.style.borderColor = 'var(--hc-primary)';
          }}
          onMouseLeave={(e) => {
            e.currentTarget.style.borderColor = 'var(--hc-n40)';
          }}
        >
          <SearchIcon sx={{ fontSize: 18 }} style={{ color: 'var(--hc-n200)' }} />
          <span style={{ flex: 1 }}>Search or run a command</span>
          <span
            style={{
              padding: '1px 6px',
              fontSize: '11px',
              border: '1px solid var(--hc-border)',
              borderRadius: '4px',
              color: 'var(--hc-text-muted)',
            }}
          >
            {modKey}K
          </span>
        </button>
      </div>

      {/* Right section - fixed width */}
      <div className="flex items-center gap-1 shrink-0">
        {/* Create button */}
        <button
          onClick={openNewProjectModal}
          className="btn btn-primary"
        >
          <AddIcon sx={{ fontSize: 18 }} />
          <span>Create</span>
        </button>

        {/* Notifications */}
        <button className="icon-btn" title="Notifications">
          <NotificationsNoneOutlinedIcon sx={{ fontSize: 22 }} />
        </button>

        {/* Help */}
        <button className="icon-btn" title="Keyboard shortcuts" onClick={openKeyboardShortcutsModal}>
          <HelpOutlineOutlinedIcon sx={{ fontSize: 22 }} />
        </button>

        {/* Settings */}
        <button
          onClick={openSettingsModal}
          className="icon-btn"
          title="Settings"
        >
          <SettingsOutlinedIcon sx={{ fontSize: 22 }} />
        </button>

        {/* User avatar */}
        <div style={{ position: 'relative', marginLeft: '8px' }}>
          <button
            onClick={() => setShowUserMenu(!showUserMenu)}
            style={{
              width: '32px',
              height: '32px',
              borderRadius: '50%',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              fontSize: '14px',
              fontWeight: 500,
              backgroundColor: 'var(--hc-purple-500)',
              color: 'var(--hc-text-inverse)',
              border: 'none',
              cursor: 'pointer',
            }}
            title={user?.email || 'Account'}
          >
            {user?.name?.charAt(0).toUpperCase() || user?.email?.charAt(0).toUpperCase() || 'U'}
          </button>

          {/* User dropdown menu */}
          {showUserMenu && (
            <>
              {/* Backdrop */}
              <div
                onClick={() => setShowUserMenu(false)}
                style={{
                  position: 'fixed',
                  inset: 0,
                  zIndex: 40,
                }}
              />
              {/* Dropdown */}
              <div
                style={{
                  position: 'absolute',
                  right: 0,
                  top: '100%',
                  marginTop: '8px',
                  width: '240px',
                  backgroundColor: 'var(--hc-bg-card)',
                  border: '1px solid var(--hc-border)',
                  borderRadius: '4px',
                  boxShadow: '0 4px 12px rgba(9, 30, 66, 0.15)',
                  zIndex: 50,
                  overflow: 'hidden',
                }}
              >
                {/* User info */}
                <div
                  style={{
                    padding: '16px',
                    borderBottom: '1px solid var(--hc-border)',
                  }}
                >
                  <div style={{ display: 'flex', alignItems: 'center', gap: '12px' }}>
                    <div
                      style={{
                        width: '40px',
                        height: '40px',
                        borderRadius: '50%',
                        display: 'flex',
                        alignItems: 'center',
                        justifyContent: 'center',
                        fontSize: '16px',
                        fontWeight: 500,
                        backgroundColor: 'var(--hc-purple-500)',
                        color: 'var(--hc-text-inverse)',
                        flexShrink: 0,
                      }}
                    >
                      {user?.name?.charAt(0).toUpperCase() || user?.email?.charAt(0).toUpperCase() || 'U'}
                    </div>
                    <div style={{ flex: 1, minWidth: 0 }}>
                      <div
                        style={{
                          fontSize: '14px',
                          fontWeight: 500,
                          color: 'var(--hc-text)',
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                          whiteSpace: 'nowrap',
                        }}
                      >
                        {user?.name || 'User'}
                      </div>
                      <div
                        style={{
                          fontSize: '12px',
                          color: 'var(--hc-text-subtle)',
                          overflow: 'hidden',
                          textOverflow: 'ellipsis',
                          whiteSpace: 'nowrap',
                        }}
                      >
                        {user?.email}
                      </div>
                    </div>
                  </div>
                </div>

                {/* Menu items */}
                <div style={{ padding: '4px 0' }}>
                  <button
                    onClick={() => {
                      setShowUserMenu(false);
                      openSettingsModal();
                    }}
                    style={{
                      display: 'block',
                      width: '100%',
                      padding: '8px 16px',
                      textAlign: 'left',
                      fontSize: '14px',
                      color: 'var(--hc-text)',
                      backgroundColor: 'transparent',
                      border: 'none',
                      cursor: 'pointer',
                    }}
                    onMouseEnter={(e) => e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)'}
                    onMouseLeave={(e) => e.currentTarget.style.backgroundColor = 'transparent'}
                  >
                    Account settings
                  </button>
                  <button
                    onClick={() => {
                      setShowUserMenu(false);
                      logout();
                    }}
                    style={{
                      display: 'block',
                      width: '100%',
                      padding: '8px 16px',
                      textAlign: 'left',
                      fontSize: '14px',
                      color: 'var(--hc-text)',
                      backgroundColor: 'transparent',
                      border: 'none',
                      cursor: 'pointer',
                    }}
                    onMouseEnter={(e) => e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)'}
                    onMouseLeave={(e) => e.currentTarget.style.backgroundColor = 'transparent'}
                  >
                    Log out
                  </button>
                </div>
              </div>
            </>
          )}
        </div>
      </div>
    </header>
  );
}
