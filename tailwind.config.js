/** @type {import('tailwindcss').Config} */
export default {
  content: ['./index.html', './src/**/*.{js,ts,jsx,tsx}'],
  darkMode: 'class',
  theme: {
    extend: {
      colors: {
        // Semantic control slots follow the active HouseCat theme. Retain the
        // remaining numeric swatches for deliberate palette-based visuals.
        primary: {
          DEFAULT: 'var(--hc-primary)',
          dark: 'var(--hc-primary-hover)',
          light: 'var(--hc-text-link-hover)',
          50: '#E8F0FE',
          100: '#D2E3FC',
          200: '#AECBFA',
          300: 'var(--hc-border-focused)',
          400: '#669DF6',
          500: '#4285F4',
          600: 'var(--hc-primary)',
          700: 'var(--hc-primary-hover)',
          800: 'var(--hc-primary-hover)',
          900: '#0A2855',
        },
        
        // Secondary - Gold/Orange
        secondary: {
          DEFAULT: '#E37400',
          dark: '#B45D00',
          light: '#FBBC04',
          50: '#FEF3E0',
          100: '#FDE7C2',
          200: '#FBD68A',
          300: '#FBBC04',
          400: '#F9AB00',
          500: '#E37400',
          600: '#B45D00',
          700: '#8B4500',
          800: '#5C2E00',
          900: '#4A2800',
        },

        // Legacy numbered surface utilities are used as semantic control slots.
        surface: {
          DEFAULT: 'var(--hc-bg-card)',
          dim: 'var(--hc-bg-page)',
          50: 'var(--hc-bg-card)',
          100: 'var(--hc-bg-input)',
          200: 'var(--hc-bg-input-hover)',
          300: 'var(--hc-bg-hover)',
          400: 'var(--hc-border)',
          500: 'var(--hc-border-bold)',
          600: 'var(--hc-text-disabled)',
          700: 'var(--hc-text-subtle)',
          800: 'var(--hc-text)',
          900: 'var(--hc-text)',
        },

        // HouseCat legacy theme mapping
        hc: {
          surface: 'var(--hc-bg-card)',
          DEFAULT: 'var(--hc-bg-page)',
          dark: 'var(--hc-bg-input)',
          header: 'var(--hc-bg-header)',
          sidebar: 'var(--hc-bg-sidebar)',
        },

        // Semantic colors for translation status
        status: {
          initial: '#80868B',
          draft: '#E37400',
          translated: '#188038',
          reviewed: '#1A73E8',
          approved: '#188038',
          locked: '#5F6368',
        },

        // Match quality colors
        match: {
          100: '#188038',
          101: '#137333',
          102: '#0D5C2B',
          fuzzyHigh: '#E37400',
          fuzzyMid: '#B45D00',
          fuzzyLow: '#8B4500',
          mt: '#6750A4',
          none: '#80868B',
        },

        // TM source colors
        tm: {
          master: '#188038',
          project: '#E37400',
          client: '#E37400',
          reference: '#5F6368',
          mt: '#6750A4',
        },

        // Error/Success/Warning/Info
        error: {
          DEFAULT: 'var(--hc-danger)',
          light: 'var(--hc-danger)',
          dark: 'var(--hc-red-700)',
          container: 'var(--hc-danger-subtle)',
        },
        success: {
          DEFAULT: 'var(--hc-success)',
          light: 'var(--hc-success)',
          dark: 'var(--hc-green-700)',
          container: 'var(--hc-success-subtle)',
        },
        warning: {
          DEFAULT: 'var(--hc-warning)',
          light: 'var(--hc-warning)',
          dark: 'var(--hc-yellow-700)',
          container: 'var(--hc-warning-subtle)',
        },
        info: {
          DEFAULT: 'var(--hc-text-link)',
          light: 'var(--hc-text-link-hover)',
          dark: 'var(--hc-text-link-hover)',
          container: 'var(--hc-primary-subtle)',
        },
      },

      fontFamily: {
        sans: ['Inter', 'system-ui', '-apple-system', 'BlinkMacSystemFont', 'Segoe UI', 'Roboto', 'sans-serif'],
        mono: ['JetBrains Mono', 'Fira Code', 'SF Mono', 'Consolas', 'monospace'],
      },

      fontSize: {
        '2xs': ['0.625rem', { lineHeight: '0.75rem' }],
        xs: ['0.75rem', { lineHeight: '1rem' }],
        sm: ['0.875rem', { lineHeight: '1.25rem' }],
        base: ['1rem', { lineHeight: '1.5rem' }],
        lg: ['1.125rem', { lineHeight: '1.75rem' }],
        xl: ['1.25rem', { lineHeight: '1.75rem' }],
        '2xl': ['1.5rem', { lineHeight: '2rem' }],
        '3xl': ['1.875rem', { lineHeight: '2.25rem' }],
      },

      spacing: {
        18: '4.5rem',
        112: '28rem',
        128: '32rem',
        // Panel dimensions
        sidebar: '280px',
        'sidebar-collapsed': '64px',
        'right-panel': '360px',
        header: '56px',
        statusbar: '32px',
      },

      borderRadius: {
        '4xl': '2rem',
        '5xl': '2.5rem',
      },

      boxShadow: {
        'elevation-1': '0 1px 2px 0 rgb(0 0 0 / 0.05)',
        'elevation-2': '0 1px 3px 0 rgb(0 0 0 / 0.1), 0 1px 2px -1px rgb(0 0 0 / 0.1)',
        'elevation-3': '0 4px 6px -1px rgb(0 0 0 / 0.1), 0 2px 4px -2px rgb(0 0 0 / 0.1)',
        'elevation-4': '0 10px 15px -3px rgb(0 0 0 / 0.1), 0 4px 6px -4px rgb(0 0 0 / 0.1)',
        'focus-ring': '0 0 0 3px rgba(26, 115, 232, 0.35)',
      },

      animation: {
        'fade-in': 'fadeIn 0.2s ease-out',
        'fade-out': 'fadeOut 0.2s ease-out',
        'slide-up': 'slideUp 0.2s ease-out',
        'slide-down': 'slideDown 0.2s ease-out',
        'slide-in-right': 'slideInRight 0.2s ease-out',
        'slide-out-right': 'slideOutRight 0.2s ease-out',
        'scale-in': 'scaleIn 0.15s ease-out',
        'spin-slow': 'spin 2s linear infinite',
      },

      keyframes: {
        fadeIn: {
          '0%': { opacity: '0' },
          '100%': { opacity: '1' },
        },
        fadeOut: {
          '0%': { opacity: '1' },
          '100%': { opacity: '0' },
        },
        slideUp: {
          '0%': { opacity: '0', transform: 'translateY(10px)' },
          '100%': { opacity: '1', transform: 'translateY(0)' },
        },
        slideDown: {
          '0%': { opacity: '0', transform: 'translateY(-10px)' },
          '100%': { opacity: '1', transform: 'translateY(0)' },
        },
        slideInRight: {
          '0%': { opacity: '0', transform: 'translateX(20px)' },
          '100%': { opacity: '1', transform: 'translateX(0)' },
        },
        slideOutRight: {
          '0%': { opacity: '1', transform: 'translateX(0)' },
          '100%': { opacity: '0', transform: 'translateX(20px)' },
        },
        scaleIn: {
          '0%': { opacity: '0', transform: 'scale(0.95)' },
          '100%': { opacity: '1', transform: 'scale(1)' },
        },
      },

      transitionDuration: {
        '0': '0ms',
        '75': '75ms',
        '100': '100ms',
        '150': '150ms',
        '200': '200ms',
        '250': '250ms',
        '300': '300ms',
        '400': '400ms',
        '500': '500ms',
      },

      zIndex: {
        dropdown: '100',
        sticky: '200',
        fixed: '300',
        'modal-backdrop': '400',
        modal: '500',
        popover: '600',
        tooltip: '700',
        toast: '800',
      },

      minHeight: {
        'segment-row': '64px',
      },

      maxWidth: {
        'modal-sm': '400px',
        'modal-md': '560px',
        'modal-lg': '720px',
        'modal-xl': '960px',
      },
    },
  },
  plugins: [],
};
