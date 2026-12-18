import { Computer, HardDrive, Laptop, Monitor, Server } from 'lucide-react';
import type { DeviceInfo } from './DeviceIsland';

const icons = { laptop: Laptop, mini: HardDrive, desktop: Monitor, server: Server, generic: Computer };

export function DeviceIcon({ kind, size }: { kind?: DeviceInfo['kind'] | null; size: number }) {
  const Icon = (kind && icons[kind]) || Computer;
  return <Icon size={size} aria-hidden="true" />;
}
