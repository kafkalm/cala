import { workspaceApi } from './workspace';

const completeKey = 'cala.setup.complete';

export async function isSetupComplete() {
  // Verify the paired connection before trusting this browser's saved setup.
  await workspaceApi('gitStatus');
  return localStorage.getItem(completeKey) === '1';
}

export function completeSetup() {
  localStorage.setItem(completeKey, '1');
}
