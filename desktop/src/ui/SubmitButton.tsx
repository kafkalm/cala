import React from 'react';
import {Check,LoaderCircle} from 'lucide-react';
import {uiText} from '../i18n';

type Props={
  children:string;form?:string;disabled?:boolean;busy:boolean;
  uploading?:boolean;progress?:string;saved?:boolean;
};

// Stack translated states in one cell so neither the button nor its neighbours move.
export function SubmitButton({children,form,disabled,busy,uploading,progress,saved}:Props){
  const saving=saved!==undefined;
  return <button type="submit" form={form} className="settings-primary form-submit"
    disabled={disabled&&!busy} aria-disabled={busy||undefined} aria-busy={busy} aria-live="polite"
    aria-label={busy&&saving?uiText('saving'):undefined}
    onClick={event=>{if(busy)event.preventDefault()}}
    onPointerDown={event=>{
      // Keep the keyboard and button in place until the tap activates it.
      if(event.pointerType==='touch'&&document.activeElement?.matches('textarea,input'))event.preventDefault();
    }}>
    <span aria-hidden={busy||saved===true}>{children}</span>
    <span aria-hidden={!busy}>
      <LoaderCircle size={16} className={busy?'spin':undefined}/>
      {!saving&&<span aria-hidden={!!uploading}>{progress||uiText('creating')}</span>}
      {uploading!=null&&<span aria-hidden={!uploading}>{uiText('uploading')}</span>}
    </span>
    {saving&&<span aria-hidden={busy||!saved}><Check size={16}/>{uiText('saved')}</span>}
  </button>;
}
