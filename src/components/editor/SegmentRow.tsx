/**
 * Segment Row Component
 * 
 * Material Design 3 styled segment row.
 */

import React, { memo } from 'react';
import type { Segment } from '../../types';

// MUI Icons
import CheckCircleIcon from '@mui/icons-material/CheckCircle';
import LockOutlinedIcon from '@mui/icons-material/LockOutlined';
import CheckOutlinedIcon from '@mui/icons-material/CheckOutlined';

interface SegmentRowProps {
  segment: Segment;
  index: number;
  displayIndex: number;
  isSelected: boolean;
  onSelect: () => void;
}

export const SegmentRow = memo(function SegmentRow({ 
  segment, 
  index: _index, 
  displayIndex: _displayIndex,
  isSelected, 
  onSelect 
}: SegmentRowProps) {
  // _index and _displayIndex are available for future use
  void _index;
  void _displayIndex;
  
  // Status background color logic (M3 colors)
  const getStatusBg = () => {
    if (isSelected) return 'bg-[#D2E3FC]';
    if (segment.status === 'approved') return 'bg-[#E6F4EA]';
    if (segment.status === 'translated') return 'bg-[#FFFFFF]';
    if (segment.locked) return 'bg-[#F1F3F4] opacity-75';
    return 'bg-[#FFFFFF]';
  };

  return (
    <div
      onClick={onSelect}
      className={`flex group items-stretch min-h-[4rem] text-sm cursor-pointer transition-all ${
        isSelected 
          ? 'bg-[#D2E3FC] border-l-4 border-l-[#1A73E8]' 
          : 'border-l-4 border-l-transparent hover:bg-[#F1F3F4]'
      } ${getStatusBg()}`}
    >
      {/* 1. ID Column */}
      <div className="w-16 shrink-0 flex items-center justify-center text-sm text-[#80868B] font-mono">
        {segment.segment_number + 1}
      </div>

      {/* 2. Status Column */}
      <div className="w-12 shrink-0 flex items-center justify-center">
        <StatusIndicator status={segment.status} locked={segment.locked} />
      </div>

      {/* 3. Source Column */}
      <div className="flex-1 px-6 py-4 relative">
        <div className="text-[#202124] leading-relaxed">
          {highlightTags(segment.source)}
        </div>
      </div>

      {/* 4. Target Column */}
      <div className="flex-1 px-6 py-4 relative">
        {segment.target ? (
          <div className="text-[#202124] leading-relaxed">
            {highlightTags(segment.target)}
          </div>
        ) : (
          <div className="text-[#DADCE0] italic">
            Click to translate...
          </div>
        )}
      </div>

      {/* 5. Match Column */}
      <div className="w-20 shrink-0 flex items-center justify-center">
        {segment.match_info && (
          <MatchBadge 
            type={segment.match_info.match_type} 
            percentage={segment.match_info.match_percentage} 
          />
        )}
      </div>
    </div>
  );
});

function StatusIndicator({ status, locked }: { status: string, locked?: boolean }) {
  if (locked) {
    return <LockOutlinedIcon sx={{ fontSize: 18 }} className="text-[#80868B]" />;
  }

  switch (status) {
    case 'approved':
      return <CheckOutlinedIcon sx={{ fontSize: 20 }} className="text-[#188038]" />;
    case 'reviewed':
      return <CheckCircleIcon sx={{ fontSize: 20 }} className="text-[#1A73E8]" />;
    case 'translated':
      return <div className="w-3 h-3 rounded-full bg-[#188038]" />;
    case 'draft':
      return <div className="w-3 h-3 rounded-full bg-[#E37400]" />;
    case 'initial':
    default:
      return <div className="w-3 h-3 rounded-full border-2 border-[#DADCE0]" />;
  }
}

function MatchBadge({ type, percentage }: { type: string; percentage: number }) {
  const getColorClass = () => {
    if (percentage >= 100) return 'bg-[#188038] text-white';
    if (type === 'context_101') return 'bg-[#166616] text-white';
    if (type === 'context_102') return 'bg-[#0F5C0F] text-white';
    if (percentage >= 90) return 'bg-[#E37400] text-white';
    if (percentage >= 70) return 'bg-[#8B6914] text-white';
    if (type === 'mt') return 'bg-[#1A73E8] text-white';
    return 'bg-[#B45309] text-white';
  };

  return (
    <span className={`px-3 py-1 text-xs font-semibold rounded-full ${getColorClass()}`}>
      {type === 'mt' ? 'MT' : `${percentage}%`}
    </span>
  );
}

function highlightTags(text: string): React.ReactNode {
  // Matches tags <...> and placeholders {..} or [..]
  const tagRegex = /((?:<[^>]+>)|(?:\{[^}]+\})|(?:\[[^\]]+\]))/g;
  const parts = text.split(tagRegex);

  return (
    <>
      {parts.map((part, index) => {
        if (tagRegex.test(part)) {
          return (
            <span 
              key={index} 
              className="inline-flex items-center mx-1 px-2 py-0.5 rounded-lg text-xs font-mono bg-[#D2E3FC] text-[#1A73E8] border border-[#DADCE0] select-none cursor-help" 
              title="Tag"
            >
              {part}
            </span>
          );
        }
        return <span key={index}>{part}</span>;
      })}
    </>
  );
}
