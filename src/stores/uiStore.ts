/**
 * UI Store
 * 
 * Manages UI state including current view, modals, panels,
 * and other transient UI state.
 */

import { create } from 'zustand';
import { devtools, persist } from 'zustand/middleware';
import type { Theme } from '../types';

type ViewType =
  | 'context'
  | 'editor'
  | 'project-settings'
  | 'tm'
  | 'glossary'
  | 'characters'
  | 'voice'
  | 'prompts'
  | 'git'
  | 'qa';

type PanelType = 'tm' | 'glossary' | 'qa' | 'mt' | 'notes' | 'chat';
type TmPanelTab = 'matches' | 'concordance';

/** Track which panels have their content collapsed (header only) */
type CollapsedPanels = Record<PanelType, boolean>;

interface ExportFileContext {
  fileId: string;
  filename: string;
}

/** Stored search options for repeat search */
interface LastSearch {
  query: string;
  scope: 'both' | 'source' | 'target';
  useRegex: boolean;
  caseSensitive: boolean;
  wholeWord: boolean;
}

interface UIState {
  // Navigation
  currentView: ViewType;
  
  // Theme
  theme: Theme;
  
  // Panels
  leftPanelOpen: boolean;
  leftPanelWidth: number;
  rightPanelOpen: boolean;
  rightPanelWidth: number;
  activeRightPanel: PanelType;
  rightPanelRequestId: number;
  tmPanelTab: TmPanelTab;
  collapsedPanels: CollapsedPanels;
  
  // Last search for F3 repeat
  lastSearch: LastSearch | null;
  
  // Modals
  settingsModalOpen: boolean;
  newProjectModalOpen: boolean;
  importFileModalOpen: boolean;
  exportFileModalOpen: boolean;
  exportFileContext: ExportFileContext | null;
  newTmModalOpen: boolean;
  newGlossaryModalOpen: boolean;
  addGlossaryTermModalOpen: boolean;
  checkpointModalOpen: boolean;
  propagationModalOpen: boolean;
  phaseBoundaryModalOpen: boolean;
  jumpToSegmentModalOpen: boolean;
  searchSegmentModalOpen: boolean;
  batchQaModalOpen: boolean;
  statisticsModalOpen: boolean;
  pretranslateModalOpen: boolean;
  findReplaceModalOpen: boolean;
  keyboardShortcutsModalOpen: boolean;
  batchTranslationModalOpen: boolean;
  batchTranslationSelectedIds: string[];
  
  // Editor UI state
  showSourcePreview: boolean;
  showTargetPreview: boolean;
  splitViewHorizontal: boolean;
  
  // Notifications
  notifications: Notification[];
  
  // Actions
  setCurrentView: (view: ViewType) => void;
  setTheme: (theme: Theme) => void;
  
  // Panel actions
  toggleLeftPanel: () => void;
  setLeftPanelWidth: (width: number) => void;
  toggleRightPanel: () => void;
  setRightPanelWidth: (width: number) => void;
  setActiveRightPanel: (panel: PanelType) => void;
  setTmPanelTab: (tab: TmPanelTab) => void;
  openConcordanceSearch: () => void;
  togglePanelCollapsed: (panel: PanelType) => void;
  isPanelCollapsed: (panel: PanelType) => boolean;
  
  // Modal actions
  openSettingsModal: () => void;
  closeSettingsModal: () => void;
  openNewProjectModal: () => void;
  closeNewProjectModal: () => void;
  openImportFileModal: () => void;
  closeImportFileModal: () => void;
  openExportFileModal: (fileId: string, filename: string) => void;
  closeExportFileModal: () => void;
  openNewTmModal: () => void;
  closeNewTmModal: () => void;
  openNewGlossaryModal: () => void;
  closeNewGlossaryModal: () => void;
  openAddGlossaryTermModal: () => void;
  closeAddGlossaryTermModal: () => void;
  openCheckpointModal: () => void;
  closeCheckpointModal: () => void;
  openPropagationModal: () => void;
  closePropagationModal: () => void;
  openPhaseBoundaryModal: () => void;
  closePhaseBoundaryModal: () => void;
  openJumpToSegmentModal: () => void;
  closeJumpToSegmentModal: () => void;
  openSearchSegmentModal: () => void;
  closeSearchSegmentModal: () => void;
  openBatchQaModal: () => void;
  closeBatchQaModal: () => void;
  openStatisticsModal: () => void;
  closeStatisticsModal: () => void;
  openPretranslateModal: () => void;
  closePretranslateModal: () => void;
  openFindReplaceModal: () => void;
  closeFindReplaceModal: () => void;
  openKeyboardShortcutsModal: () => void;
  closeKeyboardShortcutsModal: () => void;
  openBatchTranslationModal: (selectedIds?: string[]) => void;
  closeBatchTranslationModal: () => void;

  // Editor UI actions
  toggleSourcePreview: () => void;
  toggleTargetPreview: () => void;
  toggleSplitViewOrientation: () => void;
  
  // Search actions
  setLastSearch: (search: LastSearch) => void;
  getLastSearch: () => LastSearch | null;
  
  // Notification actions
  addNotification: (notification: Omit<Notification, 'id'>) => void;
  removeNotification: (id: string) => void;
  clearNotifications: () => void;
}

interface Notification {
  id: string;
  type: 'success' | 'error' | 'warning' | 'info';
  title: string;
  message?: string;
  duration?: number;
}

export const useUIStore = create<UIState>()(
  devtools(
    persist(
      (set, get) => ({
        // Initial state
        currentView: 'editor',
        theme: 'dark',
        
        leftPanelOpen: true,
        leftPanelWidth: 240,
        rightPanelOpen: true,
        rightPanelWidth: 320,
        activeRightPanel: 'tm',
        rightPanelRequestId: 0,
        tmPanelTab: 'matches' as TmPanelTab,
        collapsedPanels: {
          tm: false,
          glossary: false,
          qa: false,
          mt: false,
          notes: false,
          chat: false,
        } as CollapsedPanels,
        
        lastSearch: null,
        
        settingsModalOpen: false,
        newProjectModalOpen: false,
        importFileModalOpen: false,
        exportFileModalOpen: false,
        exportFileContext: null,
        newTmModalOpen: false,
        newGlossaryModalOpen: false,
        addGlossaryTermModalOpen: false,
        checkpointModalOpen: false,
        propagationModalOpen: false,
        phaseBoundaryModalOpen: false,
        jumpToSegmentModalOpen: false,
        searchSegmentModalOpen: false,
        batchQaModalOpen: false,
        statisticsModalOpen: false,
        pretranslateModalOpen: false,
        findReplaceModalOpen: false,
        keyboardShortcutsModalOpen: false,
        batchTranslationModalOpen: false,
        batchTranslationSelectedIds: [],
        
        showSourcePreview: true,
        showTargetPreview: true,
        splitViewHorizontal: false,
        
        notifications: [],

        // Navigation
        setCurrentView: (view) => set({ currentView: view }),
        setTheme: (theme) => set({ theme }),

        // Panel actions
        toggleLeftPanel: () => set((state) => ({ leftPanelOpen: !state.leftPanelOpen })),
        setLeftPanelWidth: (width) => set({ leftPanelWidth: width }),
        toggleRightPanel: () => set((state) => ({ rightPanelOpen: !state.rightPanelOpen })),
        setRightPanelWidth: (width) => set({ rightPanelWidth: width }),
        setActiveRightPanel: (panel) => set(state => ({ activeRightPanel: panel, rightPanelOpen: true, rightPanelRequestId: state.rightPanelRequestId + 1 })),
        setTmPanelTab: (tab) => set({ tmPanelTab: tab }),
        openConcordanceSearch: () => set(state => ({
          activeRightPanel: 'tm',
          rightPanelRequestId: state.rightPanelRequestId + 1,
          rightPanelOpen: true,
          tmPanelTab: 'concordance'
        })),
        togglePanelCollapsed: (panel: PanelType) => set((state) => ({
          collapsedPanels: {
            ...state.collapsedPanels,
            [panel]: !state.collapsedPanels[panel],
          },
        })),
        isPanelCollapsed: (panel: PanelType) => get().collapsedPanels[panel],

        // Modal actions
        openSettingsModal: () => set({ settingsModalOpen: true }),
        closeSettingsModal: () => set({ settingsModalOpen: false }),
        openNewProjectModal: () => set({ newProjectModalOpen: true }),
        closeNewProjectModal: () => set({ newProjectModalOpen: false }),
        openImportFileModal: () => set({ importFileModalOpen: true }),
        closeImportFileModal: () => set({ importFileModalOpen: false }),
        openExportFileModal: (fileId: string, filename: string) => set({ 
          exportFileModalOpen: true, 
          exportFileContext: { fileId, filename } 
        }),
        closeExportFileModal: () => set({ exportFileModalOpen: false, exportFileContext: null }),
        openNewTmModal: () => set({ newTmModalOpen: true }),
        closeNewTmModal: () => set({ newTmModalOpen: false }),
        openNewGlossaryModal: () => set({ newGlossaryModalOpen: true }),
        closeNewGlossaryModal: () => set({ newGlossaryModalOpen: false }),
        openAddGlossaryTermModal: () => set({ addGlossaryTermModalOpen: true }),
        closeAddGlossaryTermModal: () => set({ addGlossaryTermModalOpen: false }),
        openCheckpointModal: () => set({ checkpointModalOpen: true }),
        closeCheckpointModal: () => set({ checkpointModalOpen: false }),
        openPropagationModal: () => set({ propagationModalOpen: true }),
        closePropagationModal: () => set({ propagationModalOpen: false }),
        // Marking a phase boundary restamps a range of segments, so the dialog
        // lives at view level rather than inside a virtualized row that could
        // unmount underneath it.
        openPhaseBoundaryModal: () => set({ phaseBoundaryModalOpen: true }),
        closePhaseBoundaryModal: () => set({ phaseBoundaryModalOpen: false }),
        openJumpToSegmentModal: () => set({ jumpToSegmentModalOpen: true }),
        closeJumpToSegmentModal: () => set({ jumpToSegmentModalOpen: false }),
        openSearchSegmentModal: () => set({ searchSegmentModalOpen: true }),
        closeSearchSegmentModal: () => set({ searchSegmentModalOpen: false }),
        openBatchQaModal: () => set({ batchQaModalOpen: true }),
        closeBatchQaModal: () => set({ batchQaModalOpen: false }),
        openStatisticsModal: () => set({ statisticsModalOpen: true }),
        closeStatisticsModal: () => set({ statisticsModalOpen: false }),
        openPretranslateModal: () => set({ pretranslateModalOpen: true }),
        closePretranslateModal: () => set({ pretranslateModalOpen: false }),
        openFindReplaceModal: () => set({ findReplaceModalOpen: true }),
        closeFindReplaceModal: () => set({ findReplaceModalOpen: false }),
        openKeyboardShortcutsModal: () => set({ keyboardShortcutsModalOpen: true }),
        closeKeyboardShortcutsModal: () => set({ keyboardShortcutsModalOpen: false }),
        openBatchTranslationModal: (selectedIds?: string[]) => set({
          batchTranslationModalOpen: true,
          batchTranslationSelectedIds: selectedIds || [],
        }),
        closeBatchTranslationModal: () => set({
          batchTranslationModalOpen: false,
          batchTranslationSelectedIds: [],
        }),

        // Editor UI actions
        toggleSourcePreview: () => set((state) => ({ showSourcePreview: !state.showSourcePreview })),
        toggleTargetPreview: () => set((state) => ({ showTargetPreview: !state.showTargetPreview })),
        toggleSplitViewOrientation: () => set((state) => ({ splitViewHorizontal: !state.splitViewHorizontal })),

        // Search actions
        setLastSearch: (search) => set({ lastSearch: search }),
        getLastSearch: () => get().lastSearch,

        // Notification actions
        addNotification: (notification) =>
          set((state) => ({
            notifications: [
              ...state.notifications,
              { ...notification, id: crypto.randomUUID() },
            ],
          })),
        removeNotification: (id) =>
          set((state) => ({
            notifications: state.notifications.filter((n) => n.id !== id),
          })),
        clearNotifications: () => set({ notifications: [] }),
      }),
      {
        name: 'housecat-ui',
        partialize: (state) => ({
          theme: state.theme,
          leftPanelOpen: state.leftPanelOpen,
          leftPanelWidth: state.leftPanelWidth,
          rightPanelOpen: state.rightPanelOpen,
          rightPanelWidth: state.rightPanelWidth,
          activeRightPanel: state.activeRightPanel,
          collapsedPanels: state.collapsedPanels,
          showSourcePreview: state.showSourcePreview,
          showTargetPreview: state.showTargetPreview,
          splitViewHorizontal: state.splitViewHorizontal,
        }),
      }
    ),
    { name: 'ui-store' }
  )
);
