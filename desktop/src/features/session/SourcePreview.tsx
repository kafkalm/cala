import React, {useLayoutEffect, useRef} from 'react';
import {Compartment, EditorState, type Extension} from '@codemirror/state';
import {Decoration, EditorView, lineNumbers} from '@codemirror/view';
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

const hitStyle = new Compartment();
export function SourcePreview({artifact,active}:{artifact:SessionArtifact;active:boolean}) {
  const parent = useRef<HTMLDivElement>(null);
  const view = useRef<EditorView>(null);
  const lastTarget = useRef<SessionArtifact>(null);
  const {text='',name} = artifact;
  useLayoutEffect(()=>{
    const suffix = name.toLowerCase().split('.').pop() || '';
    const editor = new EditorView({
      parent:parent.current!,
      state:EditorState.create({doc:text,extensions:[
        EditorState.readOnly.of(true), EditorView.editable.of(false),
        EditorView.contentAttributes.of({tabindex:'0','aria-label':name,'aria-readonly':'true'}),
        lineNumbers(), EditorView.lineWrapping, syntaxHighlighting(classHighlighter),
        Object.hasOwn(modes,suffix) ? modes[suffix] : [], hitStyle.of([]),
      ]}),
    });
    view.current=editor;
    lastTarget.current=null;
    return ()=>{editor.destroy();view.current=null};
  },[text,name]);
  useLayoutEffect(()=>{
    const editor=view.current;
    if (!editor || !active || lastTarget.current===artifact) return;
    lastTarget.current=artifact;
    const number=artifact.location?.line;
    if (!number || number<1 || number>editor.state.doc.lines) {
      editor.dispatch({effects:hitStyle.reconfigure([])});
      return;
    }
    const pos=editor.state.doc.line(number).from;
    const end=Math.min(artifact.location?.endLine||number,editor.state.doc.lines);
    const hit=Decoration.line({class:'source-hit'});
    const lines=[hit.range(pos)];
    for(let n=number+1;n<=end;n++)lines.push(hit.range(editor.state.doc.line(n).from));
    editor.dispatch({effects:[
      hitStyle.reconfigure(EditorView.decorations.of(Decoration.set(lines))),
      EditorView.scrollIntoView(pos,{y:'center'}),
    ]});
  },[artifact,active]);
  return <div className="session-source" ref={parent}/>;
}
