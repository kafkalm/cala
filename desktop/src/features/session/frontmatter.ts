import {parseDocument,isMap} from 'yaml';

export function frontmatter(text:string) {
  const header=text.match(/^\uFEFF?---[ \t]*\r?\n([\s\S]*?)\r?\n(?:---|\.\.\.)[ \t]*(?:\r?\n|$)/);
  if(!header)return;
  try {
    const doc=parseDocument(header[1],{schema:'core'});
    if(doc.errors.length||!isMap(doc.contents)||!doc.contents.items.length)return;
    const values=doc.toJS({maxAliasCount:0});
    const fields=Object.entries(values).map(([key,value])=>({
      key,value:typeof value==='string'?value:JSON.stringify(value)
    }));
    return {fields,body:text.slice(header[0].length)};
  } catch { return; } // Preserve the original Markdown when YAML can't be rendered.
}
