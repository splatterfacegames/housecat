import { CacheProvider } from '@emotion/react';
import createCache from '@emotion/cache';
import { useState, type ReactNode } from 'react';

/** Keep runtime MUI styles inside the desktop's generated CSP policy. */
export function AppStyles({ children }: { children: ReactNode }) {
  const [cache] = useState(() => {
    // Tauri supplies this nonce to the existing bootstrap style at asset serving.
    // Read the DOM property: browsers may hide nonce values from getAttribute.
    const nonce = document.getElementById('housecat-bootstrap-style')?.nonce;
    return createCache({ key: 'housecat', ...(nonce ? { nonce } : {}) });
  });
  return <CacheProvider value={cache}>{children}</CacheProvider>;
}
