// Native surfaces that AppKit manages outside the Metal layer. No Core
// credentials, objects or IPC handlers are made available to page scripts.
#import <AppKit/AppKit.h>
#import <WebKit/WebKit.h>
#import <PDFKit/PDFKit.h>

#import <Carbon/Carbon.h>
#import <objc/runtime.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>

bool cala_choose_paths(void *parent, bool directory, bool multiple, bool create,
                       bool zip, const char *initial, void *ctx, void (*receive)(void *, const char *)) {
    NSWindow *owner = ((__bridge NSView *)parent).window;
    NSOpenPanel *panel = NSOpenPanel.openPanel;
    if (!owner || !panel) return false;
    panel.canChooseDirectories = directory;
    panel.canChooseFiles = !directory;
    panel.allowsMultipleSelection = multiple;
    panel.canCreateDirectories = create;
    if (initial) panel.directoryURL = [NSURL fileURLWithFileSystemRepresentation:initial isDirectory:YES relativeToURL:nil];
    if (zip) {
        if (@available(macOS 11.0, *)) panel.allowedContentTypes = @[UTTypeZIP];
    }
    [panel beginSheetModalForWindow:owner completionHandler:^(NSModalResponse response) {
        if (response == NSModalResponseOK) {
            for (NSURL *url in panel.URLs) receive(ctx, url.fileSystemRepresentation);
        }
        receive(ctx, NULL);
    }];
    return true;
}

static void (*sendToCala)(const char *);
// GPUI 0.3 handles applicationWillTerminate:, which is too late for a
// pending Core write. Supply the optional earlier delegate method only
// when editing. Never replace an existing delegate implementation.
static bool checkEdits;
static NSApplicationTerminateReply askBeforeQuit(id self, SEL cmd, NSApplication *app) {
    (void)self; (void)cmd; (void)app;
    if (!checkEdits) return NSTerminateNow;
    // GPUI uses dispatch_get_main_queue() for both the original quit and
    // the write response. Leave AppKit's modal run loop, then reissue quit
    // through the normal action once the Core has acknowledged every edit.
    sendToCala("terminate");
    return NSTerminateCancel;
}
void cala_watch_edits(bool dirty) {
    if (dirty) {
        static dispatch_once_t once;
        dispatch_once(&once, ^{
            SEL action=@selector(applicationShouldTerminate:);
            if (![NSApp.delegate respondsToSelector:action]) {
                struct objc_method_description method=protocol_getMethodDescription(@protocol(NSApplicationDelegate),action,NO,YES);
                class_addMethod([NSApp.delegate class],action,(IMP)askBeforeQuit,method.types);
            }
        });
    }
    checkEdits=dirty;
}
static NSArray<NSString *> *bindings;
static EventHotKeyRef registeredKey;
static EventHandlerRef keyHandler;

static OSStatus botShortcut(EventHandlerCallRef next,EventRef event,void *ctx) {
    (void)next;(void)ctx;
    EventHotKeyID id;
    if (GetEventParameter(event,kEventParamDirectObject,typeEventHotKeyID,NULL,sizeof(id),NULL,&id)!=noErr ||
        id.signature!='Cala') return eventNotHandledErr;
    sendToCala("bot");
    return noErr;
}
bool cala_app_keys(const char *data,void (*callback)(const char *),bool global) {
    sendToCala=callback;
    static dispatch_once_t displayObservers;
    dispatch_once(&displayObservers, ^{
        NSNotificationCenter *workspace = NSWorkspace.sharedWorkspace.notificationCenter;
        NSNotificationCenter *session = NSDistributedNotificationCenter.defaultCenter;
        [workspace addObserverForName:NSWorkspaceScreensDidSleepNotification object:nil queue:nil
                          usingBlock:^(NSNotification * __unused note) { sendToCala("display:sleep"); }];
        [workspace addObserverForName:NSWorkspaceScreensDidWakeNotification object:nil queue:nil
                          usingBlock:^(NSNotification * __unused note) { sendToCala("display:wake"); }];
        [session addObserverForName:@"com.apple.screenIsLocked" object:nil queue:nil
                        usingBlock:^(NSNotification * __unused note) { sendToCala("display:lock"); }];
        [session addObserverForName:@"com.apple.screenIsUnlocked" object:nil queue:nil
                        usingBlock:^(NSNotification * __unused note) { sendToCala("display:unlock"); }];
        NSDictionary *state = CFBridgingRelease(CGSessionCopyCurrentDictionary());
        if ([state[@"CGSSessionScreenIsLocked"] boolValue]) sendToCala("display:lock");
    });
    NSString *previous=bindings.firstObject;
    bindings=[NSJSONSerialization JSONObjectWithData:[NSData dataWithBytes:data length:strlen(data)] options:0 error:nil];
    NSString *next=bindings.firstObject;
    if ([previous isEqualToString:next] && registeredKey && global) return true;
    if (registeredKey){UnregisterEventHotKey(registeredKey);registeredKey=NULL;}
    if (!global || !next.length) return false;
    if (!keyHandler){
        EventTypeSpec type={kEventClassKeyboard,kEventHotKeyPressed};
        if(InstallApplicationEventHandler(botShortcut,1,&type,NULL,&keyHandler)!=noErr) return false;
    }
    UInt32 code=[next hasSuffix:@"+J"]?kVK_ANSI_J:kVK_ANSI_K;
    UInt32 mods=cmdKey|([next containsString:@"Shift"]?shiftKey:optionKey);
    return RegisterEventHotKey(code,mods,(EventHotKeyID){'Cala',1},GetApplicationEventTarget(),0,&registeredKey)==noErr;
}
void cala_app_dock(const unsigned char *bytes,size_t length){
    NSImage *image=[[NSImage alloc] initWithData:[NSData dataWithBytes:bytes length:length]];
    // The 1024-pixel source otherwise asks AppKit for a 1024-point
    // Dock tile, including a 2048 × 2048 Retina backing image.
    image.size=NSMakeSize(256,256);
    if (image) NSApp.applicationIconImage=image;
}
static BOOL surfaceKey(NSView *view, NSEvent *event) {
    id focused=view.window.firstResponder;
    if(![focused isKindOfClass:NSView.class] || ![(NSView *)focused isDescendantOf:view])return NO;
    NSEventModifierFlags mods=event.modifierFlags;
    NSMutableString *chord=[NSMutableString string];
    if(mods & NSEventModifierFlagCommand)[chord appendString:@"Meta+"];
    if(mods & NSEventModifierFlagControl)[chord appendString:@"Control+"];
    if(mods & NSEventModifierFlagOption)[chord appendString:@"Alt+"];
    if(mods & NSEventModifierFlagShift)[chord appendString:@"Shift+"];
    if(!chord.length)return NO;
    NSString *key=event.keyCode==kVK_ANSI_Grave?@"`":event.charactersIgnoringModifiers.uppercaseString;
    if(!key.length)return NO;
    [chord appendString:key];
    if([bindings containsObject:chord]||[chord isEqualToString:@"Meta+L"]){
        if (!event.isARepeat) {
            [view.window makeFirstResponder:view.superview.superview];
            sendToCala([chord isEqualToString:bindings.firstObject]?"bot":chord.UTF8String);
        }
        return YES;
    }
    return [chord isEqualToString:@"Meta+W"];
}

typedef void (*WebNotify)(const void *,float,float,float);
static char titleObservation;
@interface CalaWeb : WKWebView <WKNavigationDelegate, WKUIDelegate>
@property(copy) NSString *failure;
@property(copy) NSString *nextPath;
@property BOOL embedded;
@property(nonatomic,assign) const void *observerContext;
@property(nonatomic,assign) WebNotify webNotify;
@property BOOL diagram;
@property(copy) NSDictionary *graph;
@end
@implementation CalaWeb
- (void)observeValueForKeyPath:(NSString *)path ofObject:(id)object change:(NSDictionary *)change context:(void *)context {
    if(context==&titleObservation)self.webNotify(self.observerContext,0,0,0);
    else [super observeValueForKeyPath:path ofObject:object change:change context:context];
}
- (void)webView:(WKWebView *)webView decidePolicyForNavigationAction:(WKNavigationAction *)action decisionHandler:(void (^)(WKNavigationActionPolicy))decide {
    if(self.embedded && ![action.request.URL.scheme isEqualToString:@"about"]) {
        decide(WKNavigationActionPolicyCancel);
        return;
    }
    decide(WKNavigationActionPolicyAllow);
}
- (void)webView:(WKWebView *)view didFailProvisionalNavigation:(WKNavigation *)n withError:(NSError *)e {
    if (e.code != NSURLErrorCancelled) self.failure = e.localizedDescription;
}
- (void)webView:(WKWebView *)view didFailNavigation:(WKNavigation *)n withError:(NSError *)e {
    if (e.code != NSURLErrorCancelled) self.failure = e.localizedDescription;
}
- (void)webView:(WKWebView *)view didStartProvisionalNavigation:(WKNavigation *)n {
    self.failure = @"";
}
- (void)webView:(WKWebView *)view didFinishNavigation:(WKNavigation *)n {
    // Local HTML tabs are mounted at their final viewport while loading.
    // Fade in the first document only. Reloads keep the previous page visible.
    if (view.alphaValue == 0) {
        [NSAnimationContext runAnimationGroup:^(NSAnimationContext *context) {
            context.duration=NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceMotion?0:0.12;
            view.animator.alphaValue=1;
        } completionHandler:nil];
    }
    if (self.diagram) {
        if (@available(macOS 11.0, *)) {
            [view callAsyncJavaScript:@"return await window.rendered" arguments:@{} inFrame:nil
                       inContentWorld:WKContentWorld.pageWorld completionHandler:^(id result, NSError *error) {
                if ([result isKindOfClass:NSDictionary.class]) self.graph=result;
                else self.failure=error.localizedDescription?:@"Mermaid";
            }];
        } else self.failure=@"Mermaid";
        return;
    }
    if (self.nextPath.length && ![view.URL.path hasPrefix:@"/.cala/open/"]) {
        NSURL *url = [NSURL URLWithString:self.nextPath relativeToURL:view.URL].absoluteURL;
        self.nextPath = nil;
        if (url && ![url isEqual:view.URL]) [view loadRequest:[NSURLRequest requestWithURL:url]];
    }
}
- (WKWebView *)webView:(WKWebView *)view createWebViewWithConfiguration:(WKWebViewConfiguration *)config
    forNavigationAction:(WKNavigationAction *)action windowFeatures:(WKWindowFeatures *)features {
    if (!self.embedded && !action.targetFrame && [@[@"http",@"https"] containsObject:action.request.URL.scheme]) {
        [view loadRequest:action.request];
    }
    return nil;
}
- (void)scrollWheel:(NSEvent *)event {
    if(self.embedded && fabs(event.scrollingDeltaY)>fabs(event.scrollingDeltaX)) {
        [self.superview.superview scrollWheel:event];
    } else [super scrollWheel:event];
}
- (BOOL)performKeyEquivalent:(NSEvent *)event {
    if(surfaceKey(self,event))return YES;
    return [super performKeyEquivalent:event];
}
@end

static void *mountView(NSView *container, NSView *view){
    view.hidden=YES;
    NSView *clip=[[NSView alloc] initWithFrame:NSZeroRect];
    clip.wantsLayer=YES;
    clip.layer.masksToBounds=YES;
    clip.hidden=YES;
    [clip addSubview:view];
    [container addSubview:clip];
    return (__bridge_retained void *)view;
}

// WKWebView and PDFView are mounted outside GPUI's focus tree. Removing
// a focused view without handing off first leaves the window as responder.
static void returnFocus(NSView *parent, NSView *from) {
    NSWindow *window=parent.window;
    NSResponder *first=window.firstResponder;
    if(first==parent)return;
    if(first==window || ([first isKindOfClass:NSView.class] && [(NSView *)first isDescendantOf:from]))
        [window makeFirstResponder:parent];
}

void cala_focus_parent(void *handle) {
    NSView *parent=(__bridge NSView *)handle;
    returnFocus(parent,parent);
}

static void unmountView(NSView *view) {
    NSView *clip=view.superview;
    returnFocus(clip.superview,view);
    [clip removeFromSuperview];
    [view removeFromSuperview];
}

@interface CalaPDFView : PDFView
@property CGFloat fitScale;
- (void)fitWidth;
@end
@implementation CalaPDFView
// PDFKit's continuous auto-fit includes the non-overlay scrollbar. Use
// the actual reading area so a fitted page never scrolls sideways.
- (void)fitWidth{
    PDFPage *page=self.currentPage ?: [self.document pageAtIndex:0];
    NSSize paper=[page boundsForBox:self.displayBox].size;
    if(page.rotation%180)paper=NSMakeSize(paper.height,paper.width);
    if(paper.width<=0)return;
    NSEdgeInsets margin=self.pageBreakMargins;
    CGFloat width=NSWidth(self.bounds)-margin.left-margin.right;
    NSScrollerStyle style=NSScroller.preferredScrollerStyle;
    if(style==NSScrollerStyleLegacy &&
       (self.document.pageCount>1 || width*paper.height/paper.width+margin.top+margin.bottom>NSHeight(self.bounds))){
        width-=[NSScroller scrollerWidthForControlSize:NSControlSizeRegular scrollerStyle:style];
    }
    self.scaleFactor=MAX(1.,width)/paper.width;
    self.fitScale=self.scaleFactor;
}
- (void)setFrameSize:(NSSize)newSize{
    BOOL fit=self.document && (!self.fitScale || fabs(self.fitScale-self.scaleFactor)<0.0001);
    [super setFrameSize:newSize];
    if(fit) [self fitWidth];
}
- (BOOL)performKeyEquivalent:(NSEvent *)event {
    if(surfaceKey(self,event))return YES;
    return [super performKeyEquivalent:event];
}
@end

// Tiled layers can omit pages when the reader is covered. Use PDFKit's
// page transform and the active viewport to include even partial pages.
void cala_pdf_draw(PDFView *view,CGContextRef context){
    if(!view.hidden)[view.layer renderInContext:context];
    else{
        CGContextSetFillColorWithColor(context,view.backgroundColor.CGColor);
        CGContextFillRect(context,view.bounds);
    }
    for(PDFPage *page in view.visiblePages){
        NSRect box=[page boundsForBox:view.displayBox];
        NSRect rect=[view convertRect:box fromPage:page];
        if(view.isFlipped)rect.origin.y=NSHeight(view.bounds)-NSMaxY(rect);
        CGRect clipped=CGRectIntersection(view.bounds,rect);
        if(CGRectIsEmpty(clipped))continue;
        CGContextSaveGState(context);
        CGContextClipToRect(context,clipped);
        if(view.hidden){
            CGContextSetRGBFillColor(context,1,1,1,1);
            CGContextFillRect(context,rect);
        }
        CGContextTranslateCTM(context,rect.origin.x,rect.origin.y);
        CGContextScaleCTM(context,view.scaleFactor,view.scaleFactor);
        [view drawPage:page toContext:context];
        CGContextRestoreGState(context);
    }
}

// The backing view stays mounted and retains its zoom, scroll and form
// state. Flatten just its current viewport while a GPUI menu covers it.
typedef void (*CalaStillReady)(void *, const unsigned char *, uint32_t, uint32_t);
void cala_surface_still(void *handle,void *context,CalaStillReady ready){
    NSView *view=(__bridge NSView *)handle;
    NSRect bounds=view.bounds;
    if(NSIsEmptyRect(bounds)){ready(context,NULL,0,0);return;}
    // Preserve glyphs at backing resolution while a popup covers a small
    // document. Bound the extra texture for full-window previews.
    CGFloat scale=MIN(MAX(1.,view.window.backingScaleFactor),2048./MAX(NSWidth(bounds),NSHeight(bounds)));
    uint32_t width=ceil(NSWidth(bounds)*scale),height=ceil(NSHeight(bounds)*scale);
    void (^paint)(NSImage *)=^(NSImage *snapshot){
        CGColorSpaceRef space=CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
        CGContextRef buffer=CGBitmapContextCreate(NULL,width,height,8,4*width,space,
            kCGBitmapByteOrder32Little|kCGImageAlphaPremultipliedFirst);
        CGColorSpaceRelease(space);
        if(!buffer){ready(context,NULL,0,0);return;}
        CGContextScaleCTM(buffer,width/NSWidth(bounds),height/NSHeight(bounds));
        if(snapshot){
            CGImageRef frame=[snapshot CGImageForProposedRect:NULL context:nil hints:nil];
            if(frame)CGContextDrawImage(buffer,bounds,frame);
        }else{
            cala_pdf_draw((PDFView *)view,buffer);
        }
        ready(context,CGBitmapContextGetData(buffer),width,height);
        CGContextRelease(buffer);
    };
    if([view isKindOfClass:PDFView.class]){
        paint(nil);
    }else{
        WKSnapshotConfiguration *config=[WKSnapshotConfiguration new];
        config.snapshotWidth=@(width/MAX(1.,view.window.backingScaleFactor));
        [(WKWebView *)view takeSnapshotWithConfiguration:config completionHandler:^(NSImage *image,NSError *error){
            if(image && !error)paint(image);
            else ready(context,NULL,0,0);
        }];
    }
}

void *cala_pdf_new(void *parent,const char *path,double scale){
    (void)scale;
    PDFDocument *document=[[PDFDocument alloc] initWithURL:[NSURL fileURLWithPath:[NSString stringWithUTF8String:path]]];
    if(!document)return NULL;
    PDFView *view=[[CalaPDFView alloc] initWithFrame:NSMakeRect(0,0,620,800)];
    view.displayMode=kPDFDisplaySinglePageContinuous;
    view.backgroundColor=[NSColor colorWithSRGBRed:.14 green:.14 blue:.14 alpha:1];
    view.pageBreakMargins=NSEdgeInsetsMake(2,2,8,2);
    view.document=document;
    view.autoScales=NO;
    return mountView((__bridge NSView *)parent,view);
}
void cala_pdf_release(void *handle){
    PDFView *view=(__bridge_transfer PDFView *)handle;
    unmountView(view);
}
void cala_pdf_action(void *handle,int action){
    PDFView *view=(__bridge PDFView *)handle;
    switch(action){
        case 0:[view zoomOut:nil];break;
        case 1:[view zoomIn:nil];break;
        case 2:[view goToPreviousPage:nil];break;
        case 3:[view goToNextPage:nil];break;
        case 4:[(CalaPDFView *)view fitWidth];break;
        case 5:[view printWithInfo:[NSPrintInfo.sharedPrintInfo copy] autoRotate:YES];break;
    }
}
size_t cala_pdf_status(void *handle,int key){
    PDFView *v=(__bridge PDFView *)handle;
    switch(key){
        case 0:return v.document.pageCount;
        case 1:return v.currentPage?[v.document indexForPage:v.currentPage]+1:0;
        case 2:return v.scaleFactor*100+.5;
        case 3:return !v.hidden&&v.superview.superview!=nil;
        default:return 0;
    }
}

// Read-only attachment previews. These views never join the window or
// acquire first responder. Rust retains just the small BGRA result.
@interface CalaPageTile : NSObject <WKNavigationDelegate>
@property(nonatomic,strong) WKWebView *page;
@property(nonatomic,strong) NSImage *image;
@property(nonatomic) BOOL failed;
@end
@implementation CalaPageTile
- (void)webView:(WKWebView *)view didFinishNavigation:(WKNavigation *)navigation {
    __weak CalaPageTile *tile=self;
    WKSnapshotConfiguration *snapshot=[WKSnapshotConfiguration new];
    snapshot.afterScreenUpdates=NO;
    snapshot.snapshotWidth=@220;
    [view takeSnapshotWithConfiguration:snapshot completionHandler:^(NSImage *result,NSError *error){
        tile.image=result;
        tile.failed=error!=nil||result==nil;
    }];
}
- (void)webView:(WKWebView *)view didFailProvisionalNavigation:(WKNavigation *)nav withError:(NSError *)error {
    self.failed=YES;
}
- (void)webView:(WKWebView *)view didFailNavigation:(WKNavigation *)nav withError:(NSError *)error {
    self.failed=YES;
}
@end

void *cala_tile_new(const char *html) {
    WKWebViewConfiguration *config=[WKWebViewConfiguration new];
    config.websiteDataStore=[WKWebsiteDataStore nonPersistentDataStore];
    config.defaultWebpagePreferences.allowsContentJavaScript=NO;
    CalaPageTile *tile=[CalaPageTile new];
    tile.page=[[WKWebView alloc] initWithFrame:NSMakeRect(0,0,550,405) configuration:config];
    tile.page.appearance=[NSAppearance appearanceNamed:NSAppearanceNameAqua];
    tile.page.navigationDelegate=tile;
    [tile.page loadHTMLString:[NSString stringWithUTF8String:html] baseURL:nil];
    return (__bridge_retained void *)tile;
}
int cala_tile_read(void *ptr, uint8_t *bgra) {
    CalaPageTile *tile=(__bridge CalaPageTile *)ptr;
    if(tile.failed) return -1;
    if(!tile.image) return 0;
    CGImageRef image=[tile.image CGImageForProposedRect:NULL context:nil hints:nil];
    if(!image) return -1;
    CGColorSpaceRef color=CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGContextRef bitmap=CGBitmapContextCreate(bgra,220,162,8,220*4,color,
        kCGBitmapByteOrder32Little | kCGImageAlphaPremultipliedFirst);
    CGColorSpaceRelease(color);
    if(!bitmap) return -1;
    CGContextSetInterpolationQuality(bitmap,kCGInterpolationHigh);
    CGContextDrawImage(bitmap,CGRectMake(0,0,220,162),image);
    CGContextRelease(bitmap);
    return 1;
}
void cala_tile_release(void *ptr) {
    CalaPageTile *tile=(__bridge_transfer CalaPageTile *)ptr;
    tile.page.navigationDelegate=nil;
    [tile.page stopLoading];
}

void *cala_web_new(void *parent, double width, double scale) {
    (void)scale; // AppKit already uses logical points.
    NSView *container=(__bridge NSView *)parent;
    WKWebViewConfiguration *config=[WKWebViewConfiguration new];
    config.websiteDataStore=[WKWebsiteDataStore nonPersistentDataStore];
    CalaWeb *view=[[CalaWeb alloc] initWithFrame:NSMakeRect(0,0,width,156) configuration:config];
    view.navigationDelegate=view;
    view.UIDelegate=view;
    view.allowsBackForwardNavigationGestures=YES;
    return mountView(container,view);
}
void cala_web_observe(void *handle,const void *context,WebNotify notify) {
    CalaWeb *view=(__bridge CalaWeb *)handle;
    view.observerContext=context;
    view.webNotify=notify;
    [view addObserver:view forKeyPath:@"title" options:0 context:&titleObservation];
}
void cala_web_release(void *handle) {
    CalaWeb *view=(__bridge_transfer CalaWeb *)handle;
    if(view.webNotify){
        [view removeObserver:view forKeyPath:@"title" context:&titleObservation];
        view.webNotify=NULL;
    }
    [view stopLoading];
    view.navigationDelegate=nil;
    view.UIDelegate=nil;
    unmountView(view);
}
void cala_native_crop(void *handle, double x, double y, double width, double height,
                   double dx, double dy, double fullWidth, double fullHeight) {
    NSView *view=(__bridge NSView *)handle;
    NSView *clip=view.superview;
    NSView *parent=clip.superview;
    if (width<=0 || height<=0) {
        if(!view.hidden)returnFocus(parent,view);
        view.hidden=YES;
        clip.hidden=YES;
        return;
    }
    NSRect frame=NSMakeRect(x,parent.isFlipped ? y : NSHeight(parent.bounds)-y-height,width,height);
    NSRect content=NSMakeRect(-dx,height-fullHeight+dy,fullWidth,fullHeight);
    if (!NSEqualRects(frame,clip.frame))clip.frame=frame;
    if (!NSEqualRects(content,view.frame))view.frame=content;
    clip.hidden=NO;
    view.hidden=NO;
}
void cala_native_frame(void *handle, double x, double y, double width,double height) {
    cala_native_crop(handle,x,y,width,height,0,0,width,height);
}
void cala_web_command(void *handle, int cmd, const char *str, const char *path) {
    CalaWeb *view=(__bridge CalaWeb *)handle;
    NSString *text=[NSString stringWithUTF8String:str];
    switch(cmd){
    case 0: {
        NSURL *url=[NSURL URLWithString:text];
        if (!url) break;
        view.nextPath=[NSString stringWithUTF8String:path];
        [view loadRequest:[NSURLRequest requestWithURL:url]];
        break;
    }
    case 1: [view goBack];break;
    case 2: [view goForward];break;
    case 3: [view reload];break;
    case 4: [view stopLoading];break;
    case 6: [view.window makeFirstResponder:view.superview.superview];break;
    case 8: {
        NSData *data=[[NSData alloc] initWithBase64EncodedString:text options:0];
        view.embedded=YES;
        if(data) [view loadData:data MIMEType:@"application/pdf" characterEncodingName:@"" baseURL:[NSURL URLWithString:@"about:blank"]];
        break;
    }
    case 10:
        if (!view.URL) view.alphaValue=0;
        [view loadHTMLString:text baseURL:nil];
        break;
    case 11: [view evaluateJavaScript:text completionHandler:nil];break;
    case 9: view.diagram=YES; view.embedded=YES;[view loadHTMLString:text baseURL:nil];break;
    case 7: view.embedded=YES;[view loadHTMLString:text baseURL:nil];break;
    }
}
const char *cala_web_state(void *handle) {
    CalaWeb *view=(__bridge CalaWeb *)handle;
    NSDictionary *value=@{@"title":view.title?:@"",@"url":view.URL.absoluteString?:@"",
        @"back":@(view.canGoBack),@"forward":@(view.canGoForward),@"loading":@(view.loading),
        @"error":view.failure?:@"",@"diagram":view.graph?:NSNull.null};
    NSData *data=[NSJSONSerialization dataWithJSONObject:value options:0 error:NULL];
    return strdup([[[NSString alloc] initWithData:data encoding:NSUTF8StringEncoding] UTF8String]);
}

void cala_release_string(char *s) { free(s); }

#import <AVFoundation/AVFoundation.h>
// Called on the capture worker. Never wait on the GPUI main thread.
int cala_audio_status(void) {
    switch([AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeAudio]){
        case AVAuthorizationStatusAuthorized: return 1;
        case AVAuthorizationStatusRestricted: return 2;
        case AVAuthorizationStatusNotDetermined: return 0;
        default: return 3;
    }
}
bool cala_audio_allowed(bool prompt) {
    @autoreleasepool {
        AVAuthorizationStatus status=[AVCaptureDevice authorizationStatusForMediaType:AVMediaTypeAudio];
        if(status==AVAuthorizationStatusAuthorized) return true;
        if(status!=AVAuthorizationStatusNotDetermined || !prompt) return false;
        dispatch_semaphore_t ready=dispatch_semaphore_create(0);
        __block bool result=false;
        [AVCaptureDevice requestAccessForMediaType:AVMediaTypeAudio completionHandler:^(BOOL granted){
            result=granted;
            dispatch_semaphore_signal(ready);
        }];
        dispatch_semaphore_wait(ready,DISPATCH_TIME_FOREVER);
        return result;
    }
}
char *cala_locale_name(const char *identifier,const char *language){
    @autoreleasepool {
        NSLocale *locale=[NSLocale localeWithLocaleIdentifier:[NSString stringWithUTF8String:language]];
        NSString *display=[locale localizedStringForLocaleIdentifier:[NSString stringWithUTF8String:identifier]];
        return strdup(display.UTF8String ?: identifier);
    }
}

@interface CalaMenuTarget:NSObject
@property NSInteger selected;
@end
@implementation CalaMenuTarget
- (void)choose:(NSMenuItem *)item { self.selected=item.tag; }
@end
void cala_submenu(const char *json,void *context,void (*done)(void *,int64_t)){
    NSArray *items=[NSJSONSerialization JSONObjectWithData:[NSData dataWithBytes:json length:strlen(json)] options:0 error:NULL];
    dispatch_async(dispatch_get_main_queue(),^{
        NSMenu *menu=[[NSMenu alloc] init];
        CalaMenuTarget *target=[[CalaMenuTarget alloc] init];
        target.selected=-1;
        NSInteger index=0;
        for(NSArray *pair in items){
            NSMenuItem *parent=[menu addItemWithTitle:pair[0] action:NULL keyEquivalent:@""];
            NSMenu *sub=[[NSMenu alloc] initWithTitle:pair[0]];
            parent.submenu=sub;
            NSInteger offset=0;
            for(NSString *label in pair[1]){
                NSMenuItem *item=[sub addItemWithTitle:label action:@selector(choose:) keyEquivalent:@""];
                item.tag=index*2+offset++;
                item.target=target;
            }
            index++;
        }
        [menu popUpMenuPositioningItem:nil atLocation:NSEvent.mouseLocation inView:nil];
        done(context,target.selected);
    });
}

#import <Accelerate/Accelerate.h>
uint32_t cala_text_selection(bool dark) {
    NSAppearance *appearance = [NSAppearance appearanceNamed:dark ? NSAppearanceNameDarkAqua : NSAppearanceNameAqua];
    __block uint32_t rgb;
    [appearance performAsCurrentDrawingAppearance:^{
        NSColor *color = [NSColor.selectedTextBackgroundColor colorUsingColorSpace:NSColorSpace.sRGBColorSpace];
        rgb = (lround(color.redComponent * 255) << 16) | (lround(color.greenComponent * 255) << 8) | lround(color.blueComponent * 255);
    }];
    return rgb;
}
bool cala_transparency(void){
    return !NSWorkspace.sharedWorkspace.accessibilityDisplayShouldReduceTransparency;
}
bool cala_frost(unsigned char *source,uint32_t width,uint32_t height,
                unsigned char *dest,uint32_t w,uint32_t h) {
    vImage_Buffer full={source,height,width,4ul*width};
    vImage_Buffer small={dest,h,w,4ul*w};
    vImage_Buffer temp={0};
    if(vImageBuffer_Init(&temp,h,w,32,kvImageNoFlags)!=kvImageNoError)return false;
    const uint8_t bgra[]={2,1,0,3};
    bool ok = vImageScale_ARGB8888(&full,&small,NULL,kvImageNoFlags)==kvImageNoError &&
        vImageBoxConvolve_ARGB8888(&small,&temp,NULL,0,0,5,5,NULL,kvImageEdgeExtend)==kvImageNoError &&
        vImageBoxConvolve_ARGB8888(&temp,&small,NULL,0,0,5,5,NULL,kvImageEdgeExtend)==kvImageNoError &&
        vImageBoxConvolve_ARGB8888(&small,&temp,NULL,0,0,3,3,NULL,kvImageEdgeExtend)==kvImageNoError &&
        vImagePermuteChannels_ARGB8888(&temp,&small,bgra,kvImageNoFlags)==kvImageNoError;
    free(temp.data);
    return ok;
}

#import <mach/mach.h>
#import <sys/resource.h>
void cala_memory(double *cpu, int64_t *rss, int64_t *total) {
    *total=(int64_t)(NSProcessInfo.processInfo.physicalMemory/1024);
    struct rusage usage;
    if (getrusage(RUSAGE_SELF,&usage)==0)
        *cpu=usage.ru_utime.tv_sec+usage.ru_stime.tv_sec+(usage.ru_utime.tv_usec+usage.ru_stime.tv_usec)/1e6;
    mach_task_basic_info_data_t info;
    mach_msg_type_number_t count=MACH_TASK_BASIC_INFO_COUNT;
    if(task_info(mach_task_self(),MACH_TASK_BASIC_INFO,(task_info_t)&info,&count)==KERN_SUCCESS)
        *rss=(int64_t)(info.resident_size/1024);
}
