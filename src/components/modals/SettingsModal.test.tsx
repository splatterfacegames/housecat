import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, expect, it } from 'vitest';
import { SettingsModal } from './SettingsModal';
import { getMtApiConfiguration, resetMtApiConfiguration } from '../../stores/mtConfigStore';
import { useSettingsStore } from '../../stores/settingsStore';

beforeEach(() => {
  resetMtApiConfiguration();
  useSettingsStore.setState({ isLoading: false, error: null });
});
afterEach(cleanup);

it('does not apply MT credentials when Settings is cancelled', () => {
  render(<SettingsModal />);
  fireEvent.click(screen.getByRole('button', { name: 'Machine Translation' }));
  fireEvent.change(screen.getAllByPlaceholderText('API Key')[1]!, { target: { value: 'discard-me' } });
  fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
  expect(getMtApiConfiguration().openai).toBe('');
});
