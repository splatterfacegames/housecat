import { useRef, useState } from 'react';
import { Copy, TriangleAlert } from 'lucide-react';
import { useEditorStore } from '../../stores/editorStore';
import { Button } from '../ui/Button';
import { ConfirmModal, Modal } from '../ui/Modal';

export function DraftConflictNotice() {
  const { committedConflict, editingTarget, discardConflictedDraft } = useEditorStore();
  const [open, setOpen] = useState(false);
  const [confirming, setConfirming] = useState(false);
  const [pending, setPending] = useState(false);
  const pendingRef = useRef(false);
  const [copyFeedback, setCopyFeedback] = useState('');
  const [reloadError, setReloadError] = useState('');

  if (!committedConflict) return null;

  const copyDraft = async () => {
    try {
      await navigator.clipboard.writeText(editingTarget);
      setCopyFeedback('Draft copied.');
    } catch {
      setCopyFeedback('Could not copy. Select the draft text and copy it manually.');
    }
  };

  const discardDraft = async () => {
    if (pendingRef.current) return;
    pendingRef.current = true;
    setPending(true);
    setReloadError('');
    try {
      if (await discardConflictedDraft()) {
        setConfirming(false);
        setOpen(false);
      } else {
        setConfirming(false);
        setReloadError('Could not reload safely. Your draft is still here. Try again.');
      }
    } catch {
      setConfirming(false);
      setReloadError('Could not reload safely. Your draft is still here. Try again.');
    } finally {
      pendingRef.current = false;
      setPending(false);
    }
  };

  return <>
    <div role="status" style={{ display: 'flex', alignItems: 'center', gap: 8, padding: '4px 12px', flexShrink: 0, fontSize: 12, color: 'var(--hc-text)', background: 'var(--hc-bg-subtle)', borderBottom: '1px solid var(--hc-border)' }}>
      <TriangleAlert size={16} aria-hidden="true" style={{ flexShrink: 0 }} />
      <span style={{ flex: 1 }}>Saved translation changed. Your draft is preserved.</span>
      <Button size="sm" variant="secondary" onClick={() => { setCopyFeedback(''); setOpen(true); }}>Review draft</Button>
    </div>
    <Modal isOpen={open} onClose={() => { if (!pendingRef.current) setOpen(false); }} title="Review your unsaved draft" size="md"
      footer={<>
        <Button variant="secondary" disabled={pending} onClick={() => setOpen(false)}>Keep draft</Button>
        <Button variant="danger" disabled={pending} onClick={() => setConfirming(true)}>Discard draft and reload…</Button>
      </>}>
      <p>The saved translation changed while you were editing. Copy your draft before discarding it to load the latest translation. Saving is paused until this is resolved.</p>
      <textarea aria-label="Your unsaved draft" readOnly value={editingTarget} style={{ width: '100%', minHeight: 160, resize: 'vertical', padding: 8, boxSizing: 'border-box', color: 'var(--hc-text)', background: 'var(--hc-bg)', border: '1px solid var(--hc-border)', borderRadius: 4, font: 'inherit' }} />
      <Button variant="secondary" onClick={() => { void copyDraft(); }}><Copy size={16} aria-hidden="true" />Copy draft</Button>
      {copyFeedback && <p role="status">{copyFeedback}</p>}
      {reloadError && <p role="alert">{reloadError}</p>}
    </Modal>
    <ConfirmModal isOpen={open && confirming} onClose={() => { if (!pendingRef.current) setConfirming(false); }} onConfirm={() => { void discardDraft(); }}
      title="Discard your unsaved draft?" message="Your unsaved draft will be replaced with the latest saved translation. Copy anything you want to keep first."
      confirmText="Discard and reload" cancelText="Keep draft" variant="danger" loading={pending} />
  </>;
}
