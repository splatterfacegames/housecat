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
    color: 'text-[#80868B]'
  },
  { 
    value: 'draft', 
    label: 'Draft', 
    icon: <EditOutlinedIcon sx={{ fontSize: 16 }} />,
    color: 'text-[#E37400]'
  },
  { 
    value: 'translated', 
    label: 'Translated', 
    icon: <HourglassEmptyOutlinedIcon sx={{ fontSize: 16 }} />,
    color: 'text-[#188038]'
  },
  { 
    value: 'reviewed', 
    label: 'Reviewed', 
    icon: <CheckCircleIcon sx={{ fontSize: 16 }} />,
    color: 'text-[#1A73E8]'
  },
  { 
    value: 'approved', 
    label: 'Approved', 
    icon: <VerifiedOutlinedIcon sx={{ fontSize: 16 }} />,
    color: 'text-[#188038]'
  },
  { 
    value: 'rejected', 
    label: 'Rejected', 
    icon: <BlockOutlinedIcon sx={{ fontSize: 16 }} />,
    color: 'text-[#D93025]'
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

  // Locked state
  if (locked) {
    return (
      <div className="relative flex items-center justify-center" title="Locked">
        <LockOutlinedIcon sx={{ fontSize: 18 }} className="text-[#80868B]" />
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
        className="flex items-center justify-center w-8 h-8 rounded-full hover:bg-[#E8EAED] transition-colors group"
        title={`Status: ${status} (click to change)`}
      >
        {renderStatusIcon(status)}
      </button>

      {/* Dropdown menu */}
      {isOpen && (
        <div
          ref={menuRef}
          className="absolute left-1/2 -translate-x-1/2 top-full mt-1 z-50 bg-white rounded-xl shadow-lg border border-[#DADCE0] py-1 min-w-[150px] animate-in fade-in-0 zoom-in-95 duration-150"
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
                  ? 'bg-[#E8F0FE] text-[#1A73E8]'
                  : 'text-[#202124] hover:bg-[#F1F3F4]'
              }`}
            >
              <span className={option.color}>{option.icon}</span>
              <span>{option.label}</span>
              {option.value === status && (
                <CheckOutlinedIcon sx={{ fontSize: 14 }} className="ml-auto text-[#1A73E8]" />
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
      return <CheckOutlinedIcon sx={{ fontSize: 20 }} className="text-[#188038]" />;
    case 'reviewed':
      return <CheckCircleIcon sx={{ fontSize: 20 }} className="text-[#1A73E8]" />;
    case 'translated':
      return <div className="w-3 h-3 rounded-full bg-[#188038]" />;
    case 'draft':
      return <div className="w-3 h-3 rounded-full bg-[#E37400]" />;
    case 'rejected':
      return <div className="w-3 h-3 rounded-full bg-[#D93025]" />;
    case 'initial':
    default:
      return <div className="w-3 h-3 rounded-full border-2 border-[#DADCE0]" />;
  }
}

export default StatusIndicator;
