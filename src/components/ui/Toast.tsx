/**
 * Toast Component & Toast Manager
 *
 * A notification system with multiple toast types and auto-dismiss.
 * Uses a singleton store pattern for easy access from anywhere.
 */

import { useEffect, useState, useCallback, useRef, createContext, useContext, type ReactNode, type CSSProperties } from 'react';
import { createPortal } from 'react-dom';

// Toast type colors using CSS custom properties
const toastTypeStyles: Record<string, { bg: string; border: string; text: string; iconColor: string }> = {
  success: {
    bg: 'var(--hc-success-bg, rgba(34, 197, 94, 0.1))',
    border: 'var(--hc-success, #22c55e)',
    text: 'var(--hc-success-text, #166534)',
    iconColor: 'var(--hc-success, #22c55e)',
  },
  error: {
    bg: 'var(--hc-error-bg, rgba(239, 68, 68, 0.1))',
    border: 'var(--hc-error, #ef4444)',
    text: 'var(--hc-error-text, #991b1b)',
    iconColor: 'var(--hc-error, #ef4444)',
  },
  warning: {
    bg: 'var(--hc-warning-bg, rgba(245, 158, 11, 0.1))',
    border: 'var(--hc-warning, #f59e0b)',
    text: 'var(--hc-warning-text, #92400e)',
    iconColor: 'var(--hc-warning, #f59e0b)',
  },
  info: {
    bg: 'var(--hc-info-bg, rgba(59, 130, 246, 0.1))',
    border: 'var(--hc-info, #3b82f6)',
    text: 'var(--hc-info-text, #1e40af)',
    iconColor: 'var(--hc-info, #3b82f6)',
  },
};

// Icons for each toast type
function SuccessIcon({ color }: { color: string }) {
  return (
    <svg xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" strokeWidth={2} stroke="currentColor" style={{ width: '20px', height: '20px', color }}>
      <path strokeLinecap="round" strokeLinejoin="round" d="M9 12.75L11.25 15 15 9.75M21 12a9 9 0 11-18 0 9 9 0 0118 0z" />
    </svg>
  );
}

function ErrorIcon({ color }: { color: string }) {
  return (
    <svg xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" strokeWidth={2} stroke="currentColor" style={{ width: '20px', height: '20px', color }}>
      <path strokeLinecap="round" strokeLinejoin="round" d="M12 9v3.75m9-.75a9 9 0 11-18 0 9 9 0 0118 0zm-9 3.75h.008v.008H12v-.008z" />
    </svg>
  );
}

function WarningIcon({ color }: { color: string }) {
  return (
    <svg xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" strokeWidth={2} stroke="currentColor" style={{ width: '20px', height: '20px', color }}>
      <path strokeLinecap="round" strokeLinejoin="round" d="M12 9v3.75m-9.303 3.376c-.866 1.5.217 3.374 1.948 3.374h14.71c1.73 0 2.813-1.874 1.948-3.374L13.949 3.378c-.866-1.5-3.032-1.5-3.898 0L2.697 16.126zM12 15.75h.007v.008H12v-.008z" />
    </svg>
  );
}

function InfoIcon({ color }: { color: string }) {
  return (
    <svg xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" strokeWidth={2} stroke="currentColor" style={{ width: '20px', height: '20px', color }}>
      <path strokeLinecap="round" strokeLinejoin="round" d="M11.25 11.25l.041-.02a.75.75 0 011.063.852l-.708 2.836a.75.75 0 001.063.853l.041-.021M21 12a9 9 0 11-18 0 9 9 0 0118 0zm-9-3.75h.008v.008H12V8.25z" />
    </svg>
  );
}

function getToastIcon(type: ToastType) {
  const color = toastTypeStyles[type]?.iconColor ?? toastTypeStyles.info!.iconColor;
  switch (type) {
    case 'success':
      return <SuccessIcon color={color} />;
    case 'error':
      return <ErrorIcon color={color} />;
    case 'warning':
      return <WarningIcon color={color} />;
    case 'info':
    default:
      return <InfoIcon color={color} />;
  }
}

export type ToastType = 'success' | 'error' | 'warning' | 'info';

export interface ToastAction {
  label: string;
  onClick: () => void;
}

export interface Toast {
  id: string;
  /** Changes whenever a deduped toast is replaced, without changing its DOM identity. */
  lifecycle: number;
  type: ToastType;
  title?: string | undefined;
  message: string;
  duration?: number | undefined;
  dismissible?: boolean | undefined;
  action?: ToastAction | undefined;
  /** Stable operation key used to collapse repeated refresh/background errors. */
  dedupeKey?: string | undefined;
}

export interface ToastOptions {
  type?: ToastType;
  title?: string;
  duration?: number;
  dismissible?: boolean;
  action?: ToastAction;
  /** Optional stable key; only one visible toast is kept for a key. */
  dedupeKey?: string;
  /** Alias accepted by callers that use the shorter name. */
  key?: string;
}

const MAX_VISIBLE_TOASTS = 5;
let nextToastLifecycle = 0;

/**
 * Add a toast while treating only an explicit, non-empty key as a request to
 * replace an existing toast. Missing keys intentionally remain unique; API
 * failures provide correlation IDs unless a caller deliberately supplies a
 * stable operation key.
 */
function enqueueToast(previous: Toast[], nextToast: Toast): Toast[] {
  const key = nextToast.dedupeKey;
  if (key) {
    const existingIndex = previous.findIndex((toast) => toast.dedupeKey === key);
    if (existingIndex >= 0) {
      const next = [...previous];
      const replacement = { ...nextToast, id: previous[existingIndex]!.id };
      // Replacement is a fresh notification: keep its DOM identity for
      // accessibility, but move it to the end so recency is visible when the
      // cap is full and restart its lifecycle through the new counter.
      next.splice(existingIndex, 1);
      next.push(replacement);
      return next.slice(-MAX_VISIBLE_TOASTS);
    }
  }
  return [...previous, nextToast].slice(-MAX_VISIBLE_TOASTS);
}

// Toast Context for provider pattern
interface ToastContextValue {
  toasts: Toast[];
  addToast: (message: string, options?: ToastOptions) => string;
  removeToast: (id: string) => void;
  clearToasts: () => void;
}

const ToastContext = createContext<ToastContextValue | null>(null);

// Singleton store for imperative API
let globalAddToast: ((message: string, options?: ToastOptions) => string) | null = null;

/**
 * Imperative toast API - can be called from anywhere
 */
export const toast = {
  show: (message: string, options?: ToastOptions) => {
    if (globalAddToast) {
      return globalAddToast(message, options);
    }
    console.warn('Toast provider not mounted');
    return '';
  },
  success: (message: string, options?: Omit<ToastOptions, 'type'>) => {
    return toast.show(message, { ...options, type: 'success' });
  },
  error: (message: string, options?: Omit<ToastOptions, 'type'>) => {
    return toast.show(message, { ...options, type: 'error' });
  },
  warning: (message: string, options?: Omit<ToastOptions, 'type'>) => {
    return toast.show(message, { ...options, type: 'warning' });
  },
  info: (message: string, options?: Omit<ToastOptions, 'type'>) => {
    return toast.show(message, { ...options, type: 'info' });
  },
};

/**
 * Toast Provider - wrap your app with this
 */
export function ToastProvider({ children }: { children: ReactNode }) {
  const [toasts, setToasts] = useState<Toast[]>([]);
  const toastsRef = useRef<Toast[]>([]);
  const toastIdsByKeyRef = useRef(new Map<string, string>());

  const addToast = useCallback((message: string, options: ToastOptions = {}) => {
    const key = options.dedupeKey ?? options.key;
    const existing = key ? toastsRef.current.find((toast) => toast.dedupeKey === key) : undefined;
    const id = existing?.id ?? (key ? toastIdsByKeyRef.current.get(key) : undefined) ?? `toast-${Date.now()}-${Math.random().toString(36).slice(2, 9)}`;
    if (key) toastIdsByKeyRef.current.set(key, id);
    const newToast: Toast = {
      id,
      lifecycle: ++nextToastLifecycle,
      type: options.type ?? 'info',
      title: options.title,
      message,
      duration: options.duration ?? 5000,
      dismissible: options.dismissible ?? true,
      action: options.action,
      dedupeKey: key,
    };

    setToasts((prev) => {
      const next = enqueueToast(prev, newToast);
      toastsRef.current = next;
      // A capped list can evict a keyed toast. Do not retain its old ID in
      // the key index: a later operation should receive a new visible ID.
      for (const [knownKey, knownId] of toastIdsByKeyRef.current) {
        if (!next.some(toast => toast.dedupeKey === knownKey && toast.id === knownId)) {
          toastIdsByKeyRef.current.delete(knownKey);
        }
      }
      return next;
    });
    return id;
  }, []);

  const removeToast = useCallback((id: string) => {
    setToasts((prev) => {
      const next = prev.filter((t) => t.id !== id);
      toastsRef.current = next;
      for (const [key, toastId] of toastIdsByKeyRef.current) if (toastId === id) toastIdsByKeyRef.current.delete(key);
      return next;
    });
  }, []);

  const clearToasts = useCallback(() => {
    toastsRef.current = [];
    toastIdsByKeyRef.current.clear();
    setToasts([]);
  }, []);

  // Register global API
  useEffect(() => {
    globalAddToast = addToast;
    return () => {
      globalAddToast = null;
    };
  }, [addToast]);

  return (
    <ToastContext.Provider value={{ toasts, addToast, removeToast, clearToasts }}>
      {children}
      <ToastContainer toasts={toasts} onDismiss={removeToast} />
    </ToastContext.Provider>
  );
}

/**
 * Hook to use toast context
 */
export function useToast() {
  const context = useContext(ToastContext);
  if (!context) {
    throw new Error('useToast must be used within a ToastProvider');
  }
  return context;
}

// Styles for ToastItem
const toastItemBaseStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'flex-start',
  gap: '12px',
  padding: '16px',
  borderRadius: '8px',
  borderWidth: '1px',
  borderStyle: 'solid',
  boxShadow: '0 10px 15px -3px rgba(0, 0, 0, 0.1), 0 4px 6px -2px rgba(0, 0, 0, 0.05)',
};

const iconContainerStyle: CSSProperties = {
  flexShrink: 0,
  marginTop: '2px',
};

const contentContainerStyle: CSSProperties = {
  flex: 1,
  minWidth: 0,
};

const titleStyle: CSSProperties = {
  fontWeight: 500,
  fontSize: '14px',
  margin: 0,
};

const messageStyle: CSSProperties = {
  fontSize: '14px',
  margin: 0,
};

const actionButtonStyle: CSSProperties = {
  marginTop: '8px',
  fontSize: '14px',
  fontWeight: 500,
  textDecoration: 'underline',
  background: 'none',
  border: 'none',
  padding: 0,
  cursor: 'pointer',
  transition: 'text-decoration 150ms',
};

const dismissButtonStyle: CSSProperties = {
  flexShrink: 0,
  padding: '4px',
  borderRadius: '4px',
  background: 'none',
  border: 'none',
  cursor: 'pointer',
  transition: 'background-color 150ms',
};

/**
 * Individual Toast component
 */
function ToastItem({
  toast: toastData,
  onDismiss,
}: {
  toast: Toast;
  onDismiss: (id: string) => void;
}) {
  const [isExiting, setIsExiting] = useState(false);
  const typeStyle = toastTypeStyles[toastData.type] ?? toastTypeStyles.info!;

  // Auto-dismiss timer
  useEffect(() => {
    setIsExiting(false);
    if (toastData.duration && toastData.duration > 0) {
      const timer = setTimeout(() => {
        setIsExiting(true);
      }, toastData.duration);

      return () => clearTimeout(timer);
    }
  }, [toastData.duration, toastData.lifecycle]);

  // Handle exit animation
  useEffect(() => {
    if (isExiting) {
      const timer = setTimeout(() => {
        onDismiss(toastData.id);
      }, 200);
      return () => clearTimeout(timer);
    }
  }, [isExiting, onDismiss, toastData.id, toastData.lifecycle]);

  const handleDismiss = () => {
    setIsExiting(true);
  };

  const toastStyle: CSSProperties = {
    ...toastItemBaseStyle,
    backgroundColor: typeStyle.bg,
    borderColor: typeStyle.border,
    color: typeStyle.text,
    opacity: isExiting ? 0 : 1,
    transform: isExiting ? 'translateX(100%)' : 'translateX(0)',
    transition: 'opacity 200ms, transform 200ms',
  };

  return (
    <div style={toastStyle} role="alert">
      {/* Icon */}
      <div style={iconContainerStyle}>{getToastIcon(toastData.type)}</div>

      {/* Content */}
      <div style={contentContainerStyle}>
        {toastData.title && (
          <p style={titleStyle}>{toastData.title}</p>
        )}
        <p style={{
          ...messageStyle,
          marginTop: toastData.title ? '4px' : 0,
          opacity: toastData.title ? 0.9 : 1,
        }}>
          {toastData.message}
        </p>
        {toastData.action && (
          <button
            type="button"
            onClick={() => {
              toastData.action?.onClick();
              handleDismiss();
            }}
            style={actionButtonStyle}
            onMouseEnter={(e) => {
              e.currentTarget.style.textDecoration = 'none';
            }}
            onMouseLeave={(e) => {
              e.currentTarget.style.textDecoration = 'underline';
            }}
          >
            {toastData.action.label}
          </button>
        )}
      </div>

      {/* Dismiss button */}
      {toastData.dismissible && (
        <button
          type="button"
          onClick={handleDismiss}
          style={dismissButtonStyle}
          onMouseEnter={(e) => {
            e.currentTarget.style.backgroundColor = 'rgba(0, 0, 0, 0.1)';
          }}
          onMouseLeave={(e) => {
            e.currentTarget.style.backgroundColor = 'transparent';
          }}
          aria-label="Dismiss"
        >
          <svg
            xmlns="http://www.w3.org/2000/svg"
            fill="none"
            viewBox="0 0 24 24"
            strokeWidth={2}
            stroke="currentColor"
            style={{ width: '16px', height: '16px' }}
          >
            <path strokeLinecap="round" strokeLinejoin="round" d="M6 18L18 6M6 6l12 12" />
          </svg>
        </button>
      )}
    </div>
  );
}

// Styles for ToastContainer
const containerStyle: CSSProperties = {
  position: 'fixed',
  top: '16px',
  right: '16px',
  zIndex: 9999,
  display: 'flex',
  flexDirection: 'column',
  gap: '8px',
  maxWidth: '384px',
  width: '100%',
  pointerEvents: 'none',
};

const toastWrapperStyle: CSSProperties = {
  pointerEvents: 'auto',
};

/**
 * Toast Container - renders all toasts in a portal
 */
function ToastContainer({
  toasts,
  onDismiss,
}: {
  toasts: Toast[];
  onDismiss: (id: string) => void;
}) {
  if (toasts.length === 0) return null;

  return createPortal(
    <div
      style={containerStyle}
      aria-live="polite"
      aria-atomic="true"
    >
      {toasts.map((t) => (
        <div key={t.id} style={toastWrapperStyle}>
          <ToastItem toast={t} onDismiss={onDismiss} />
        </div>
      ))}
    </div>,
    document.body
  );
}

export default toast;
