import { cleanup, render } from '@testing-library/react';
import SearchIcon from '@mui/icons-material/Search';
import { afterEach, expect, it } from 'vitest';
import { AppStyles } from './AppStyles';

afterEach(() => {
  cleanup();
  document.getElementById('housecat-bootstrap-style')?.remove();
  document.querySelectorAll('style[data-emotion^="housecat"]').forEach(node => node.remove());
});

it('authorizes dynamically generated icon styles with the desktop bootstrap nonce', () => {
  const bootstrap = document.createElement('style');
  bootstrap.id = 'housecat-bootstrap-style';
  bootstrap.nonce = 'fixture-desktop-nonce';
  document.head.append(bootstrap);
  const { container } = render(<AppStyles><SearchIcon sx={{ fontSize: 18 }} /></AppStyles>);
  const styles = [...document.querySelectorAll<HTMLStyleElement>('style[data-emotion^="housecat"]')];
  expect(styles.length).toBeGreaterThan(0);
  expect(styles.every(style => style.nonce === bootstrap.nonce)).toBe(true);
  expect(container.querySelector('svg')?.classList.toString()).toContain('housecat-');
});
