import { useEffect, useRef } from 'react';
import { useUIStore, type Notification } from '../../stores/uiStore';

/** Renders notifications published by UI-owned flows (modals and stores). */
export function StoreNotifications() {
  const notifications = useUIStore((state) => state.notifications);
  const removeNotification = useUIStore((state) => state.removeNotification);
  const timerIdsRef = useRef(new Map<string, number>());

  useEffect(() => {
    const visibleIds = new Set(notifications.map(notification => notification.id));
    for (const [id, timer] of timerIdsRef.current) {
      if (!visibleIds.has(id)) {
        window.clearTimeout(timer);
        timerIdsRef.current.delete(id);
      }
    }
    for (const notification of notifications) {
      if (notification.duration === 0 || timerIdsRef.current.has(notification.id)) continue;
      const timer = window.setTimeout(() => {
        timerIdsRef.current.delete(notification.id);
        removeNotification(notification.id);
      }, notification.duration ?? 5000);
      timerIdsRef.current.set(notification.id, timer);
    }
  }, [notifications, removeNotification]);

  useEffect(() => () => {
    for (const timer of timerIdsRef.current.values()) window.clearTimeout(timer);
    timerIdsRef.current.clear();
  }, []);

  if (notifications.length === 0) return null;
  return (
    <div
      aria-live="polite"
      aria-atomic="true"
      style={{ position: 'fixed', top: 16, right: 16, zIndex: 9998, display: 'grid', gap: 8, width: 'min(384px, calc(100vw - 32px))' }}
    >
      {notifications.map((notification: Notification) => (
        <div
          key={notification.id}
          role="alert"
          style={{ padding: 16, borderRadius: 8, border: `1px solid var(--hc-${notification.type}, #4285f4)`, background: 'var(--hc-bg-card)', color: 'var(--hc-text)', boxShadow: '0 10px 24px rgba(0,0,0,.2)' }}
        >
          <div style={{ fontWeight: 600 }}>{notification.title}</div>
          {notification.message && <div style={{ marginTop: 4 }}>{notification.message}</div>}
          <button type="button" aria-label="Dismiss" onClick={() => removeNotification(notification.id)} style={{ float: 'right', marginTop: -24, background: 'none', border: 0, cursor: 'pointer', color: 'inherit' }}>×</button>
        </div>
      ))}
    </div>
  );
}
