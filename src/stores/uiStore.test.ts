import { beforeEach, describe, expect, it } from 'vitest';
import { useUIStore } from './uiStore';

const initialState = { ...useUIStore.getState() };

const persistedState = () => {
  const raw = localStorage.getItem('housecat-ui');
  if (!raw) return null;
  return (JSON.parse(raw) as { state: Record<string, unknown> }).state;
};

describe('ui store', () => {
  beforeEach(() => {
    useUIStore.setState({ ...initialState });
    localStorage.removeItem('housecat-ui');
  });

  it('bumps rightPanelRequestId on every explicit panel request, even repeats', () => {
    useUIStore.setState({ rightPanelOpen: false });
    const store = useUIStore.getState();
    store.setActiveRightPanel('qa');
    expect(useUIStore.getState().activeRightPanel).toBe('qa');
    expect(useUIStore.getState().rightPanelOpen).toBe(true);
    expect(useUIStore.getState().rightPanelRequestId).toBe(1);

    store.setActiveRightPanel('qa');
    expect(useUIStore.getState().rightPanelRequestId).toBe(2);
  });

  it('openConcordanceSearch reveals the tm panel on the concordance tab', () => {
    useUIStore.setState({ rightPanelOpen: false, tmPanelTab: 'matches', activeRightPanel: 'chat' });
    useUIStore.getState().openConcordanceSearch();
    const state = useUIStore.getState();
    expect(state.activeRightPanel).toBe('tm');
    expect(state.rightPanelOpen).toBe(true);
    expect(state.tmPanelTab).toBe('concordance');
  });

  it('toggles panel collapse and reports it', () => {
    expect(useUIStore.getState().isPanelCollapsed('qa')).toBe(false);
    useUIStore.getState().togglePanelCollapsed('qa');
    expect(useUIStore.getState().isPanelCollapsed('qa')).toBe(true);
    expect(useUIStore.getState().isPanelCollapsed('tm')).toBe(false);
  });

  it('recordCommandUse deduplicates, orders most-recent-first, and caps at eight', () => {
    const store = useUIStore.getState();
    for (const id of ['a', 'b', 'c']) store.recordCommandUse(id);
    expect(useUIStore.getState().recentCommandIds).toEqual(['c', 'b', 'a']);
    store.recordCommandUse('a');
    expect(useUIStore.getState().recentCommandIds).toEqual(['a', 'c', 'b']);

    for (let i = 0; i < 12; i++) store.recordCommandUse(`cmd-${i}`);
    const recent = useUIStore.getState().recentCommandIds;
    expect(recent).toHaveLength(8);
    expect(recent[0]).toBe('cmd-11');
    expect(recent).not.toContain('a');
  });

  it('notifyCheckpointCreated bumps the revision counter', () => {
    useUIStore.getState().notifyCheckpointCreated();
    useUIStore.getState().notifyCheckpointCreated();
    expect(useUIStore.getState().checkpointRevision).toBe(2);
  });

  it('manages notifications with unique ids', () => {
    const store = useUIStore.getState();
    store.addNotification({ type: 'success', title: 'Saved' });
    store.addNotification({ type: 'error', title: 'Failed' });
    const [first, second] = useUIStore.getState().notifications;
    expect(first?.id).not.toBe(second?.id);
    expect(useUIStore.getState().notifications).toHaveLength(2);

    useUIStore.getState().removeNotification(first!.id);
    expect(useUIStore.getState().notifications.map(n => n.title)).toEqual(['Failed']);

    useUIStore.getState().clearNotifications();
    expect(useUIStore.getState().notifications).toEqual([]);
  });

  it('remembers the last search for repeat searches', () => {
    const search = {
      query: 'bonjour',
      scope: 'target' as const,
      useRegex: false,
      caseSensitive: true,
      wholeWord: false,
    };
    useUIStore.getState().setLastSearch(search);
    expect(useUIStore.getState().getLastSearch()).toEqual(search);
  });

  it('persists only the whitelisted view preferences', () => {
    useUIStore.getState().setTheme('light');
    useUIStore.getState().openSettingsModal();
    useUIStore.getState().addNotification({ type: 'info', title: 'transient' });

    const persisted = persistedState();
    expect(persisted).not.toBeNull();
    expect(persisted).toMatchObject({ theme: 'light' });
    for (const key of [
      'settingsModalOpen',
      'currentView',
      'notifications',
      'checkpointRevision',
      'lastSearch',
    ]) {
      expect(persisted).not.toHaveProperty(key);
    }
  });
});
