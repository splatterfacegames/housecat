/**
 * Input Component
 *
 * A versatile text input component with validation states, icons, and variants.
 * Follows Google Material Design 3 patterns with HouseCat branding.
 */

import { forwardRef, useId, type CSSProperties } from 'react';
import type { InputHTMLAttributes, ReactNode } from 'react';

// Size configurations
const sizes: Record<string, { paddingX: string; paddingY: string; fontSize: string }> = {
  sm: { paddingX: '10px', paddingY: '6px', fontSize: '14px' },
  md: { paddingX: '12px', paddingY: '8px', fontSize: '14px' },
  lg: { paddingX: '16px', paddingY: '10px', fontSize: '16px' },
};

export interface InputProps extends Omit<InputHTMLAttributes<HTMLInputElement>, 'size'> {
  /** Input variant style */
  variant?: 'default' | 'filled' | 'outline';
  /** Input size */
  size?: keyof typeof sizes;
  /** Validation state */
  state?: 'error' | 'success' | 'warning' | 'default';
  /** Label text */
  label?: string;
  /** Helper text below input */
  helperText?: string;
  /** Error message (overrides helperText when present) */
  errorMessage?: string;
  /** Icon to display at the start */
  leftIcon?: ReactNode;
  /** Icon to display at the end */
  rightIcon?: ReactNode;
  /** Full width input */
  fullWidth?: boolean;
  /** Custom className for the input */
  className?: string;
  /** Custom className for the container */
  containerClassName?: string;
}

// Styles
const labelStyle: CSSProperties = {
  display: 'block',
  fontSize: '14px',
  fontWeight: 500,
  marginBottom: '6px',
};

const inputWrapperStyle: CSSProperties = {
  position: 'relative',
};

const iconStyle: CSSProperties = {
  position: 'absolute',
  top: 0,
  bottom: 0,
  display: 'flex',
  alignItems: 'center',
  pointerEvents: 'none',
};

const helperTextStyle: CSSProperties = {
  marginTop: '6px',
  fontSize: '12px',
};

/**
 * Input component with label, helper text, and validation states
 */
export const Input = forwardRef<HTMLInputElement, InputProps>(
  (
    {
      variant = 'default',
      size = 'md',
      state = 'default',
      label,
      helperText,
      errorMessage,
      leftIcon,
      rightIcon,
      fullWidth = false,
      disabled,
      id,
      ...props
    },
    ref
  ) => {
    const generatedId = useId();
    const inputId = id ?? generatedId;
    const hasError = state === 'error' || !!errorMessage;
    const displayState = hasError ? 'error' : state;
    const displayMessage = errorMessage ?? helperText;
    const sizeConfig = sizes[size] ?? sizes.md!;

    const getInputStyle = (): CSSProperties => {
      let backgroundColor = 'var(--hc-bg-secondary)';
      let borderColor = 'var(--hc-border)';

      if (variant === 'filled') {
        backgroundColor = 'var(--hc-bg-tertiary)';
        borderColor = 'transparent';
      } else if (variant === 'outline') {
        backgroundColor = 'transparent';
      }

      if (displayState === 'error') {
        borderColor = 'var(--hc-error)';
      } else if (displayState === 'success') {
        borderColor = 'var(--hc-success)';
      } else if (displayState === 'warning') {
        borderColor = 'var(--hc-warning)';
      }

      return {
        display: 'block',
        width: '100%',
        borderRadius: '12px',
        border: `1px solid ${borderColor}`,
        backgroundColor: disabled ? 'var(--hc-bg-tertiary)' : backgroundColor,
        color: disabled ? 'var(--hc-text-muted)' : 'var(--hc-text)',
        transition: 'border-color 150ms, box-shadow 150ms',
        outline: 'none',
        paddingTop: sizeConfig.paddingY,
        paddingBottom: sizeConfig.paddingY,
        paddingLeft: leftIcon ? '36px' : sizeConfig.paddingX,
        paddingRight: rightIcon ? '36px' : sizeConfig.paddingX,
        fontSize: sizeConfig.fontSize,
        cursor: disabled ? 'not-allowed' : 'text',
      };
    };

    const getLabelStyle = (): CSSProperties => ({
      ...labelStyle,
      color: hasError ? 'var(--hc-error)' : (disabled ? 'var(--hc-text-muted)' : 'var(--hc-text)'),
    });

    const getIconColor = (): string => {
      if (hasError) return 'var(--hc-error)';
      return 'var(--hc-text-muted)';
    };

    const getHelperStyle = (): CSSProperties => {
      let color = 'var(--hc-text-muted)';
      if (hasError) color = 'var(--hc-error)';
      else if (state === 'success') color = 'var(--hc-success)';
      else if (state === 'warning') color = 'var(--hc-warning)';

      return {
        ...helperTextStyle,
        color,
      };
    };

    return (
      <div style={{ width: fullWidth ? '100%' : 'auto' }}>
        {/* Label */}
        {label && (
          <label
            htmlFor={inputId}
            style={getLabelStyle()}
          >
            {label}
          </label>
        )}

        {/* Input wrapper */}
        <div style={inputWrapperStyle}>
          {/* Left icon */}
          {leftIcon && (
            <div style={{ ...iconStyle, left: 0, paddingLeft: '12px' }}>
              <span style={{ width: '16px', height: '16px', color: getIconColor() }}>
                {leftIcon}
              </span>
            </div>
          )}

          {/* Input element */}
          <input
            ref={ref}
            id={inputId}
            disabled={disabled}
            style={getInputStyle()}
            aria-invalid={hasError}
            aria-describedby={displayMessage ? `${inputId}-helper` : undefined}
            {...props}
          />

          {/* Right icon */}
          {rightIcon && (
            <div style={{ ...iconStyle, right: 0, paddingRight: '12px' }}>
              <span style={{ width: '16px', height: '16px', color: getIconColor() }}>
                {rightIcon}
              </span>
            </div>
          )}
        </div>

        {/* Helper/Error text */}
        {displayMessage && (
          <p
            id={`${inputId}-helper`}
            style={getHelperStyle()}
          >
            {displayMessage}
          </p>
        )}
      </div>
    );
  }
);

Input.displayName = 'Input';

/**
 * Textarea component - extends Input styling to textareas
 */
export interface TextareaProps extends Omit<React.TextareaHTMLAttributes<HTMLTextAreaElement>, 'size'> {
  /** Input variant style */
  variant?: 'default' | 'filled' | 'outline';
  /** Input size */
  size?: keyof typeof sizes;
  /** Validation state */
  state?: 'error' | 'success' | 'warning' | 'default';
  /** Label text */
  label?: string;
  /** Helper text below input */
  helperText?: string;
  /** Error message */
  errorMessage?: string;
  /** Full width */
  fullWidth?: boolean;
  /** Container className */
  containerClassName?: string;
}

export const Textarea = forwardRef<HTMLTextAreaElement, TextareaProps>(
  (
    {
      variant = 'default',
      size = 'md',
      state = 'default',
      label,
      helperText,
      errorMessage,
      fullWidth = false,
      disabled,
      id,
      rows = 3,
      ...props
    },
    ref
  ) => {
    const generatedId = useId();
    const inputId = id ?? generatedId;
    const hasError = state === 'error' || !!errorMessage;
    const displayState = hasError ? 'error' : state;
    const displayMessage = errorMessage ?? helperText;
    const sizeConfig = sizes[size] ?? sizes.md!;

    const getTextareaStyle = (): CSSProperties => {
      let backgroundColor = 'var(--hc-bg-secondary)';
      let borderColor = 'var(--hc-border)';

      if (variant === 'filled') {
        backgroundColor = 'var(--hc-bg-tertiary)';
        borderColor = 'transparent';
      } else if (variant === 'outline') {
        backgroundColor = 'transparent';
      }

      if (displayState === 'error') {
        borderColor = 'var(--hc-error)';
      } else if (displayState === 'success') {
        borderColor = 'var(--hc-success)';
      } else if (displayState === 'warning') {
        borderColor = 'var(--hc-warning)';
      }

      return {
        display: 'block',
        width: '100%',
        borderRadius: '12px',
        border: `1px solid ${borderColor}`,
        backgroundColor: disabled ? 'var(--hc-bg-tertiary)' : backgroundColor,
        color: disabled ? 'var(--hc-text-muted)' : 'var(--hc-text)',
        transition: 'border-color 150ms, box-shadow 150ms',
        outline: 'none',
        resize: 'vertical',
        padding: `${sizeConfig.paddingY} ${sizeConfig.paddingX}`,
        fontSize: sizeConfig.fontSize,
        cursor: disabled ? 'not-allowed' : 'text',
      };
    };

    const getLabelStyle = (): CSSProperties => ({
      ...labelStyle,
      color: hasError ? 'var(--hc-error)' : (disabled ? 'var(--hc-text-muted)' : 'var(--hc-text)'),
    });

    const getHelperStyle = (): CSSProperties => {
      let color = 'var(--hc-text-muted)';
      if (hasError) color = 'var(--hc-error)';
      else if (state === 'success') color = 'var(--hc-success)';
      else if (state === 'warning') color = 'var(--hc-warning)';

      return {
        ...helperTextStyle,
        color,
      };
    };

    return (
      <div style={{ width: fullWidth ? '100%' : 'auto' }}>
        {label && (
          <label
            htmlFor={inputId}
            style={getLabelStyle()}
          >
            {label}
          </label>
        )}

        <textarea
          ref={ref}
          id={inputId}
          disabled={disabled}
          rows={rows}
          style={getTextareaStyle()}
          aria-invalid={hasError}
          aria-describedby={displayMessage ? `${inputId}-helper` : undefined}
          {...props}
        />

        {displayMessage && (
          <p
            id={`${inputId}-helper`}
            style={getHelperStyle()}
          >
            {displayMessage}
          </p>
        )}
      </div>
    );
  }
);

Textarea.displayName = 'Textarea';

export default Input;
