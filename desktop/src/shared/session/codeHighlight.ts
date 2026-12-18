import hljs from 'highlight.js/lib/core';
import javascript from 'highlight.js/lib/languages/javascript';
import typescript from 'highlight.js/lib/languages/typescript';
import xml from 'highlight.js/lib/languages/xml';
import css from 'highlight.js/lib/languages/css';
import json from 'highlight.js/lib/languages/json';
import python from 'highlight.js/lib/languages/python';
import bash from 'highlight.js/lib/languages/bash';
import rust from 'highlight.js/lib/languages/rust';
import go from 'highlight.js/lib/languages/go';
import sql from 'highlight.js/lib/languages/sql';
import yaml from 'highlight.js/lib/languages/yaml';
import markdown from 'highlight.js/lib/languages/markdown';
for(const [name,grammar] of Object.entries({javascript,typescript,xml,css,json,python,bash,rust,go,sql,yaml,markdown}))hljs.registerLanguage(name,grammar);
hljs.registerAliases(['jsx'],{languageName:'javascript'});
hljs.registerAliases(['tsx'],{languageName:'typescript'});
export const escapeCode=(s:string)=>s.replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]!));
export function highlightCode(code:string,language:string){return hljs.getLanguage(language)?hljs.highlight(code,{language,ignoreIllegals:true}).value:escapeCode(code)}
