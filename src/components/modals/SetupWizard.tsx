/**
 * Setup Wizard
 *
 * First-launch wizard to configure preferred languages.
 */

import { useState } from 'react';
import { useSettingsStore } from '../../stores/settingsStore';
import { ALL_LANGUAGES } from '../../types/settings';
import {
  Check as CheckIcon,
  Languages as TranslateIcon,
} from 'lucide-react';

export function SetupWizard() {
  const { saveSettings } = useSettingsStore();
  const [selectedLanguages, setSelectedLanguages] = useState<string[]>([]);
  const [isSaving, setIsSaving] = useState(false);

  const toggleLanguage = (code: string) => {
    setSelectedLanguages((prev) =>
      prev.includes(code)
        ? prev.filter((c) => c !== code)
        : [...prev, code]
    );
  };

  const handleComplete = async () => {
    if (selectedLanguages.length < 2) return;

    setIsSaving(true);
    try {
      await saveSettings({
        setup_completed: true,
        preferred_languages: selectedLanguages,
      });
    } catch (error) {
      console.error('Failed to save settings:', error);
    } finally {
      setIsSaving(false);
    }
  };

  const isValid = selectedLanguages.length >= 2;

  return (
    <div
      style={{
        position: 'fixed',
        inset: 0,
        backgroundColor: 'var(--hc-bg)',
        zIndex: 200,
        display: 'flex',
        flexDirection: 'column',
        alignItems: 'center',
        justifyContent: 'center',
        padding: '24px',
      }}
    >
      <div
        style={{
          width: '100%',
          maxWidth: '600px',
          display: 'flex',
          flexDirection: 'column',
          gap: '32px',
        }}
      >
        {/* Header */}
        <div style={{ textAlign: 'center' }}>
          <div
            style={{
              width: '64px',
              height: '64px',
              borderRadius: '16px',
              backgroundColor: 'var(--hc-primary)',
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'center',
              margin: '0 auto 16px',
            }}
          >
            <TranslateIcon aria-hidden="true" size={32} style={{ flexShrink: 0, color: 'white' }} />
          </div>
          <h1
            style={{
              fontSize: '28px',
              fontWeight: 700,
              color: 'var(--hc-text)',
              marginBottom: '8px',
            }}
          >
            Welcome to HouseCat
          </h1>
          <p
            style={{
              fontSize: '16px',
              color: 'var(--hc-text-subtle)',
              maxWidth: '400px',
              margin: '0 auto',
            }}
          >
            Select the languages you work with. This will simplify project
            creation by only showing relevant options.
          </p>
        </div>

        {/* Language Selection */}
        <div
          style={{
            backgroundColor: 'var(--hc-bg-card)',
            borderRadius: '8px',
            border: '1px solid var(--hc-border)',
            padding: '8px',
            maxHeight: '400px',
            overflowY: 'auto',
          }}
        >
          <div
            style={{
              display: 'grid',
              gridTemplateColumns: 'repeat(auto-fill, minmax(180px, 1fr))',
              gap: '4px',
            }}
          >
            {ALL_LANGUAGES.map((lang) => {
              const isSelected = selectedLanguages.includes(lang.code);
              return (
                <button
                  key={lang.code}
                  onClick={() => toggleLanguage(lang.code)}
                  style={{
                    display: 'flex',
                    alignItems: 'center',
                    gap: '8px',
                    padding: '10px 12px',
                    borderRadius: '6px',
                    border: isSelected
                      ? '2px solid var(--hc-primary)'
                      : '2px solid transparent',
                    backgroundColor: isSelected
                      ? 'var(--hc-primary-subtle)'
                      : 'transparent',
                    cursor: 'pointer',
                    textAlign: 'left',
                    transition: 'all 0.15s',
                  }}
                  onMouseEnter={(e) => {
                    if (!isSelected) {
                      e.currentTarget.style.backgroundColor = 'var(--hc-bg-hover)';
                    }
                  }}
                  onMouseLeave={(e) => {
                    if (!isSelected) {
                      e.currentTarget.style.backgroundColor = 'transparent';
                    }
                  }}
                >
                  <div
                    style={{
                      width: '20px',
                      height: '20px',
                      borderRadius: '4px',
                      border: isSelected
                        ? 'none'
                        : '2px solid var(--hc-border)',
                      backgroundColor: isSelected
                        ? 'var(--hc-primary)'
                        : 'transparent',
                      display: 'flex',
                      alignItems: 'center',
                      justifyContent: 'center',
                      flexShrink: 0,
                    }}
                  >
                    {isSelected && (
                      <CheckIcon aria-hidden="true" size={14} style={{ flexShrink: 0, color: 'white' }} />
                    )}
                  </div>
                  <div style={{ flex: 1, minWidth: 0 }}>
                    <div
                      style={{
                        fontSize: '14px',
                        fontWeight: 500,
                        color: 'var(--hc-text)',
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                        whiteSpace: 'nowrap',
                      }}
                    >
                      {lang.name}
                    </div>
                    {lang.native && lang.native !== lang.name && (
                      <div
                        style={{
                          fontSize: '12px',
                          color: 'var(--hc-text-subtle)',
                        }}
                      >
                        {lang.native}
                      </div>
                    )}
                  </div>
                  <span
                    style={{
                      fontSize: '12px',
                      color: 'var(--hc-text-subtlest)',
                      fontFamily: 'monospace',
                    }}
                  >
                    {lang.code}
                  </span>
                </button>
              );
            })}
          </div>
        </div>

        {/* Footer */}
        <div
          style={{
            display: 'flex',
            flexDirection: 'column',
            alignItems: 'center',
            gap: '12px',
          }}
        >
          <p
            style={{
              fontSize: '14px',
              color: selectedLanguages.length < 2
                ? 'var(--hc-warning)'
                : 'var(--hc-text-subtle)',
            }}
          >
            {selectedLanguages.length === 0
              ? 'Select at least 2 languages to continue'
              : selectedLanguages.length === 1
                ? 'Select at least 1 more language'
                : `${selectedLanguages.length} languages selected`}
          </p>
          <button
            onClick={handleComplete}
            disabled={!isValid || isSaving}
            style={{
              padding: '12px 32px',
              fontSize: '16px',
              fontWeight: 600,
              backgroundColor: isValid ? 'var(--hc-primary)' : 'var(--hc-n40)',
              color: 'white',
              border: 'none',
              borderRadius: '6px',
              cursor: isValid ? 'pointer' : 'not-allowed',
              opacity: isSaving ? 0.7 : 1,
              transition: 'all 0.15s',
            }}
            onMouseEnter={(e) => {
              if (isValid && !isSaving) {
                e.currentTarget.style.opacity = '0.9';
              }
            }}
            onMouseLeave={(e) => {
              e.currentTarget.style.opacity = isSaving ? '0.7' : '1';
            }}
          >
            {isSaving ? 'Saving...' : 'Get Started'}
          </button>
          <p
            style={{
              fontSize: '12px',
              color: 'var(--hc-text-subtlest)',
            }}
          >
            You can change this later in Settings
          </p>
        </div>
      </div>
    </div>
  );
}
