/**
 * Notes Panel Component
 * 
 * Material Design 3 styled panel for viewing and adding segment notes/comments.
 * Supports different note types: Comment, Instruction, Warning, Context.
 */

import { useState, useEffect } from 'react';
import { useEditorStore } from '../../stores/editorStore';
import { segmentApi } from '../../lib/api';
import { toast } from '../ui/Toast';
import type { SegmentNote, NoteType } from '../../types';

// MUI Icons
import NoteAddOutlinedIcon from '@mui/icons-material/NoteAddOutlined';
import CommentOutlinedIcon from '@mui/icons-material/CommentOutlined';
import InfoOutlinedIcon from '@mui/icons-material/InfoOutlined';
import WarningAmberOutlinedIcon from '@mui/icons-material/WarningAmberOutlined';
import SchoolOutlinedIcon from '@mui/icons-material/SchoolOutlined';
import SendOutlinedIcon from '@mui/icons-material/SendOutlined';

const NOTE_TYPE_CONFIG: Record<NoteType, { label: string; icon: typeof CommentOutlinedIcon; color: string; bgColor: string }> = {
  comment: { 
    label: 'Comment', 
    icon: CommentOutlinedIcon, 
    color: 'text-[#6750A4]',
    bgColor: 'bg-[#E8DEF8]'
  },
  instruction: { 
    label: 'Instruction', 
    icon: SchoolOutlinedIcon, 
    color: 'text-[#0061A4]',
    bgColor: 'bg-[#D1E4FF]'
  },
  warning: { 
    label: 'Warning', 
    icon: WarningAmberOutlinedIcon, 
    color: 'text-[#7D5700]',
    bgColor: 'bg-[#FFEFD5]'
  },
  qa: { 
    label: 'Context', 
    icon: InfoOutlinedIcon, 
    color: 'text-[#006E1C]',
    bgColor: 'bg-[#D3E8D3]'
  },
};

export function NotesPanel() {
  const { currentSegment } = useEditorStore();
  const [notes, setNotes] = useState<SegmentNote[]>([]);
  const [newNoteContent, setNewNoteContent] = useState('');
  const [newNoteType, setNewNoteType] = useState<NoteType>('comment');
  const [isAdding, setIsAdding] = useState(false);

  // Load notes when segment changes
  useEffect(() => {
    if (currentSegment) {
      // Notes are already in the segment object
      setNotes(currentSegment.notes || []);
    } else {
      setNotes([]);
    }
  }, [currentSegment]);

  // Handle adding a new note
  const handleAddNote = async () => {
    if (!currentSegment || !newNoteContent.trim()) return;

    setIsAdding(true);
    try {
      const newNote = await segmentApi.addNote(
        currentSegment.id,
        newNoteContent.trim(),
        newNoteType
      );
      
      setNotes(prev => [...prev, newNote]);
      setNewNoteContent('');
      toast.success('Note added');
    } catch (error) {
      console.error('Failed to add note:', error);
      toast.error('Failed to add note');
    } finally {
      setIsAdding(false);
    }
  };

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      handleAddNote();
    }
  };

  if (!currentSegment) {
    return (
      <div className="h-full flex flex-col items-center justify-center text-[#79747E] text-sm bg-[#FFFBFE]">
        <NoteAddOutlinedIcon sx={{ fontSize: 32, opacity: 0.3 }} className="mb-3" />
        <p>Select a segment to view notes</p>
      </div>
    );
  }

  return (
    <div className="h-full flex flex-col bg-[#FFFBFE] text-[#1D1B20]">
      {/* Header */}
      <div className="flex items-center justify-between px-4 py-3.5 bg-[#F7F2FA] border-b border-[#CAC4D0]">
        <div className="flex items-center gap-2">
          <NoteAddOutlinedIcon sx={{ fontSize: 18 }} className="text-[#6750A4]" />
          <span className="text-xs font-semibold uppercase tracking-wide text-[#49454F]">
            Notes ({notes.length})
          </span>
        </div>
        <span className="text-xs text-[#79747E]">
          Segment #{currentSegment.segment_number + 1}
        </span>
      </div>

      {/* Notes list */}
      <div className="flex-1 overflow-y-auto p-3 space-y-2">
        {notes.length === 0 ? (
          <div className="flex flex-col items-center justify-center h-32 text-[#79747E] text-xs">
            <CommentOutlinedIcon sx={{ fontSize: 24, opacity: 0.3 }} className="mb-2" />
            <p>No notes for this segment</p>
          </div>
        ) : (
          notes.map((note) => (
            <NoteCard key={note.id} note={note} />
          ))
        )}
      </div>

      {/* Add note form */}
      <div className="p-3 border-t border-[#CAC4D0] bg-[#F7F2FA]">
        {/* Note type selector */}
        <div className="flex gap-1 mb-2">
          {(Object.keys(NOTE_TYPE_CONFIG) as NoteType[]).map((type) => {
            const config = NOTE_TYPE_CONFIG[type];
            const Icon = config.icon;
            const isSelected = newNoteType === type;
            
            return (
              <button
                key={type}
                onClick={() => setNewNoteType(type)}
                className={`
                  flex items-center gap-1 px-2 py-1 text-xs rounded-full transition-colors
                  ${isSelected 
                    ? `${config.bgColor} ${config.color} font-medium` 
                    : 'text-[#79747E] hover:bg-[#E6E0E9]'
                  }
                `}
                title={config.label}
              >
                <Icon sx={{ fontSize: 14 }} />
                <span className="hidden sm:inline">{config.label}</span>
              </button>
            );
          })}
        </div>

        {/* Note input */}
        <div className="relative">
          <textarea
            value={newNoteContent}
            onChange={(e) => setNewNoteContent(e.target.value)}
            onKeyDown={handleKeyDown}
            placeholder="Add a note... (Ctrl+Enter to submit)"
            rows={2}
            className="
              w-full px-3 py-2 pr-10 text-sm
              bg-[#FFFBFE] border border-[#CAC4D0] rounded-xl
              text-[#1D1B20] placeholder-[#79747E]
              focus:outline-none focus:border-[#6750A4] focus:ring-2 focus:ring-[#E8DEF8]
              transition-all resize-none
            "
          />
          <button
            onClick={handleAddNote}
            disabled={isAdding || !newNoteContent.trim()}
            className="
              absolute right-2 bottom-2 p-1.5 rounded-full
              text-[#6750A4] hover:bg-[#E8DEF8]
              disabled:opacity-30 disabled:cursor-not-allowed
              transition-colors
            "
            title="Add note (Ctrl+Enter)"
          >
            <SendOutlinedIcon sx={{ fontSize: 18 }} />
          </button>
        </div>
      </div>
    </div>
  );
}

interface NoteCardProps {
  note: SegmentNote;
}

function NoteCard({ note }: NoteCardProps) {
  const config = NOTE_TYPE_CONFIG[note.note_type] || NOTE_TYPE_CONFIG.comment;
  const Icon = config.icon;
  
  const formatDate = (dateString: string) => {
    try {
      const date = new Date(dateString);
      return date.toLocaleDateString(undefined, { 
        month: 'short', 
        day: 'numeric',
        hour: '2-digit',
        minute: '2-digit'
      });
    } catch {
      return dateString;
    }
  };

  return (
    <div className={`rounded-xl border border-[#CAC4D0] overflow-hidden ${config.bgColor}`}>
      {/* Note header */}
      <div className="flex items-center gap-2 px-3 py-2 bg-white/50 border-b border-[#E6E0E9]">
        <Icon sx={{ fontSize: 14 }} className={config.color} />
        <span className={`text-xs font-medium ${config.color}`}>{config.label}</span>
        {note.author && (
          <span className="text-xs text-[#79747E]">by {note.author}</span>
        )}
        <span className="text-xs text-[#79747E] ml-auto">{formatDate(note.created_at)}</span>
      </div>
      
      {/* Note content */}
      <div className="px-3 py-2 text-sm text-[#1D1B20] whitespace-pre-wrap">
        {note.content}
      </div>
    </div>
  );
}

export default NotesPanel;
