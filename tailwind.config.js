/** @type {import('tailwindcss').Config} */
export default {
  content: ['./index.html', './src/**/*.{js,ts,jsx,tsx}'],
  darkMode: 'class',
  theme: {
    extend: {
      colors: {
        // HouseCat Professional Theme
        hc: {
          surface: 'var(--bg-secondary)',
          DEFAULT: 'var(--bg-primary)',
          dark: 'var(--bg-tertiary)',
          header: 'var(--bg-header)',
          sidebar: 'var(--hc-sidebar)',
        },
        // Semantic colors for translation status
        status: {
          draft: '#fbbf24',     // Amber-400
          translated: '#34d399', // Emerald-400
          reviewed: '#60a5fa',   // Blue-400
          approved: '#22c55e',   // Green-500
          locked: '#64748b',     // Slate-500
        },
        // Match quality colors
        match: {
          '100': '#22c55e',
          '101': '#10b981',
          '102': '#059669',
          fuzzy: '#f59e0b',
          mt: '#8b5cf6',
          none: '#6b7280',
        },
      },
      fontFamily: {
        sans: ['Inter', 'system-ui', 'sans-serif'],
        mono: ['JetBrains Mono', 'Consolas', 'monospace'],
      },
      fontSize: {
        '2xs': ['0.625rem', { lineHeight: '0.75rem' }],
      },
      spacing: {
        18: '4.5rem',
        112: '28rem',
        128: '32rem',
      },
      animation: {
        'fade-in': 'fadeIn 0.2s ease-out',
        'slide-up': 'slideUp 0.2s ease-out',
        'slide-down': 'slideDown 0.2s ease-out',
      },
      keyframes: {
        fadeIn: {
          '0%': { opacity: '0' },
          '100%': { opacity: '1' },
        },
        slideUp: {
          '0%': { opacity: '0', transform: 'translateY(10px)' },
          '100%': { opacity: '1', transform: 'translateY(0)' },
        },
        slideDown: {
          '0%': { opacity: '0', transform: 'translateY(-10px)' },
          '100%': { opacity: '1', transform: 'translateY(0)' },
        },
      },
    },
  },
  plugins: [],
};
