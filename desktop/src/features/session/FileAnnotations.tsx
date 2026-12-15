import {uiText} from '../../i18n';
import {useTextSelectionGesture} from '../../ui/useTextSelectionGesture';
import React,{useEffect,useRef,useState} from 'react';
import type {ChangeDesc} from '@codemirror/state';
import type {EditorView} from '@codemirror/view';
import {Dialog} from '@base-ui/react/dialog';
import {MessageSquare,MessageSquarePlus,X} from 'lucide-react';
import {FileContextMenu,type FileMenuTarget} from './FileContextMenu';

type Passage={text:string;range:Range}|{text:string;from:number;to:number};
type Note={id:number;passage:Passage;feedback:string};
export type SourceReview={
  view:React.RefObject<EditorView|null>;
  notes:Note[];
  remap:(changes:ChangeDesc)=>void;
  onSelect?:(view:EditorView)=>void;
};
type Editor='list'|{id?:number;passage:Passage};

function readSelection(root:HTMLElement,view?:EditorView|null):Passage|undefined{
  if(view){
    const {from,to}=view.state.selection.main;
    if(from!==to)return {from,to,text:view.state.sliceDoc(from,to)};
  }else{
    const selected=document.getSelection();
    if(!selected?.rangeCount||selected.isCollapsed)return;
    const range=selected.getRangeAt(0);
    if(root.contains(range.commonAncestorContainer))return {text:selected.toString(),range:range.cloneRange()};
  }
}

export function FileAnnotations({active,compact,path,address,onAddToMessage,toolbar,mode,find,children}:{
  active:boolean;compact?:boolean;path:string;address?:string;mode:string;find:()=>void;
  onAddToMessage?:(feedback:string)=>void;toolbar:React.ReactNode;children:(review:SourceReview)=>React.ReactNode;
}){
  const article=useRef<HTMLDivElement>(null);
  const view=useRef<EditorView|null>(null);
  const textSelection=useTextSelectionGesture();
  const input=useRef<HTMLTextAreaElement>(null);
  const nextId=useRef(1);
  const [selection,setSelection]=useState<Passage>();
  const [notes,setNotes]=useState<Note[]>([]);
  const [removed,setRemoved]=useState<Note[]>([]);
  const [editor,setEditor]=useState<Editor>();
  const [feedback,setFeedback]=useState('');
  const [menu,setMenu]=useState<FileMenuTarget&{passage?:Passage}>();
  const [error,setError]=useState('');
  const source=mode==='source'||mode==='edit';
  const touch=compact||matchMedia('(pointer:coarse)').matches;

  useEffect(()=>{
    setSelection(undefined);
    setMenu(undefined);
    if(!active||!touch||!onAddToMessage||source)return;
    const read=()=>setSelection(readSelection(article.current!));
    document.addEventListener('selectionchange',read);
    return()=>document.removeEventListener('selectionchange',read);
  },[active,mode,touch,!!onAddToMessage]);

  useEffect(()=>{
    if(!active||source||!notes.length||!globalThis.CSS?.highlights)return;
    const ranges=notes.flatMap(({passage:p})=>'range' in p&&p.range.toString()===p.text?[p.range]:[]);
    CSS.highlights.set('cala-markdown-review',new Highlight(...ranges));
    return()=>{CSS.highlights.delete('cala-markdown-review')};
  },[active,mode,notes]);

  function remap(changes:ChangeDesc){
    function move(note:Note){
      const p=note.passage;
      if('range' in p)return note;
      const from=changes.mapPos(p.from,1),to=changes.mapPos(p.to,-1);
      return {...note,passage:{...p,from,to:Math.max(from,to)}};
    }
    if(notes.length)setNotes(items=>items.map(move));
    if(removed.length)setRemoved(items=>items.map(move));
  }

  function edit(passage:Passage,id?:number,body=''){
    setEditor({id,passage});
    setFeedback(body);
    if(source&&view.current){
      const cm=view.current;
      cm.dispatch({selection:{anchor:cm.state.selection.main.head}});
    }else document.getSelection()?.removeAllRanges();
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
    const heading=uiText('fileReviewInstruction');
    const items=notes.map(({passage,feedback},i)=>{
      const quote=passage.text.split(/\r?\n/).map(line=>'> '+line).join('\n');
      const doc=view.current?.state.doc;
      const line='from' in passage&&doc&&passage.to<=doc.length&&passage.to>passage.from?
        ' · L'+doc.lineAt(passage.from).number:'';
      return `${i+1}. ${uiText('selectedText')}${line}\n${quote}\n\n${uiText('requestedChange')}${feedback}`;
    });
    onAddToMessage?.([`${heading}${uiText('noteSeparator')}${path}`,...items].join('\n\n'));
    setNotes([]);setRemoved([]);
    setEditor(undefined);
  }

  function openMenu(x:number,y:number,keyboard=false){
    const cm=source?view.current:null;
    const root=cm?.contentDOM??article.current!.querySelector<HTMLElement>(mode==='diff'?'.file-diff':'.tool-document-scroll')!;
    let target:FileMenuTarget['source'];
    if(cm){
      const {from,to,head}=cm.state.selection.main;
      const pos=keyboard?head:cm.posAtCoords({x,y},false);
      if(pos<from||pos>to)cm.dispatch({selection:{anchor:pos}});
      const selection=cm.state.selection.main;
      target={view:cm,from:selection.from,to:selection.to};
    }
    const passage=readSelection(root,cm);
    setError('');
    setMenu({root,x,y,passage,text:passage?.text??'',source:target});
  }

  const editing=editor&&editor!=='list';
  const canAnnotate=active&&!!onAddToMessage;
  return <>
    <div className="tool-document-bar markdown-review-bar">
      {toolbar}
      {canAnnotate&&(notes.length>0||removed.length>0)&&
        <button type="button" className="file-notes" title={uiText('reviewNotes')} onClick={()=>setEditor('list')}>
          <MessageSquare size={15}/>{uiText('notes')} · {notes.length}
        </button>}
      {error&&<span className="file-action-error" role="alert">{error}</span>}
    </div>
    <div ref={article} className="file-review-body" onPointerDown={textSelection.onPointerDown}
      onContextMenu={event=>{
        if((event.nativeEvent as PointerEvent).pointerType==='touch'||(event.target as Element).closest('button,a'))return;
        event.preventDefault();
        openMenu(event.clientX,event.clientY);
      }}
      onKeyDown={event=>{
        if(event.key!=='ContextMenu'&&!(event.shiftKey&&event.key==='F10'))return;
        event.preventDefault();
        const selection=document.getSelection();
        const rect=selection?.rangeCount?selection.getRangeAt(0).getBoundingClientRect():null;
        const box=event.currentTarget.getBoundingClientRect();
        openMenu(rect?.left||box.left,rect?.bottom||box.top,true);
      }}
      onClick={event=>{
        if(!canAnnotate||!notes.length||mode==='edit'||textSelection.didSelectText(event)||
          (event.target as Element).closest('a,button'))return;
        const id=(event.target as Element).closest<HTMLElement>('[data-file-note]')?.dataset.fileNote;
        const note=notes.find(({passage,id:noteId})=>'range' in passage?
          passage.range.toString()===passage.text&&Array.from(passage.range.getClientRects()).some(rect=>
            event.clientX>=rect.left&&event.clientX<=rect.right&&event.clientY>=rect.top&&event.clientY<=rect.bottom)
          :String(noteId)===id);
        if(note)edit(note.passage,note.id,note.feedback);
      }}>
      {children({view,notes,remap,onSelect:touch&&canAnnotate&&source?cm=>setSelection(readSelection(article.current!,cm)):undefined})}
    </div>
    {menu&&<FileContextMenu target={menu} address={address} find={find} close={()=>setMenu(undefined)} onError={setError}
      addNote={canAnnotate&&menu.passage?.text.trim()?()=>edit(menu.passage!):undefined}/>}
    {touch&&canAnnotate&&selection?.text.trim()&&<div className="markdown-review-actions">
      <button type="button" className="markdown-review-primary" onPointerDown={event=>event.preventDefault()} onClick={()=>edit(selection)}>
        <MessageSquarePlus size={15}/>{uiText('addNote')}
      </button>
    </div>}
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
