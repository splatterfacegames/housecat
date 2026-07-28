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
  useMemo,
  useId,
  forwardRef,
  type ReactNode,
  type KeyboardEvent,
  type CSSProperties,
} from 'react';

// Size configurations
const sizes: Record<string, { paddingX: string; paddingY: string; fontSize: string }> = {
  sm: { paddingX: '10px', paddingY: '6px', fontSize: '14px' },
  md: { paddingX: '12px', paddingY: '8px', fontSize: '14px' },
  lg: { paddingX: '16px', paddingY: '10px', fontSize: '16px' },
};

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
function ChevronDown({ isOpen }: { isOpen: boolean }) {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      fill="none"
      viewBox="0 0 24 24"
      strokeWidth={2}
      stroke="currentColor"
      style={{
        width: '16px',
        height: '16px',
        transition: 'transform 200ms',
        transform: isOpen ? 'rotate(180deg)' : 'rotate(0deg)',
      }}
    >
      <path strokeLinecap="round" strokeLinejoin="round" d="M19.5 8.25l-7.5 7.5-7.5-7.5" />
    </svg>
  );
}

/**
 * Check icon for selected items
 */
function CheckIcon({ size = 16 }: { size?: number }) {
  return (
    <svg
      xmlns="http://www.w3.org/2000/svg"
      fill="none"
      viewBox="0 0 24 24"
      strokeWidth={2}
      stroke="currentColor"
      style={{ width: `${size}px`, height: `${size}px` }}
    >
      <path strokeLinecap="round" strokeLinejoin="round" d="M4.5 12.75l6 6 9-13.5" />
    </svg>
  );
}

// Styles
const labelStyle: CSSProperties = {
  display: 'block',
  fontSize: '14px',
  fontWeight: 500,
  marginBottom: '6px',
};

const dropdownStyle: CSSProperties = {
  position: 'absolute',
  zIndex: 50,
  width: '100%',
  marginTop: '4px',
  backgroundColor: 'var(--hc-bg-card)',
  borderRadius: '8px',
  border: '1px solid var(--hc-border)',
  boxShadow: '0 10px 15px -3px rgba(0, 0, 0, 0.1), 0 4px 6px -2px rgba(0, 0, 0, 0.05)',
  maxHeight: '240px',
  overflow: 'hidden',
};

const searchContainerStyle: CSSProperties = {
  padding: '8px',
  borderBottom: '1px solid var(--hc-border)',
};

const searchInputStyle: CSSProperties = {
  width: '100%',
  padding: '6px 12px',
  fontSize: '14px',
  borderRadius: '6px',
  border: '1px solid var(--hc-border)',
  backgroundColor: 'var(--hc-bg-secondary)',
  color: 'var(--hc-text)',
  outline: 'none',
};

const optionsListStyle: CSSProperties = {
  overflowY: 'auto',
  maxHeight: '192px',
  padding: '4px 0',
  margin: 0,
  listStyle: 'none',
};

const helperTextStyle: CSSProperties = {
  marginTop: '6px',
  fontSize: '12px',
};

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
    const sizeConfig = sizes[size] ?? sizes.md!;

    // Normalize value to array
    const selectedValues = useMemo(
      () => multiple
        ? (Array.isArray(value) ? value : value ? [value] : [])
        : (value ? [value as string] : []),
      [multiple, value]
    );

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

    const getTriggerStyle = (): CSSProperties => ({
      width: '100%',
      display: 'flex',
      alignItems: 'center',
      justifyContent: 'space-between',
      borderRadius: '8px',
      border: `1px solid ${hasError ? 'var(--hc-error)' : 'var(--hc-border)'}`,
      backgroundColor: disabled ? 'var(--hc-bg-tertiary)' : 'var(--hc-bg-secondary)',
      color: disabled ? 'var(--hc-text-muted)' : 'var(--hc-text)',
      cursor: disabled ? 'not-allowed' : 'pointer',
      transition: 'border-color 150ms, box-shadow 150ms',
      paddingLeft: sizeConfig.paddingX,
      paddingRight: sizeConfig.paddingX,
      paddingTop: sizeConfig.paddingY,
      paddingBottom: sizeConfig.paddingY,
      fontSize: sizeConfig.fontSize,
      outline: 'none',
    });

    const getOptionStyle = (isHighlighted: boolean, isSelected: boolean, isDisabled: boolean): CSSProperties => ({
      display: 'flex',
      alignItems: 'center',
      gap: '8px',
      padding: '8px 12px',
      fontSize: '14px',
      cursor: isDisabled ? 'not-allowed' : 'pointer',
      backgroundColor: isHighlighted ? 'var(--hc-bg-hover)' : 'transparent',
      color: isSelected ? 'var(--hc-primary)' : 'var(--hc-text)',
      fontWeight: isSelected ? 500 : 400,
      opacity: isDisabled ? 0.5 : 1,
    });

    const getCheckboxStyle = (isSelected: boolean): CSSProperties => ({
      display: 'flex',
      alignItems: 'center',
      justifyContent: 'center',
      width: '16px',
      height: '16px',
      borderRadius: '4px',
      border: `1px solid ${isSelected ? 'var(--hc-primary)' : 'var(--hc-border)'}`,
      backgroundColor: isSelected ? 'var(--hc-primary)' : 'transparent',
      flexShrink: 0,
    });

    return (
      <div
        ref={ref}
        style={{ width: fullWidth ? '100%' : 'auto' }}
      >
        {/* Label */}
        {label && (
          <label
            style={{
              ...labelStyle,
              color: hasError ? 'var(--hc-error)' : (disabled ? 'var(--hc-text-muted)' : 'var(--hc-text)'),
            }}
          >
            {label}
          </label>
        )}

        {/* Select container */}
        <div ref={containerRef} style={{ position: 'relative' }}>
          {/* Trigger button */}
          <button
            type="button"
            onClick={() => !disabled && setIsOpen(!isOpen)}
            onKeyDown={handleKeyDown}
            disabled={disabled}
            aria-haspopup="listbox"
            aria-expanded={isOpen}
            aria-labelledby={label ? `${generatedId}-label` : undefined}
            style={getTriggerStyle()}
          >
            <span
              style={{
                overflow: 'hidden',
                textOverflow: 'ellipsis',
                whiteSpace: 'nowrap',
                color: selectedValues.length === 0 ? 'var(--hc-text-muted)' : 'var(--hc-text)',
              }}
            >
              {getDisplayText()}
            </span>
            <span style={{ marginLeft: '8px', flexShrink: 0, color: 'var(--hc-text-muted)' }}>
              <ChevronDown isOpen={isOpen} />
            </span>
          </button>

          {/* Dropdown */}
          {isOpen && (
            <div style={dropdownStyle}>
              {/* Search input */}
              {searchable && (
                <div style={searchContainerStyle}>
                  <input
                    ref={searchInputRef}
                    type="text"
                    value={search}
                    onChange={(e) => setSearch(e.target.value)}
                    onKeyDown={handleKeyDown}
                    placeholder="Search..."
                    style={searchInputStyle}
                  />
                </div>
              )}

              {/* Options list */}
              <ul
                id={listboxId}
                role="listbox"
                aria-multiselectable={multiple}
                style={optionsListStyle}
              >
                {filteredOptions.length === 0 ? (
                  <li style={{ padding: '8px 12px', fontSize: '14px', color: 'var(--hc-text-muted)' }}>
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
                        style={getOptionStyle(isHighlighted, isSelected, !!option.disabled)}
                      >
                        {/* Checkbox for multi-select */}
                        {multiple && (
                          <span style={getCheckboxStyle(isSelected)}>
                            {isSelected && (
                              <CheckIcon size={12} />
                            )}
                          </span>
                        )}

                        {/* Option icon */}
                        {option.icon && (
                          <span style={{ flexShrink: 0 }}>{option.icon}</span>
                        )}

                        {/* Option label */}
                        <span style={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap' }}>
                          {option.label}
                        </span>

                        {/* Single select check */}
                        {!multiple && isSelected && (
                          <span style={{ marginLeft: 'auto', color: 'var(--hc-primary)', flexShrink: 0 }}>
                            <CheckIcon size={16} />
                          </span>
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
            style={{
              ...helperTextStyle,
              color: hasError ? 'var(--hc-error)' : 'var(--hc-text-muted)',
            }}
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
