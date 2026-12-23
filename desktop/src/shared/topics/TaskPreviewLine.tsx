import React from 'react';
import {FilePen,FileText,FolderOpen,ListTodo,Search,Terminal,Wrench} from 'lucide-react';
import {previewPlainText,type FormattedPreview} from './taskPreview';

function previewIcon(preview:FormattedPreview){
  if(preview.kind==='plan')return ListTodo;
  if(preview.kind!=='tool')return null;
  switch(preview.action){
    case 'run':return Terminal;
    case 'edit':return FilePen;
    case 'read':return FileText;
    case 'search':return Search;
    case 'list':return FolderOpen;
    default:return Wrench;
  }
}

export function TaskPreviewLine({preview,compact,className}:{preview:FormattedPreview;compact?:boolean;className?:string}){
  const Icon=previewIcon(preview);
  const full=previewPlainText(preview);
  return <span
    className={className?`execution-task-preview ${className}`:'execution-task-preview'}
    data-kind={preview.kind}
    data-compact={compact||undefined}
    data-muted={preview.muted||undefined}
    title={full}
  >
    {Icon&&<Icon size={12} aria-hidden="true"/>}
    <span className="execution-preview-text">
      {preview.verb&&<span className="execution-preview-verb">{preview.verb} </span>}
      <span className={preview.mono?'execution-preview-code':undefined}>{preview.text}</span>
    </span>
  </span>;
}
