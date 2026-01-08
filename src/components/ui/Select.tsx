/**
 * Select Component
 * 
 * A dropdown select component with search, single/multi-select support.
 * Follows accessibility best practices with keyboard navigation.
 */

import {
  useState,
  useRef,
  useEffect,
  useCallback,
  useId,
  forwardRef,
  type ReactNode,
  type KeyboardEvent,
} from 'react';

// Size configurations
const sizes = {
  sm: 'px-2.5 py-1.5 text-sm',
  md: 'px-3 py-2 text-sm',
  lg: 'px-4 py-2.5 text-base',
} as const;

export interface SelectOption {
  value: string;
  label: string;
  disabled?: boolean | undefined;
  icon?: ReactNode;
}

export interface SelectProps {
  /** Available options */
  options: SelectOption[];
  /** Selected value(s) */
  value?: string | string[];
  /** Callback when selection changes */
  onChange?: (value: string | string[]) => void;
  /** Placeholder text */
  placeholder?: string;
  /** Label text */
  label?: string;
  /** Helper text */
  helperText?: string;
  /** Error message */
  errorMessage?: string;
  /** Whether multiple selection is allowed */
  multiple?: boolean;
  /** Whether the select is searchable */
  searchable?: boolean;
  /** Whether the select is disabled */
  disabled?: boolean;
  /** Size variant */
  size?: keyof typeof sizes;
  /** Full width */
  fullWidth?: boolean;
  /** Custom className */
  className?: string;
  /** Container className */
  containerClassName?: string;
}

/**
 * Chevron icon for dropdown indicator
 */
function ChevronDown({ className = '' }: { className?: string }) {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      fill="none"
      viewBox="0 0 24 24"
      strokeWidth={2}
      stroke="currentColor"
      className={className}
    >
      <path strokeLinecap="round" strokeLinejoin="round" d="M19.5 8.25l-7.5 7.5-7.5-7.5" />
    </svg>
  );
}

/**
 * Check icon for selected items
 */
function CheckIcon({ className = '' }: { className?: string }) {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      fill="none"
      viewBox="0 0 24 24"
      strokeWidth={2}
      stroke="currentColor"
      className={className}
    >
      <path strokeLinecap="round" strokeLinejoin="round" d="M4.5 12.75l6 6 9-13.5" />
    </svg>
  );
}

/**
 * Select component
 */
export const Select = forwardRef<HTMLDivElement, SelectProps>(
  (
    {
      options,
      value,
      onChange,
      placeholder = 'Select...',
      label,
      helperText,
      errorMessage,
      multiple = false,
      searchable = false,
      disabled = false,
      size = 'md',
      fullWidth = false,
      className = '',
      containerClassName = '',
    },
    ref
  ) => {
    const [isOpen, setIsOpen] = useState(false);
    const [search, setSearch] = useState('');
    const [highlightedIndex, setHighlightedIndex] = useState(0);
    
    const generatedId = useId();
    const listboxId = `${generatedId}-listbox`;
    const containerRef = useRef<HTMLDivElement>(null);
    const searchInputRef = useRef<HTMLInputElement>(null);
    
    const hasError = !!errorMessage;
    const displayMessage = errorMessage ?? helperText;

    // Normalize value to array
    const selectedValues = multiple
      ? (Array.isArray(value) ? value : value ? [value] : [])
      : (value ? [value as string] : []);

    // Filter options by search
    const filteredOptions = searchable && search
      ? options.filter((opt) =>
          opt.label.toLowerCase().includes(search.toLowerCase())
        )
      : options;

    // Get display text for selected values
    const getDisplayText = () => {
      if (selectedValues.length === 0) return placeholder;
      if (multiple) {
        return selectedValues.length === 1
          ? options.find((o) => o.value === selectedValues[0])?.label ?? placeholder
          : `${selectedValues.length} selected`;
      }
      return options.find((o) => o.value === selectedValues[0])?.label ?? placeholder;
    };

    // Handle option selection
    const handleSelect = useCallback(
      (optionValue: string) => {
        if (multiple) {
          const newValue = selectedValues.includes(optionValue)
            ? selectedValues.filter((v) => v !== optionValue)
            : [...selectedValues, optionValue];
          onChange?.(newValue);
        } else {
          onChange?.(optionValue);
          setIsOpen(false);
        }
        setSearch('');
      },
      [multiple, selectedValues, onChange]
    );

    // Handle keyboard navigation
    const handleKeyDown = useCallback(
      (e: KeyboardEvent) => {
        if (disabled) return;

        switch (e.key) {
          case 'Enter':
          case ' ':
            e.preventDefault();
            if (!isOpen) {
              setIsOpen(true);
            } else if (filteredOptions[highlightedIndex]) {
              const option = filteredOptions[highlightedIndex];
              if (!option.disabled) {
                handleSelect(option.value);
              }
            }
            break;
          case 'ArrowDown':
            e.preventDefault();
            if (!isOpen) {
              setIsOpen(true);
            } else {
              setHighlightedIndex((prev) =>
                prev < filteredOptions.length - 1 ? prev + 1 : prev
              );
            }
            break;
          case 'ArrowUp':
            e.preventDefault();
            if (isOpen) {
              setHighlightedIndex((prev) => (prev > 0 ? prev - 1 : prev));
            }
            break;
          case 'Escape':
            e.preventDefault();
            setIsOpen(false);
            setSearch('');
            break;
          case 'Tab':
            setIsOpen(false);
            setSearch('');
            break;
        }
      },
      [disabled, isOpen, filteredOptions, highlightedIndex, handleSelect]
    );

    // Click outside to close
    useEffect(() => {
      const handleClickOutside = (e: MouseEvent) => {
        if (containerRef.current && !containerRef.current.contains(e.target as Node)) {
          setIsOpen(false);
          setSearch('');
        }
      };

      document.addEventListener('mousedown', handleClickOutside);
      return () => document.removeEventListener('mousedown', handleClickOutside);
    }, []);

    // Focus search input when opening
    useEffect(() => {
      if (isOpen && searchable && searchInputRef.current) {
        searchInputRef.current.focus();
      }
    }, [isOpen, searchable]);

    // Reset highlighted index when search changes
    useEffect(() => {
      setHighlightedIndex(0);
    }, [search]);

    const sizeClass = sizes[size];

    return (
      <div
        ref={ref}
        className={`${fullWidth ? 'w-full' : ''} ${containerClassName}`}
      >
        {/* Label */}
        {label && (
          <label
            className={`
              block text-sm font-medium mb-1.5
              ${hasError ? 'text-error' : 'text-surface-onSurface'}
              ${disabled ? 'text-surface-onSurfaceVariant/50' : ''}
            `}
          >
            {label}
          </label>
        )}

        {/* Select container */}
        <div ref={containerRef} className="relative">
          {/* Trigger button */}
          <button
            type="button"
            onClick={() => !disabled && setIsOpen(!isOpen)}
            onKeyDown={handleKeyDown}
            disabled={disabled}
            aria-haspopup="listbox"
            aria-expanded={isOpen}
            aria-labelledby={label ? `${generatedId}-label` : undefined}
            className={`
              w-full flex items-center justify-between
              rounded-lg border
              bg-surface-containerLow border-outline-variant
              hover:border-outline
              focus:border-primary focus:ring-2 focus:ring-primary-300/50 focus:outline-none
              disabled:bg-surface-container disabled:text-surface-onSurfaceVariant/50 disabled:cursor-not-allowed
              transition-all duration-150
              ${sizeClass}
              ${hasError ? 'border-error focus:border-error focus:ring-error/30' : ''}
              ${className}
            `}
          >
            <span
              className={`
                truncate
                ${selectedValues.length === 0 ? 'text-surface-onSurfaceVariant/50' : 'text-surface-onSurface'}
              `}
            >
              {getDisplayText()}
            </span>
            <ChevronDown
              className={`
                w-4 h-4 shrink-0 ml-2 text-surface-onSurfaceVariant
                transition-transform duration-200
                ${isOpen ? 'rotate-180' : ''}
              `}
            />
          </button>

          {/* Dropdown */}
          {isOpen && (
            <div
              className="
                absolute z-dropdown w-full mt-1
                bg-surface rounded-lg border border-outline-variant shadow-lg
                max-h-60 overflow-hidden
                animate-in fade-in slide-in-from-top-2 duration-150
              "
            >
              {/* Search input */}
              {searchable && (
                <div className="p-2 border-b border-outline-variant">
                  <input
                    ref={searchInputRef}
                    type="text"
                    value={search}
                    onChange={(e) => setSearch(e.target.value)}
                    onKeyDown={handleKeyDown}
                    placeholder="Search..."
                    className="
                      w-full px-3 py-1.5 text-sm
                      rounded-md border border-outline-variant
                      bg-surface-containerLow
                      focus:border-primary focus:ring-1 focus:ring-primary-300/50 focus:outline-none
                    "
                  />
                </div>
              )}

              {/* Options list */}
              <ul
                id={listboxId}
                role="listbox"
                aria-multiselectable={multiple}
                className="overflow-y-auto max-h-48 py-1"
              >
                {filteredOptions.length === 0 ? (
                  <li className="px-3 py-2 text-sm text-surface-onSurfaceVariant">
                    No options found
                  </li>
                ) : (
                  filteredOptions.map((option, index) => {
                    const isSelected = selectedValues.includes(option.value);
                    const isHighlighted = index === highlightedIndex;

                    return (
                      <li
                        key={option.value}
                        role="option"
                        aria-selected={isSelected}
                        aria-disabled={option.disabled}
                        onClick={() => !option.disabled && handleSelect(option.value)}
                        onMouseEnter={() => setHighlightedIndex(index)}
                        className={`
                          flex items-center gap-2 px-3 py-2 text-sm cursor-pointer
                          ${isHighlighted ? 'bg-surface-containerHigh' : ''}
                          ${isSelected ? 'text-primary font-medium' : 'text-surface-onSurface'}
                          ${option.disabled ? 'opacity-50 cursor-not-allowed' : 'hover:bg-surface-container'}
                        `}
                      >
                        {/* Checkbox for multi-select */}
                        {multiple && (
                          <span
                            className={`
                              flex items-center justify-center w-4 h-4
                              rounded border shrink-0
                              ${isSelected 
                                ? 'bg-primary border-primary' 
                                : 'border-outline-variant'
                              }
                            `}
                          >
                            {isSelected && (
                              <CheckIcon className="w-3 h-3 text-white" />
                            )}
                          </span>
                        )}

                        {/* Option icon */}
                        {option.icon && (
                          <span className="shrink-0">{option.icon}</span>
                        )}

                        {/* Option label */}
                        <span className="truncate">{option.label}</span>

                        {/* Single select check */}
                        {!multiple && isSelected && (
                          <CheckIcon className="w-4 h-4 ml-auto text-primary shrink-0" />
                        )}
                      </li>
                    );
                  })
                )}
              </ul>
            </div>
          )}
        </div>

        {/* Helper/Error text */}
        {displayMessage && (
          <p
            className={`
              mt-1.5 text-xs
              ${hasError ? 'text-error' : 'text-surface-onSurfaceVariant'}
            `}
          >
            {displayMessage}
          </p>
        )}
      </div>
    );
  }
);

Select.displayName = 'Select';

export default Select;
