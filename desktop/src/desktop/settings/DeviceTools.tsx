import { DeviceGit, type DeviceToolsProps } from '../../shared/settings/DeviceGit';
import { WorktreeSettings } from './WorktreeSettings';

export function DeviceTools(props: DeviceToolsProps) {
  return (
    <>
      <DeviceGit {...props} />
      <WorktreeSettings {...props} />
    </>
  );
}
