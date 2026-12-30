//! Capture the real GPUI Metal scene and exercise it through window events.
use gpui::*;
use std::{env, time::Duration};
mod pace;

fn matches_state(value: &serde_json::Value, want: &str) -> bool {
    match value {
        serde_json::Value::String(s) => s == want,
        // Compare CSS coordinates before rounding. One device pixel at 2x.
        serde_json::Value::Number(n) if want.starts_with('~') => {
            (n.as_f64().unwrap() - want[1..].parse::<f64>().unwrap()).abs() <= 0.5
        }
        _ => serde_json::from_str::<serde_json::Value>(want).is_ok_and(|v| *value == v),
    }
}
fn main() -> std::io::Result<()> {
    let mut actions = env::args().skip(1).collect::<Vec<_>>();
    if actions.first().is_some_and(|s| s == "-AppleShowScrollBars") {
        actions.drain(..2);
    }
    cala_desktop::run(move |handle, cx| {
        #[cfg(target_os = "macos")]
        let mut handle = handle;
        // Record the actual scrollbar preference alongside screenshots. It
        // can change with the pointing device, even on the same Mac.
        println!(
            "scrollbars overlay={} mode={:?}",
            cx.should_auto_hide_scrollbars(),
            gpui_base::Theme::global(cx).scrollbar.mode()
        );
        cx.spawn(async move |cx| {
            // AppKit may constrain the first content rect when the display
            // changes. Request the same initial viewport as Electron and
            // reject any capture that did not reach its requested size.
            let mut requested = size(px(1440.), px(868.));
            cx.update_window(handle.into(), move |_, w, _| {
                if w.viewport_size() != requested {
                    w.resize(requested);
                }
            }).unwrap();
            let mut anchors=std::collections::HashMap::new();
            let mut commands=std::collections::VecDeque::from(actions);
            let mut prefix=None;
            let mut origin=None;
            let mut previous=None;
            'scenario: loop {
                let Some(step)=commands.pop_front() else{
                    let Some(prefix)=prefix.as_ref()else{break};
                    let state=handle.read_with(cx,cala_desktop::workspace_state).unwrap();
                    println!("ready {state}");
                    let line=cx.background_spawn(async{
                        let mut line=String::new();
                        let _=std::io::stdin().read_line(&mut line);
                        line
                    }).await;
                    if line.trim().is_empty()||line.trim()=="exit"{break}
                    commands.extend(line.split_whitespace().map(|s|if s.contains('='){s.to_owned()}else{format!("{prefix}{s}.png")}));
                    continue
                };
                #[cfg(target_os = "macos")]
                if let Some(event) = step.strip_prefix("display=") {
                    // Process-local only. Never change the Mac's power or lock state.
                    assert!(matches!(event,"lock"|"unlock"|"sleep"|"wake"));
                    cx.update(|cx|cala_desktop::display_event(&format!("display:{event}"),cx));
                    continue
                }
                if let Some(pref)=step.strip_prefix("reduce-motion=") {
                    cx.update(|cx|cx.set_reduce_motion(pref.parse().expect("true or false")));
                    continue
                }
                if let Some(name)=step.strip_prefix("interactive="){prefix=Some(name.to_owned());continue}
                if let Some(pos)=step.strip_prefix("chat-click=") {
                    let state=handle.read_with(cx,cala_desktop::workspace_state).unwrap();
                    let left=state["session_left"].as_f64().expect("visible conversation");
                    let (x,y)=pos.split_once(',').unwrap();
                    commands.push_front(format!("click={},{y}",left+x.parse::<f64>().unwrap()));
                    continue
                }

                #[cfg(target_os="macos")]
                if let Some(arg)=step.strip_prefix("tap=").or_else(||step.strip_prefix("hover_button=")).or_else(||step.strip_prefix("right_button=")).or_else(||step.strip_prefix("button=")).or_else(||step.strip_prefix("drag_button=")){
                    let (label,dest)=if step.starts_with("drag_button="){
                        let (name,dest)=arg.rsplit_once(':').unwrap();
                        (name,Some(dest))
                    }else{(arg,None)};
                    use raw_window_handle::{HasWindowHandle,RawWindowHandle};
                    use std::ffi::{c_char,c_void,CString};
                    unsafe extern "C"{fn cala_button(view:*mut c_void,label:*const c_char,x:*mut f64,y:*mut f64)->i32;}
                    let ptr=cx.update_window(handle.into(),|_,w,_|{
                        let RawWindowHandle::AppKit(handle)=HasWindowHandle::window_handle(w).unwrap().as_raw()else{unreachable!()};
                        handle.ns_view.as_ptr()
                    }).unwrap();
                    let query=CString::new(label.replace('~'," ")).unwrap();
                    let (mut x,mut y)=(0.,0.);
                    let deadline=std::time::Instant::now()+Duration::from_secs(if step.starts_with("button="){12}else{4});
                    loop{
                        let hits=unsafe{cala_button(ptr,query.as_ptr(),&mut x,&mut y)};
                        if hits==1{break}
                        if std::time::Instant::now()>=deadline{
                            let (enabled,active,tree)=cx.update_window(handle.into(),|_,w,_|(w.is_a11y_enabled(),w.is_a11y_active(),w.debug_a11y_tree_json())).unwrap();
                            let tree=tree.unwrap_or_default();
                            let count=tree.matches("\"Button\"").count();
                            let found=tree.contains(&label.replace('~'," "));
                            println!("ASSERT FAILED tap {label} ({hits} matches, enabled={enabled}, active={active}, buttons={count}, label={found})");
                            break 'scenario;
                        }
                        cx.background_executor().timer(Duration::from_millis(80)).await;
                        // AccessKit activates after its first query. An occluded window
                        // may not get a display-link tick to publish the requested tree.
                        cx.update_window(handle.into(), |_, w, cx| w.draw(cx).clear(cx)).unwrap();
                    }
                    println!("{step} {x:.1},{y:.1}");
                    if let Some(dest)=dest{commands.push_front(format!("drag={x},{y},{dest}"))}
                    else if step.starts_with("hover_button="){commands.push_front(format!("move={x},{y}"))}
                    else if step.starts_with("right_button="){commands.push_front(format!("right={x},{y}"))}
                    else if step.starts_with("tap="){commands.push_front(format!("click={x},{y}"))}
                    continue
                }
                #[cfg(target_os="macos")]
                if let Some(cmd)=step.strip_prefix("native="){
                    use raw_window_handle::{HasWindowHandle,RawWindowHandle};
                    use std::ffi::{c_char,c_void,CString};
                    unsafe extern "C"{fn cala_scenario(cmd:*const c_char,view:*mut c_void)->i32;}
                    let ptr=if cmd=="reopen"{std::ptr::null_mut()}else{
                        cx.update_window(handle.into(),|_,w,_|{
                            let RawWindowHandle::AppKit(handle)=HasWindowHandle::window_handle(w).unwrap().as_raw()else{unreachable!()};
                            handle.ns_view.as_ptr()
                        }).unwrap()
                    };
                    let request=CString::new(cmd).unwrap();
                    let mut count=unsafe{cala_scenario(request.as_ptr(),ptr)};
                    let surface_size=cmd.starts_with("surface:size:");
                    if count<1 && surface_size {
                        // An occluded WKWebView can suspend its display link. Request
                        // one real WebKit paint to deliver pending ResizeObservers.
                        unsafe extern "C"{fn cala_start_web_snapshot(parent:*mut c_void)->i32;}
                        unsafe{cala_start_web_snapshot(ptr);}
                    }
                    // WebKit resize and the binding menu's Core reads finish asynchronously.
                    // Poll only their read-only probes, never replay the action.
                    if count<1 && (surface_size || cmd=="entries") {
                        let deadline=std::time::Instant::now()+Duration::from_secs(8);
                        while count<1 && std::time::Instant::now()<deadline{
                            cx.background_executor().timer(Duration::from_millis(160)).await;
                            cx.update_window(handle.into(),|_,w,cx|w.draw(cx).clear(cx)).unwrap();
                            count=unsafe{cala_scenario(request.as_ptr(),ptr)};
                        }
                    }
                    // AppKit reports focus only for the key window. Inspect
                    // GPUI's own AccessKit focus as well, including when the
                    // window is locked or occluded. Never infer it from a click.
                    if let Some(label)=cmd.strip_prefix("ax:focused:") {
                        let (visible,tree)=cx.update_window(handle.into(),|_,w,cx|{
                            w.draw(cx).clear(cx);
                            (w.is_window_active() && w.is_visible(),w.debug_a11y_tree_json().unwrap_or_default())
                        }).unwrap();
                        let tree:serde_json::Value=serde_json::from_str(&tree).unwrap();
                        let id=tree["gpui_focus"].as_str().unwrap_or("");
                        let aria=&tree["nodes"][id]["aria"];
                        let title=aria["label"].as_str().unwrap_or_default();
                        println!("focus tree {title} role={} visible={visible} AppKit={count}",aria["role"]);
                        if title != label && !title.starts_with(&format!("{label} · ")) {
                            println!("ASSERT FAILED focus expected {label}");
                            break
                        }
                        if !visible { continue }
                    }
                    println!("native {cmd} {count}");
                    if count<1{println!("ASSERT FAILED native {cmd}");break}
                    cx.background_executor().timer(Duration::from_millis(590)).await;
                    if cmd=="accessibility" {
                        let active=cx.update_window(handle.into(),|_,w,cx|{
                            w.draw(cx).clear(cx);
                            w.is_a11y_active()
                        }).unwrap();
                        if !active{println!("ASSERT FAILED accessibility activation");break}
                    }
                    let windows=cx.update(|cx|cx.windows());
                    if cmd=="close"{
                        if !windows.is_empty(){println!("ASSERT FAILED close");break}
                    }else if cmd=="reopen"{
                        if windows.len()!=1{println!("ASSERT FAILED reopen");break}
                        handle=windows[0].downcast().unwrap();
                    }
                    continue
                }
                #[cfg(target_os="macos")]
                if step=="ime-ink=1" {
                    // Locate the underline in actual pixels, independently of the
                    // rectangle AppKit returned. The editor can insert spacing
                    // where Latin text meets CJK, so compare each shape separately.
                    let ink=cx.update_window(handle.into(),|_,w,cx|{
                        w.draw(cx).clear(cx);
                        let img=w.render_to_image().expect("composition readback");
                        let scale=w.scale_factor();
                        let from=(480.*scale) as u32;
                        let to=(790.*scale) as u32;
                        let mut widest=(0,0,0);
                        for row in (725.*scale) as u32..(795.*scale) as u32 {
                            let mut start=from;
                            for col in from..to {
                                let p=img.get_pixel(col,row);
                                if p[0].max(p[1]).max(p[2])<96 {
                                    let n=col+1-start;
                                    if n>widest.2 {widest=(start,row,n)}
                                } else { start=col+1 }
                            }
                        }
                        [widest.0 as f32/scale,widest.1 as f32/scale,widest.2 as f32/scale]
                    }).unwrap();
                    println!("AppKit underline {} {} {}",ink[0],ink[1],ink[2]);
                    continue
                }
                #[cfg(target_os="macos")]
                if step.starts_with("marked=")||step.starts_with("commit=")||step.starts_with("expect-input=")||step.starts_with("expect-mark=")||step.starts_with("ime-anchor="){
                    use raw_window_handle::{HasWindowHandle,RawWindowHandle};
                    use objc2::{msg_send,runtime::AnyObject};
                    use objc2_foundation::{NSRange,NSRect,NSString};
                    if step.starts_with("ime-anchor=") {
                        cx.update_window(handle.into(),|_,w,cx|w.draw(cx).clear(cx)).unwrap();
                    }
                    let view=cx.update_window(handle.into(),|_,w,_|{
                        let RawWindowHandle::AppKit(handle)=HasWindowHandle::window_handle(w).unwrap().as_raw() else{unreachable!()};
                        handle.ns_view.cast::<AnyObject>()
                    }).unwrap();
                    let (op,text)=step.split_once('=').unwrap();
                    let input=NSString::from_str(text);
                    let none=NSRange::new(isize::MAX as usize,0);
                    // Same main thread, no yield since the window lookup. Drive AppKit's
                    // NSTextInputClient without switching the user's keyboard source.
                    unsafe{
                        let view=view.as_ref();
                        match op{
                            "marked"=>{let _:()=msg_send![view,setMarkedText:&*input,selectedRange:NSRange::new(text.encode_utf16().count(),0),replacementRange:none];}
                            "commit"=>{let _:()=msg_send![view,insertText:&*input,replacementRange:none];}
                            "expect-input"=>{
                                let range=NSRange::new(0,text.encode_utf16().count());
                                let mut actual=range;
                                let part:*mut AnyObject=msg_send![view,attributedSubstringForProposedRange:range,actualRange:&mut actual];
                                if part.is_null(){println!("ASSERT FAILED no input text");break}
                                let value:*mut NSString=msg_send![part,string];
                                let equal:bool=msg_send![value,isEqualToString:&*input];
                                if !equal || range!=actual {println!("ASSERT FAILED AppKit input mismatch");break}
                            }
                            "ime-anchor"=>{
                                // Ask the actual NSTextInputClient where an IME should place
                                // the candidate window. Coordinates are in logical content-view points.
                                let coords:Vec<f64>=text.split(',').map(|n|n.parse().unwrap()).collect();
                                let &[start,left,top,right,bottom,width]=coords.as_slice() else{panic!("ime-anchor arguments")};
                                let range:NSRange=msg_send![view,markedRange];
                                let host:*mut AnyObject=msg_send![view,window];
                                let bounds:NSRect=msg_send![view,bounds];
                                let in_window:NSRect=msg_send![view,convertRect:bounds,toView:std::ptr::null_mut::<AnyObject>()];
                                let frame:NSRect=msg_send![host,convertRectToScreen:in_window];
                                let rect:NSRect=msg_send![view,firstRectForCharacterRange:range,actualRange:std::ptr::null_mut::<NSRange>()];
                                let x=rect.origin.x-frame.origin.x;
                                let y=frame.origin.y+frame.size.height-rect.origin.y-rect.size.height;
                                println!("AppKit composition at {} + {} UTF16, bounds {x:.1} {y:.1} {:.1} {:.1}",range.location,range.length,rect.size.width,rect.size.height);
                                if range.location!=start as usize||range.length==0||rect.size.height<=0.||rect.size.width<width||
                                    !(left..=right).contains(&x)||!(top..=bottom).contains(&y) {
                                    println!("ASSERT FAILED IME anchor expected {text}");break
                                }
                            }
                            _=>{
                                let range:NSRange=msg_send![view,markedRange];
                                println!("AppKit marked length {}",range.length);
                                if range.length!=text.parse::<usize>().unwrap(){println!("ASSERT FAILED marked length {} expected {text}",range.length);break}
                            }
                        }
                    }
                    continue
                }
                #[cfg(target_os="macos")]
                if let Some(test)=step.strip_prefix("web="){
                    use raw_window_handle::{HasWindowHandle,RawWindowHandle};
                    use std::ffi::{c_void,c_char,CString};
                    unsafe extern "C"{fn cala_capture_surfaces(parent:*mut c_void,name:*const c_char)->i32;}
                    let (want,path)=test.split_once(',').unwrap_or((test,""));
                    let prefix=CString::new(path).unwrap();
                    let count=cx.update_window(handle.into(),|_,w,_|{
                        let RawWindowHandle::AppKit(handle)=HasWindowHandle::window_handle(w).unwrap().as_raw() else{unreachable!()};
                        unsafe{cala_capture_surfaces(handle.ns_view.as_ptr(),prefix.as_ptr())}
                    }).unwrap();
                    let actual=format!("{}/{}/{}",count>>16,(count>>8)&255,count&255);
                    println!("web total/visible/ready {actual}");
                    if want=="inline" {
                        if (count>>8)&255 != count&255 {println!("ASSERT FAILED unready inline web view");break}
                        continue
                    }
                    if want!="inspect"&&actual!=want{println!("ASSERT FAILED web {want}");break}
                    continue
                }
                if let Some(font)=step.strip_prefix("font="){
                    cx.update_window(handle.into(),|_,w,cx|{
                        gpui_component::Theme::global_mut(cx).font_family=font.to_owned().into();
                        w.refresh();
                    }).unwrap();
                    continue
                }
                if let Some(mode)=step.strip_prefix("anchor="){
                    let position=handle.read_with(cx,cala_desktop::reading_position).unwrap();
                    println!("anchor {mode} {}",serde_json::to_string(&position).unwrap());
                    let valid=match mode{
                        "closed"=>position.is_none(),
                        "end"=>position.is_some_and(|p|p.2),
                        _=>position.is_some()
                    };
                    if !valid{println!("ASSERT FAILED anchor {mode}");break}
                    if let Some((event,offset,..))=position{
                        anchors.insert(mode.to_owned(),(event,offset));
                    }
                    continue
                }
                if let Some(name)=step.strip_prefix("same="){
                    let pos=handle.read_with(cx,cala_desktop::reading_position).unwrap();
                    if !pos.is_some_and(|(event,y,..)|anchors.get(name)==Some(&(event,y))){
                        println!("ASSERT FAILED restored reading position {name}");break
                    }
                    println!("ok reading {name}");
                    continue
                }
                if step=="window=draw"{
                    // A single layout and scene build before the interactive
                    // state reply. Unlike wait=, this does not draw twice.
                    cx.update_window(handle.into(), |_, w, cx| w.draw(cx).clear(cx)).unwrap();
                    continue
                }
                if step=="window=state"{
                    let info=cx.update_window(handle.into(),|_,w,_|(w.is_window_active(),w.is_visible())).unwrap();
                    println!("active {} visible {}",info.0,info.1);
                    cx.update_window(handle.into(),|_,_,cx|{
                        println!("scrollbars overlay={} mode={:?}",cx.should_auto_hide_scrollbars(),gpui_base::Theme::global(cx).scrollbar.mode());
                    }).unwrap();
                    continue
                }
                if let Some(expected)=step.strip_prefix("selection-json="){
                    let s=cx.update_window(handle.into(),|_,w,cx|gpui_base::TextSelection::selected_text(w,cx)).unwrap();
                    let s=handle.read_with(cx,|root,cx|cala_desktop::selection_text(root,&s,cx)).unwrap();
                    if s!=serde_json::from_str::<String>(expected).unwrap(){println!("ASSERT FAILED selection text {:?}",s);break}
                    println!("ok {} exact selection bytes",s.len());
                    continue
                }
                if let Some(expected)=step.strip_prefix("selected="){
                    let s=cx.update_window(handle.into(),|_,w,cx|gpui_base::TextSelection::selected_text(w,cx).trim().to_owned()).unwrap();
                    if s!=expected{println!("ASSERT FAILED selection length {}, trimmed match {}",s.len(),s.trim()==expected);break}
                    println!("ok {} selected bytes",s.len());
                    continue
                }
                if let Some(test)=step.strip_prefix("focus="){
                    let (focused,inside)=cx.update_window(handle.into(),|_,w,cx|{
                        (w.focused(cx),gpui_base::active_focus_trap(w,cx).is_some())
                    }).unwrap();
                    let pass=focused.is_some() && match test {
                        "save"=>{origin=focused.as_ref().map(FocusHandle::downgrade);true},
                        "back"=>!inside && focused==origin.as_ref().and_then(|f|f.upgrade()),
                        "inside"=>inside,
                        "moved"=>inside && previous!=focused,
                        _=>panic!("unknown focus assertion {test}"),
                    };
                    if !pass{println!("ASSERT FAILED focus {test}, inside {inside}, current {focused:?}, previous {previous:?}");break}
                    previous=focused;
                    println!("ok focus {test}");
                    continue
                }
                if let Some(conditions)=step.strip_prefix("until="){
                    let deadline=std::time::Instant::now()+Duration::from_secs(12);
                    loop{
                        cx.background_executor().timer(Duration::from_millis(120)).await;
                        cx.update_window(handle.into(), |_, w, cx| w.draw(cx).clear(cx)).unwrap();
                        let state=handle.read_with(cx,cala_desktop::workspace_state).unwrap();
                        if conditions.split(',').all(|pair|{
                            let (key,want)=pair.split_once(':').expect("name:expected");
                            matches_state(&state[key],want)
                        }){println!("ok {conditions}");break}
                        if std::time::Instant::now()>=deadline{println!("ASSERT FAILED timeout {conditions}, view {state}");break 'scenario}
                    }
                    continue
                }
                if let Some(conditions)=step.strip_prefix("expect="){
                    let state=handle.read_with(cx,cala_desktop::workspace_state).unwrap();
                    for pair in conditions.split(','){
                        let (name,want)=pair.split_once(':').expect("name:expected");
                        if !matches_state(&state[name],want){println!("ASSERT FAILED {name}, expected {want}, view {state}");break 'scenario}
                    }
                    println!("ok {conditions}");
                    continue
                }
                if let Some(name) = step.strip_prefix("mark=") {
                    // Timestamp only. The continuous memory sampler must not
                    // add delays or capture screenshots between reopens.
                    println!("probe {name}");
                    continue;
                }
                if let Some(name) = step.strip_prefix("probe=").or_else(|| step.strip_prefix("spot=")) {
                    let instant=step.starts_with("spot=");
                    if instant {
                        // Occluded windows need an explicit frame for the
                        // settled list bounds and scrollbar geometry.
                        cx.update_window(handle.into(), |_, w, cx| w.draw(cx).clear(cx)).unwrap();
                    } else {
                        println!("probe {name}");
                    }
                    let state=handle.read_with(cx,cala_desktop::workspace_state).unwrap();
                    println!("sample {name} {}",serde_json::json!({
                        "anchor":handle.read_with(cx,cala_desktop::reading_position).unwrap(),
                        "visible":instant.then(||handle.read_with(cx,cala_desktop::reading_frame).unwrap()).flatten().map(|f|f.1),
                        "loaded":state["loaded_bytes"],"prompts":state["loaded_prompts"],
                        "settingsTop":state["settings_top"],"settingsExtent":state["settings_extent"],
                        "replyPreviewBytes":state["reply_preview_bytes"],"boardFirst":state["board_first"],"scroll":state["session_scroll"],"sessionLeft":state["session_left"],"railLeft":state["rail_list_left"],"clip":state["session_clip"],
                        "draftHeight":state["draft_height"],"draftLine":state["draft_line"],"draftCaret":state["draft_caret"],"traySize":state["tray_size"],
                        "botWindow":state["bot_window"],"emoji":state["emoji_scroll"],"older":state["older"],"later":state["later"],"first":state["first_event"],"last":state["cursor"]
                    }));
                    if instant {continue}
                    cx.background_executor()
                        .timer(Duration::from_millis(1700))
                        .await;
                    continue;
                }
                if let Some(source)=step.strip_prefix("pace="){
                    let (name,n)=source.split_once(',').expect("operation,count");
                    let (tx,rx)=tokio::sync::oneshot::channel();
                    let op=name.to_owned();
                    let n=n.parse::<usize>().unwrap();
                    cx.update_window(handle.into(),move|_,w,_|pace::start(w,op,n,tx)).unwrap();
                    // A hidden macOS window may stop receiving display callbacks
                    // entirely. Record its real state without forcing a frame.
                    let timeout=cx.background_executor().timer(Duration::from_secs(12));
                    let observation=match futures_util::future::select(rx, timeout).await {
                        futures_util::future::Either::Left((Ok(result),_))=>result,
                        futures_util::future::Either::Left((Err(_),_))=>{
                            println!("ASSERT FAILED {name} interrupted");
                            break
                        }
                        futures_util::future::Either::Right(_)=>{
                            let (visible,active)=cx.update_window(handle.into(),|_,w,_|(w.is_visible(),w.is_window_active())).unwrap();
                            println!("ASSERT FAILED {name} frame callback timeout visible={visible} active={active}");
                            break
                        }
                    };
                    println!("pace {name} {}",serde_json::to_string(&observation).unwrap());
                    if observation.intervals.len()!=n{
                        println!("ASSERT FAILED {name} lost focus after {} / {n}",observation.intervals.len());
                        break
                    }
                    continue
                }
                let horizontal = step.starts_with("scroll-x=");
                if let Some(count) = step.strip_prefix("scroll=").or_else(||step.strip_prefix("scroll-x=")) {
                    let mut args=count.split(',');
                    let count:i32=args.next().unwrap().parse().unwrap();
                    let col=args.next().map_or(1180.,|s|s.parse().unwrap());
                    let row=args.next().map_or(436.,|s|s.parse().unwrap());
                    let delta=args.next().map_or(86.,|s|s.parse::<f32>().unwrap());
                    let spacing=args.next().map_or(18,|s|s.parse::<u64>().unwrap());
                    let mut times = vec![];
                    let trace_pages = env::var_os("CALA_TRACE_PAGES").is_some();
                    for ix in 0..count.abs() {
                        let now = std::time::Instant::now();
                        cx.update_window(handle.into(), |_, w, cx| {
                            w.dispatch_event(
                                PlatformInput::Scroll(ScrollEvent {
                                    position: point(px(col), px(row)),
                                    delta: ScrollDelta::Pixels({
                                        let delta = px(delta * count.signum() as f32);
                                        if horizontal {point(delta,px(0.))} else {point(px(0.),delta)}
                                    }),
                                    ..Default::default()
                                }),
                                cx,
                            );
                            w.draw(cx).clear(cx);
                        })
                        .unwrap();
                        times.push(now.elapsed().as_micros());
                        if env::var_os("TRACE_SCROLL").is_some(){
                            println!("step {count} {ix} {}",serde_json::to_string(&handle.read_with(cx,cala_desktop::reading_position).unwrap()).unwrap())
                        }
                        let before = trace_pages.then(|| handle.read_with(cx,cala_desktop::reading_frame).unwrap()).flatten();
                        if spacing > 0 {
                            cx.background_executor()
                                .timer(Duration::from_millis(spacing))
                                .await;
                        }
                        if let Some(before) = before {
                            // No scroll input between these two layouts. Apply any
                            // page that arrived while the regular frame was pending.
                            cx.update_window(handle.into(), |_, w, cx| w.draw(cx).clear(cx)).unwrap();
                            let after = handle.read_with(cx,cala_desktop::reading_frame).unwrap().unwrap();
                            if before.0 != after.0 {
                                println!("paging {}",serde_json::json!({"delta":count.signum(),"before":before,"after":after}));
                                if count > 0 && after.0[0] == 1 { break; }
                            }
                        }
                    }
                    println!("draw {}", serde_json::to_string(&times).unwrap());
                    continue;
                }
                if let Some(ms) = step.strip_prefix("idle=") {
                    // Do not force redraws while measuring an ordered-out window.
                    cx.background_executor()
                        .timer(Duration::from_millis(ms.parse().unwrap()))
                        .await;
                    continue;
                }
                if let Some(ms) = step.strip_prefix("wait=") {
                    // Start newly mounted animations now, even if AppKit has
                    // suspended display-link callbacks for an occluded window.
                    cx.update_window(handle.into(), |_, w, cx| w.draw(cx).clear(cx))
                        .unwrap();
                    cx.background_executor()
                        .timer(Duration::from_millis(ms.parse().unwrap()))
                        .await;
                    cx.update_window(handle.into(), |_, w, cx| w.draw(cx).clear(cx))
                        .unwrap();
                    continue;
                }
                if let Some(next)=step.strip_prefix("resize="){
                    let (width,height)=next.split_once(',').unwrap();
                    requested=size(px(width.parse().unwrap()),px(height.parse().unwrap()));
                    cx.update_window(handle.into(),move|_,w,_|w.resize(requested)).unwrap();
                    continue
                }
                if let Some(drag)=step.strip_prefix("drag="){
                    let mut args=drag.split(',');
                    let [x,y,to_x,to_y]:[f32;4]=std::array::from_fn(|_|args.next().unwrap().parse().unwrap());
                    // Keep the button down at the edge for an optional dwell,
                    // so auto-scroll runs before the release, including offscreen.
                    let release=14+args.next().map_or(0,|ms|ms.parse::<u32>().unwrap().div_ceil(23));
                    let finish=args.next().map(|x|point(px(x.parse().unwrap()),px(args.next().unwrap().parse().unwrap())));
                    let trace = env::var_os("CALA_TRACE_PAGES").is_some();
                    for i in 0..=release{
                        if i==release && trace && let Some((cursors,rows))=handle.read_with(cx,cala_desktop::reading_frame).unwrap() {
                            println!("held {}",serde_json::json!({"first":cursors[0],"visible":rows}));
                        }
                        let t=(i as f32/13.).min(1.);
                        let position=point(px(x+(to_x-x)*t),px(y+(to_y-y)*t));
                        let position=if i+1>=release {finish.unwrap_or(position)}else{position};
                        let button=MouseButton::Left;
                        let modifiers=Modifiers::default();
                        let event=match i{
                            0=>PlatformInput::MouseDown(MouseDownEvent{button,position,modifiers,click_count:1,first_mouse:false}),
                            _ if i==release=>PlatformInput::MouseUp(MouseUpEvent{button,position,modifiers,click_count:1}),
                            _=>PlatformInput::MouseMove(MouseMoveEvent{position,pressed_button:Some(button),..Default::default()})
                        };
                        cx.update_window(handle.into(),move|_,w,cx|{w.dispatch_event(event,cx);w.draw(cx).clear(cx)}).unwrap();
                        cx.background_executor().timer(Duration::from_millis(23)).await;
                    }
                    continue
                }
                if let Some(drop) = step.strip_prefix("drop=") {
                    let mut args=drop.splitn(3,',');
                    let position=point(px(args.next().unwrap().parse().unwrap()),px(args.next().unwrap().parse().unwrap()));
                    let paths=ExternalPaths(vec![args.next().unwrap().into()].into());
                    for event in [FileDropEvent::Entered{position,paths},FileDropEvent::Pending{position},FileDropEvent::Submit{position},FileDropEvent::Ended]{
                        cx.update_window(handle.into(),move|_,window,cx|{
                            window.dispatch_event(PlatformInput::FileDrop(event),cx);
                        }).unwrap();
                        cx.background_executor().timer(Duration::from_millis(34)).await;
                    }
                    continue;
                }
                if step.ends_with(".png")&&!step.contains('='){
                    // A non-key window may not receive a display link tick. Include any
                    // deferred layout (e.g. reveal an input) before snapshotting the
                    // GPUI scene and the native child views together. An occluded
                    // window can retain a cached child at the start of a fade.
                    cx.update_window(handle.into(), |_, w, cx| {
                        w.refresh();
                        w.draw(cx).clear(cx)
                    }).unwrap();
                }
                #[cfg(target_os="macos")]
                if step.ends_with(".png")&&!step.contains('='){
                    use raw_window_handle::{HasWindowHandle,RawWindowHandle};
                    unsafe extern "C"{
                        fn cala_start_web_snapshot(parent:*mut std::ffi::c_void)->i32;
                        fn cala_pending_web_snapshot()->i32;
                    }
                    let count=cx.update_window(handle.into(),|_,w,_|{
                        let RawWindowHandle::AppKit(ns)=HasWindowHandle::window_handle(w).unwrap().as_raw()else{unreachable!()};
                        unsafe{cala_start_web_snapshot(ns.ns_view.as_ptr())}
                    }).unwrap();
                    if count>0{
                        let deadline=std::time::Instant::now()+Duration::from_secs(if step.starts_with("button="){12}else{4});
                        while unsafe{cala_pending_web_snapshot()}>0&&std::time::Instant::now()<deadline{
                            cx.background_executor().timer(Duration::from_millis(15)).await;
                        }
                    }
                }
                let dispatched=cx.update_window(handle.into(), move |_, window, cx| {
                    if let Some(pos) = step.strip_prefix("move=") {
                        let (x,y)=pos.split_once(',').unwrap();
                        let position=point(px(x.parse().unwrap()),px(y.parse().unwrap()));
                        window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent{position,..Default::default()}),cx);
                    }else if let Some(pos) = step.strip_prefix("click=").or_else(||step.strip_prefix("right=")).or_else(||step.strip_prefix("double=")) {
                        let button=if step.starts_with("right="){MouseButton::Right}else{MouseButton::Left};
                        let click_count=if step.starts_with("double="){2}else{1};
                        let (pos,modifiers)=if let Some((pos,prefix))=pos.split_once(':'){
                            (pos,Keystroke::parse_with_os(&format!("{prefix}-x"),cx.platform_info().os).unwrap().modifiers)
                        }else{(pos,Modifiers::default())};
                        let (x, y) = pos.split_once(',').unwrap();
                        let position = point(px(x.parse().unwrap()), px(y.parse().unwrap()));
                        window.dispatch_event(
                            PlatformInput::MouseDown(MouseDownEvent {
                                button,
                                position,
                                modifiers,
                                click_count,
                                first_mouse: false,
                            }),
                            cx,
                        );
                        window.dispatch_event(
                            PlatformInput::MouseUp(MouseUpEvent {
                                button,
                                position,
                                modifiers,
                                click_count,
                            }),
                            cx,
                        );
                    } else if step.starts_with("text=")||step.starts_with("textfile=") {
                        let text=if let Some(path)=step.strip_prefix("textfile="){std::fs::read_to_string(path).expect("test input")}else{step[5..].to_owned()};
                        let mut k = Keystroke::parse_with_os("a", cx.platform_info().os).unwrap();
                        k.key_char = Some(text);
                        if !window.dispatch_keystroke(k,cx){return false}
                    } else if let Some(key) = step.strip_prefix("key=").or_else(||step.strip_prefix("held=")) {
                        let keystroke = Keystroke::parse_with_os(key, cx.platform_info().os).unwrap();
                        let is_held = step.starts_with("held=");
                        window.dispatch_event(
                            PlatformInput::KeyDown(KeyDownEvent {
                                keystroke: keystroke.clone(),
                                is_held,
                                prefer_character_input: false,
                            }),
                            cx,
                        );
                        if !is_held {
                            window.dispatch_event(PlatformInput::KeyUp(KeyUpEvent {keystroke}),cx);
                        }
                    } else {
                        let img = window.render_to_image().expect("Metal capture");
                        let scaled = |p: Pixels| (p.as_f32() * window.scale_factor()).round() as u32;
                        assert_eq!(img.dimensions(), (scaled(requested.width), scaled(requested.height)), "viewport at {step}");
                        #[cfg(target_os="macos")]
                        let mut img = img;
                        println!("scrollbars overlay={} mode={:?}",cx.should_auto_hide_scrollbars(),gpui_base::Theme::global(cx).scrollbar.mode());
                        #[cfg(target_os="macos")]
                        {
                            use raw_window_handle::{HasWindowHandle,RawWindowHandle};
                            use std::ffi::c_void;
                            unsafe extern "C"{
                                fn cala_paint_web_snapshot(parent:*mut c_void,pixels:*mut u8,width:usize,height:usize)->i32;
                                fn cala_capture_pdfs(parent:*mut c_void,pixels:*mut u8,width:usize,height:usize)->i32;}
                            if let Ok(h)=HasWindowHandle::window_handle(window)&&let RawWindowHandle::AppKit(ns)=h.as_raw(){
                                let (width,height)=img.dimensions();
                                let count=unsafe{cala_capture_pdfs(ns.ns_view.as_ptr(),img.as_mut_ptr(),width as usize,height as usize)};
                                if count>0{println!("PDFKit views captured {count}")}
                                let count=unsafe{cala_paint_web_snapshot(ns.ns_view.as_ptr(),img.as_mut_ptr(),width as usize,height as usize)};
                                if count>0{println!("WebKit views captured {count}")}
                            }
                        }
                        println!(
                            "scene {} {}x{} @{}",
                            step,
                            img.width(),
                            img.height(),
                            window.scale_factor()
                        );
                        use image::{ImageEncoder,codecs::png::{PngEncoder,CompressionType,FilterType}};
                        let output=std::io::BufWriter::new(std::fs::File::create(&step).unwrap());
                        PngEncoder::new_with_quality(output,CompressionType::Fast,FilterType::Up)
                            .write_image(img.as_raw(),img.width(),img.height(),image::ExtendedColorType::Rgba8).unwrap();
                    }
                    true
                })
                .unwrap();
                if !dispatched {println!("ASSERT FAILED no focused input");break}
            }
            cx.update(|cx| cx.quit());
        })
        .detach();
    })
}
