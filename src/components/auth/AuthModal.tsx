/**
 * Auth Modal
 *
 * Clean Atlassian-style login/register modal.
 */

import { useState } from 'react';
import { useAuthStore } from '../../stores/authStore';

// Shared styles
const labelStyle: React.CSSProperties = {
  display: 'block',
  fontSize: '12px',
  fontWeight: 600,
  color: 'var(--hc-text-subtle)',
  marginBottom: '8px',
  textTransform: 'uppercase',
  letterSpacing: '0.04em',
};

const inputStyle: React.CSSProperties = {
  width: '100%',
  padding: '8px 12px',
  fontSize: '14px',
  backgroundColor: 'var(--hc-n0)',
  border: '1px solid var(--hc-n40)',
  borderRadius: '3px',
  color: 'var(--hc-text)',
  outline: 'none',
};

export function AuthModal() {
  const [mode, setMode] = useState<'login' | 'register'>('login');
  const [email, setEmail] = useState('');
  const [password, setPassword] = useState('');
  const [name, setName] = useState('');

  const { login, register, error, isLoading, clearError } = useAuthStore();

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    clearError();

    try {
      if (mode === 'login') {
        await login(email, password);
      } else {
        await register(email, password, name || undefined);
      }
    } catch {
      // Error is handled in store
    }
  };

  const switchMode = () => {
    clearError();
    setMode(mode === 'login' ? 'register' : 'login');
  };

  return (
    <>
      {/* Backdrop / Full page background */}
      <div
        style={{
          position: 'fixed',
          inset: 0,
          backgroundColor: 'var(--hc-bg-page)',
          zIndex: 100,
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
        }}
      >
        {/* Modal */}
        <div
          style={{
            width: '100%',
            maxWidth: '384px',
            backgroundColor: 'var(--hc-bg-card)',
            borderRadius: '3px',
            boxShadow: '0 8px 16px -4px rgba(9, 30, 66, 0.25), 0 0 0 1px rgba(9, 30, 66, 0.08)',
          }}
        >
          {/* Logo */}
          <div
            style={{
              paddingTop: '40px',
              paddingBottom: '24px',
              textAlign: 'center',
            }}
          >
            <div
              style={{
                width: '48px',
                height: '48px',
                margin: '0 auto 16px',
                borderRadius: '4px',
                backgroundColor: 'var(--hc-primary)',
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
              }}
            >
              <svg
                style={{ width: '28px', height: '28px', color: 'white' }}
                fill="currentColor"
                viewBox="0 0 24 24"
              >
                <path d="M12 2L2 7l10 5 10-5-10-5zM2 17l10 5 10-5M2 12l10 5 10-5" />
              </svg>
            </div>
            <h1
              style={{
                fontSize: '20px',
                fontWeight: 600,
                color: 'var(--hc-text)',
                margin: 0,
              }}
            >
              {mode === 'login' ? 'Log in to HouseCat' : 'Sign up for HouseCat'}
            </h1>
          </div>

          {/* Form */}
          <form
            onSubmit={handleSubmit}
            style={{
              padding: '0 40px 40px',
            }}
          >
            {error && (
              <div
                style={{
                  marginBottom: '16px',
                  padding: '12px',
                  borderRadius: '3px',
                  fontSize: '14px',
                  backgroundColor: 'var(--hc-danger-subtle)',
                  color: 'var(--hc-red-700)',
                  border: '1px solid var(--hc-red-400)',
                }}
              >
                {error}
              </div>
            )}

            <div
              style={{
                display: 'flex',
                flexDirection: 'column',
                gap: '16px',
              }}
            >
              {mode === 'register' && (
                <div>
                  <label style={labelStyle}>Name</label>
                  <input
                    type="text"
                    value={name}
                    onChange={(e) => setName(e.target.value)}
                    placeholder="Enter your name"
                    style={inputStyle}
                  />
                </div>
              )}

              <div>
                <label style={labelStyle}>Email</label>
                <input
                  type="email"
                  value={email}
                  onChange={(e) => setEmail(e.target.value)}
                  placeholder="Enter email"
                  required
                  style={inputStyle}
                />
              </div>

              <div>
                <label style={labelStyle}>Password</label>
                <input
                  type="password"
                  value={password}
                  onChange={(e) => setPassword(e.target.value)}
                  placeholder="Enter password"
                  required
                  minLength={6}
                  style={inputStyle}
                />
              </div>
            </div>

            <button
              type="submit"
              disabled={isLoading}
              className="btn btn-primary"
              style={{
                width: '100%',
                marginTop: '24px',
                padding: '10px 16px',
                opacity: isLoading ? 0.5 : 1,
              }}
            >
              {isLoading
                ? 'Please wait...'
                : mode === 'login'
                ? 'Log in'
                : 'Sign up'}
            </button>

            <div
              style={{
                marginTop: '24px',
                paddingTop: '24px',
                textAlign: 'center',
                fontSize: '14px',
                borderTop: '1px solid var(--hc-border)',
              }}
            >
              <span style={{ color: 'var(--hc-text-subtle)' }}>
                {mode === 'login' ? "Don't have an account?" : 'Already have an account?'}{' '}
              </span>
              <button
                type="button"
                onClick={switchMode}
                style={{
                  fontWeight: 500,
                  color: 'var(--hc-text-link)',
                  background: 'none',
                  border: 'none',
                  cursor: 'pointer',
                  padding: 0,
                  textDecoration: 'none',
                }}
                onMouseEnter={(e) => {
                  e.currentTarget.style.textDecoration = 'underline';
                }}
                onMouseLeave={(e) => {
                  e.currentTarget.style.textDecoration = 'none';
                }}
              >
                {mode === 'login' ? 'Sign up' : 'Log in'}
              </button>
            </div>
          </form>
        </div>
      </div>
    </>
  );
}
