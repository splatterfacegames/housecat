import { createWindowCommands } from '@jethac/tools-frontend-stack/host';
import { isTauri } from './tauri';

export const windowCommands = createWindowCommands({ unavailableReason: () => isTauri()
  ? 'The workspace is still connecting; try again in a moment.'
  : 'Separate windows require the desktop application' });
export const registerWindowCommands = windowCommands.register;
