/**
 * Input Component
 * 
 * A versatile text input component with validation states, icons, and variants.
 * Follows Google Material Design 3 patterns with HouseCat branding.
 */

import { forwardRef, useId } from 'react';
import type { InputHTMLAttributes, ReactNode } from 'react';

// Variant styles
const variants = {
  default: `
    bg-surface-containerLow border-outline-variant
    hover:border-outline
    focus:border-primary focus:ring-2 focus:ring-primary-300/50
  `,
  filled: `
    bg-surface-container border-transparent
    hover:bg-surface-containerHigh
    focus:border-primary focus:ring-2 focus:ring-primary-300/50
  `,
  outline: `
    bg-transparent border-outline
    hover:border-outline
    focus:border-primary focus:ring-2 focus:ring-primary-300/50
  `,
} as const;

// Size styles
const sizes = {
  sm: 'px-2.5 py-1.5 text-sm',
  md: 'px-3 py-2 text-sm',
  lg: 'px-4 py-2.5 text-base',
} as const;

// State styles
const stateStyles = {
  error: `
    border-error text-error
    focus:border-error focus:ring-error/30
    placeholder:text-error/50
  `,
  success: `
    border-success text-success
    focus:border-success focus:ring-success/30
  `,
  warning: `
    border-warning text-warning
    focus:border-warning focus:ring-warning/30
  `,
} as const;

export interface InputProps extends Omit<InputHTMLAttributes<HTMLInputElement>, 'size'> {
  /** Input variant style */
  variant?: keyof typeof variants;
  /** Input size */
  size?: keyof typeof sizes;
  /** Validation state */
  state?: keyof typeof stateStyles | 'default';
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
      className = '',
      containerClassName = '',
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

    const baseClasses = `
      block w-full rounded-lg border
      transition-all duration-150
      placeholder:text-surface-onSurfaceVariant/50
      disabled:bg-surface-container disabled:text-surface-onSurfaceVariant/50 disabled:cursor-not-allowed
      focus:outline-none
    `;

    const variantClass = variants[variant];
    const sizeClass = sizes[size];
    const stateClass = displayState !== 'default' ? stateStyles[displayState] : '';
    const iconPaddingLeft = leftIcon ? 'pl-9' : '';
    const iconPaddingRight = rightIcon ? 'pr-9' : '';

    return (
      <div className={`${fullWidth ? 'w-full' : ''} ${containerClassName}`}>
        {/* Label */}
        {label && (
          <label
            htmlFor={inputId}
            className={`
              block text-sm font-medium mb-1.5
              ${hasError ? 'text-error' : 'text-surface-onSurface'}
              ${disabled ? 'text-surface-onSurfaceVariant/50' : ''}
            `}
          >
            {label}
          </label>
        )}

        {/* Input wrapper */}
        <div className="relative">
          {/* Left icon */}
          {leftIcon && (
            <div className="absolute inset-y-0 left-0 flex items-center pl-3 pointer-events-none">
              <span className={`w-4 h-4 ${hasError ? 'text-error' : 'text-surface-onSurfaceVariant'}`}>
                {leftIcon}
              </span>
            </div>
          )}

          {/* Input element */}
          <input
            ref={ref}
            id={inputId}
            disabled={disabled}
            className={`
              ${baseClasses}
              ${variantClass}
              ${sizeClass}
              ${stateClass}
              ${iconPaddingLeft}
              ${iconPaddingRight}
              ${className}
            `.trim().replace(/\s+/g, ' ')}
            aria-invalid={hasError}
            aria-describedby={displayMessage ? `${inputId}-helper` : undefined}
            {...props}
          />

          {/* Right icon */}
          {rightIcon && (
            <div className="absolute inset-y-0 right-0 flex items-center pr-3 pointer-events-none">
              <span className={`w-4 h-4 ${hasError ? 'text-error' : 'text-surface-onSurfaceVariant'}`}>
                {rightIcon}
              </span>
            </div>
          )}
        </div>

        {/* Helper/Error text */}
        {displayMessage && (
          <p
            id={`${inputId}-helper`}
            className={`
              mt-1.5 text-xs
              ${hasError ? 'text-error' : ''}
              ${state === 'success' ? 'text-success' : ''}
              ${state === 'warning' ? 'text-warning' : ''}
              ${state === 'default' && !hasError ? 'text-surface-onSurfaceVariant' : ''}
            `}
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
  variant?: keyof typeof variants;
  /** Input size */
  size?: keyof typeof sizes;
  /** Validation state */
  state?: keyof typeof stateStyles | 'default';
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
      className = '',
      containerClassName = '',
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

    const baseClasses = `
      block w-full rounded-lg border resize-y
      transition-all duration-150
      placeholder:text-surface-onSurfaceVariant/50
      disabled:bg-surface-container disabled:text-surface-onSurfaceVariant/50 disabled:cursor-not-allowed
      focus:outline-none
    `;

    const variantClass = variants[variant];
    const sizeClass = sizes[size];
    const stateClass = displayState !== 'default' ? stateStyles[displayState] : '';

    return (
      <div className={`${fullWidth ? 'w-full' : ''} ${containerClassName}`}>
        {label && (
          <label
            htmlFor={inputId}
            className={`
              block text-sm font-medium mb-1.5
              ${hasError ? 'text-error' : 'text-surface-onSurface'}
              ${disabled ? 'text-surface-onSurfaceVariant/50' : ''}
            `}
          >
            {label}
          </label>
        )}

        <textarea
          ref={ref}
          id={inputId}
          disabled={disabled}
          rows={rows}
          className={`
            ${baseClasses}
            ${variantClass}
            ${sizeClass}
            ${stateClass}
            ${className}
          `.trim().replace(/\s+/g, ' ')}
          aria-invalid={hasError}
          aria-describedby={displayMessage ? `${inputId}-helper` : undefined}
          {...props}
        />

        {displayMessage && (
          <p
            id={`${inputId}-helper`}
            className={`
              mt-1.5 text-xs
              ${hasError ? 'text-error' : ''}
              ${state === 'success' ? 'text-success' : ''}
              ${state === 'warning' ? 'text-warning' : ''}
              ${state === 'default' && !hasError ? 'text-surface-onSurfaceVariant' : ''}
            `}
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
