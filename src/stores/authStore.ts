/**
 * Auth Store
 *
 * Manages authentication state for the app.
 * Works in both web dev mode and Tauri production.
 */

import { create } from 'zustand';
import { devtools } from 'zustand/middleware';
import { authApi, type AuthUser } from '../lib/authApi';
import { resetMtApiConfiguration } from './mtConfigStore';

interface AuthState {
  // State
  user: AuthUser | null;
  isAuthenticated: boolean;
  isLoading: boolean;
  error: string | null;

  // Actions
  login: (email: string, password: string) => Promise<void>;
  register: (email: string, password: string, name?: string) => Promise<void>;
  logout: () => void;
  checkAuth: () => Promise<void>;
  clearError: () => void;
}

export const useAuthStore = create<AuthState>()(
  devtools(
    (set) => ({
      // Initial state
      user: null,
      isAuthenticated: false,
      isLoading: true,
      error: null,

      // Login action
      login: async (email, password) => {
        set({ isLoading: true, error: null });
        try {
          const result = await authApi.login(email, password);
          set({
            user: result.user,
            isAuthenticated: true,
            isLoading: false,
            error: null,
          });
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Login failed',
            isLoading: false,
          });
          throw error;
        }
      },

      // Register action
      register: async (email, password, name) => {
        set({ isLoading: true, error: null });
        try {
          const result = await authApi.register(email, password, name);
          set({
            user: result.user,
            isAuthenticated: true,
            isLoading: false,
            error: null,
          });
        } catch (error) {
          set({
            error: error instanceof Error ? error.message : 'Registration failed',
            isLoading: false,
          });
          throw error;
        }
      },

      // Logout action
      logout: () => {
        authApi.logout();
        resetMtApiConfiguration();
        set({
          user: null,
          isAuthenticated: false,
          error: null,
        });
      },

      // Check if user is already authenticated (on app load)
      // For local-first usage, auto-authenticate. Cloud sync auth can be added later.
      checkAuth: async () => {
        // Auto-authenticate for local usage (no cloud auth required)
        set({
          user: {
            id: 'local-user',
            email: 'translator@local',
            name: 'Translator',
          },
          isAuthenticated: true,
          isLoading: false,
        });
      },

      // Clear error message
      clearError: () => {
        set({ error: null });
      },
    }),
    { name: 'auth-store' }
  )
);
