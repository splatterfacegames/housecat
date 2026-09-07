import { ThemeProvider, ToastProvider } from '@jethac/tools-frontend-stack/ui';
import type { ReactNode } from 'react';
import { useAppTheme } from '../hooks/useAppTheme';

/** Authorize shared theme styles using the native asset-serving nonce. */
export function AppStyles({ children }: { children: ReactNode }) {
  const theme = useAppTheme();
  const nonce = document.getElementById('housecat-bootstrap-style')?.nonce;
  return <ThemeProvider theme={theme} {...(nonce ? { nonce } : {})}>
    <ToastProvider>{children}</ToastProvider>
  </ThemeProvider>;
}
