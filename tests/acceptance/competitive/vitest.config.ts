import { defineConfig } from 'vitest/config';

// Explicit independent acceptance invocation; production test selection is unchanged.
export default defineConfig({
  test: {
    environment: 'jsdom',
    include: ['tests/acceptance/competitive/*.test.ts'],
    setupFiles: ['./src/test/setup.ts'],
    maxWorkers: 1,
  },
});
