import { cleanup, render } from '@testing-library/react';
import { Search } from 'lucide-react';
import { afterEach, expect, it } from 'vitest';
import { AppStyles } from './AppStyles';

afterEach(() => {
  cleanup();
  document.getElementById('housecat-bootstrap-style')?.remove();
});

it('authorizes shared root theme styles with the desktop bootstrap nonce', () => {
  const bootstrap = document.createElement('style');
  bootstrap.id = 'housecat-bootstrap-style';
  bootstrap.nonce = 'fixture-desktop-nonce';
  document.head.append(bootstrap);
  const { container } = render(<AppStyles><Search size={18} /></AppStyles>);
  const styles = [...container.querySelectorAll<HTMLStyleElement>('style')];
  expect(styles.length).toBeGreaterThan(0);
  expect(styles.every(style => style.nonce === bootstrap.nonce)).toBe(true);
  expect(styles[0]?.textContent).toContain('--atelier-color-surface');
  expect(container.querySelector('svg')?.getAttribute('width')).toBe('18');
});
