/**
 * Checkbox & Switch Components
 * 
 * Toggle components for boolean values with accessible labels and descriptions.
 */

import { forwardRef, useId, type InputHTMLAttributes, type ReactNode } from 'react';

// Size configurations
const checkboxSizes = {
  sm: 'w-4 h-4',
  md: 'w-5 h-5',
  lg: 'w-6 h-6',
} as const;

const switchSizes = {
  sm: { track: 'w-8 h-4', thumb: 'w-3 h-3', translate: 'translate-x-4' },
  md: { track: 'w-10 h-5', thumb: 'w-4 h-4', translate: 'translate-x-5' },
  lg: { track: 'w-12 h-6', thumb: 'w-5 h-5', translate: 'translate-x-6' },
} as const;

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
function CheckIcon({ className = '' }: { className?: string }) {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      fill="none"
      viewBox="0 0 24 24"
      strokeWidth={3}
      stroke="currentColor"
      className={className}
    >
      <path strokeLinecap="round" strokeLinejoin="round" d="M4.5 12.75l6 6 9-13.5" />
    </svg>
  );
}

/**
 * Minus icon for indeterminate state
 */
function MinusIcon({ className = '' }: { className?: string }) {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      fill="none"
      viewBox="0 0 24 24"
      strokeWidth={3}
      stroke="currentColor"
      className={className}
    >
      <path strokeLinecap="round" strokeLinejoin="round" d="M18 12H6" />
    </svg>
  );
}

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
      className = '',
      containerClassName = '',
      id,
      ...props
    },
    ref
  ) => {
    const generatedId = useId();
    const inputId = id ?? generatedId;
    const sizeClass = checkboxSizes[size];

    return (
      <div className={`flex items-start gap-3 ${containerClassName}`}>
        {/* Checkbox input */}
        <div className="relative flex items-center">
          <input
            ref={ref}
            type="checkbox"
            id={inputId}
            checked={checked}
            disabled={disabled}
            className="sr-only peer"
            aria-describedby={description ? `${inputId}-description` : undefined}
            {...props}
          />
          <div
            className={`
              ${sizeClass}
              rounded border-2 flex items-center justify-center
              transition-all duration-150
              cursor-pointer
              peer-focus-visible:ring-2 peer-focus-visible:ring-primary-300 peer-focus-visible:ring-offset-2
              ${disabled ? 'cursor-not-allowed opacity-50' : ''}
              ${error
                ? 'border-error peer-checked:bg-error peer-checked:border-error'
                : 'border-outline-variant peer-checked:bg-primary peer-checked:border-primary'
              }
              ${!checked && !indeterminate ? 'bg-transparent' : ''}
              ${indeterminate ? 'bg-primary border-primary' : ''}
            `}
            onClick={() => {
              if (!disabled) {
                const input = document.getElementById(inputId) as HTMLInputElement;
                input?.click();
              }
            }}
          >
            {(checked || indeterminate) && (
              <span className="text-white">
                {indeterminate ? (
                  <MinusIcon className="w-3 h-3" />
                ) : (
                  <CheckIcon className="w-3 h-3" />
                )}
              </span>
            )}
          </div>
        </div>

        {/* Label and description */}
        {(label || description) && (
          <div className="flex flex-col">
            {label && (
              <label
                htmlFor={inputId}
                className={`
                  text-sm font-medium cursor-pointer select-none
                  ${disabled ? 'text-surface-onSurfaceVariant/50 cursor-not-allowed' : 'text-surface-onSurface'}
                  ${error ? 'text-error' : ''}
                `}
              >
                {label}
              </label>
            )}
            {description && (
              <p
                id={`${inputId}-description`}
                className={`
                  text-xs mt-0.5
                  ${disabled ? 'text-surface-onSurfaceVariant/40' : 'text-surface-onSurfaceVariant'}
                `}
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
      className = '',
      containerClassName = '',
      id,
      ...props
    },
    ref
  ) => {
    const generatedId = useId();
    const inputId = id ?? generatedId;
    const { track, thumb, translate } = switchSizes[size];

    return (
      <div className={`flex items-start gap-3 ${containerClassName}`}>
        {/* Switch input */}
        <div className="relative flex items-center">
          <input
            ref={ref}
            type="checkbox"
            id={inputId}
            checked={checked}
            disabled={disabled}
            className="sr-only peer"
            role="switch"
            aria-checked={checked}
            aria-describedby={description ? `${inputId}-description` : undefined}
            {...props}
          />
          <div
            className={`
              ${track}
              rounded-full
              transition-colors duration-200
              cursor-pointer
              peer-focus-visible:ring-2 peer-focus-visible:ring-primary-300 peer-focus-visible:ring-offset-2
              ${disabled ? 'cursor-not-allowed opacity-50' : ''}
              ${checked
                ? error ? 'bg-error' : 'bg-primary'
                : 'bg-surface-containerHighest'
              }
            `}
            onClick={() => {
              if (!disabled) {
                const input = document.getElementById(inputId) as HTMLInputElement;
                input?.click();
              }
            }}
          >
            <div
              className={`
                ${thumb}
                absolute top-0.5 left-0.5
                rounded-full bg-white shadow-sm
                transition-transform duration-200
                ${checked ? translate : 'translate-x-0'}
              `}
            />
          </div>
        </div>

        {/* Label and description */}
        {(label || description) && (
          <div className="flex flex-col">
            {label && (
              <label
                htmlFor={inputId}
                className={`
                  text-sm font-medium cursor-pointer select-none
                  ${disabled ? 'text-surface-onSurfaceVariant/50 cursor-not-allowed' : 'text-surface-onSurface'}
                  ${error ? 'text-error' : ''}
                `}
              >
                {label}
              </label>
            )}
            {description && (
              <p
                id={`${inputId}-description`}
                className={`
                  text-xs mt-0.5
                  ${disabled ? 'text-surface-onSurfaceVariant/40' : 'text-surface-onSurfaceVariant'}
                `}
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
