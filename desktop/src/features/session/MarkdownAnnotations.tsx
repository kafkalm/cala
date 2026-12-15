import {uiText} from '../../i18n';
import React,{useEffect,useRef,useState} from 'react';
import {SourcePreview} from './SourcePreview';
import type {SessionArtifact} from './transcript';
import {Dialog} from '@base-ui/react/dialog';
import {Code,Eye,MessageSquare,MessageSquarePlus,X} from 'lucide-react';

type Passage={text:string;range:Range};
type Note={id:number;passage:Passage;feedback:string};
type Editor='list'|{id?:number;passage:Passage};

export function MarkdownAnnotations({active,compact,artifact,onAddToMessage,toolbar,children}:{
  active:boolean;compact?:boolean;artifact:SessionArtifact;
  onAddToMessage?:(feedback:string)=>void;toolbar?:React.ReactNode;children:React.ReactNode;
}){
  const {text:markdown,path=artifact.name}=artifact;
  const article=useRef<HTMLDivElement>(null);
  const input=useRef<HTMLTextAreaElement>(null);
  const nextId=useRef(1);
  const [source,setSource]=useState(Boolean(artifact.location));

  React.useLayoutEffect(()=>{if(artifact.location)setSource(true)},[artifact.location]);
  const [selection,setSelection]=useState<Passage>();
  const [notes,setNotes]=useState<Note[]>([]);
  const [removed,setRemoved]=useState<Note[]>([]);
  const [editor,setEditor]=useState<Editor>();
  const [feedback,setFeedback]=useState('');


  useEffect(()=>{
    if(!active||source){setSelection(undefined);return}
    const read=()=>{
      const selected=document.getSelection();
      const range=selected?.rangeCount?selected.getRangeAt(0):undefined;
      const text=selected?.toString().trim();
      setSelection(range&&text&&article.current?.contains(range.commonAncestorContainer)
        ?{text,range:range.cloneRange()}:undefined);
    };
    document.addEventListener('selectionchange',read);
    return()=>document.removeEventListener('selectionchange',read);
  },[active,source,markdown]);

  useEffect(()=>{
    if(!active||source||!notes.length||!globalThis.CSS?.highlights)return;
    const ranges=notes.map(note=>note.passage).filter(passage=>passage.range.toString().trim()===passage.text);
    CSS.highlights.set('cala-markdown-review',new Highlight(...ranges.map(passage=>passage.range)));
    return()=>{CSS.highlights.delete('cala-markdown-review')};
  },[active,source,markdown,notes]);

  function edit(passage:Passage,id?:number,body=''){
    setEditor({id,passage});
    setFeedback(body);
    document.getSelection()?.removeAllRanges();
    setSelection(undefined);
  }

  function save(event:React.FormEvent){
    event.preventDefault();
    if(!editor||editor==='list'||!feedback.trim())return;
    const note={id:editor.id??nextId.current++,passage:editor.passage,feedback:feedback.trim()};
    setNotes(current=>editor.id?current.map(item=>item.id===editor.id?note:item):[...current,note]);
    setEditor(undefined);
  }

  function addToMessage(){
    const heading=uiText('markdownReviewInstruction');
    const items=notes.map(({passage,feedback},i)=>{
      const quote=passage.text.split('\n').map(line=>'> '+line).join('\n');
      return `${i+1}. ${uiText('selectedText')}\n${quote}\n\n${uiText('requestedChange')}${feedback}`;
    });
    onAddToMessage?.([`${heading}${uiText('noteSeparator')}${path}`,...items].join('\n\n'));
    setNotes([]);setRemoved([]);
    setEditor(undefined);
  }

  const editing=editor&&editor!=='list';
  const actions=onAddToMessage&&active&&!source&&(selection||notes.length>0||removed.length>0)&&<div className="markdown-review-actions" data-compact={compact}>
      {(notes.length>0||removed.length>0)&&<button type="button" onClick={()=>setEditor('list')}>
        <MessageSquare size={15}/>{uiText('notes')} · {notes.length}
      </button>}
      {selection&&<button type="button" className="markdown-review-primary"
        onPointerDown={event=>event.preventDefault()} onClick={()=>edit(selection)}>
        <MessageSquarePlus size={15}/>{uiText('addNote')}
      </button>}
  </div>;
  return <>
    <div className="tool-document-bar markdown-review-bar">
      {toolbar}
      <div className="file-modes">
        <button type="button" title={uiText('preview')} aria-label={uiText('preview')} aria-pressed={!source} onClick={()=>setSource(false)}><Eye size={15}/></button>
        <button type="button" title={uiText('sourceCode')} aria-label={uiText('sourceCode')} aria-pressed={source} onClick={()=>setSource(true)}><Code size={15}/></button>
      </div>
      {!compact&&actions}
    </div>
    <div className="tool-document-scroll" hidden={source}>
      <div ref={article} onClick={event=>{
        if(!notes.length||document.getSelection()?.toString().trim()||
          (event.target as Element).closest('a,button'))return;
        const note=notes.find(({passage})=>Array.from(passage.range.getClientRects()).some(rect=>
          event.clientX>=rect.left&&event.clientX<=rect.right&&event.clientY>=rect.top&&event.clientY<=rect.bottom));
        if(note)edit(note.passage,note.id,note.feedback);
      }}>{children}</div>
    </div>
    {source&&<SourcePreview artifact={artifact} active={active}/>}
    {compact&&actions}
    <Dialog.Root open={active&&Boolean(editor)} onOpenChange={open=>{if(!open)setEditor(undefined)}}>
      <Dialog.Portal container={document.querySelector('.workspace-app')}>
        <Dialog.Backdrop className="base-dialog-backdrop"/>
        <Dialog.Popup className="base-dialog markdown-review-dialog" data-compact={compact} initialFocus={editing?input:undefined}>
          <header>
            <Dialog.Title>{editing?(editor.id?uiText('editNote'):uiText('addNote')):uiText('reviewNotes')}</Dialog.Title>
            <Dialog.Close className="markdown-review-close" aria-label={uiText('dismissProject')}><X size={17}/></Dialog.Close>
          </header>
          {editing?<form onSubmit={save}>
            <blockquote>{editor.passage.text}</blockquote>
            <textarea ref={input} rows={3} aria-label={uiText('requestedChangeLabel')} placeholder={uiText('whatShouldChange')}
              value={feedback} onChange={event=>setFeedback(event.currentTarget.value)}/>
            <footer><button type="submit" className="markdown-review-primary" disabled={!feedback.trim()}>{uiText('saveNote')}</button></footer>
          </form>:<div className="markdown-review-list">
            {notes.map(note=><section key={note.id}>
              <blockquote>{note.passage.text}</blockquote>
              <p>{note.feedback}</p>
              <div>
                <button type="button" onClick={()=>edit(note.passage,note.id,note.feedback)}>{uiText('edit')}</button>
                <button type="button" onClick={()=>{setRemoved(current=>[...current,note]);setNotes(current=>current.filter(item=>item.id!==note.id))}}>{uiText('remove')}</button>
              </div>
            </section>)}
             {removed.map(note=><p key={note.id}>{note.passage.text} <button type="button" onClick={()=>{setNotes(current=>[...current,note].sort((a,b)=>a.id-b.id));setRemoved(current=>current.filter(item=>item.id!==note.id))}}>{uiText('undoRemoval')}</button></p>)}
            <footer><button type="button" className="markdown-review-primary" disabled={!notes.length} onClick={addToMessage}>{uiText('addToMessage')}</button></footer>
          </div>}
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  </>;
}
