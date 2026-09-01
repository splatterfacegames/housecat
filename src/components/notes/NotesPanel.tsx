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
    color: 'var(--hc-primary)',
    bgColor: 'var(--hc-primary-100)',
  },
  instruction: {
    label: 'Instruction',
    icon: SchoolOutlinedIcon,
    color: 'var(--hc-info)',
    bgColor: 'var(--hc-info-container)',
  },
  warning: {
    label: 'Warning',
    icon: WarningAmberOutlinedIcon,
    color: 'var(--hc-warning)',
    bgColor: 'var(--hc-warning-container)',
  },
  context: {
    label: 'Context',
    icon: InfoOutlinedIcon,
    color: 'var(--hc-success)',
    bgColor: 'var(--hc-success-container)',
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
      <div style={{
        height: '100%',
        display: 'flex',
        flexDirection: 'column',
        alignItems: 'center',
        justifyContent: 'center',
        color: 'var(--hc-text-subtle)',
        fontSize: '14px',
        backgroundColor: 'var(--hc-bg-card)',
      }}>
        <NoteAddOutlinedIcon sx={{ fontSize: 32, opacity: 0.3 }} style={{ marginBottom: '12px' }} />
        <p>Select a segment to view notes</p>
      </div>
    );
  }

  return (
    <div style={{
      height: '100%',
      display: 'flex',
      flexDirection: 'column',
      backgroundColor: 'var(--hc-bg-card)',
      color: 'var(--hc-text)',
    }}>
      {/* Header */}
      <div style={{
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'space-between',
        padding: '14px 16px',
        backgroundColor: 'var(--hc-bg-subtle)',
        borderBottom: '1px solid var(--hc-border)',
      }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
          <NoteAddOutlinedIcon sx={{ fontSize: 18 }} style={{ color: 'var(--hc-primary)' }} />
          <span style={{
            fontSize: '12px',
            fontWeight: 600,
            textTransform: 'uppercase',
            letterSpacing: '0.05em',
            color: 'var(--hc-text-subtle)',
          }}>
            Notes ({notes.length})
          </span>
        </div>
        <span style={{ fontSize: '12px', color: 'var(--hc-text-subtle)' }}>
          Segment #{currentSegment.segment_number + 1}
        </span>
      </div>

      {/* Notes list */}
      <div style={{
        flex: 1,
        overflowY: 'auto',
        padding: '12px',
        display: 'flex',
        flexDirection: 'column',
        gap: '8px',
      }}>
        {notes.length === 0 ? (
          <div style={{
            display: 'flex',
            flexDirection: 'column',
            alignItems: 'center',
            justifyContent: 'center',
            height: '128px',
            color: 'var(--hc-text-subtle)',
            fontSize: '12px',
          }}>
            <CommentOutlinedIcon sx={{ fontSize: 24, opacity: 0.3 }} style={{ marginBottom: '8px' }} />
            <p>No notes for this segment</p>
          </div>
        ) : (
          notes.map((note) => (
            <NoteCard key={note.id} note={note} />
          ))
        )}
      </div>

      {/* Add note form */}
      <div style={{
        padding: '12px',
        borderTop: '1px solid var(--hc-border)',
        backgroundColor: 'var(--hc-bg-subtle)',
      }}>
        {/* Note type selector */}
        <div style={{ display: 'flex', gap: '4px', marginBottom: '8px' }}>
          {(Object.keys(NOTE_TYPE_CONFIG) as NoteType[]).map((type) => {
            const config = NOTE_TYPE_CONFIG[type];
            const Icon = config.icon;
            const isSelected = newNoteType === type;

            return (
              <button
                key={type}
                onClick={() => setNewNoteType(type)}
                style={{
                  display: 'flex',
                  alignItems: 'center',
                  gap: '4px',
                  padding: '4px 8px',
                  fontSize: '12px',
                  borderRadius: '9999px',
                  transition: 'all 0.15s ease',
                  backgroundColor: isSelected ? config.bgColor : 'transparent',
                  color: isSelected ? config.color : 'var(--hc-text-subtle)',
                  fontWeight: isSelected ? 500 : 400,
                  border: 'none',
                  cursor: 'pointer',
                }}
                title={config.label}
              >
                <Icon sx={{ fontSize: 14 }} />
                <span>{config.label}</span>
              </button>
            );
          })}
        </div>

        {/* Note input */}
        <div style={{ position: 'relative' }}>
          <textarea
            value={newNoteContent}
            onChange={(e) => setNewNoteContent(e.target.value)}
            onKeyDown={handleKeyDown}
            placeholder="Add a note... (Ctrl+Enter to submit)"
            rows={2}
            style={{
              width: '100%',
              padding: '8px 40px 8px 12px',
              fontSize: '14px',
              backgroundColor: 'var(--hc-bg-card)',
              border: '1px solid var(--hc-border)',
              borderRadius: '12px',
              color: 'var(--hc-text)',
              outline: 'none',
              resize: 'none',
              lineHeight: 1.5,
            }}
          />
          <button
            onClick={handleAddNote}
            disabled={isAdding || !newNoteContent.trim()}
            style={{
              position: 'absolute',
              right: '8px',
              bottom: '8px',
              padding: '6px',
              borderRadius: '50%',
              color: 'var(--hc-primary)',
              backgroundColor: 'transparent',
              border: 'none',
              cursor: (isAdding || !newNoteContent.trim()) ? 'not-allowed' : 'pointer',
              opacity: (isAdding || !newNoteContent.trim()) ? 0.3 : 1,
              transition: 'all 0.15s ease',
            }}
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
        minute: '2-digit',
      });
    } catch {
      return dateString;
    }
  };

  return (
    <div style={{
      borderRadius: '12px',
      border: '1px solid var(--hc-border)',
      overflow: 'hidden',
      backgroundColor: config.bgColor,
    }}>
      {/* Note header */}
      <div style={{
        display: 'flex',
        alignItems: 'center',
        gap: '8px',
        padding: '8px 12px',
        backgroundColor: 'rgba(255,255,255,0.5)',
        borderBottom: '1px solid var(--hc-border)',
      }}>
        <Icon sx={{ fontSize: 14 }} style={{ color: config.color }} />
        <span style={{ fontSize: '12px', fontWeight: 500, color: config.color }}>{config.label}</span>
        {note.author && (
          <span style={{ fontSize: '12px', color: 'var(--hc-text-subtle)' }}>by {note.author}</span>
        )}
        <span style={{ fontSize: '12px', color: 'var(--hc-text-subtle)', marginLeft: 'auto' }}>
          {formatDate(note.created_at)}
        </span>
      </div>

      {/* Note content */}
      <div style={{
        padding: '8px 12px',
        fontSize: '14px',
        color: 'var(--hc-text)',
        whiteSpace: 'pre-wrap',
        lineHeight: 1.5,
      }}>
        {note.content}
      </div>
    </div>
  );
}

export default NotesPanel;
