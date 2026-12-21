import { Folder, LayoutGrid } from 'lucide-react';
import { uiText } from '../i18n';

export function ProjectLabel({ name }: { name?: string }) {
  const Icon = name ? Folder : LayoutGrid;
  const label = name || uiText('allProjects');
  return (
    <span className="project-label" title={label}>
      <Icon size="1.12em" aria-hidden="true" />
      <bdi>{label}</bdi>
    </span>
  );
}
