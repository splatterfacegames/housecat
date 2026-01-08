/**
 * Toast Component & Toast Manager
 * 
 * A notification system with multiple toast types and auto-dismiss.
 * Uses a singleton store pattern for easy access from anywhere.
 */

import { useEffect, useState, useCallback, createContext, useContext, type ReactNode } from 'react';
import { createPortal } from 'react-dom';

// Toast types and their styles
const toastTypes = {
  success: {
    bg: 'bg-success-container',
    border: 'border-success',
    text: 'text-success-onContainer',
    icon: (
      <svg xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" strokeWidth={2} stroke="currentColor" className="w-5 h-5 text-success">
        <path strokeLinecap="round" strokeLinejoin="round" d="M9 12.75L11.25 15 15 9.75M21 12a9 9 0 11-18 0 9 9 0 0118 0z" />
      </svg>
    ),
  },
  error: {
    bg: 'bg-error-container',
    border: 'border-error',
    text: 'text-error-onContainer',
    icon: (
      <svg xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" strokeWidth={2} stroke="currentColor" className="w-5 h-5 text-error">
        <path strokeLinecap="round" strokeLinejoin="round" d="M12 9v3.75m9-.75a9 9 0 11-18 0 9 9 0 0118 0zm-9 3.75h.008v.008H12v-.008z" />
      </svg>
    ),
  },
  warning: {
    bg: 'bg-warning-container',
    border: 'border-warning',
    text: 'text-warning-onContainer',
    icon: (
      <svg xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" strokeWidth={2} stroke="currentColor" className="w-5 h-5 text-warning">
        <path strokeLinecap="round" strokeLinejoin="round" d="M12 9v3.75m-9.303 3.376c-.866 1.5.217 3.374 1.948 3.374h14.71c1.73 0 2.813-1.874 1.948-3.374L13.949 3.378c-.866-1.5-3.032-1.5-3.898 0L2.697 16.126zM12 15.75h.007v.008H12v-.008z" />
      </svg>
    ),
  },
  info: {
    bg: 'bg-info-container',
    border: 'border-info',
    text: 'text-info-onContainer',
    icon: (
      <svg xmlns="http://www.w3.org/2000/svg" fill="none" viewBox="0 0 24 24" strokeWidth={2} stroke="currentColor" className="w-5 h-5 text-info">
        <path strokeLinecap="round" strokeLinejoin="round" d="M11.25 11.25l.041-.02a.75.75 0 011.063.852l-.708 2.836a.75.75 0 001.063.853l.041-.021M21 12a9 9 0 11-18 0 9 9 0 0118 0zm-9-3.75h.008v.008H12V8.25z" />
      </svg>
    ),
  },
} as const;

export type ToastType = keyof typeof toastTypes;

export interface ToastAction {
  label: string;
  onClick: () => void;
}

export interface Toast {
  id: string;
  type: ToastType;
  title?: string | undefined;
  message: string;
  duration?: number | undefined;
  dismissible?: boolean | undefined;
  action?: ToastAction | undefined;
}

export interface ToastOptions {
  type?: ToastType;
  title?: string;
  duration?: number;
  dismissible?: boolean;
  action?: ToastAction;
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

  const addToast = useCallback((message: string, options: ToastOptions = {}) => {
    const id = `toast-${Date.now()}-${Math.random().toString(36).slice(2, 9)}`;
    const newToast: Toast = {
      id,
      type: options.type ?? 'info',
      title: options.title,
      message,
      duration: options.duration ?? 5000,
      dismissible: options.dismissible ?? true,
      action: options.action,
    };

    setToasts((prev) => [...prev, newToast]);
    return id;
  }, []);

  const removeToast = useCallback((id: string) => {
    setToasts((prev) => prev.filter((t) => t.id !== id));
  }, []);

  const clearToasts = useCallback(() => {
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
  const { bg, border, text, icon } = toastTypes[toastData.type];

  // Auto-dismiss timer
  useEffect(() => {
    if (toastData.duration && toastData.duration > 0) {
      const timer = setTimeout(() => {
        setIsExiting(true);
      }, toastData.duration);

      return () => clearTimeout(timer);
    }
  }, [toastData.duration]);

  // Handle exit animation
  useEffect(() => {
    if (isExiting) {
      const timer = setTimeout(() => {
        onDismiss(toastData.id);
      }, 200);
      return () => clearTimeout(timer);
    }
  }, [isExiting, onDismiss, toastData.id]);

  const handleDismiss = () => {
    setIsExiting(true);
  };

  return (
    <div
      className={`
        flex items-start gap-3 p-4 rounded-lg border shadow-lg
        ${bg} ${border} ${text}
        ${isExiting 
          ? 'animate-out fade-out slide-out-to-right duration-200' 
          : 'animate-in fade-in slide-in-from-right duration-300'
        }
      `}
      role="alert"
    >
      {/* Icon */}
      <div className="shrink-0 mt-0.5">{icon}</div>

      {/* Content */}
      <div className="flex-1 min-w-0">
        {toastData.title && (
          <p className="font-medium text-sm">{toastData.title}</p>
        )}
        <p className={`text-sm ${toastData.title ? 'mt-1 opacity-90' : ''}`}>
          {toastData.message}
        </p>
        {toastData.action && (
          <button
            type="button"
            onClick={() => {
              toastData.action?.onClick();
              handleDismiss();
            }}
            className="mt-2 text-sm font-medium underline hover:no-underline transition-all"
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
          className="shrink-0 p-1 rounded hover:bg-black/10 transition-colors"
          aria-label="Dismiss"
        >
          <svg
            xmlns="http://www.w3.org/2000/svg"
            fill="none"
            viewBox="0 0 24 24"
            strokeWidth={2}
            stroke="currentColor"
            className="w-4 h-4"
          >
            <path strokeLinecap="round" strokeLinejoin="round" d="M6 18L18 6M6 6l12 12" />
          </svg>
        </button>
      )}
    </div>
  );
}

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
      className="fixed top-4 right-4 z-toast flex flex-col gap-2 max-w-sm w-full pointer-events-none"
      aria-live="polite"
      aria-atomic="true"
    >
      {toasts.map((t) => (
        <div key={t.id} className="pointer-events-auto">
          <ToastItem toast={t} onDismiss={onDismiss} />
        </div>
      ))}
    </div>,
    document.body
  );
}

export default toast;
