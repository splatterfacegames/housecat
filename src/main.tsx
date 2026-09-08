import React from 'react';
import ReactDOM from 'react-dom/client';
import App from './App';
// Loaded here rather than inside HousecatWorkspace: the native recovery
// banner renders while the workspace is unmounted, and its button must not
// be unstyled at the one moment it is the only way out.
import '@jethac/tools-frontend-stack/ui/styles.css';
import './index.css';
import { ToastProvider } from './components/ui/Toast';
import { AppStyles } from './components/AppStyles';

ReactDOM.createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <AppStyles><ToastProvider><App /></ToastProvider></AppStyles>
  </React.StrictMode>
);
