/**
 * Modal Component
 *
 * A flexible modal/dialog component with overlay, sizes, and keyboard handling.
 * Follows accessibility best practices with focus trap and escape key handling.
 */

import { useEffect, useRef, useState, useId, useCallback, type ReactNode, type MouseEvent, type CSSProperties } from 'react';
import { createPortal } from 'react-dom';

// Shared only by this component: nested dialogs own keyboard input and scroll locking.
const openDialogs: HTMLDivElement[] = [];
let bodyOverflow = '';

function focusableElements(dialog: HTMLElement): HTMLElement[] {
  return Array.from(dialog.querySelectorAll<HTMLElement>(
    'a[href], button, input, select, textarea, [tabindex], [contenteditable="true"]'
  )).filter(element => {
    if (element.tabIndex < 0 || element.matches(':disabled') || element.closest('[hidden], [inert]')) return false;
    for (let ancestor: HTMLElement | null = element; ancestor; ancestor = ancestor.parentElement) {
      const style = getComputedStyle(ancestor);
      if (style.display === 'none' || style.visibility === 'hidden' || style.visibility === 'collapse') return false;
      if (ancestor === dialog) break;
    }
    return true;
  });
}

// Size configurations (max-width values in pixels)
const sizes: Record<string, string> = {
  sm: '384px',
  md: '448px',
  lg: '512px',
  xl: '576px',
  '2xl': '672px',
  '3xl': '768px',
  '4xl': '896px',
  full: '90vw',
};

export interface ModalProps {
  /** Whether the modal is open */
  isOpen: boolean;
  /** Callback when modal should close */
  onClose: () => void;
  /** Modal title */
  title?: ReactNode;
  /** Modal content */
  children: ReactNode;
  /** Modal size */
  size?: keyof typeof sizes;
  /** Right-aligned tool drawer; shares the standard dialog focus stack. */
  placement?: 'center' | 'right';
  /** Whether to close on overlay click */
  closeOnOverlayClick?: boolean;
  /** Whether to close on Escape key */
  closeOnEscape?: boolean;
  /** Whether to show close button */
  showCloseButton?: boolean;
  /** Footer content (typically buttons) */
  footer?: ReactNode;
  /** Custom className for the modal container */
  className?: string;
  /** Custom className for the overlay */
  overlayClassName?: string;
}

/**
 * Close icon SVG component
 */
function CloseIcon() {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      fill="none"
      viewBox="0 0 24 24"
      strokeWidth={1.5}
      stroke="currentColor"
      style={{ width: '20px', height: '20px' }}
    >
      <path
        strokeLinecap="round"
        strokeLinejoin="round"
        d="M6 18L18 6M6 6l12 12"
      />
    </svg>
  );
}

// Styles
const overlayStyle: CSSProperties = {
  position: 'fixed',
  inset: 0,
  zIndex: 1000,
  display: 'flex',
  alignItems: 'center',
  justifyContent: 'center',
  padding: '16px',
  overflowY: 'auto',
  backgroundColor: 'rgba(0, 0, 0, 0.5)',
  backdropFilter: 'blur(4px)',
};

const modalContainerStyle: CSSProperties = {
  width: '100%',
  maxHeight: 'calc(100dvh - 32px)',
  display: 'flex',
  flexDirection: 'column',
  minHeight: 0,
  overflow: 'hidden',
  backgroundColor: 'var(--hc-bg-card)',
  borderRadius: '12px',
  boxShadow: '0 25px 50px -12px rgba(0, 0, 0, 0.25)',
  outline: 'none',
};

const headerStyle: CSSProperties = {
  flexShrink: 0,
  display: 'flex',
  alignItems: 'center',
  justifyContent: 'space-between',
  padding: '16px 24px',
  borderBottom: '1px solid var(--hc-border)',
};

const titleStyle: CSSProperties = {
  fontSize: '18px',
  fontWeight: 600,
  color: 'var(--hc-text)',
  margin: 0,
};

const closeButtonStyle: CSSProperties = {
  padding: '6px',
  borderRadius: '8px',
  color: 'var(--hc-text-muted)',
  backgroundColor: 'transparent',
  border: 'none',
  cursor: 'pointer',
  display: 'flex',
  alignItems: 'center',
  justifyContent: 'center',
  transition: 'background-color 150ms, color 150ms',
};

const contentStyle: CSSProperties = {
  padding: '16px 24px',
  minHeight: 0,
  flex: '1 1 auto',
  overflowY: 'auto',
};

const footerStyle: CSSProperties = {
  flexShrink: 0,
  flexWrap: 'wrap',
  display: 'flex',
  alignItems: 'center',
  justifyContent: 'flex-end',
  gap: '12px',
  padding: '16px 24px',
  borderTop: '1px solid var(--hc-border)',
  backgroundColor: 'var(--hc-bg-secondary)',
  borderBottomLeftRadius: '12px',
  borderBottomRightRadius: '12px',
};

/**
 * Modal component
 */
export function Modal({
  isOpen,
  onClose,
  title,
  children,
  size = 'md',
  placement = 'center',
  closeOnOverlayClick = true,
  closeOnEscape = true,
  showCloseButton = true,
  footer,
}: ModalProps) {
  const modalRef = useRef<HTMLDivElement>(null);
  // Capture before children commit autofocus, and again when a mounted dialog reopens.
  const [focusOrigin, setFocusOrigin] = useState(() => ({ isOpen, element: document.activeElement as HTMLElement | null }));
  if (focusOrigin.isOpen !== isOpen) {
    setFocusOrigin({ isOpen, element: document.activeElement as HTMLElement | null });
  }
  const titleId = useId();
  const closeOptions = useRef({ closeOnEscape, onClose });
  useEffect(() => { closeOptions.current = { closeOnEscape, onClose }; }, [closeOnEscape, onClose]);

  // Handle overlay click
  const handleOverlayClick = useCallback(
    (event: MouseEvent<HTMLDivElement>) => {
      if (openDialogs.at(-1) === modalRef.current && closeOnOverlayClick && event.target === event.currentTarget) {
        onClose();
      }
    },
    [closeOnOverlayClick, onClose]
  );

  useEffect(() => {
    const dialog = modalRef.current;
    if (!isOpen || !dialog) return;
    const previousActiveElement = focusOrigin.element;
    if (openDialogs.length === 0) bodyOverflow = document.body.style.overflow;
    openDialogs.push(dialog);
    document.body.style.overflow = 'hidden';
    const isTop = () => openDialogs.at(-1) === dialog;
    const focusDialog = () => dialog.focus({ preventScroll: true });
    const handleKeyDown = (event: KeyboardEvent) => {
      if (!isTop()) return;
      // Keep window-level editor shortcuts from acting behind the dialog.
      event.stopPropagation();
      if (event.defaultPrevented || event.isComposing || event.keyCode === 229) return;
      if (event.key === 'Escape') {
        event.preventDefault();
        event.stopPropagation();
        if (closeOptions.current.closeOnEscape) closeOptions.current.onClose();
      } else if (event.key === 'Tab') {
        const elements = focusableElements(dialog);
        const first = elements[0];
        const last = elements.at(-1);
        if (!first || !last) {
          event.preventDefault();
          focusDialog();
        } else if (!dialog.contains(document.activeElement) || document.activeElement === dialog) {
          event.preventDefault();
          (event.shiftKey ? last : first).focus();
        } else if (event.shiftKey && document.activeElement === first) {
          event.preventDefault();
          last.focus();
        } else if (!event.shiftKey && document.activeElement === last) {
          event.preventDefault();
          first.focus();
        }
      }
    };
    const containFocus = (event: FocusEvent) => {
      if (isTop() && event.target instanceof Node && !dialog.contains(event.target)) focusDialog();
    };
    document.addEventListener('keydown', handleKeyDown);
    document.addEventListener('focusin', containFocus);
    if (!dialog.contains(document.activeElement)) focusDialog();
    return () => {
      const wasTop = isTop();
      openDialogs.splice(openDialogs.indexOf(dialog), 1);
      document.removeEventListener('keydown', handleKeyDown);
      document.removeEventListener('focusin', containFocus);
      if (openDialogs.length === 0) document.body.style.overflow = bodyOverflow;
      if (wasTop) {
        if (previousActiveElement?.isConnected) previousActiveElement.focus({ preventScroll: true });
        else openDialogs.at(-1)?.focus({ preventScroll: true });
      }
    };
  }, [isOpen, focusOrigin]);

  // Don't render if not open
  if (!isOpen) return null;

  const modal = (
    <div
      style={{ ...overlayStyle, ...(placement === 'right' ? { alignItems: 'stretch', justifyContent: 'flex-end' } : {}) }}
      onClick={handleOverlayClick}
    >
      <div
        ref={modalRef}
        aria-modal="true"
        role="dialog"
        aria-labelledby={title ? titleId : undefined}
        tabIndex={-1}
        style={{
          ...modalContainerStyle,
          ...(placement === 'right' ? { height: 'calc(100dvh - 32px)' } : {}),
          maxWidth: sizes[size] || sizes.md,
        }}
      >
        {/* Header */}
        {(title || showCloseButton) && (
          <div style={headerStyle}>
            {title && (
              <h2
                id={titleId}
                style={titleStyle}
              >
                {title}
              </h2>
            )}
            {showCloseButton && (
              <button
                type="button"
                onClick={onClose}
                style={closeButtonStyle}
                onMouseEnter={(e) => {
                  e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)';
                  e.currentTarget.style.color = 'var(--hc-text)';
                }}
                onMouseLeave={(e) => {
                  e.currentTarget.style.backgroundColor = 'transparent';
                  e.currentTarget.style.color = 'var(--hc-text-muted)';
                }}
                aria-label="Close modal"
              >
                <CloseIcon />
              </button>
            )}
          </div>
        )}

        {/* Content */}
        <div style={{ ...contentStyle, ...(placement === 'right' ? { padding: 0, display: 'flex', flexDirection: 'column' as const } : {}) }}>
          {children}
        </div>

        {/* Footer */}
        {footer && (
          <div style={footerStyle}>
            {footer}
          </div>
        )}
      </div>
    </div>
  );

  // Render in portal
  return createPortal(modal, document.body);
}

/**
 * Confirmation Modal - specialized modal for confirm/cancel actions
 */
export interface ConfirmModalProps {
  isOpen: boolean;
  onClose: () => void;
  onConfirm: () => void;
  title: string;
  message: ReactNode;
  confirmText?: string;
  cancelText?: string;
  variant?: 'default' | 'danger';
  loading?: boolean;
}

const cancelButtonStyle: CSSProperties = {
  padding: '8px 16px',
  fontSize: '14px',
  fontWeight: 500,
  borderRadius: '8px',
  color: 'var(--hc-text)',
  backgroundColor: 'var(--hc-bg-secondary)',
  border: 'none',
  cursor: 'pointer',
  transition: 'background-color 150ms',
};

const confirmButtonBaseStyle: CSSProperties = {
  padding: '8px 16px',
  fontSize: '14px',
  fontWeight: 500,
  borderRadius: '8px',
  color: 'white',
  border: 'none',
  cursor: 'pointer',
  transition: 'background-color 150ms',
  display: 'flex',
  alignItems: 'center',
  gap: '8px',
};

const spinnerStyle: CSSProperties = {
  width: '16px',
  height: '16px',
  animation: 'spin 1s linear infinite',
};

const messageStyle: CSSProperties = {
  color: 'var(--hc-text-muted)',
};

export function ConfirmModal({
  isOpen,
  onClose,
  onConfirm,
  title,
  message,
  confirmText = 'Confirm',
  cancelText = 'Cancel',
  variant = 'default',
  loading = false,
}: ConfirmModalProps) {
  const confirmButtonStyle: CSSProperties = {
    ...confirmButtonBaseStyle,
    backgroundColor: variant === 'danger' ? 'var(--hc-error)' : 'var(--hc-primary)',
    opacity: loading ? 0.5 : 1,
    cursor: loading ? 'not-allowed' : 'pointer',
  };

  return (
    <Modal
      isOpen={isOpen}
      onClose={onClose}
      title={title}
      size="sm"
      footer={
        <>
          <button
            type="button"
            onClick={onClose}
            disabled={loading}
            style={{
              ...cancelButtonStyle,
              opacity: loading ? 0.5 : 1,
              cursor: loading ? 'not-allowed' : 'pointer',
            }}
            onMouseEnter={(e) => {
              if (!loading) {
                e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)';
              }
            }}
            onMouseLeave={(e) => {
              e.currentTarget.style.backgroundColor = 'var(--hc-bg-secondary)';
            }}
          >
            {cancelText}
          </button>
          <button
            type="button"
            onClick={onConfirm}
            disabled={loading}
            style={confirmButtonStyle}
            onMouseEnter={(e) => {
              if (!loading) {
                e.currentTarget.style.opacity = '0.9';
              }
            }}
            onMouseLeave={(e) => {
              e.currentTarget.style.opacity = loading ? '0.5' : '1';
            }}
          >
            {loading && (
              <svg
                style={spinnerStyle}
                xmlns="http://www.w3.org/2000/svg"
                fill="none"
                viewBox="0 0 24 24"
              >
                <circle
                  style={{ opacity: 0.25 }}
                  cx="12"
                  cy="12"
                  r="10"
                  stroke="currentColor"
                  strokeWidth="4"
                />
                <path
                  style={{ opacity: 0.75 }}
                  fill="currentColor"
                  d="M4 12a8 8 0 018-8V0C5.373 0 0 5.373 0 12h4zm2 5.291A7.962 7.962 0 014 12H0c0 3.042 1.135 5.824 3 7.938l3-2.647z"
                />
              </svg>
            )}
            {confirmText}
          </button>
        </>
      }
    >
      <p style={messageStyle}>{message}</p>
    </Modal>
  );
}

export default Modal;
