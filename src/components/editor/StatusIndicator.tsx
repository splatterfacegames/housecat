/**
 * Status Indicator Component
 *
 * Shows segment translation status with click-to-change functionality.
 * Provides a dropdown menu to quickly change segment status.
 */

import { useState, useRef, useEffect } from 'react';
import { createPortal } from 'react-dom';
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
    color: 'var(--hc-text-subtle)'
  },
  {
    value: 'draft',
    label: 'Draft',
    icon: <EditOutlinedIcon sx={{ fontSize: 16 }} />,
    color: '#d97706'
  },
  {
    value: 'translated',
    label: 'Translated',
    icon: <HourglassEmptyOutlinedIcon sx={{ fontSize: 16 }} />,
    color: '#16a34a'
  },
  {
    value: 'reviewed',
    label: 'Reviewed',
    icon: <CheckCircleIcon sx={{ fontSize: 16 }} />,
    color: 'var(--hc-primary)'
  },
  {
    value: 'approved',
    label: 'Approved',
    icon: <VerifiedOutlinedIcon sx={{ fontSize: 16 }} />,
    color: '#16a34a'
  },
  {
    value: 'rejected',
    label: 'Rejected',
    icon: <BlockOutlinedIcon sx={{ fontSize: 16 }} />,
    color: '#dc2626'
  },
];

export function StatusIndicator({
  status,
  locked = false,
  onStatusChange,
  disabled = false,
}: StatusIndicatorProps) {
  const [isOpen, setIsOpen] = useState(false);
  const [isHovered, setIsHovered] = useState(false);
  const [menuPosition, setMenuPosition] = useState<{ top: number; left: number } | null>(null);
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
      if (!isOpen && buttonRef.current) {
        const rect = buttonRef.current.getBoundingClientRect();
        setMenuPosition({
          top: rect.bottom + 4,
          left: rect.left + rect.width / 2,
        });
      }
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
      <div
        style={{
          position: 'relative',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
        }}
        title={`${status} (Locked)`}
      >
        {renderStatusIcon(status)}
        <div
          style={{
            position: 'absolute',
            bottom: '-2px',
            right: '-2px',
            backgroundColor: 'var(--hc-bg-card)',
            borderRadius: '9999px',
            padding: '2px',
          }}
        >
          <LockOutlinedIcon sx={{ fontSize: 10 }} style={{ color: '#d97706' }} />
        </div>
      </div>
    );
  }

  // Read-only state (no onStatusChange)
  if (!onStatusChange || disabled) {
    return (
      <div
        style={{
          position: 'relative',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
        }}
        title={status}
      >
        {renderStatusIcon(status)}
      </div>
    );
  }

  return (
    <div style={{ position: 'relative' }}>
      <button
        ref={buttonRef}
        onClick={handleClick}
        onMouseEnter={() => setIsHovered(true)}
        onMouseLeave={() => setIsHovered(false)}
        style={{
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          width: '32px',
          height: '32px',
          borderRadius: '9999px',
          border: 'none',
          backgroundColor: isHovered ? 'var(--hc-bg-hover)' : 'transparent',
          cursor: 'pointer',
          transition: 'all 0.15s',
        }}
        title={`Status: ${status} (click to change)`}
      >
        {renderStatusIcon(status)}
      </button>

      {/* Dropdown menu - rendered in portal to escape overflow containers */}
      {isOpen && menuPosition && createPortal(
        <div
          ref={menuRef}
          style={{
            position: 'fixed',
            top: menuPosition.top,
            left: menuPosition.left,
            transform: 'translateX(-50%)',
            zIndex: 9999,
            backgroundColor: 'var(--hc-bg-card)',
            borderRadius: '8px',
            boxShadow: '0 4px 12px rgba(0, 0, 0, 0.15)',
            border: '1px solid var(--hc-border)',
            minWidth: '150px',
            overflow: 'hidden',
          }}
        >
          {STATUS_OPTIONS.map((option) => (
            <StatusOptionButton
              key={option.value}
              option={option}
              isSelected={option.value === status}
              onClick={() => handleStatusSelect(option.value)}
            />
          ))}
        </div>,
        document.body
      )}
    </div>
  );
}

function StatusOptionButton({
  option,
  isSelected,
  onClick,
}: {
  option: typeof STATUS_OPTIONS[0];
  isSelected: boolean;
  onClick: () => void;
}) {
  const [isHovered, setIsHovered] = useState(false);

  return (
    <button
      onClick={(e) => {
        e.stopPropagation();
        onClick();
      }}
      onMouseEnter={() => setIsHovered(true)}
      onMouseLeave={() => setIsHovered(false)}
      style={{
        width: '100%',
        display: 'flex',
        alignItems: 'center',
        gap: '8px',
        padding: '8px 12px',
        fontSize: '14px',
        textAlign: 'left',
        border: 'none',
        cursor: 'pointer',
        transition: 'all 0.15s',
        backgroundColor: isSelected
          ? 'rgba(66, 133, 244, 0.1)'
          : isHovered
            ? 'var(--hc-bg-hover)'
            : 'var(--hc-bg-card)',
        color: isSelected ? 'var(--hc-primary)' : 'var(--hc-text)',
      }}
    >
      <span style={{ color: option.color }}>{option.icon}</span>
      <span>{option.label}</span>
      {isSelected && (
        <CheckOutlinedIcon
          sx={{ fontSize: 14 }}
          style={{ marginLeft: 'auto', color: 'var(--hc-primary)' }}
        />
      )}
    </button>
  );
}

function renderStatusIcon(status: SegmentStatus) {
  switch (status) {
    case 'approved':
      return <CheckOutlinedIcon sx={{ fontSize: 20 }} style={{ color: '#16a34a' }} />;
    case 'reviewed':
      return <CheckCircleIcon sx={{ fontSize: 20 }} style={{ color: 'var(--hc-primary)' }} />;
    case 'translated':
      return (
        <div
          style={{
            width: '12px',
            height: '12px',
            borderRadius: '9999px',
            backgroundColor: '#16a34a',
          }}
        />
      );
    case 'draft':
      return (
        <div
          style={{
            width: '12px',
            height: '12px',
            borderRadius: '9999px',
            backgroundColor: '#d97706',
          }}
        />
      );
    case 'rejected':
      return (
        <div
          style={{
            width: '12px',
            height: '12px',
            borderRadius: '9999px',
            backgroundColor: '#dc2626',
          }}
        />
      );
    case 'initial':
    default:
      return (
        <div
          style={{
            width: '12px',
            height: '12px',
            borderRadius: '9999px',
            border: '2px solid var(--hc-border)',
          }}
        />
      );
  }
}

export default StatusIndicator;
