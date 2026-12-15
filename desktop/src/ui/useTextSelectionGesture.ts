import {useRef,type MouseEvent,type PointerEvent} from 'react';

function selectedRange(element:HTMLElement){
  const selection=window.getSelection();
  return selection?.type==='Range'&&element.contains(selection.anchorNode)?selection.getRangeAt(0):null;
}

// A tap can move the range endpoints from an element to its text nodes
// without changing the selected passage.
function samePassage(before:Range,after:Range){
  return before===after||(
    before.comparePoint(after.startContainer,after.startOffset)===0&&
    before.comparePoint(after.endContainer,after.endOffset)===0&&
    before.toString()===after.toString()
  );
}

export function useTextSelectionGesture(){
  const atPress=useRef<Range|null>(null);
  function onPointerDown(event:PointerEvent<HTMLElement>){
    atPress.current=selectedRange(event.currentTarget);
  }
  function didSelectText(event:MouseEvent<HTMLElement>){
    const before=atPress.current;
    atPress.current=null;
    const after=selectedRange(event.currentTarget);
    return event.detail>0&&after!==null&&(!before||!samePassage(before,after));
  }
  return {onPointerDown,didSelectText};
}
