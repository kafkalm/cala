// A WKWebView is a sibling of the CAMetalLayer. Capture its own backing
// surface through WebKit. Only this example's NSView is inspected.
#import <AppKit/AppKit.h>
#import <WebKit/WebKit.h>
#import <PDFKit/PDFKit.h>
#import <QuartzCore/QuartzCore.h>
#import <QuartzCore/CAMetalLayer.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>

// One capture in flight, driven on the main thread by this example.
// Never spin the AppKit loop recursively or hold the GPUI pixel buffer
// across an asynchronous WebKit callback.
@interface WebSnapshot : NSObject
@property NSInteger pending;
@property(strong) NSMapTable<NSView *,NSImage *> *images;
@end
@implementation WebSnapshot
@end
static WebSnapshot *snapshot;

int cala_start_web_snapshot(void *parent){
    NSView *container=(__bridge NSView *)parent;
    WebSnapshot *request=[WebSnapshot new];
    request.images=[NSMapTable weakToStrongObjectsMapTable];
    snapshot=request;
    for(NSView *clip in container.subviews){
        for(NSView *item in clip.subviews){
            if(![item isKindOfClass:WKWebView.class]||item.isHiddenOrHasHiddenAncestor||NSIsEmptyRect(clip.bounds))continue;
            request.pending++;
            [(WKWebView *)item takeSnapshotWithConfiguration:nil completionHandler:^(NSImage *image,NSError *error){
                if(image)[request.images setObject:image forKey:item];
                else NSLog(@"WebKit snapshot failed %@",error.localizedDescription);
                request.pending--;
            }];
        }
    }
    return (int)request.pending;
}
int cala_pending_web_snapshot(void){return (int)snapshot.pending;}

int cala_paint_web_snapshot(void *parent,unsigned char *pixels,size_t width,size_t height){
    NSView *container=(__bridge NSView *)parent;
    int count=0;
    for(NSView *view in snapshot.images){
        if(view.isHiddenOrHasHiddenAncestor||view.superview.superview!=container)continue;
        NSImage *image=[snapshot.images objectForKey:view];
        NSRect frame=[view convertRect:view.bounds toView:container];
        NSView *clip=view.superview;
        NSRect area=[clip convertRect:clip.bounds toView:container];
        if(container.isFlipped){
            frame.origin.y=NSHeight(container.bounds)-NSMaxY(frame);
            area.origin.y=NSHeight(container.bounds)-NSMaxY(area);
        }
        CGImageRef cg=[image CGImageForProposedRect:NULL context:nil hints:nil];
        if(!cg)continue;
        CGColorSpaceRef space=CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
        CGContextRef ctx=CGBitmapContextCreate(pixels,width,height,8,4*width,space,kCGBitmapByteOrder32Big|kCGImageAlphaPremultipliedLast);
        CGColorSpaceRelease(space);
        if(!ctx)continue;
        CGFloat scale=width/NSWidth(container.bounds);
        CGContextScaleCTM(ctx,scale,scale);
        CGContextClipToRect(ctx,area);
        CGContextDrawImage(ctx,frame,cg);
        CGContextRelease(ctx);
        count++;
    }
    snapshot=nil;
    return count;
}
// PDFKit is a native sibling of the captured Metal layer. Read the
// on-screen view's own display cache in its actual window coordinates.
extern void cala_pdf_draw(PDFView *view,CGContextRef context);
int cala_capture_pdfs(void *parent,unsigned char *pixels,size_t width,size_t height){
    NSView *container=(__bridge NSView *)parent;
    int count=0;
    for (NSView *clip in container.subviews) {
        for(NSView *item in clip.subviews){
            if(![item isKindOfClass:PDFView.class]||item.isHiddenOrHasHiddenAncestor||NSIsEmptyRect(clip.bounds))continue;
            [item layoutSubtreeIfNeeded];
            [item displayIfNeeded];
            if(!item.layer)continue;
            CGColorSpaceRef space=CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
            CGContextRef context=CGBitmapContextCreate(pixels,width,height,8,4*width,space,kCGBitmapByteOrder32Big|kCGImageAlphaPremultipliedLast);
            CGColorSpaceRelease(space);
            if(!context)continue;
            NSRect frame=[item convertRect:item.bounds toView:container];
            CGFloat scale=width/NSWidth(container.bounds);
            if(container.isFlipped)frame.origin.y=NSHeight(container.bounds)-NSMaxY(frame);
            CGContextScaleCTM(context,scale,scale);
            CGContextTranslateCTM(context,frame.origin.x,frame.origin.y);
            CGContextClipToRect(context,item.bounds);
            PDFView *reader=(PDFView *)item;
            for(PDFPage *page in reader.visiblePages){
                NSRect rect=[reader convertRect:[page boundsForBox:reader.displayBox] fromPage:page];
                printf("PDFKit page %zu %.2f x %.2f at %.1f,%.1f scale %.3f\n",
                    [reader.document indexForPage:page]+1, NSWidth(rect), NSHeight(rect), NSMinX(rect), NSMinY(rect), reader.scaleFactor);
            }
            cala_pdf_draw(reader,context);
            CGContextRelease(context);
            count++;
        }
    }
    return count;
}

int cala_capture_surfaces(void *parent,const char *path) {
    NSView *container=(__bridge NSView *)parent;
    NSString *prefix=[NSString stringWithUTF8String:path];
    int total=0,visible=0,ready=0;
    for (NSView *clip in container.subviews) {
        for(NSView *item in clip.subviews){
            if (![item isKindOfClass:WKWebView.class]) continue;
            total++;
            WKWebView *web=(WKWebView *)item;
            if (web.isHiddenOrHasHiddenAncestor || NSIsEmptyRect(clip.bounds)) continue;
            if ([web.title hasPrefix:@"ready-"])ready++;
            NSRect r=[clip convertRect:clip.bounds toView:container];
            printf("web visible frame %.1f %.1f %.1f %.1f crop %.1f %.1f\n",
                   r.origin.x,container.isFlipped?r.origin.y:NSHeight(container.bounds)-NSMaxY(r),r.size.width,r.size.height,
                   -web.frame.origin.x,NSHeight(web.bounds)-NSHeight(clip.bounds)+web.frame.origin.y);
            if (prefix.length>0) {
                NSString *target=[NSString stringWithFormat:@"%@-%d.png",prefix,visible];
                [web takeSnapshotWithConfiguration:nil completionHandler:^(NSImage *image,NSError *error){
                    if(error||!image)return;
                    NSBitmapImageRep *bitmap=[NSBitmapImageRep imageRepWithData:image.TIFFRepresentation];
                    [[bitmap representationUsingType:NSBitmapImageFileTypePNG properties:@{}] writeToFile:target atomically:YES];
                }];
            }
            visible++;
        }
    }
    return (total<<16)|(visible<<8)|ready;
}


static int submenuEntries;
static id observer;

// Resolve controls through the private test window's actual AccessKit adapter.
// No system-wide accessibility permission or keyboard/mouse control is involved.
static void findButtons(NSArray *nodes,NSString *title,NSMutableArray *hits) {
    for(id node in nodes) {
        NSString *role=[node accessibilityRole];
        if([role isEqualToString:NSAccessibilityButtonRole] ||
           [role isEqualToString:NSAccessibilityMenuItemRole] ||
           [role isEqualToString:NSAccessibilityCheckBoxRole]) {
            NSString *s=[node accessibilityTitle];
            if([s isEqualToString:title]||[s hasPrefix:[title stringByAppendingString:@" · "]])[hits addObject:node];
        }
        if([node respondsToSelector:@selector(accessibilityChildren)])
            findButtons([node accessibilityChildren],title,hits);
    }
}
static NSArray *buttonMatches(NSView *view,NSString *title) {
    NSMutableArray *hits=[NSMutableArray array];
    findButtons(view.window.contentView.accessibilityChildren,title,hits);
    // Prefer a verbatim title over a prefix carrying a count or project name.
    if(hits.count<2) return hits;
    NSMutableArray *exact=[NSMutableArray array];
    for(id node in hits)
        if([[node accessibilityTitle] isEqualToString:title])[exact addObject:node];
    return exact.count?exact:hits;
}
int cala_button(void *parent,const char *name,double *x,double *y) {
    NSView *view=(__bridge NSView *)parent;
    // Repeated controls in the global toolbar, session and open menu share
    // their real label. Resolve the optional visual edge in this window only.
    NSString *title=[NSString stringWithUTF8String:name];
    NSArray *hits=buttonMatches(view,title);
    if (!hits.count) {
        NSArray *parts=[title componentsSeparatedByString:@"|"];
        NSString *edge=parts.lastObject;
        if(parts.count==2 && [@[@"top",@"bottom",@"left",@"right"] containsObject:edge]){
            hits=buttonMatches(view,parts.firstObject);
            if(hits.count>1){
                BOOL horizontal=[edge isEqualToString:@"left"]||[edge isEqualToString:@"right"];
                // AppKit screen Y grows upward.
                CGFloat sign=([edge isEqualToString:@"top"]||[edge isEqualToString:@"right"])?1:-1;
                NSMutableArray *nearest=[NSMutableArray array];
                CGFloat best=-CGFLOAT_MAX;
                for(id hit in hits){
                    NSRect frame=[hit accessibilityFrame];
                    CGFloat pos=sign*(horizontal?NSMidX(frame):NSMidY(frame));
                    if(pos>best){[nearest removeAllObjects];best=pos;}
                    if(pos==best)[nearest addObject:hit];
                }
                hits=nearest;
            }
        }
    }
    if(hits.count!=1)return (int)hits.count;
    NSRect screen=[hits.firstObject accessibilityFrame];
    NSRect frame=[view convertRect:[view.window convertRectFromScreen:screen] fromView:nil];
    if(NSIsEmptyRect(frame)||!NSIntersectsRect(frame,view.bounds))return -1;
    *x=NSMidX(frame);
    *y=view.isFlipped?NSMidY(frame):NSHeight(view.bounds)-NSMidY(frame);
    return 1;
}
// Hidden test windows do not route sendEvent:. Hit-test and deliver both
// halves of the click locally, without posting events to the user's Mac.
static int clickAt(NSView *container, NSString *command, NSView *focus) {
    NSArray<NSString *> *xy=[command componentsSeparatedByString:@","];
    if(xy.count!=2)return 0;
    NSPoint p=NSMakePoint(xy[0].doubleValue,xy[1].doubleValue);
    if(!container.isFlipped)p.y=NSHeight(container.bounds)-p.y;
    if(!NSPointInRect(p,container.bounds))return 0;
    p=[container convertPoint:p toView:nil];
    NSView *hit=[container hitTest:[container.superview convertPoint:p fromView:nil]];
    if(!hit)return 0;
    NSWindow *window=container.window;
    if(focus)[window makeFirstResponder:focus];
    NSTimeInterval now=NSProcessInfo.processInfo.systemUptime;
    for(int i=0;i<2;i++){
        NSEvent *event=[NSEvent mouseEventWithType:i?NSEventTypeLeftMouseUp:NSEventTypeLeftMouseDown location:p modifierFlags:0 timestamp:now+.05*i windowNumber:window.windowNumber context:nil eventNumber:100+i clickCount:1 pressure:1];
        if(i)[hit mouseUp:event];
        else [hit mouseDown:event];
    }
    return 1;
}

int cala_scenario(const char *request,void *parent){
    NSString *action=[NSString stringWithUTF8String:request];
    if([action isEqualToString:@"reopen"]){
        [NSApp.delegate applicationShouldHandleReopen:NSApp hasVisibleWindows:NO];
        return 1;
    }
    NSView *view=(__bridge NSView *)parent;
    if ([action hasPrefix:@"drawables:"]) {
        CAMetalLayer *layer = (CAMetalLayer *)view.layer;
        if (![layer isKindOfClass:CAMetalLayer.class]) return 0;
        NSUInteger count = (NSUInteger)[[action substringFromIndex:10] integerValue];
        if (count != 2 && count != 3) return 0;
        layer.maximumDrawableCount = count;
        return layer.maximumDrawableCount == count;
    }
    if([action isEqualToString:@"accessibility"]){
        (void)view.window.contentView.accessibilityChildren;
        return 1;
    }
    // Exercise GPUI's AppKit key path without posting an event or activating the app.
    if ([action isEqualToString:@"unfocus-view"]) {
        NSWindow *window=view.window;
        if(window.isVisible || window.firstResponder!=view)return 0;
        [window makeFirstResponder:nil];
        return window.firstResponder==window;
    }
    if ([action isEqualToString:@"type-k"]) {
        NSWindow *window=view.window;
        if(window.isVisible)return 0;
        NSTimeInterval now=NSProcessInfo.processInfo.systemUptime;
        for(int i=0;i<2;i++){
            NSEvent *event=[NSEvent keyEventWithType:i?NSEventTypeKeyUp:NSEventTypeKeyDown
                location:NSZeroPoint modifierFlags:0 timestamp:now+.05*i
                windowNumber:window.windowNumber context:nil characters:@"k"
                charactersIgnoringModifiers:@"k" isARepeat:NO keyCode:40];
            [window sendEvent:event];
        }
        return 1;
    }
    if ([action isEqualToString:@"responder"])
        return view.window.firstResponder==view && view.inputContext!=nil;
    if ([action isEqualToString:@"web-responder"])
        return [view.window.firstResponder isKindOfClass:WKWebView.class];
    if ([action isEqualToString:@"release-focused-web"]) {
        extern void *cala_web_new(void *,double,double);
        extern void cala_native_frame(void *,double,double,double,double);
        extern void cala_web_release(void *);
        void *web=cala_web_new(parent,320,1);
        cala_native_frame(web,0,0,320,156);
        [view.window makeFirstResponder:(__bridge NSView *)web];
        BOOL focused=view.window.firstResponder==(__bridge NSView *)web;
        cala_web_release(web);
        return focused;
    }
    if ([action hasPrefix:@"click:"])
        return clickAt(view,[action substringFromIndex:6],nil);
    // These requests stay within the app's own NSView. Exercise the
    // platform adapter's actions without posting events to the user's Mac.
    if ([action hasPrefix:@"ax:"]) {
        NSArray<NSString *> *parts=[action componentsSeparatedByString:@":"];
        NSString *verb=parts[1];
        NSArray *hits=buttonMatches(view,[parts[2] stringByReplacingOccurrencesOfString:@"~" withString:@" "]);
        if(hits.count!=1) return 0;
        id node=hits.firstObject;
        if([verb isEqualToString:@"press"])return [node accessibilityPerformPress];
        if([verb isEqualToString:@"focus"]){
            [node setAccessibilityFocused:YES];
            return 1;
        }
        if([verb isEqualToString:@"focused"])return [node isAccessibilityFocused];
        if([verb isEqualToString:@"on"]||[verb isEqualToString:@"off"]){
            NSNumber *state=[node accessibilityValue];
            return [[node accessibilityRole] isEqualToString:NSAccessibilityCheckBoxRole] &&
                   state && [state boolValue]==[verb isEqualToString:@"on"];
        }
        return 0;
    }
    if ([action hasPrefix:@"picker:"]) {
        NSOpenPanel *dialog = (NSOpenPanel *)view.window.attachedSheet;
        if (![dialog isKindOfClass:NSOpenPanel.class]) return 0;
        NSString *kind = [action substringFromIndex:7];
        BOOL project = [kind isEqual:@"project"];
        BOOL zip = [kind isEqual:@"zip"];
        BOOL attachments = [kind isEqual:@"attachments"];
        BOOL folder = project || [kind isEqual:@"folder"];
        BOOL ok = dialog.canChooseDirectories == folder && dialog.canChooseFiles == !folder
                && dialog.allowsMultipleSelection == attachments && !dialog.canCreateDirectories;
        if (project) ok = ok && [dialog.directoryURL.lastPathComponent isEqual:@"chooser"];
        if (zip) {
            if (@available(macOS 11.0, *)) ok = ok && [dialog.allowedContentTypes containsObject:UTTypeZIP];
        }
        [dialog cancel:nil];
        return ok ? 1 : 0;
    }
    if([action hasPrefix:@"surface:"]){
        NSString *command=[action substringFromIndex:8];
        for(NSView *clip in view.subviews){
            for(NSView *item in clip.subviews){
                if(item.isHiddenOrHasHiddenAncestor||NSIsEmptyRect(clip.bounds)
                   ||(![item isKindOfClass:WKWebView.class]&&![item isKindOfClass:PDFView.class]))continue;
                if([command hasPrefix:@"size:"]){
                    NSArray<NSString *> *wh=[[command substringFromIndex:5] componentsSeparatedByString:@","];
                    if(wh.count!=2)return 0;
                    CGFloat width=wh[0].doubleValue;
                    if([wh[0] isEqualToString:@"chat"]){
                        // A 1440-point window gives this chat 410 points inside the
                        // message padding. Only a non-overlay scrollbar uses 11.
                        width=NSScroller.preferredScrollerStyle==NSScrollerStyleOverlay?410:399;
                    }
                    return fabs(NSWidth(item.bounds)-width)<=1 && fabs(NSHeight(item.bounds)-wh[1].doubleValue)<=1;
                }
                NSWindow *window=view.window;
                NSTimeInterval now=NSProcessInfo.processInfo.systemUptime;
                if([command isEqualToString:@"close"]){
                    if(![window makeFirstResponder:item])return 0;
                    NSEvent *event=[NSEvent keyEventWithType:NSEventTypeKeyDown location:NSZeroPoint modifierFlags:NSEventModifierFlagCommand timestamp:now windowNumber:window.windowNumber context:nil characters:@"w" charactersIgnoringModifiers:@"w" isARepeat:NO keyCode:13];
                    return [window performKeyEquivalent:event];
                }
                return clickAt(clip,command,item);
            }
        }
        return 0;
    }
    if([action isEqualToString:@"hide"]){
        [view.window orderOut:nil];
        return !view.window.visible;
    }
    if([action isEqualToString:@"activate"]){
        [NSApp activateIgnoringOtherApps:YES];
        [view.window makeKeyAndOrderFront:nil];
        NSLog(@"capture: key %d active %d visible %d",view.window.isKeyWindow,NSApp.active,view.window.isVisible);
        return 1;
    }
    if([action isEqualToString:@"terminate"]){
        dispatch_async(dispatch_get_main_queue(), ^{ [NSApp terminate:nil]; });
        return 1;
    }
    if([action isEqualToString:@"close"]){
        [view.window performClose:nil];
        return 1;
    }
    if([action isEqualToString:@"entries"]) return submenuEntries;
    for (NSMenuItem *top in NSApp.mainMenu.itemArray) {
        NSMenu *menu=top.submenu;
        NSInteger index=[menu indexOfItemWithTitle:action];
        if(index<0)continue;
        if([action isEqualToString:@"管理绑定…"]){
            submenuEntries=0;
            observer=[NSNotificationCenter.defaultCenter addObserverForName:NSMenuDidBeginTrackingNotification object:nil queue:nil usingBlock:^(NSNotification *note){
                NSMenu *popup=note.object;
                if(![popup isKindOfClass:NSMenu.class]||popup==NSApp.mainMenu)return;
                [NSNotificationCenter.defaultCenter removeObserver:observer];
                observer=nil;
                for(NSMenuItem *row in popup.itemArray) if(row.submenu.numberOfItems)submenuEntries++;
                NSLog(@"Cala capture: %d native menu entries",submenuEntries);
                [popup performSelector:@selector(cancelTracking) withObject:nil afterDelay:0.1
                    inModes:@[NSEventTrackingRunLoopMode,NSModalPanelRunLoopMode,NSDefaultRunLoopMode]];
            }];
        }
        [menu update];
        [menu performActionForItemAtIndex:index];
        return 1;
    }
    return 0;
}
