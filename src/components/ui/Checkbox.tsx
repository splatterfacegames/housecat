/**
 * Checkbox & Switch Components
 *
 * Toggle components for boolean values with accessible labels and descriptions.
 */

import { forwardRef, useId, type InputHTMLAttributes, type ReactNode, type CSSProperties } from 'react';

// Size configurations (width/height in pixels)
const checkboxSizes: Record<string, { width: string; height: string }> = {
  sm: { width: '16px', height: '16px' },
  md: { width: '20px', height: '20px' },
  lg: { width: '24px', height: '24px' },
};

const switchSizes: Record<string, { trackWidth: string; trackHeight: string; thumbSize: string; translateX: string }> = {
  sm: { trackWidth: '32px', trackHeight: '16px', thumbSize: '12px', translateX: '16px' },
  md: { trackWidth: '40px', trackHeight: '20px', thumbSize: '16px', translateX: '20px' },
  lg: { trackWidth: '48px', trackHeight: '24px', thumbSize: '20px', translateX: '24px' },
};

// =============================================================================
// CHECKBOX COMPONENT
// =============================================================================

export interface CheckboxProps extends Omit<InputHTMLAttributes<HTMLInputElement>, 'type' | 'size'> {
  /** Checkbox label */
  label?: ReactNode;
  /** Description below label */
  description?: string;
  /** Size variant */
  size?: keyof typeof checkboxSizes;
  /** Indeterminate state */
  indeterminate?: boolean;
  /** Error state */
  error?: boolean;
  /** Container className */
  containerClassName?: string;
}

/**
 * Check icon for checkbox
 */
function CheckIcon() {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      fill="none"
      viewBox="0 0 24 24"
      strokeWidth={3}
      stroke="currentColor"
      style={{ width: '12px', height: '12px' }}
    >
      <path strokeLinecap="round" strokeLinejoin="round" d="M4.5 12.75l6 6 9-13.5" />
    </svg>
  );
}

/**
 * Minus icon for indeterminate state
 */
function MinusIcon() {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      fill="none"
      viewBox="0 0 24 24"
      strokeWidth={3}
      stroke="currentColor"
      style={{ width: '12px', height: '12px' }}
    >
      <path strokeLinecap="round" strokeLinejoin="round" d="M18 12H6" />
    </svg>
  );
}

// Styles
const containerStyle: CSSProperties = {
  display: 'flex',
  alignItems: 'flex-start',
  gap: '12px',
};

const checkboxWrapperStyle: CSSProperties = {
  position: 'relative',
  display: 'flex',
  alignItems: 'center',
};

const hiddenInputStyle: CSSProperties = {
  position: 'absolute',
  width: '1px',
  height: '1px',
  padding: 0,
  margin: '-1px',
  overflow: 'hidden',
  clip: 'rect(0, 0, 0, 0)',
  whiteSpace: 'nowrap',
  border: 0,
};

const labelContainerStyle: CSSProperties = {
  display: 'flex',
  flexDirection: 'column',
};

export const Checkbox = forwardRef<HTMLInputElement, CheckboxProps>(
  (
    {
      label,
      description,
      size = 'md',
      indeterminate = false,
      error = false,
      disabled = false,
      checked,
      id,
      ...props
    },
    ref
  ) => {
    const generatedId = useId();
    const inputId = id ?? generatedId;
    const sizeConfig = checkboxSizes[size] ?? checkboxSizes.md!;

    const getCheckboxStyle = (): CSSProperties => {
      const isCheckedOrIndeterminate = checked || indeterminate;

      return {
        width: sizeConfig.width,
        height: sizeConfig.height,
        borderRadius: '4px',
        borderWidth: '2px',
        borderStyle: 'solid',
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        transition: 'all 150ms',
        cursor: disabled ? 'not-allowed' : 'pointer',
        opacity: disabled ? 0.5 : 1,
        backgroundColor: isCheckedOrIndeterminate
          ? (error ? 'var(--hc-error)' : 'var(--hc-primary)')
          : 'transparent',
        borderColor: isCheckedOrIndeterminate
          ? (error ? 'var(--hc-error)' : 'var(--hc-primary)')
          : (error ? 'var(--hc-error)' : 'var(--hc-border)'),
      };
    };

    const getLabelStyle = (): CSSProperties => ({
      fontSize: '14px',
      fontWeight: 500,
      cursor: disabled ? 'not-allowed' : 'pointer',
      userSelect: 'none',
      color: disabled
        ? 'var(--hc-text-muted)'
        : (error ? 'var(--hc-error)' : 'var(--hc-text)'),
    });

    const getDescriptionStyle = (): CSSProperties => ({
      fontSize: '12px',
      marginTop: '2px',
      color: disabled ? 'var(--hc-text-disabled)' : 'var(--hc-text-muted)',
    });

    return (
      <div style={containerStyle}>
        {/* Checkbox input */}
        <div style={checkboxWrapperStyle}>
          <input
            ref={ref}
            type="checkbox"
            id={inputId}
            checked={checked}
            disabled={disabled}
            style={hiddenInputStyle}
            aria-describedby={description ? `${inputId}-description` : undefined}
            {...props}
          />
          <div
            style={getCheckboxStyle()}
            onClick={() => {
              if (!disabled) {
                const input = document.getElementById(inputId) as HTMLInputElement;
                input?.click();
              }
            }}
          >
            {(checked || indeterminate) && (
              <span style={{ color: 'white' }}>
                {indeterminate ? <MinusIcon /> : <CheckIcon />}
              </span>
            )}
          </div>
        </div>

        {/* Label and description */}
        {(label || description) && (
          <div style={labelContainerStyle}>
            {label && (
              <label
                htmlFor={inputId}
                style={getLabelStyle()}
              >
                {label}
              </label>
            )}
            {description && (
              <p
                id={`${inputId}-description`}
                style={getDescriptionStyle()}
              >
                {description}
              </p>
            )}
          </div>
        )}
      </div>
    );
  }
);

Checkbox.displayName = 'Checkbox';

// =============================================================================
// SWITCH COMPONENT
// =============================================================================

export interface SwitchProps extends Omit<InputHTMLAttributes<HTMLInputElement>, 'type' | 'size'> {
  /** Switch label */
  label?: ReactNode;
  /** Description below label */
  description?: string;
  /** Size variant */
  size?: keyof typeof switchSizes;
  /** Error state */
  error?: boolean;
  /** Container className */
  containerClassName?: string;
}

export const Switch = forwardRef<HTMLInputElement, SwitchProps>(
  (
    {
      label,
      description,
      size = 'md',
      error = false,
      disabled = false,
      checked,
      id,
      ...props
    },
    ref
  ) => {
    const generatedId = useId();
    const inputId = id ?? generatedId;
    const sizeConfig = switchSizes[size] ?? switchSizes.md!;

    const getTrackStyle = (): CSSProperties => ({
      width: sizeConfig.trackWidth,
      height: sizeConfig.trackHeight,
      borderRadius: '9999px',
      transition: 'background-color 200ms',
      cursor: disabled ? 'not-allowed' : 'pointer',
      opacity: disabled ? 0.5 : 1,
      backgroundColor: checked
        ? (error ? 'var(--hc-error)' : 'var(--hc-primary)')
        : 'var(--hc-bg-tertiary)',
      position: 'relative',
    });

    const getThumbStyle = (): CSSProperties => ({
      width: sizeConfig.thumbSize,
      height: sizeConfig.thumbSize,
      position: 'absolute',
      top: '2px',
      left: '2px',
      borderRadius: '9999px',
      backgroundColor: 'white',
      boxShadow: '0 1px 2px rgba(0, 0, 0, 0.1)',
      transition: 'transform 200ms',
      transform: checked ? `translateX(${sizeConfig.translateX})` : 'translateX(0)',
    });

    const getLabelStyle = (): CSSProperties => ({
      fontSize: '14px',
      fontWeight: 500,
      cursor: disabled ? 'not-allowed' : 'pointer',
      userSelect: 'none',
      color: disabled
        ? 'var(--hc-text-muted)'
        : (error ? 'var(--hc-error)' : 'var(--hc-text)'),
    });

    const getDescriptionStyle = (): CSSProperties => ({
      fontSize: '12px',
      marginTop: '2px',
      color: disabled ? 'var(--hc-text-disabled)' : 'var(--hc-text-muted)',
    });

    return (
      <div style={containerStyle}>
        {/* Switch input */}
        <div style={checkboxWrapperStyle}>
          <input
            ref={ref}
            type="checkbox"
            id={inputId}
            checked={checked}
            disabled={disabled}
            style={hiddenInputStyle}
            role="switch"
            aria-checked={checked}
            aria-describedby={description ? `${inputId}-description` : undefined}
            {...props}
          />
          <div
            style={getTrackStyle()}
            onClick={() => {
              if (!disabled) {
                const input = document.getElementById(inputId) as HTMLInputElement;
                input?.click();
              }
            }}
          >
            <div style={getThumbStyle()} />
          </div>
        </div>

        {/* Label and description */}
        {(label || description) && (
          <div style={labelContainerStyle}>
            {label && (
              <label
                htmlFor={inputId}
                style={getLabelStyle()}
              >
                {label}
              </label>
            )}
            {description && (
              <p
                id={`${inputId}-description`}
                style={getDescriptionStyle()}
              >
                {description}
              </p>
            )}
          </div>
        )}
      </div>
    );
  }
);

Switch.displayName = 'Switch';

export default Checkbox;
