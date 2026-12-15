import React, {useLayoutEffect, useRef} from 'react';
import {Compartment, EditorState, type Extension} from '@codemirror/state';
import {defaultKeymap,history,historyKeymap} from '@codemirror/commands';
import {Decoration, EditorView, keymap, lineNumbers} from '@codemirror/view';
import {StreamLanguage, syntaxHighlighting} from '@codemirror/language';
import {classHighlighter} from '@lezer/highlight';
import {javascript} from '@codemirror/lang-javascript';
import {html} from '@codemirror/lang-html';
import {json} from '@codemirror/lang-json';
import {markdown} from '@codemirror/lang-markdown';
import {python} from '@codemirror/legacy-modes/mode/python';
import {rust} from '@codemirror/legacy-modes/mode/rust';
import {go} from '@codemirror/legacy-modes/mode/go';
import {shell} from '@codemirror/legacy-modes/mode/shell';
import {css, sCSS, less} from '@codemirror/legacy-modes/mode/css';
import {c, cpp, java, kotlin, csharp} from '@codemirror/legacy-modes/mode/clike';
import {swift} from '@codemirror/legacy-modes/mode/swift';
import {standardSQL} from '@codemirror/legacy-modes/mode/sql';
import {toml} from '@codemirror/legacy-modes/mode/toml';
import {yaml} from '@codemirror/legacy-modes/mode/yaml';
import {xml} from '@codemirror/legacy-modes/mode/xml';
import {dockerFile} from '@codemirror/legacy-modes/mode/dockerfile';
import type {SourceReview} from './FileAnnotations';
import type {SourceFind} from './FileFind';
import type {SessionArtifact} from './transcript';

const modes:Record<string,Extension> = {};
function register(extensions:string, language:Extension) {
  for (const extension of extensions.split(' ')) modes[extension] = language;
}
register('js mjs cjs', javascript());
register('jsx', javascript({jsx:true}));
register('ts mts cts', javascript({typescript:true}));
register('tsx', javascript({typescript:true,jsx:true}));
register('html htm', html());
register('json jsonl', json());
register('md markdown', markdown());
register('py pyi', StreamLanguage.define(python));
register('rs', StreamLanguage.define(rust));
register('go', StreamLanguage.define(go));
register('sh bash zsh', StreamLanguage.define(shell));
register('css', StreamLanguage.define(css));
register('scss', StreamLanguage.define(sCSS));
register('less', StreamLanguage.define(less));
register('c h', StreamLanguage.define(c));
register('cpp cxx cc hpp', StreamLanguage.define(cpp));
register('java', StreamLanguage.define(java));
register('kt kts', StreamLanguage.define(kotlin));
register('cs', StreamLanguage.define(csharp));
register('swift', StreamLanguage.define(swift));
register('sql', StreamLanguage.define(standardSQL));
register('toml', StreamLanguage.define(toml));
register('yaml yml', StreamLanguage.define(yaml));
register('xml svg plist', StreamLanguage.define(xml));
register('dockerfile', StreamLanguage.define(dockerFile));

// CodeMirror injects unlayered styles. Override them through its own theme.
const fileTheme=EditorView.theme({
  '&.cm-focused':{outline:'none'},
  '.cm-scroller':{overflow:'auto',fontFamily:'var(--qt-font-mono)',lineHeight:'1.65',tabSize:'4'},
  '.cm-content':{padding:'12px 0',caretColor:'var(--wordmark)',userSelect:'text','-webkit-user-select':'text',boxShadow:'none'},
  '.cm-line':{paddingInline:'12px 14px'},
  '.cm-gutters':{backgroundColor:'var(--canvas)',borderRight:'1px solid var(--seam)',color:'var(--text-secondary)'},
  '.cm-lineNumbers .cm-gutterElement':{minWidth:'3.5ch',padding:'0 9px 0 10px',fontVariantNumeric:'tabular-nums'},
});
const searchStyle=new Compartment();
const hitStyle = new Compartment();
const access = new Compartment();
const annotations = new Compartment();

function permissions(edit:boolean){
  return [EditorState.readOnly.of(!edit),EditorView.editable.of(edit),
    EditorView.contentAttributes.of({'aria-readonly':String(!edit)})];
}
export function SourcePreview({artifact,active,edit=false,onChange,find,review}:{
  review:SourceReview;artifact:SessionArtifact;active:boolean;edit?:boolean;find?:SourceFind;onChange?:(text:string)=>void;
}) {
  const change=useRef(onChange);
  change.current=onChange;
  const parent = useRef<HTMLDivElement>(null);
  const {view,notes}=review;
  const latest=useRef(review);
  latest.current=review;
  const {text='',name} = artifact;
  const displayed=useRef(text);
  useLayoutEffect(()=>{
    const suffix = name.toLowerCase().split('.').pop() || '';
    const editor = new EditorView({
      parent:parent.current!,
      state:EditorState.create({doc:text,extensions:[
        access.of(permissions(edit)),annotations.of([]),history(),keymap.of([...defaultKeymap,...historyKeymap]),
        EditorView.updateListener.of(update=>{
          if(update.docChanged){
            latest.current.remap(update.changes);
            displayed.current=update.state.sliceDoc();
            change.current?.(displayed.current);
          }
          if(update.selectionSet||update.docChanged)latest.current.onSelect?.(update.view);
        }),
        text.includes('\r\n')?EditorState.lineSeparator.of('\r\n'):[],
        EditorView.contentAttributes.of({tabindex:'0','aria-label':name,spellcheck:'false'}),
        fileTheme, lineNumbers(), EditorView.lineWrapping, syntaxHighlighting(classHighlighter),
        Object.hasOwn(modes,suffix) ? modes[suffix] : [], hitStyle.of([]),searchStyle.of([]),
      ]}),
    });
    displayed.current=text;
    view.current=editor;
    return ()=>{editor.destroy();view.current=null};
  },[name]);
  useLayoutEffect(()=>{
    const editor=view.current;
    if(!editor)return;
    const marks=notes.flatMap(({id,passage:p})=>{
      if(!('from' in p)||p.from>=p.to||p.to>editor.state.doc.length||editor.state.sliceDoc(p.from,p.to)!==p.text)return [];
      return [Decoration.mark({class:'file-note',attributes:{'data-file-note':String(id)}}).range(p.from,p.to)];
    });
    editor.dispatch({effects:annotations.reconfigure(EditorView.decorations.of(Decoration.set(marks,true)))});
  },[notes,name]);
  useLayoutEffect(()=>{
    const editor=view.current;
    if(!editor||displayed.current===text)return;
    const listener=change.current;
    change.current=undefined;
    editor.dispatch({changes:{from:0,to:editor.state.doc.length,insert:text}});
    change.current=listener;
  },[text]);
  useLayoutEffect(()=>{
    const editor=view.current;
    if(!editor)return;
    editor.dispatch({effects:access.reconfigure(permissions(edit))});
    if(active&&edit)editor.focus();
  },[edit,active]);
  useLayoutEffect(()=>{
    const editor=view.current;
    if (!editor || !active) return;
    const number=artifact.location?.line;
    if (edit || !number || number<1 || number>editor.state.doc.lines) {
      editor.dispatch({effects:hitStyle.reconfigure([])});
      return;
    }
    const pos=editor.state.doc.line(number).from;
    const end=Math.min(artifact.location?.endLine||number,editor.state.doc.lines);
    const hit=Decoration.line({class:'source-hit'});
    const lines=[hit.range(pos)];
    for(let n=number+1;n<=end;n++)lines.push(hit.range(editor.state.doc.line(n).from));
    editor.dispatch({selection:{anchor:pos},effects:[
      hitStyle.reconfigure(EditorView.decorations.of(Decoration.set(lines))),
      EditorView.scrollIntoView(pos,{y:'center'}),
    ]});
  },[artifact.location,active,edit]);
  useLayoutEffect(()=>{
    const editor=view.current;
    if(!editor||!active)return;
    if(!find?.positions.length){
      editor.dispatch({effects:searchStyle.reconfigure([])});
      return;
    }
    const {positions,index,length}=find;
    const paint=EditorView.decorations.of(view=>{
      const {from,to}=view.viewport;
      let lo=0,hi=positions.length;
      while(lo<hi){
        const mid=(lo+hi)>>>1;
        if(positions[mid]+length<=from)lo=mid+1;else hi=mid;
      }
      const marks=[];
      for(let i=lo;i<positions.length&&positions[i]<to;i++){
        const start=positions[i];
        if(start+length<=view.state.doc.length)
          marks.push(Decoration.mark({class:i===index?'file-find-current':'file-find-match'}).range(start,start+length));
      }
      return Decoration.set(marks);
    });
    const effects=[searchStyle.reconfigure(paint)];
    if(!editor.hasFocus)effects.push(EditorView.scrollIntoView(positions[index],{y:'center'}));
    editor.dispatch({effects});
  },[active,find]);
  return <div className="session-source" ref={parent}/>;
}
