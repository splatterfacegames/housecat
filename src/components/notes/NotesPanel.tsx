/**
 * Notes Panel Component
 * 
 * Google Blue styled panel for viewing and adding segment notes/comments.
 * Supports different note types: Comment, Instruction, Warning, Context.
 * Supports both light and dark modes.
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
    color: 'text-primary dark:text-primary-300',
    bgColor: 'bg-primary-100 dark:bg-primary-800'
  },
  instruction: { 
    label: 'Instruction', 
    icon: SchoolOutlinedIcon, 
    color: 'text-info dark:text-info-light',
    bgColor: 'bg-info-container dark:bg-info-dark/30'
  },
  warning: { 
    label: 'Warning', 
    icon: WarningAmberOutlinedIcon, 
    color: 'text-warning-dark dark:text-warning-light',
    bgColor: 'bg-warning-container dark:bg-warning-dark/30'
  },
  qa: { 
    label: 'Context', 
    icon: InfoOutlinedIcon, 
    color: 'text-success dark:text-success-light',
    bgColor: 'bg-success-container dark:bg-success-dark/30'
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
      <div className="h-full flex flex-col items-center justify-center text-surface-700 dark:text-surface-500 text-sm bg-surface dark:bg-surface-900">
        <NoteAddOutlinedIcon sx={{ fontSize: 32, opacity: 0.3 }} className="mb-3" />
        <p>Select a segment to view notes</p>
      </div>
    );
  }

  return (
    <div className="h-full flex flex-col bg-surface dark:bg-surface-900 text-surface-900 dark:text-surface-100">
      {/* Header */}
      <div className="flex items-center justify-between px-4 py-3.5 bg-surface-100 dark:bg-surface-700 border-b border-surface-400 dark:border-surface-600">
        <div className="flex items-center gap-2">
          <NoteAddOutlinedIcon sx={{ fontSize: 18 }} className="text-primary dark:text-primary-300" />
          <span className="text-xs font-semibold uppercase tracking-wide text-surface-800 dark:text-surface-400">
            Notes ({notes.length})
          </span>
        </div>
        <span className="text-xs text-surface-700 dark:text-surface-500">
          Segment #{currentSegment.segment_number + 1}
        </span>
      </div>

      {/* Notes list */}
      <div className="flex-1 overflow-y-auto p-3 space-y-2">
        {notes.length === 0 ? (
          <div className="flex flex-col items-center justify-center h-32 text-surface-700 dark:text-surface-500 text-xs">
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
      <div className="p-3 border-t border-surface-400 dark:border-surface-600 bg-surface-100 dark:bg-surface-700">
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
                    : 'text-surface-700 dark:text-surface-500 hover:bg-surface-200 dark:hover:bg-surface-600'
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
              bg-surface dark:bg-surface-800 border border-surface-400 dark:border-surface-600 rounded-xl
              text-surface-900 dark:text-surface-100 placeholder-surface-700 dark:placeholder-surface-500
              focus:outline-none focus:border-primary dark:focus:border-primary-300 focus:ring-2 focus:ring-primary-100 dark:focus:ring-primary-800
              transition-all resize-none
            "
          />
          <button
            onClick={handleAddNote}
            disabled={isAdding || !newNoteContent.trim()}
            className="
              absolute right-2 bottom-2 p-1.5 rounded-full
              text-primary dark:text-primary-300 hover:bg-primary-100 dark:hover:bg-primary-800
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
    <div className={`rounded-xl border border-surface-400 dark:border-surface-600 overflow-hidden ${config.bgColor}`}>
      {/* Note header */}
      <div className="flex items-center gap-2 px-3 py-2 bg-white/50 dark:bg-black/20 border-b border-surface-300 dark:border-surface-600">
        <Icon sx={{ fontSize: 14 }} className={config.color} />
        <span className={`text-xs font-medium ${config.color}`}>{config.label}</span>
        {note.author && (
          <span className="text-xs text-surface-700 dark:text-surface-500">by {note.author}</span>
        )}
        <span className="text-xs text-surface-700 dark:text-surface-500 ml-auto">{formatDate(note.created_at)}</span>
      </div>
      
      {/* Note content */}
      <div className="px-3 py-2 text-sm text-surface-900 dark:text-surface-100 whitespace-pre-wrap">
        {note.content}
      </div>
    </div>
  );
}

export default NotesPanel;
