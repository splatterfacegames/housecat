/**
 * Button Component
 * 
 * A versatile button component with multiple variants, sizes, and states.
 * Follows Google Material Design 3 patterns with HouseCat branding.
 */

import React, { forwardRef } from 'react';
import type { ButtonHTMLAttributes, ReactNode } from 'react';

// Variant styles
const variants = {
  primary: `
    bg-primary-600 text-[var(--hc-text-inverse)]
    hover:bg-primary-700 active:bg-primary-800
    focus-visible:ring-2 focus-visible:ring-primary-300 focus-visible:ring-offset-2
    disabled:bg-surface-400 disabled:text-surface-600
  `,
  secondary: `
    bg-surface-200 text-surface-900
    hover:bg-surface-300 active:bg-surface-400
    focus-visible:ring-2 focus-visible:ring-surface-400 focus-visible:ring-offset-2
    disabled:bg-surface-100 disabled:text-surface-400
  `,
  outline: `
    bg-transparent border border-surface-400 text-surface-800
    hover:bg-surface-100 active:bg-surface-200
    focus-visible:ring-2 focus-visible:ring-primary-300 focus-visible:ring-offset-2
    disabled:border-surface-200 disabled:text-surface-400
  `,
  ghost: `
    bg-transparent text-surface-700
    hover:bg-surface-100 active:bg-surface-200
    focus-visible:ring-2 focus-visible:ring-surface-400 focus-visible:ring-offset-2
    disabled:text-surface-400
  `,
  danger: `
    bg-error text-[var(--hc-text-inverse)]
    hover:bg-error-dark active:bg-error-dark
    focus-visible:ring-2 focus-visible:ring-error focus-visible:ring-offset-2
    disabled:bg-surface-400 disabled:text-surface-600
  `,
  success: `
    bg-success text-[var(--hc-text-inverse)]
    hover:bg-success-dark active:bg-success-dark
    focus-visible:ring-2 focus-visible:ring-success focus-visible:ring-offset-2
    disabled:bg-surface-400 disabled:text-surface-600
  `,
} as const;

// Size styles
const sizes = {
  xs: 'px-2 py-1 text-xs gap-1',
  sm: 'px-3 py-1.5 text-sm gap-1.5',
  md: 'px-4 py-2 text-sm gap-2',
  lg: 'px-5 py-2.5 text-base gap-2',
  xl: 'px-6 py-3 text-lg gap-2.5',
} as const;

// Icon-only sizes
const iconOnlySizes = {
  xs: 'p-1',
  sm: 'p-1.5',
  md: 'p-2',
  lg: 'p-2.5',
  xl: 'p-3',
} as const;

export interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  /** Button variant style */
  variant?: keyof typeof variants;
  /** Button size */
  size?: keyof typeof sizes;
  /** Icon to display before the label */
  leftIcon?: ReactNode;
  /** Icon to display after the label */
  rightIcon?: ReactNode;
  /** Show loading spinner */
  loading?: boolean;
  /** Full width button */
  fullWidth?: boolean;
  /** Icon-only button (no text) */
  iconOnly?: boolean;
  /** Custom className */
  className?: string;
  /** Button contents */
  children?: ReactNode;
}

/**
 * Loading spinner component
 */
function LoadingSpinner({ className = '' }: { className?: string }) {
  return (
    <svg
      className={`animate-spin ${className}`}
      xmlns="http://www.w3.org/2000/svg"
      fill="none"
      viewBox="0 0 24 24"
    >
      <circle
        className="opacity-25"
        cx="12"
        cy="12"
        r="10"
        stroke="currentColor"
        strokeWidth="4"
      />
      <path
        className="opacity-75"
        fill="currentColor"
        d="M4 12a8 8 0 018-8V0C5.373 0 0 5.373 0 12h4zm2 5.291A7.962 7.962 0 014 12H0c0 3.042 1.135 5.824 3 7.938l3-2.647z"
      />
    </svg>
  );
}

/**
 * Button component
 */
export const Button = forwardRef<HTMLButtonElement, ButtonProps>(
  (
    {
      variant = 'primary',
      size = 'md',
      leftIcon,
      rightIcon,
      loading = false,
      fullWidth = false,
      iconOnly = false,
      disabled,
      className = '',
      children,
      ...props
    },
    ref
  ) => {
    const isDisabled = disabled || loading;
    
    const baseClasses = `
      inline-flex items-center justify-center
      font-medium rounded-lg
      transition-all duration-150
      select-none cursor-pointer
      disabled:cursor-not-allowed
      focus:outline-none
    `;
    
    const sizeClass = iconOnly ? iconOnlySizes[size] : sizes[size];
    const variantClass = variants[variant];
    const widthClass = fullWidth ? 'w-full' : '';
    
    // Icon size based on button size
    const iconSize = {
      xs: 'w-3 h-3',
      sm: 'w-4 h-4',
      md: 'w-4 h-4',
      lg: 'w-5 h-5',
      xl: 'w-5 h-5',
    }[size];

    return (
      <button
        ref={ref}
        disabled={isDisabled}
        className={`
          ${baseClasses}
          ${variantClass}
          ${sizeClass}
          ${widthClass}
          ${className}
        `.trim().replace(/\s+/g, ' ')}
        {...props}
      >
        {/* Loading spinner or left icon */}
        {loading ? (
          <LoadingSpinner className={iconSize} />
        ) : leftIcon ? (
          <span className={iconSize}>{leftIcon}</span>
        ) : null}
        
        {/* Button text */}
        {!iconOnly && children && (
          <span className={loading ? 'opacity-0' : ''}>{children}</span>
        )}
        
        {/* Right icon */}
        {rightIcon && !loading && (
          <span className={iconSize}>{rightIcon}</span>
        )}
      </button>
    );
  }
);

Button.displayName = 'Button';

/**
 * Button Group component for grouping related buttons
 */
export interface ButtonGroupProps {
  children: ReactNode;
  className?: string;
}

export function ButtonGroup({ children, className = '' }: ButtonGroupProps) {
  return (
    <div className={`inline-flex rounded-lg overflow-hidden ${className}`}>
      {React.Children.map(children, (child, index) => {
        if (!React.isValidElement(child)) return child;
        
        return React.cloneElement(child as React.ReactElement<ButtonProps>, {
          className: `
            ${(child as React.ReactElement<ButtonProps>).props.className || ''}
            ${index === 0 ? 'rounded-r-none' : ''}
            ${index === React.Children.count(children) - 1 ? 'rounded-l-none' : ''}
            ${index !== 0 && index !== React.Children.count(children) - 1 ? 'rounded-none' : ''}
            ${index !== 0 ? '-ml-px' : ''}
          `.trim(),
        });
      })}
    </div>
  );
}

export default Button;
