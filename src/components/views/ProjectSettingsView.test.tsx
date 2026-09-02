import { describe, expect, it } from 'vitest';
import { restoreChildName } from './ProjectSettingsView';

describe('restore destination naming', () => {
  it('derives a safe new child directory from the selected archive', () => {
    expect(restoreChildName('C:\\Backups\\Client:Demo.housecat')).toBe(
      'Client-Demo-restored',
    );
    expect(restoreChildName('/tmp/.housecat')).toBe('.housecat-restored');
  });
});
