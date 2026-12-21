import React, { useEffect, useMemo, useRef, useState } from 'react';
import {
  ArrowDownToLine,
  ArrowUpRight,
  CalendarClock,
  Check,
  ChevronRight,
  FileImage,
  FileText,
  Layers,
  LoaderCircle,
  Reply,
} from 'lucide-react';
import { BotMarkdown } from './BotMarkdown';
import { ProjectLabel } from '../../ui/ProjectLabel';
import { uiText as t } from '../../i18n';
import { workspaceApi as api, workspaceError } from '../../api/workspace';
import { type Controls, type Delivery, type Navigation, day, stamp, time } from './model';
import { Choice, CollectionHeader, End, SearchBox, useList } from './lists';

function size(bytes: number) {
  return bytes < 1024
    ? bytes + ' B'
    : bytes < 1048576
      ? Math.ceil(bytes / 1024) + ' KB'
      : (bytes / 1048576).toFixed(1) + ' MB';
}
const versionLabel = (v: number) => 'v' + v;
function FileName({ name }: { name: string }) {
  const end = name.lastIndexOf('.');
  const suffix = end > 0 && name.length - end <= 12 ? name.slice(end) : '';
  return (
    <strong className="bot-filename" title={name}>
      <span>{suffix ? name.slice(0, end) : name}</span>
      {suffix}
    </strong>
  );
}

function Preview({ file }: { file: Delivery }) {
  const [src, setSrc] = useState('');
  const target = useRef<HTMLSpanElement>(null);
  const image = file.mime.startsWith('image/');
  useEffect(() => {
    if (!image || !target.current) return;
    let generation = 0;
    const observer = new IntersectionObserver(
      ([entry]) => {
        const request = ++generation;
        if (!entry.isIntersecting) {
          setSrc('');
          return;
        }
        void api<Delivery>('botFile', { id: file.id }).then(
          (r) => {
            if (generation === request) setSrc('data:' + file.mime + ';base64,' + r.data);
          },
          () => {},
        );
      },
      { rootMargin: '160px' },
    );
    observer.observe(target.current);
    return () => {
      generation++;
      observer.disconnect();
    };
  }, [file.id]);
  const Icon = image ? FileImage : FileText;
  const lines = file.preview?.split(/\r?\n/).filter(Boolean).slice(0, 9);
  return (
    <span className="bot-preview" ref={target} aria-hidden>
      {src ? (
        <img alt="" src={src} />
      ) : lines?.length ? (
        <span className="bot-paper">
          {lines.map((line, i) => (
            <span data-heading={i === 0 || line.startsWith('#')} key={i}>
              {line.replace(/^#+\s*/, '').replace(/^[-*] /, '• ')}
            </span>
          ))}
        </span>
      ) : (
        <span>
          <Icon size={23} />
          {!image && (
            <b>
              {file.mime === 'application/pdf' ? 'PDF' : file.name.split('.').pop()?.slice(0, 5).toUpperCase()}
            </b>
          )}
        </span>
      )}
    </span>
  );
}

export function FileCard({
  file,
  open,
  tile = false,
  row = false,
  showProject = true,
}: {
  file: Delivery;
  open: () => void;
  tile?: boolean;
  row?: boolean;
  showProject?: boolean;
}) {
  return (
    <button
      className={'bot-file ' + (tile ? 'bot-tile' : row ? 'bot-file-row' : 'bot-file-inline')}
      title={file.name}
      onClick={open}
    >
      <Preview file={file} />
      <span>
        <FileName name={file.name} />
        <small className="bot-metadata">
          {showProject && <ProjectLabel name={file.projectName} />}
          <span>{tile || row ? time(file.at) : size(file.bytes)}</span>
          {file.version > 1 && <span>{versionLabel(file.version)}</span>}
        </small>
      </span>
      {!tile && <ChevronRight size={14} />}
    </button>
  );
}

export function Deliveries({ controls: { nav, workspace, revision } }: { controls: Controls }) {
  const [q, search] = useState('');
  const [project, choose] = useState(''),
    [type, filter] = useState('');
  const files = useList<Delivery>(
    'botFiles',
    { ...(q ? { q } : {}), ...(project ? { project } : {}), ...(type ? { type } : {}) },
    revision,
  );
  const groups = new Map<string, Delivery[]>();
  for (const file of files.items) {
    const key = day(file.at);
    if (!groups.has(key)) groups.set(key, []);
    groups.get(key)!.push(file);
  }
  return (
    <>
      <CollectionHeader nav={nav} title={t('botFiles')}>
        <SearchBox q={q} set={search} placeholder={t('botFileSearch')} />
        <div className="bot-filters">
          <Choice
            label={t('project')}
            value={project}
            onChange={choose}
            items={[
              ['', t('allProjects')],
              ...workspace.projects.map((p) => [p.id, p.name] as [string, string]),
            ]}
          />
          <Choice
            label={t('botTypes')}
            value={type}
            onChange={filter}
            items={[
              ['', t('botTypes')],
              ['image/', t('botImages')],
              ['application/pdf', 'PDF'],
              ['text/', t('botText')],
            ]}
          />
        </div>
      </CollectionHeader>
      {Array.from(groups, ([label, items], i) => (
        <section key={label} className="bot-section bot-day">
          <h3>{label}</h3>
          <div className={i === 0 ? 'bot-tiles' : ''}>
            {items.map((file) => (
              <FileCard
                key={file.id}
                file={file}
                showProject={!project}
                tile={!i}
                row={!!i}
                open={() => nav.inspect({ kind: 'file', id: file.id })}
              />
            ))}
          </div>
        </section>
      ))}
      <End list={files} />
    </>
  );
}

function Content({ file, nav }: { file: Delivery; nav: Navigation }) {
  const [link, setLink] = useState('');
  const versions = useList<Delivery>('botFiles', { series: file.series });
  const blob = useMemo(() => {
    const data = atob(file.data!);
    const bytes = new Uint8Array(data.length);
    for (let i = 0; i < data.length; i++) bytes[i] = data.charCodeAt(i);
    return new Blob([bytes], { type: file.mime });
  }, [file]);
  useEffect(() => {
    const url = URL.createObjectURL(blob);
    setLink(url);
    return () => URL.revokeObjectURL(url);
  }, [blob]);
  const [text, setText] = useState('');
  useEffect(() => {
    if (file.mime.startsWith('text/')) void blob.text().then((content) => setText(content.slice(0, 100000)));
  }, [blob]);
  return (
    <div className="bot-file-detail">
      <h2>{file.name}</h2>
      <small className="bot-metadata">
        <ProjectLabel name={file.projectName} />
        <span>{stamp(file.at)}</span>
        <span>{size(file.bytes)}</span>
      </small>
      <div className="bot-file-view">
        {file.mime.startsWith('image/') && link ? (
          <img src={link} alt={file.name} />
        ) : file.mime === 'application/pdf' && link ? (
          <iframe src={link} title={file.name} />
        ) : file.mime.startsWith('text/markdown') ? (
          <BotMarkdown text={text} />
        ) : (
          <pre>{text}</pre>
        )}
      </div>
      <div className="bot-links">
        <button
          className="bot-primary"
          onClick={() => nav.quote({ name: file.name + ' · v' + file.version, reference: file.id })}
        >
          <Reply size={15} />
          {t('botQuote')}
        </button>
        <a className="bot-secondary" href={link || undefined} download={file.name}>
          <ArrowDownToLine size={15} />
          {t('botDownload')}
        </a>
      </div>
      <button className="bot-line" onClick={() => nav.jump(file.id)}>
        <ArrowUpRight size={16} />
        {t('botOriginal')}
      </button>
      {file.schedule && (
        <button className="bot-line" onClick={() => nav.inspect({ kind: 'schedule', id: file.schedule! })}>
          <CalendarClock size={16} />
          {t('botSchedules')}
          <ChevronRight size={14} />
        </button>
      )}
      {versions.items.length > 1 && (
        <section className="bot-section">
          <h3>
            <Layers size={16} />
            {t('botVersions')}
          </h3>
          {versions.items.map((v) => (
            <button
              className="bot-line"
              key={v.id}
              aria-current={v.id === file.id}
              onClick={() => nav.inspect({ kind: 'file', id: v.id })}
            >
              <span>
                {versionLabel(v.version)} · {stamp(v.at)}
              </span>
              {v.id === file.id && <Check size={15} />}
            </button>
          ))}
          <End list={versions} />
        </section>
      )}
    </div>
  );
}

export function FileDetail({ id, nav }: { id: string; nav: Navigation }) {
  const [file, set] = useState<Delivery>(),
    [error, fail] = useState('');
  const [n, retry] = React.useReducer((n) => n + 1, 0);
  useEffect(() => {
    let active = true;
    fail('');
    void api<Delivery>('botFile', { id }).then(
      (data) => {
        if (active) set(data);
      },
      (e) => {
        if (active) fail(workspaceError(e));
      },
    );
    return () => {
      active = false;
    };
  }, [id, n]);
  if (error)
    return (
      <>
        <p className="bot-empty">{error}</p>
        <button className="bot-secondary" onClick={retry}>
          {t('retry')}
        </button>
        <button className="bot-line" onClick={() => nav.jump(id)}>
          {t('botOriginal')}
          <ArrowUpRight size={15} />
        </button>
      </>
    );
  return file ? <Content file={file} nav={nav} /> : <LoaderCircle className="spin" size={17} />;
}
