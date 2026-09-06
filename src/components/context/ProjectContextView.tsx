/**
 * Project Context View
 *
 * A full-page view for editing project context information.
 * This context is used to provide LLMs and translators with
 * information about the game/project being translated.
 */

import { useState, useEffect, useCallback, type CSSProperties } from 'react';
import { useProjectStore } from '../../stores/projectStore';
import { projectContextApi } from '../../lib/projectContextApi';
import type { ProjectContext } from '../../types/projectContext';
import { DEFAULT_PROJECT_CONTEXT, GENRE_SUGGESTIONS, AUDIENCE_SUGGESTIONS } from '../../types/projectContext';

import {
  FileText as DocumentTextIcon,
  Check as CheckIcon,
  TriangleAlert as ExclamationTriangleIcon,
} from 'lucide-react';

// =============================================================================
// Styles
// =============================================================================

const containerStyle: CSSProperties = {
  height: '100%',
  display: 'flex',
  flexDirection: 'column',
  backgroundColor: 'var(--hc-bg)',
};

const headerStyle: CSSProperties = {
  padding: '16px 24px',
  borderBottom: '1px solid var(--hc-border)',
  display: 'flex',
  alignItems: 'center',
  justifyContent: 'space-between',
};

const titleStyle: CSSProperties = {
  fontSize: '18px',
  fontWeight: 600,
  color: 'var(--hc-text)',
  display: 'flex',
  alignItems: 'center',
  gap: '8px',
};

const contentStyle: CSSProperties = {
  flex: 1,
  overflowY: 'auto',
  padding: '24px',
};

const formStyle: CSSProperties = {
  maxWidth: '800px',
  display: 'flex',
  flexDirection: 'column',
  gap: '24px',
};

const sectionStyle: CSSProperties = {
  display: 'flex',
  flexDirection: 'column',
  gap: '16px',
};

const sectionTitleStyle: CSSProperties = {
  fontSize: '14px',
  fontWeight: 600,
  color: 'var(--hc-text)',
  textTransform: 'uppercase',
  letterSpacing: '0.05em',
  paddingBottom: '8px',
  borderBottom: '1px solid var(--hc-border)',
};

const fieldStyle: CSSProperties = {
  display: 'flex',
  flexDirection: 'column',
  gap: '6px',
};

const labelStyle: CSSProperties = {
  fontSize: '14px',
  fontWeight: 500,
  color: 'var(--hc-text)',
};

const labelHintStyle: CSSProperties = {
  fontSize: '12px',
  fontWeight: 400,
  color: 'var(--hc-text-subtle)',
  marginLeft: '8px',
};

const inputStyle: CSSProperties = {
  padding: '10px 12px',
  backgroundColor: 'var(--hc-bg-input)',
  border: '1px solid var(--hc-border)',
  borderRadius: '6px',
  fontSize: '14px',
  color: 'var(--hc-text)',
  outline: 'none',
  transition: 'border-color 0.15s',
};

const textareaStyle: CSSProperties = {
  ...inputStyle,
  minHeight: '100px',
  resize: 'vertical',
  fontFamily: 'inherit',
  lineHeight: '1.5',
};

const rowStyle: CSSProperties = {
  display: 'grid',
  gridTemplateColumns: '1fr 1fr',
  gap: '16px',
};

const buttonStyle: CSSProperties = {
  padding: '8px 16px',
  fontSize: '14px',
  fontWeight: 500,
  borderRadius: '6px',
  cursor: 'pointer',
  display: 'flex',
  alignItems: 'center',
  gap: '6px',
  transition: 'opacity 0.15s',
};

const primaryButtonStyle: CSSProperties = {
  ...buttonStyle,
  backgroundColor: 'var(--hc-primary)',
  color: 'white',
  border: 'none',
};

const statusStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'center',
  gap: '6px',
  fontSize: '13px',
};

const noProjectStyle: CSSProperties = {
  height: '100%',
  display: 'flex',
  alignItems: 'center',
  justifyContent: 'center',
  color: 'var(--hc-text-subtle)',
  fontSize: '14px',
};

// =============================================================================
// Component
// =============================================================================

export function ProjectContextView() {
  const { currentProject } = useProjectStore();
  const [context, setContext] = useState<ProjectContext>(DEFAULT_PROJECT_CONTEXT);
  const [isLoading, setIsLoading] = useState(false);
  const [isSaving, setIsSaving] = useState(false);
  const [hasChanges, setHasChanges] = useState(false);
  const [saveStatus, setSaveStatus] = useState<'idle' | 'saved' | 'error'>('idle');
  const [error, setError] = useState<string | null>(null);

  const loadContext = useCallback(async (projectId: string) => {
    setIsLoading(true);
    setError(null);
    try {
      const loaded = await projectContextApi.getContext(projectId);
      setContext(loaded);
      setHasChanges(false);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to load project context');
    } finally {
      setIsLoading(false);
    }
  }, []);

  useEffect(() => {
    if (currentProject?.id) {
      void loadContext(currentProject.id);
    } else {
      setContext(DEFAULT_PROJECT_CONTEXT);
      setHasChanges(false);
    }
  }, [currentProject?.id, loadContext]);

  const handleSave = useCallback(async () => {
    if (!currentProject?.id) return;

    setIsSaving(true);
    setError(null);
    setSaveStatus('idle');

    try {
      await projectContextApi.saveContext(currentProject.id, context);
      setHasChanges(false);
      setSaveStatus('saved');
      setTimeout(() => setSaveStatus('idle'), 2000);
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Failed to save project context');
      setSaveStatus('error');
    } finally {
      setIsSaving(false);
    }
  }, [currentProject?.id, context]);

  const updateField = useCallback(<K extends keyof ProjectContext>(
    field: K,
    value: ProjectContext[K]
  ) => {
    setContext(prev => ({ ...prev, [field]: value }));
    setHasChanges(true);
    setSaveStatus('idle');
  }, []);

  if (!currentProject) {
    return (
      <div style={noProjectStyle}>
        Open a project to edit its context
      </div>
    );
  }

  if (isLoading) {
    return (
      <div style={noProjectStyle}>
        Loading project context...
      </div>
    );
  }

  return (
    <div style={containerStyle}>
      {/* Header */}
      <div style={headerStyle}>
        <div style={titleStyle}>
          <DocumentTextIcon aria-hidden="true" style={{ width: '20px', height: '20px' }} />
          Project Context
        </div>

        <div style={{ display: 'flex', alignItems: 'center', gap: '16px' }}>
          {/* Status indicator */}
          {saveStatus === 'saved' && (
            <div style={{ ...statusStyle, color: 'var(--hc-green-600)' }}>
              <CheckIcon aria-hidden="true" style={{ width: '16px', height: '16px' }} />
              Saved
            </div>
          )}
          {saveStatus === 'error' && (
            <div style={{ ...statusStyle, color: 'var(--hc-danger)' }}>
              <ExclamationTriangleIcon aria-hidden="true" style={{ width: '16px', height: '16px' }} />
              Error saving
            </div>
          )}
          {hasChanges && saveStatus === 'idle' && (
            <div style={{ ...statusStyle, color: 'var(--hc-warning)' }}>
              Unsaved changes
            </div>
          )}

          {/* Save button */}
          <button
            onClick={handleSave}
            disabled={isSaving || !hasChanges}
            style={{
              ...primaryButtonStyle,
              opacity: isSaving || !hasChanges ? 0.5 : 1,
              cursor: isSaving || !hasChanges ? 'not-allowed' : 'pointer',
            }}
          >
            {isSaving ? 'Saving...' : 'Save Changes'}
          </button>
        </div>
      </div>

      {/* Content */}
      <div style={contentStyle}>
        {error && (
          <div
            style={{
              padding: '12px 16px',
              backgroundColor: 'rgba(239, 68, 68, 0.1)',
              color: 'var(--hc-danger)',
              borderRadius: '6px',
              marginBottom: '24px',
              display: 'flex',
              alignItems: 'center',
              gap: '8px',
            }}
          >
            <ExclamationTriangleIcon aria-hidden="true" style={{ width: '16px', height: '16px' }} />
            {error}
          </div>
        )}

        <form style={formStyle} onSubmit={(e) => { e.preventDefault(); handleSave(); }}>
          {/* Basic Information */}
          <div style={sectionStyle}>
            <div style={sectionTitleStyle}>Basic Information</div>

            <div style={fieldStyle}>
              <label style={labelStyle}>
                Project Title
                <span style={labelHintStyle}>The name of the game or project</span>
              </label>
              <input
                type="text"
                value={context.title}
                onChange={(e) => updateField('title', e.target.value)}
                placeholder="e.g., Dark Knights Chronicle"
                style={inputStyle}
              />
            </div>

            <div style={fieldStyle}>
              <label style={labelStyle}>
                Description
                <span style={labelHintStyle}>Brief overview of the project</span>
              </label>
              <textarea
                value={context.description}
                onChange={(e) => updateField('description', e.target.value)}
                placeholder="e.g., A dark fantasy RPG about a half-demon knight commander..."
                style={textareaStyle}
              />
            </div>

            <div style={rowStyle}>
              <div style={fieldStyle}>
                <label style={labelStyle}>Genre</label>
                <input
                  type="text"
                  value={context.genre}
                  onChange={(e) => updateField('genre', e.target.value)}
                  placeholder="e.g., Dark Fantasy RPG"
                  list="genre-suggestions"
                  style={inputStyle}
                />
                <datalist id="genre-suggestions">
                  {GENRE_SUGGESTIONS.map((genre) => (
                    <option key={genre} value={genre} />
                  ))}
                </datalist>
              </div>

              <div style={fieldStyle}>
                <label style={labelStyle}>Target Audience</label>
                <input
                  type="text"
                  value={context.targetAudience}
                  onChange={(e) => updateField('targetAudience', e.target.value)}
                  placeholder="e.g., Mature 17+ (M)"
                  list="audience-suggestions"
                  style={inputStyle}
                />
                <datalist id="audience-suggestions">
                  {AUDIENCE_SUGGESTIONS.map((audience) => (
                    <option key={audience} value={audience} />
                  ))}
                </datalist>
              </div>
            </div>
          </div>

          {/* World & Setting */}
          <div style={sectionStyle}>
            <div style={sectionTitleStyle}>World & Setting</div>

            <div style={fieldStyle}>
              <label style={labelStyle}>
                Setting
                <span style={labelHintStyle}>The world and time period</span>
              </label>
              <textarea
                value={context.setting}
                onChange={(e) => updateField('setting', e.target.value)}
                placeholder="e.g., A medieval dark fantasy world where humans and demons coexist uneasily. The Demon Lord's Army maintains a fragile peace..."
                style={textareaStyle}
              />
            </div>
          </div>

          {/* Style & Tone */}
          <div style={sectionStyle}>
            <div style={sectionTitleStyle}>Style & Tone</div>

            <div style={fieldStyle}>
              <label style={labelStyle}>
                Tone & Style Guidelines
                <span style={labelHintStyle}>Overall mood and writing style</span>
              </label>
              <textarea
                value={context.tone}
                onChange={(e) => updateField('tone', e.target.value)}
                placeholder="e.g., Serious and dramatic with occasional dark humor. Formal speech for nobility, casual for commoners. Action scenes should be visceral and impactful."
                style={textareaStyle}
              />
            </div>
          </div>

          {/* Terminology */}
          <div style={sectionStyle}>
            <div style={sectionTitleStyle}>Terminology & Localization</div>

            <div style={fieldStyle}>
              <label style={labelStyle}>
                Special Terminology
                <span style={labelHintStyle}>In-world terms, proper nouns, things to keep consistent</span>
              </label>
              <textarea
                value={context.terminologyNotes}
                onChange={(e) => updateField('terminologyNotes', e.target.value)}
                placeholder="e.g., 'Dark Knights' - elite demon soldiers (not evil); 'The Pact' - treaty between humans and demons; Character uses 'Ore' (masculine first-person pronoun)"
                style={{ ...textareaStyle, minHeight: '120px' }}
              />
            </div>

            <div style={fieldStyle}>
              <label style={labelStyle}>
                Localization Guidelines
                <span style={labelHintStyle}>Specific instructions for translators</span>
              </label>
              <textarea
                value={context.localizationNotes}
                onChange={(e) => updateField('localizationNotes', e.target.value)}
                placeholder="e.g., Preserve Japanese honorifics (-san, -sama). Keep attack names in Japanese with English subtitle. Adapt jokes for Western audience while keeping the spirit."
                style={{ ...textareaStyle, minHeight: '120px' }}
              />
            </div>
          </div>

          {/* Additional Notes */}
          <div style={sectionStyle}>
            <div style={sectionTitleStyle}>Additional Notes</div>

            <div style={fieldStyle}>
              <label style={labelStyle}>
                Other Information
                <span style={labelHintStyle}>Anything else translators or LLMs should know</span>
              </label>
              <textarea
                value={context.additionalNotes}
                onChange={(e) => updateField('additionalNotes', e.target.value)}
                placeholder="e.g., This is a sequel to 'Dawn Knights' - references to events from the first game should be consistent. The protagonist's personality evolves throughout the story."
                style={{ ...textareaStyle, minHeight: '100px' }}
              />
            </div>
          </div>

          {/* Metadata */}
          {context.updatedAt && (
            <div
              style={{
                fontSize: '12px',
                color: 'var(--hc-text-subtle)',
                paddingTop: '16px',
                borderTop: '1px solid var(--hc-border)',
              }}
            >
              Last updated: {new Date(context.updatedAt).toLocaleString()}
            </div>
          )}
        </form>
      </div>
    </div>
  );
}

export default ProjectContextView;
