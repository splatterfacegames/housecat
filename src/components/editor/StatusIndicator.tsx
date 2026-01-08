/**
 * Status Indicator Component
 * 
 * Shows segment translation status with click-to-change functionality.
 * Provides a dropdown menu to quickly change segment status.
 */

import { useState, useRef, useEffect } from 'react';
import type { SegmentStatus } from '../../types';

// MUI Icons
import CheckCircleIcon from '@mui/icons-material/CheckCircle';
import LockOutlinedIcon from '@mui/icons-material/LockOutlined';
import CheckOutlinedIcon from '@mui/icons-material/CheckOutlined';
import EditOutlinedIcon from '@mui/icons-material/EditOutlined';
import HourglassEmptyOutlinedIcon from '@mui/icons-material/HourglassEmptyOutlined';
import RadioButtonUncheckedIcon from '@mui/icons-material/RadioButtonUnchecked';
import VerifiedOutlinedIcon from '@mui/icons-material/VerifiedOutlined';
import BlockOutlinedIcon from '@mui/icons-material/BlockOutlined';

interface StatusIndicatorProps {
  status: SegmentStatus;
  locked?: boolean;
  onStatusChange?: (status: SegmentStatus) => void;
  disabled?: boolean;
}

const STATUS_OPTIONS: { value: SegmentStatus; label: string; icon: React.ReactNode; color: string }[] = [
  { 
    value: 'initial', 
    label: 'Untranslated', 
    icon: <RadioButtonUncheckedIcon sx={{ fontSize: 16 }} />,
    color: 'text-surface-onSurfaceVariant'
  },
  { 
    value: 'draft', 
    label: 'Draft', 
    icon: <EditOutlinedIcon sx={{ fontSize: 16 }} />,
    color: 'text-amber-600 dark:text-amber-500'
  },
  { 
    value: 'translated', 
    label: 'Translated', 
    icon: <HourglassEmptyOutlinedIcon sx={{ fontSize: 16 }} />,
    color: 'text-success'
  },
  { 
    value: 'reviewed', 
    label: 'Reviewed', 
    icon: <CheckCircleIcon sx={{ fontSize: 16 }} />,
    color: 'text-primary'
  },
  { 
    value: 'approved', 
    label: 'Approved', 
    icon: <VerifiedOutlinedIcon sx={{ fontSize: 16 }} />,
    color: 'text-success'
  },
  { 
    value: 'rejected', 
    label: 'Rejected', 
    icon: <BlockOutlinedIcon sx={{ fontSize: 16 }} />,
    color: 'text-error'
  },
];

export function StatusIndicator({ 
  status, 
  locked = false, 
  onStatusChange,
  disabled = false,
}: StatusIndicatorProps) {
  const [isOpen, setIsOpen] = useState(false);
  const menuRef = useRef<HTMLDivElement>(null);
  const buttonRef = useRef<HTMLButtonElement>(null);

  // Close menu when clicking outside
  useEffect(() => {
    function handleClickOutside(event: MouseEvent) {
      if (menuRef.current && !menuRef.current.contains(event.target as Node) &&
          buttonRef.current && !buttonRef.current.contains(event.target as Node)) {
        setIsOpen(false);
      }
    }

    if (isOpen) {
      document.addEventListener('mousedown', handleClickOutside);
      return () => document.removeEventListener('mousedown', handleClickOutside);
    }
  }, [isOpen]);

  // Close on escape
  useEffect(() => {
    function handleEscape(event: KeyboardEvent) {
      if (event.key === 'Escape') {
        setIsOpen(false);
      }
    }

    if (isOpen) {
      document.addEventListener('keydown', handleEscape);
      return () => document.removeEventListener('keydown', handleEscape);
    }
  }, [isOpen]);

  const handleClick = (e: React.MouseEvent) => {
    e.stopPropagation();
    if (!locked && !disabled && onStatusChange) {
      setIsOpen(!isOpen);
    }
  };

  const handleStatusSelect = (newStatus: SegmentStatus) => {
    if (onStatusChange && newStatus !== status) {
      onStatusChange(newStatus);
    }
    setIsOpen(false);
  };

  // Locked state - show status with lock badge overlay
  if (locked) {
    return (
      <div className="relative flex items-center justify-center" title={`${status} (Locked)`}>
        {renderStatusIcon(status)}
        <div className="absolute -bottom-0.5 -right-0.5 bg-surface dark:bg-surface-container rounded-full p-0.5">
          <LockOutlinedIcon sx={{ fontSize: 10 }} className="text-amber-600 dark:text-amber-500" />
        </div>
      </div>
    );
  }

  // Read-only state (no onStatusChange)
  if (!onStatusChange || disabled) {
    return (
      <div className="relative flex items-center justify-center" title={status}>
        {renderStatusIcon(status)}
      </div>
    );
  }

  return (
    <div className="relative">
      <button
        ref={buttonRef}
        onClick={handleClick}
        className="flex items-center justify-center w-8 h-8 rounded-full hover:bg-surface-containerHigh dark:hover:bg-surface-containerHighest transition-colors group"
        title={`Status: ${status} (click to change)`}
      >
        {renderStatusIcon(status)}
      </button>

      {/* Dropdown menu */}
      {isOpen && (
        <div
          ref={menuRef}
          className="absolute left-1/2 -translate-x-1/2 top-full mt-1 z-50 bg-surface dark:bg-surface-container rounded-xl shadow-lg border border-outline-variant py-1 min-w-[150px] animate-in fade-in-0 zoom-in-95 duration-150"
        >
          {STATUS_OPTIONS.map((option) => (
            <button
              key={option.value}
              onClick={(e) => {
                e.stopPropagation();
                handleStatusSelect(option.value);
              }}
              className={`w-full flex items-center gap-2 px-3 py-2 text-sm text-left transition-colors ${
                option.value === status
                  ? 'bg-primary/10 text-primary'
                  : 'text-surface-onSurface hover:bg-surface-containerHigh dark:hover:bg-surface-containerHighest'
              }`}
            >
              <span className={option.color}>{option.icon}</span>
              <span>{option.label}</span>
              {option.value === status && (
                <CheckOutlinedIcon sx={{ fontSize: 14 }} className="ml-auto text-primary" />
              )}
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

function renderStatusIcon(status: SegmentStatus) {
  switch (status) {
    case 'approved':
      return <CheckOutlinedIcon sx={{ fontSize: 20 }} className="text-success" />;
    case 'reviewed':
      return <CheckCircleIcon sx={{ fontSize: 20 }} className="text-primary" />;
    case 'translated':
      return <div className="w-3 h-3 rounded-full bg-success" />;
    case 'draft':
      return <div className="w-3 h-3 rounded-full bg-amber-600 dark:bg-amber-500" />;
    case 'rejected':
      return <div className="w-3 h-3 rounded-full bg-error" />;
    case 'initial':
    default:
      return <div className="w-3 h-3 rounded-full border-2 border-outline-variant" />;
  }
}

export default StatusIndicator;
