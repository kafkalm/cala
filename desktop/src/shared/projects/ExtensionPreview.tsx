import { ChevronDown, Folder } from 'lucide-react';
import { uiText as t } from '../../i18n';
import { duration, compactNumber } from '../../i18n/format';
import { agentNames } from '../topics/AgentPicker';
import { ExtensionRow, nativeItems, type CardContext } from '../topics/CardExtensions';
import {
  cardItems,
  defaultExtensions,
  extensionName,
  localizeSource,
  settingZone,
  type ExtensionSetting,
  type ExtensionItem,
} from '../topics/cardExtensionModel';
import type { Snapshot } from '../spaces/boardModel';
import type { SettingsProject } from './ProjectSettings';

export type PreviewContext = CardContext & { topic: Snapshot['topics'][number] };

// Examples describe the output format. They never become Topic data.
export function examples(project: SettingsProject, rows: ExtensionSetting[]) {
  const ctx = project.cardContext;
  const text: Record<string, string> = {
    sources: 'PR #284 · ' + t('githubMerged'),
    git: t('gitMerged'),
    device: t('thisMac'),
    timing: duration(720000),
    usage: compactNumber(42800),
    agent: agentNames[project.default_agent || 'codex'] || project.default_agent || 'Codex',
  };
  const map = new Map<string, ExtensionItem[]>();
  for (const id of defaultExtensions) {
    const item: ExtensionItem = { id, extension: id, label: extensionName(id), text: text[id] };
    if (id === 'git') item.tone = 'positive';
    if (id === 'sources') {
      item.link = true;
      item.platform = 'github';
    }
    map.set(id, [item]);
  }
  if (ctx) {
    for (const item of nativeItems(ctx, defaultExtensions)) map.set(item.extension, [item]);
    const source = ctx.topic.source_summary?.primary;
    const resolved = ctx.topic.card_extensions?.items.find((item) => item.provider === 'sources');
    if (resolved) map.set('sources', [localizeSource(resolved)]);
    else if (source)
      map.set('sources', [
        {
          id: 'sources',
          extension: 'sources',
          label: source.label,
          text: source.label,
          link: !!source.open_url,
          platform: source.platform,
        },
      ]);
  }
  const current = new Map<string, ExtensionItem[]>();
  for (const item of ctx?.topic.card_extensions?.items ?? []) {
    const id = item.provider || item.extension;
    const group = current.get(id) ?? [];
    group.push(item);
    current.set(id, group);
  }
  for (const row of rows) {
    if (!row.name) continue;
    const declared = row.preview?.map((item, index) => ({ ...item, extension: row.id, id: row.id + '/' + index }));
    const fallback = {
      extension: row.id,
      id: row.id,
      label: row.name,
      text: row.origins?.join(', ') || row.fields?.join(', ') || t('extensionNoSample'),
    };
    map.set(row.id, current.get(row.id) ?? (declared?.length ? declared : [fallback]));
  }
  return map;
}

export function ExtensionPreview({
  project,
  rows,
  items = examples(project, rows),
  single = false,
}: {
  project: SettingsProject;
  rows: ExtensionSetting[];
  items?: ReturnType<typeof examples>;
  single?: boolean;
}) {
  const topic = project.cardContext?.topic;
  const enabled = rows.filter((row) => single || row.enabled);
  // A source provider decorates the existing link, never a second summary slot.
  const order = enabled.filter((row) => single || row.input !== 'source').map((row) => row.id);
  const providers = enabled.filter((row) => row.input === 'source');
  const combined = order.flatMap((id) => {
    if (!single && id === 'sources' && providers.length) {
      return providers.flatMap((p) =>
        (items.get(p.id) ?? []).slice(0, 1).map((i) => ({ ...i, extension: id, link: true })),
      );
    }
    return items.get(id) ?? [];
  });
  const positions = Object.fromEntries(enabled.map((row) => [row.id, settingZone(row)]));
  const summary = cardItems(order, combined, undefined, positions);
  return (
    <div className="extension-preview">
      <span>{t('extensionPreview')}</span>
      <div className="extension-preview-card">
        {!single && (
          <div className="extension-preview-project">
            <Folder size={14} />
            <span>{project.name}</span>
          </div>
        )}
        <div className="extension-preview-title">
          <ChevronDown size={14} />
          <strong>{topic?.title || t('newTopic')}</strong>
        </div>
        <ExtensionRow zone="below_title" summary={summary} topic={topic} />
        <ExtensionRow zone="footer" summary={summary} topic={topic} />
      </div>
    </div>
  );
}
