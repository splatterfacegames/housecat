/**
 * Auth API for HouseCat
 *
 * Web-compatible authentication that works in both:
 * - Browser dev mode (localStorage-based, for Chrome extension testing)
 * - Tauri production (can be extended for secure storage)
 *
 * For development, this uses localStorage to simulate auth state.
 * In production Tauri builds, this could be replaced with proper
 * secure storage via tauri-plugin-store.
 */

// Check if we're running in Tauri
const isTauri = () => {
  return '__TAURI__' in window || '__TAURI_INTERNALS__' in window;
};

// Storage keys
const TOKEN_KEY = 'housecat_auth_token';
const USER_KEY = 'housecat_auth_user';

// User type
export interface AuthUser {
  id: string;
  email: string;
  name?: string;
}

// Auth token management
let authToken: string | null = null;

export function setAuthToken(token: string | null): void {
  authToken = token;
  if (token) {
    localStorage.setItem(TOKEN_KEY, token);
  } else {
    localStorage.removeItem(TOKEN_KEY);
    localStorage.removeItem(USER_KEY);
  }
}

export function getAuthToken(): string | null {
  if (authToken) return authToken;
  authToken = localStorage.getItem(TOKEN_KEY);
  return authToken;
}

// Helper to generate a simple token (for dev mode)
function generateToken(): string {
  return 'dev_' + Math.random().toString(36).substring(2) + Date.now().toString(36);
}

// Helper to generate a user ID
function generateUserId(): string {
  return 'user_' + Math.random().toString(36).substring(2);
}

/**
 * Auth API
 *
 * In dev mode (browser), this simulates auth with localStorage.
 * Passwords are not actually verified - any password works.
 * This is intentional for easy testing with the Chrome extension.
 */
export const authApi = {
  /**
   * Register a new user
   * In dev mode, this just creates a new user in localStorage
   */
  register: async (
    email: string,
    _password: string,
    name?: string
  ): Promise<{ token: string; user: AuthUser }> => {
    // Simulate network delay
    await new Promise(resolve => setTimeout(resolve, 300));

    // Check if user already exists
    const existingUsers = JSON.parse(localStorage.getItem('housecat_users') || '{}');
    if (existingUsers[email]) {
      throw new Error('An account with this email already exists');
    }

    // Create new user
    const user: AuthUser = {
      id: generateUserId(),
      email,
      ...(name ? { name } : {}),
    };

    // Store user
    existingUsers[email] = { ...user, passwordHash: 'dev_mode' };
    localStorage.setItem('housecat_users', JSON.stringify(existingUsers));

    // Generate token
    const token = generateToken();
    setAuthToken(token);
    localStorage.setItem(USER_KEY, JSON.stringify(user));

    return { token, user };
  },

  /**
   * Login with email and password
   * In dev mode, any password works for existing users
   */
  login: async (
    email: string,
    _password: string
  ): Promise<{ token: string; user: AuthUser }> => {
    // Simulate network delay
    await new Promise(resolve => setTimeout(resolve, 300));

    // Check if user exists
    const existingUsers = JSON.parse(localStorage.getItem('housecat_users') || '{}');
    const userData = existingUsers[email];

    if (!userData) {
      throw new Error('Invalid email or password');
    }

    // Create user object (without password)
    const user: AuthUser = {
      id: userData.id,
      email: userData.email,
      name: userData.name,
    };

    // Generate token
    const token = generateToken();
    setAuthToken(token);
    localStorage.setItem(USER_KEY, JSON.stringify(user));

    return { token, user };
  },

  /**
   * Logout - clears auth state
   */
  logout: (): void => {
    setAuthToken(null);
  },

  /**
   * Get current authenticated user
   */
  getCurrentUser: async (): Promise<AuthUser> => {
    const token = getAuthToken();
    if (!token) {
      throw new Error('Not authenticated');
    }

    const userJson = localStorage.getItem(USER_KEY);
    if (!userJson) {
      throw new Error('Not authenticated');
    }

    return JSON.parse(userJson);
  },

  /**
   * Check if running in Tauri (for future Tauri-specific auth)
   */
  isTauriEnvironment: (): boolean => {
    return isTauri();
  },
};

export default authApi;
