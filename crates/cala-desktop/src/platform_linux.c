// Native GTK surfaces for GPUI. Keep the browser's process, JS
// world and ephemeral cookie store separate from all workspace credentials.
#include <gtk/gtk.h>
#include <gdk/gdkx.h>
#include <X11/Xlib.h>
#include <X11/keysym.h>
#ifdef CALA_XCOMPOSITE
#include <X11/extensions/Xcomposite.h>
#include <cairo-xlib.h>
#endif
#include <webkit2/webkit2.h>
#include <json-glib/json-glib.h>
#include <poppler.h>
#include <math.h>
#include <stdbool.h>
#include <stdint.h>

typedef void (*WebNotify)(const void *,float,float,float);
typedef struct {
    Window parent, clip;
    const void *observer_context;
    WebNotify notify;
    GtkWidget *window, *widget;
    int x,y,w,h,dx,dy,fw,fh;
    gboolean visible,embedded,diagram;
    gchar *next_path, *error;
    PopplerDocument *pdf;
    GtkWidget *paper;
    double scale, zoom, width, height;
    gboolean fit;
    int pages;
    double *tops;
} Surface;

static GdkDisplay *display;
static Display *connection;
static guint surfaces;
static JsonParser *settings;
static void (*send_key)(const char *);
static unsigned int grab_key,grab_modifiers;
static gboolean active;
static gboolean init_display(void) {
    if (display) return TRUE;
    const char *x11 = g_getenv("DISPLAY");
    gdk_set_allowed_backends(x11 && *x11 ? "x11" : "wayland");
    if (!gtk_init_check(NULL,NULL)) return FALSE;
    display = gdk_display_get_default();
    if (GDK_IS_X11_DISPLAY(display)) connection = gdk_x11_display_get_xdisplay(display);
    return TRUE;
}

typedef struct {
    void *ctx;
    void (*receive)(void *, const char *);
} FileSelection;

static void finish_selection(GtkWidget *dialog, gpointer data) {
    FileSelection *s = data;
    s->receive(s->ctx, NULL);
    g_free(s);
    --surfaces;
}

static void select_paths(GtkDialog *dialog, gint response, gpointer data) {
    FileSelection *s = data;
    if (response == GTK_RESPONSE_ACCEPT) {
        GSList *paths = gtk_file_chooser_get_filenames(GTK_FILE_CHOOSER(dialog));
        for (GSList *p = paths; p; p = p->next) s->receive(s->ctx, p->data);
        g_slist_free_full(paths, g_free);
    }
    gtk_widget_destroy(GTK_WIDGET(dialog));
}

bool cala_choose_paths(void *parent, bool directory, bool multiple, bool create, bool zip,
                       const char *initial, void *ctx, void (*receive)(void *, const char *)) {
    if (!init_display()) return false;
    GdkWindow *owner = connection ? gdk_x11_window_foreign_new_for_display(display, (Window)(uintptr_t)parent) : NULL;
    if (connection && !owner) return false;
    GtkWidget *dialog = gtk_file_chooser_dialog_new(NULL, NULL,
        directory ? GTK_FILE_CHOOSER_ACTION_SELECT_FOLDER : GTK_FILE_CHOOSER_ACTION_OPEN,
        g_dgettext("gtk30", "_Cancel"), GTK_RESPONSE_CANCEL,
        g_dgettext("gtk30", "_Open"), GTK_RESPONSE_ACCEPT, NULL);
    GtkFileChooser *chooser = GTK_FILE_CHOOSER(dialog);
    gtk_file_chooser_set_select_multiple(chooser, multiple);
    gtk_file_chooser_set_create_folders(chooser, create);
    if (initial) gtk_file_chooser_set_current_folder(chooser, initial);
    if (zip) {
        GtkFileFilter *filter = gtk_file_filter_new();
        gtk_file_filter_set_name(filter, "ZIP");
        gtk_file_filter_add_pattern(filter, "*.[zZ][iI][pP]");
        gtk_file_chooser_add_filter(chooser, filter);
    }
    FileSelection *selection = g_new(FileSelection, 1);
    *selection = (FileSelection){ctx, receive};
    ++surfaces;
    g_signal_connect(dialog, "response", G_CALLBACK(select_paths), selection);
    g_signal_connect(dialog, "destroy", G_CALLBACK(finish_selection), selection);
    gtk_dialog_set_default_response(GTK_DIALOG(dialog), GTK_RESPONSE_ACCEPT);
    gtk_window_set_modal(GTK_WINDOW(dialog), TRUE);
    gtk_widget_realize(dialog);
    if (owner) {
        gdk_window_set_transient_for(gtk_widget_get_window(dialog), owner);
        g_object_unref(owner);
    }
    gtk_widget_show(dialog);
    return true;
}

// GPUI 0.3 does not expose a Linux scene readback. Name only our own
// window's backing pixmap. Never read pixels from the root window.
bool cala_linux_frost(void *parent, unsigned char *dst, int width, int height) {
#ifdef CALA_XCOMPOSITE
    Window window=(Window)(uintptr_t)parent;
    int event,error;
    if (!window || !init_display() || !connection || !XCompositeQueryExtension(connection,&event,&error)) return false;
    XWindowAttributes attrs;
    if (!XGetWindowAttributes(connection,window,&attrs) || attrs.map_state!=IsViewable) return false;
    gdk_x11_display_error_trap_push(display);
    XCompositeRedirectWindow(connection,window,CompositeRedirectAutomatic);
    Pixmap pixmap=XCompositeNameWindowPixmap(connection,window);
    cairo_surface_t *source=cairo_xlib_surface_create(connection,pixmap,attrs.visual,attrs.width,attrs.height);
    cairo_surface_t *target=cairo_image_surface_create_for_data(dst,CAIRO_FORMAT_ARGB32,width,height,4*width);
    cairo_t *cr=cairo_create(target);
    cairo_scale(cr,(double)width/attrs.width,(double)height/attrs.height);
    cairo_set_source_surface(cr,source,0,0);
    cairo_pattern_set_extend(cairo_get_source(cr),CAIRO_EXTEND_PAD);
    cairo_paint(cr);
    cairo_surface_flush(target);
    bool ok=cairo_status(cr)==CAIRO_STATUS_SUCCESS;
    cairo_destroy(cr);
    cairo_surface_destroy(target);
    cairo_surface_destroy(source);
    XFreePixmap(connection,pixmap);
    XCompositeUnredirectWindow(connection,window,CompositeRedirectAutomatic);
    return gdk_x11_display_error_trap_pop(display)==0 && ok;
#else
    return false;
#endif
}

// Only GPUI's seat has the input serial to own the Wayland clipboard. GTK
// keeps a separate local selection for offscreen widgets. Bridge it only on
// explicit edit shortcuts. Let WebKit handle the page's own copy/paste events.
static gboolean copied;
static char *selection;
static void no_selection(GtkClipboard *c,GtkSelectionData *data,guint target,gpointer user) {}
static void replaced(GtkClipboard *c,gpointer user) { copied=TRUE; }
static void read_selection(GtkClipboard *c,const gchar *text,gpointer user) {
    if (text && *text) {
        g_free(selection);
        selection=g_strdup(text);
    }
}
void cala_offscreen_clipboard(Surface *v,bool paste,const char *text) {
    if(v->pdf) return;
    GtkClipboard *c=gtk_widget_get_clipboard(v->widget,GDK_SELECTION_CLIPBOARD);
    if (paste) {
        if(text) gtk_clipboard_set_text(c,text,-1);
        else gtk_clipboard_clear(c);
    } else {
        // Wayland has no owner-change notification for this local clipboard.
        // The clear function fires if WebKit actually provides a selection.
        GtkTargetEntry empty={"application/x-cala-empty",0,0};
        gtk_clipboard_set_with_data(c,&empty,1,no_selection,replaced,NULL);
    }
    copied=FALSE;
}

uint64_t cala_linux_poll(char **copy) {
    if (!display) return 200;
    // GPUI owns the main thread. Run only ready GTK work; blocking in GTK
    // here would also stop input delivery to the native composer.
    for (int i=0;i<12 && g_main_context_pending(NULL);++i)
        g_main_context_iteration(NULL,FALSE);
    if (copied) {
        copied=FALSE;
        gtk_clipboard_request_text(gtk_clipboard_get(GDK_SELECTION_CLIPBOARD),read_selection,NULL);
    }
    *copy=g_steal_pointer(&selection);
    return surfaces ? 12 : 80;
}

static const gchar *binding(guint i) {
    JsonArray *keys=json_node_get_array(json_parser_get_root(settings));
    return json_array_get_string_element(keys,i);
}

static GdkFilterReturn global_key(GdkXEvent *native,GdkEvent *event,gpointer data) {
    XEvent *ev=native;
    if (active && ev->type==KeyPress && ev->xkey.keycode==grab_key &&
        (ev->xkey.state & (ControlMask|ShiftMask|Mod1Mask|Mod4Mask))==grab_modifiers) {
        send_key("bot");
        return GDK_FILTER_REMOVE;
    }
    return GDK_FILTER_CONTINUE;
}

bool cala_app_keys(const char *json,void (*callback)(const char *),bool global) {
    send_key=callback;
    if (!settings) settings=json_parser_new();
    json_parser_load_from_data(settings,json,-1,NULL);
    if (!global || !init_display() || !connection) return false;
    Window root=DefaultRootWindow(connection);
    if (active) {
        gdk_window_remove_filter(NULL,global_key,NULL);
        XUngrabKey(connection,grab_key,AnyModifier,root);
        active=FALSE;
    }
    const char *key=binding(0);
    if (!*key) return false;
    grab_key=XKeysymToKeycode(connection,g_str_has_suffix(key,"+J")?XK_j:XK_k);
    grab_modifiers=ControlMask|(strstr(key,"Shift+")?ShiftMask:Mod1Mask);
    gdk_x11_display_error_trap_push(display);
    unsigned int locks[]={0,LockMask,Mod2Mask,Mod2Mask|LockMask};
    for (size_t i=0;i<G_N_ELEMENTS(locks);i++)
        XGrabKey(connection,grab_key,grab_modifiers|locks[i],root,False,GrabModeAsync,GrabModeAsync);
    if (gdk_x11_display_error_trap_pop(display)) {
        XUngrabKey(connection,grab_key,AnyModifier,root);
        return false;
    }
    gdk_window_add_filter(NULL,global_key,NULL);
    active=TRUE;
    return true;
}

static void focus_parent(Surface *v);

static gboolean shortcut(GtkWidget *widget,GdkEventKey *event,gpointer data) {
    if (!settings || !send_key || !(event->state&GDK_CONTROL_MASK)) return FALSE;
    const char *name=gdk_keyval_name(gdk_keyval_to_upper(event->keyval));
    if (!name) return FALSE;
    if (!strcmp(name,"grave")) name="\x60";
    if (!strcmp(name,"comma")) name=",";
    g_autofree char *chord=g_strconcat("Control+",
        event->state&GDK_MOD1_MASK?"Alt+":"",
        event->state&GDK_SHIFT_MASK?"Shift+":"",name,NULL);
    for (int i=0;i<8;i++) {
        if (!strcmp(chord,binding(i)) || !strcmp(chord,"Control+L")) {
            focus_parent(data);
            send_key(chord);
            return TRUE;
        }
    }
    return FALSE;
}

static void focus_parent(Surface *v) {
    if (!v->clip) return;
    Window focused;
    int revert;
    XGetInputFocus(connection,&focused,&revert);
    if (focused==GDK_WINDOW_XID(gtk_widget_get_window(v->window))) {
        XSetInputFocus(connection,v->parent,RevertToParent,CurrentTime);
        XFlush(connection);
    }
}

// X11 targets the deepest key listener under the pointer when an ancestor
// owns the focus. A hovered web view must leave key events to GPUI until
// the user clicks it, including while typing into a non-overlapping popup.
static void child_keys(GtkWidget *window,gboolean enabled) {
    GdkWindow *surface=gtk_widget_get_window(window);
    GdkEventMask keys=GDK_KEY_PRESS_MASK|GDK_KEY_RELEASE_MASK;
    GdkEventMask mask=gdk_window_get_events(surface);
    gdk_window_set_events(surface,enabled ? mask|keys : mask&~keys);
}

static gboolean keyboard_focus(GtkWidget *window,GdkEventFocus *event,gpointer data) {
    child_keys(window,event->in);
    return FALSE;
}

static gboolean focus_child(GtkWidget *widget,GdkEventButton *event,gpointer data) {
    Surface *v=data;
    XSetInputFocus(connection,GDK_WINDOW_XID(gtk_widget_get_window(v->window)),RevertToParent,CurrentTime);
    gtk_widget_grab_focus(widget);
    return FALSE;
}

// A separate X clip window lets a scrolled chart keep its natural viewport.
// The child moves inside it instead of relaying layout changes to the page.
static Surface *mount_view(void *parent,GtkWidget *widget,double width,double scale) {
    Surface *v=g_new0(Surface,1);
    ++surfaces;
    v->scale=scale;
    v->parent=(Window)(uintptr_t)parent;
    if (connection) {
        v->clip=XCreateSimpleWindow(connection,v->parent,0,0,1,1,0,0,0);
        v->window=gtk_window_new(GTK_WINDOW_POPUP);
    } else {
        // Wayland clients cannot reparent a window from GTK's connection
        // into GPUI's surface. Upload only the widget's damaged frames.
        v->window=gtk_offscreen_window_new();
        if (WEBKIT_IS_WEB_VIEW(widget)) {
            WebKitSettings *options=webkit_web_view_get_settings(WEBKIT_WEB_VIEW(widget));
            webkit_settings_set_hardware_acceleration_policy(options,WEBKIT_HARDWARE_ACCELERATION_POLICY_NEVER);
        }
    }
    gtk_window_set_default_size(GTK_WINDOW(v->window),MAX(1,(int)width),156);
    gtk_container_add(GTK_CONTAINER(v->window),widget);
    v->widget=widget;
    if(v->clip) {
        g_signal_connect(v->window,"key-press-event",G_CALLBACK(shortcut),v);
        g_signal_connect(widget,"button-press-event",G_CALLBACK(focus_child),v);
        g_signal_connect(v->window,"focus-in-event",G_CALLBACK(keyboard_focus),v);
        g_signal_connect(v->window,"focus-out-event",G_CALLBACK(keyboard_focus),v);
        gtk_widget_realize(v->window);
        child_keys(v->window,FALSE);
        XReparentWindow(connection,GDK_WINDOW_XID(gtk_widget_get_window(v->window)),v->clip,0,0);
    }
    gtk_widget_show_all(v->window);
    return v;
}

void cala_native_crop(void *ptr,double x,double y,double width,double height,
                      double dx,double dy,double full_width,double full_height) {
    Surface *v=ptr;
    if (width<1||height<1) {
        if(v->visible) {
            if(v->clip) {
                focus_parent(v);
                XUnmapWindow(connection,v->clip);
                XFlush(connection);
            } else {
                gtk_widget_hide(v->window);
            }
            v->visible=FALSE;
        }
        return;
    }
    // X geometry is in device pixels. GPUI can pick a fractional RandR
    // scale while GTK uses an integer for its own widget allocation.
    double scale=v->scale;
    int gtk=gtk_widget_get_scale_factor(v->window);
    int left=lround(x*scale),top=lround(y*scale);
    int w=lround((x+width)*scale)-left,h=lround((y+height)*scale)-top;
    int ox=left-lround((x-dx)*scale),oy=top-lround((y-dy)*scale);
    int fw=ceil(MAX(full_width*scale,w+ox)/gtk),fh=ceil(MAX(full_height*scale,h+oy)/gtk);
    if(v->visible && v->x==left && v->y==top && v->w==w && v->h==h && v->dx==ox && v->dy==oy &&
       v->fw==fw && v->fh==fh) return;
    v->x=left;v->y=top;v->w=w;v->h=h;v->dx=ox;v->dy=oy;
    if(v->fw!=fw || v->fh!=fh) {
        if(v->clip)gtk_window_resize(GTK_WINDOW(v->window),fw,fh);
        else {
            // There is no window manager to honour a configure request.
            gtk_window_set_default_size(GTK_WINDOW(v->window),fw,fh);
            gtk_widget_set_size_request(v->widget,fw,fh);
            gtk_widget_queue_resize(v->window);
        }
    }
    v->fw=fw;v->fh=fh;
    if(!v->clip) {
        if(!v->visible)gtk_widget_show(v->window);
        v->visible=TRUE;
        return;
    }
    XMoveResizeWindow(connection,v->clip,left,top,w,h);
    XMoveResizeWindow(connection,GDK_WINDOW_XID(gtk_widget_get_window(v->window)),-ox,-oy,fw*gtk,fh*gtk);
    if(!v->visible) XMapWindow(connection,v->clip);
    v->visible=TRUE;
    XFlush(connection);
}

void cala_native_frame(void *ptr,double x,double y,double width,double height) {
    cala_native_crop(ptr,x,y,width,height,0,0,width,height);
}

static void dispose(Surface *v) {
    if (v->visible) focus_parent(v);
    g_signal_handlers_disconnect_by_data(v->widget,v);
    g_signal_handlers_disconnect_by_data(v->window,v);
    // The GPUI parent may already have closed with its native children.
    if (v->clip) gdk_x11_display_error_trap_push(display);
    gtk_widget_destroy(v->window);
    if (v->clip) {
        XDestroyWindow(connection,v->clip);
        gdk_x11_display_error_trap_pop_ignored(display);
    }
    g_clear_object(&v->pdf);
    g_free(v->tops);
    g_free(v->next_path);
    g_free(v->error);
    g_free(v);
    --surfaces;
}

// Keep the child behind transient GPUI menus without mapping an X window
// above them or forwarding pointer events to the covered document.
void cala_surface_still(Surface *v,void *context,
                        void (*ready)(void *,const unsigned char *,uint32_t,uint32_t)) {
    int w=gtk_widget_get_allocated_width(v->window),h=gtk_widget_get_allocated_height(v->window);
    if(w<2||h<2) {ready(context,NULL,0,0);return;}
    double scale=MIN(1.,2048./MAX(w,h));
    int width=ceil(w*scale),height=ceil(h*scale);
    cairo_surface_t *image=cairo_image_surface_create(CAIRO_FORMAT_ARGB32,width,height);
    cairo_t *cr=cairo_create(image);
    cairo_scale(cr,(double)width/w,(double)height/h);
    gtk_widget_draw(v->window,cr);
    cairo_surface_flush(image);
    ready(context,cairo_status(cr)==CAIRO_STATUS_SUCCESS?cairo_image_surface_get_data(image):NULL,width,height);
    cairo_destroy(cr);
    cairo_surface_destroy(image);
}

// The offscreen path never samples the desktop or creates a second
// browser. GTK paints directly to the backing store for this widget.
bool cala_offscreen(Surface *v) { return !v->clip; }
unsigned long cala_offscreen_watch(Surface *v,void *data,GCallback damage) {
    return g_signal_connect(v->window,"damage-event",damage,data);
}
void cala_offscreen_unwatch(Surface *v,unsigned long id) {
    g_signal_handler_disconnect(v->window,id);
}
bool cala_offscreen_read(Surface *v,unsigned char *dst,int width,int height) {
    cairo_surface_t *frame=gtk_offscreen_window_get_surface(GTK_OFFSCREEN_WINDOW(v->window));
    if(!frame || !v->visible)return false;
    cairo_surface_t *out=cairo_image_surface_create_for_data(dst,CAIRO_FORMAT_ARGB32,width,height,width*4);
    cairo_t *cr=cairo_create(out);
    cairo_scale(cr,(double)width/MAX(1,gtk_widget_get_allocated_width(v->window)),
                   (double)height/MAX(1,gtk_widget_get_allocated_height(v->window)));
    cairo_set_source_surface(cr,frame,0,0);
    cairo_set_operator(cr,CAIRO_OPERATOR_SOURCE);
    cairo_paint(cr);
    gboolean ok=cairo_status(cr)==CAIRO_STATUS_SUCCESS;
    cairo_destroy(cr);
    cairo_surface_destroy(out);
    return ok;
}

static void deliver(Surface *v,GdkEvent *event,gboolean keyboard) {
    GdkSeat *seat=gdk_display_get_default_seat(display);
    event->any.window=g_object_ref(gtk_widget_get_window(v->widget));
    event->any.send_event=TRUE;
    gdk_event_set_device(event,keyboard?gdk_seat_get_keyboard(seat):gdk_seat_get_pointer(seat));
    gtk_widget_event(v->widget,event);
    gdk_event_free(event);
}

void cala_offscreen_focus(Surface *v,bool focused) {
    if(focused)gtk_widget_grab_focus(v->widget);
    GdkEvent *e=gdk_event_new(GDK_FOCUS_CHANGE);
    e->focus_change.in=focused;
    deliver(v,e,TRUE);
}
void cala_offscreen_pointer(Surface *v,int kind,unsigned button,unsigned state,
                            double x,double y,double dx,double dy) {
    double ratio=v->scale/gtk_widget_get_scale_factor(v->window);
    x*=ratio;y*=ratio;
    guint32 time=(guint32)(g_get_monotonic_time()/1000);
    if(kind==3){
        if(v->pdf) {
            GtkScrolledWindow *window=GTK_SCROLLED_WINDOW(v->widget);
            GtkAdjustment *a=gtk_scrolled_window_get_vadjustment(window);
            gtk_adjustment_set_value(a,gtk_adjustment_get_value(a)+dy*40*ratio);
            a=gtk_scrolled_window_get_hadjustment(window);
            gtk_adjustment_set_value(a,gtk_adjustment_get_value(a)+dx*40*ratio);
            return;
        }
        GdkEvent *e=gdk_event_new(GDK_SCROLL);
        e->scroll.time=time;e->scroll.x=x;e->scroll.y=y;e->scroll.state=state;
        e->scroll.direction=GDK_SCROLL_SMOOTH;
        e->scroll.delta_x=dx;e->scroll.delta_y=dy;
        deliver(v,e,FALSE);
    } else if(kind==2) {
        GdkEvent *e=gdk_event_new(GDK_MOTION_NOTIFY);
        e->motion.time=time;e->motion.x=x;e->motion.y=y;e->motion.state=state;
        deliver(v,e,FALSE);
    } else {
        GdkEvent *e=gdk_event_new(kind?GDK_BUTTON_RELEASE:GDK_BUTTON_PRESS);
        e->button.time=time;e->button.x=x;e->button.y=y;e->button.state=state;
        e->button.button=button;
        deliver(v,e,FALSE);
    }
}
void cala_offscreen_key(Surface *v,const char *name,unsigned state,bool down) {
    guint key=g_utf8_strlen(name,-1)==1 ? gdk_unicode_to_keyval(g_utf8_get_char(name))
                                        : gdk_keyval_from_name(name);
    if(key==GDK_KEY_VoidSymbol)return;
    GdkEvent *event=gdk_event_new(down?GDK_KEY_PRESS:GDK_KEY_RELEASE);
    GdkEventKey *k=&event->key;
    k->keyval=key;
    k->time=(guint32)(g_get_monotonic_time()/1000);
    k->state=state;
    GdkKeymapKey *keys;
    gint count;
    if(gdk_keymap_get_entries_for_keyval(gdk_keymap_get_for_display(display),key,&keys,&count)) {
        k->hardware_keycode=keys[0].keycode;
        k->group=keys[0].group;
        g_free(keys);
    }
    deliver(v,event,TRUE);
}
void cala_offscreen_insert(Surface *v,const char *text) {
    if(!v->pdf)webkit_web_view_execute_editing_command_with_argument(
        WEBKIT_WEB_VIEW(v->widget),"InsertText",text);
}

static gboolean decide(WebKitWebView *view,WebKitPolicyDecision *decision,WebKitPolicyDecisionType type,gpointer data) {
    Surface *v=data;
    if(type==WEBKIT_POLICY_DECISION_TYPE_RESPONSE) return FALSE;
    WebKitNavigationAction *action=webkit_navigation_policy_decision_get_navigation_action(WEBKIT_NAVIGATION_POLICY_DECISION(decision));
    const char *uri=webkit_uri_request_get_uri(webkit_navigation_action_get_request(action));
    if(v->embedded && !g_str_has_prefix(uri,"about:")) {
        webkit_policy_decision_ignore(decision);
        return TRUE;
    }
    if(type==WEBKIT_POLICY_DECISION_TYPE_NEW_WINDOW_ACTION) {
        if(g_str_has_prefix(uri,"https://")||g_str_has_prefix(uri,"http://"))
            webkit_web_view_load_uri(view,uri);
        webkit_policy_decision_ignore(decision);
        return TRUE;
    }
    return FALSE;
}

// Only our in-process Mermaid layout request returns SVG. User HTML and
// browser content never receive a message channel or any native binding.
static void rendered(GObject *obj,GAsyncResult *res,gpointer data) {
    WebKitWebView *web=WEBKIT_WEB_VIEW(obj);
    g_autoptr(GError) error=NULL;
    g_autoptr(JSCValue) result=webkit_web_view_call_async_javascript_function_finish(web,res,&error);
    if(result && jsc_value_is_object(result))
        g_object_set_data_full(obj,"cala-graph",jsc_value_to_json(result,0),g_free);
    else g_object_set_data_full(obj,"cala-failure",g_strdup(error?error->message:"Mermaid"),g_free);
}

static void changed(WebKitWebView *view,WebKitLoadEvent event,gpointer data) {
    Surface *v=data;
    if(event==WEBKIT_LOAD_STARTED) g_clear_pointer(&v->error,g_free);
    if(event!=WEBKIT_LOAD_FINISHED || v->error) return;
    if(v->diagram) {
        webkit_web_view_call_async_javascript_function(view,"return await window.rendered;",-1,
            NULL,NULL,NULL,NULL,rendered,NULL);
        return;
    }
    const char *uri=webkit_web_view_get_uri(view);
    if(v->next_path && uri && !strstr(uri,"/.cala/open/")) {
        g_autofree char *next=g_uri_resolve_relative(uri,v->next_path,G_URI_FLAGS_ENCODED,NULL);
        g_clear_pointer(&v->next_path,g_free);
        if(next && strcmp(uri,next)) webkit_web_view_load_uri(view,next);
    }
}
static gboolean failed(WebKitWebView *view,WebKitLoadEvent event,const char *uri,GError *error,gpointer data) {
    Surface *v=data;
    if(!g_error_matches(error,WEBKIT_NETWORK_ERROR,WEBKIT_NETWORK_ERROR_CANCELLED)) {
        g_free(v->error);
        v->error=g_strdup(error->message);
    }
    return TRUE;
}

// HTML is already sanitized and restricted by a local content policy.
// The offscreen widget exists only until the tile has been painted once.
typedef struct {
    GtkWidget *window, *view;
    cairo_surface_t *image;
    gboolean failed;
} PageTile;
static void tile_ready(GObject *source,GAsyncResult *result,gpointer unused) {
    PageTile *tile=g_object_get_data(source,"cala-page-tile");
    cairo_surface_t *image=webkit_web_view_get_snapshot_finish(WEBKIT_WEB_VIEW(source),result,NULL);
    if(!tile) {
        if(image)cairo_surface_destroy(image);
        return;
    }
    tile->image=image;
    tile->failed=!image;
}
static void tile_changed(WebKitWebView *view,WebKitLoadEvent event,gpointer unused) {
    if(event!=WEBKIT_LOAD_FINISHED)return;
    webkit_web_view_get_snapshot(view,WEBKIT_SNAPSHOT_REGION_VISIBLE,WEBKIT_SNAPSHOT_OPTIONS_NONE,
                                 NULL,tile_ready,NULL);
}
void *cala_tile_new(const char *html) {
    if(!init_display())return NULL;
    PageTile *tile=g_new0(PageTile,1);
    WebKitWebContext *context=webkit_web_context_new_ephemeral();
    tile->window=gtk_offscreen_window_new();
    tile->view=webkit_web_view_new_with_context(context);
    g_object_unref(context);
    WebKitWebView *page=WEBKIT_WEB_VIEW(tile->view);
    WebKitSettings *prefs=webkit_web_view_get_settings(page);
    webkit_settings_set_enable_javascript(prefs,FALSE);
    webkit_settings_set_hardware_acceleration_policy(prefs,WEBKIT_HARDWARE_ACCELERATION_POLICY_NEVER);
    gtk_widget_set_size_request(tile->view,550,405);
    gtk_container_add(GTK_CONTAINER(tile->window),tile->view);
    gtk_widget_show_all(tile->window);
    g_object_set_data(G_OBJECT(page),"cala-page-tile",tile);
    g_signal_connect(page,"load-changed",G_CALLBACK(tile_changed),NULL);
    webkit_web_view_load_html(page,html,NULL);
    ++surfaces;
    return tile;
}
int cala_tile_read(void *ptr,uint8_t *bgra) {
    PageTile *tile=ptr;
    if(tile->failed)return -1;
    if(!tile->image)return 0;
    if(cairo_surface_get_type(tile->image)!=CAIRO_SURFACE_TYPE_IMAGE)return -1;
    cairo_surface_t *target=cairo_image_surface_create_for_data(bgra,CAIRO_FORMAT_ARGB32,220,162,220*4);
    cairo_t *cr=cairo_create(target);
    double sx=1,sy=1;
    cairo_surface_get_device_scale(tile->image,&sx,&sy);
    cairo_scale(cr,220.*sx/cairo_image_surface_get_width(tile->image),
                    162.*sy/cairo_image_surface_get_height(tile->image));
    cairo_set_source_surface(cr,tile->image,0,0);
    cairo_pattern_set_filter(cairo_get_source(cr),CAIRO_FILTER_BEST);
    cairo_paint(cr);
    int status=cairo_status(cr)==CAIRO_STATUS_SUCCESS?1:-1;
    cairo_destroy(cr);
    cairo_surface_destroy(target);
    return status;
}
void cala_tile_release(void *ptr) {
    PageTile *tile=ptr;
    g_object_set_data(G_OBJECT(tile->view),"cala-page-tile",NULL);
    g_signal_handlers_disconnect_by_func(tile->view,G_CALLBACK(tile_changed),NULL);
    gtk_widget_destroy(tile->window);
    if(tile->image)cairo_surface_destroy(tile->image);
    g_free(tile);
    --surfaces;
}

void *cala_web_new(void *parent,double width,double scale) {
    if(!init_display())return NULL;
    WebKitWebContext *context=webkit_web_context_new_ephemeral();
    GtkWidget *view=webkit_web_view_new_with_context(context);
    g_object_unref(context);
    Surface *v=mount_view(parent,view,width,scale);
    webkit_web_view_set_zoom_level(WEBKIT_WEB_VIEW(view),scale/gtk_widget_get_scale_factor(v->window));
    g_signal_connect(view,"decide-policy",G_CALLBACK(decide),v);
    g_signal_connect(view,"load-changed",G_CALLBACK(changed),v);
    g_signal_connect(view,"load-failed",G_CALLBACK(failed),v);
    return v;
}

static void notify_title(GObject *obj,GParamSpec *spec,gpointer data) {
    Surface *v=data;
    v->notify(v->observer_context,0,0,0);
}
static gboolean scroll_chat(GtkWidget *widget,GdkEventScroll *event,gpointer data) {
    Surface *v=data;
    double dx=0,dy=0;
    if(event->direction==GDK_SCROLL_UP)dy=-1;
    else if(event->direction==GDK_SCROLL_DOWN)dy=1;
    else if(!gdk_event_get_scroll_deltas((GdkEvent *)event,&dx,&dy)||fabs(dy)<=fabs(dx))return FALSE;
    const double gtk=gtk_widget_get_scale_factor(v->window);
    v->notify(v->observer_context,(event->x*gtk+v->x-v->dx)/v->scale,(event->y*gtk+v->y-v->dy)/v->scale,-3*dy);
    return TRUE;
}
void cala_web_observe(void *ptr,const void *context,WebNotify notify) {
    Surface *v=ptr;
    v->observer_context=context;
    v->notify=notify;
    g_signal_connect(v->widget,"notify::title",G_CALLBACK(notify_title),v);
    g_signal_connect(v->widget,"scroll-event",G_CALLBACK(scroll_chat),v);
}
void cala_web_release(void *ptr) {
    Surface *v=ptr;
    webkit_web_view_stop_loading(WEBKIT_WEB_VIEW(v->widget));
    dispose(v);
}

void cala_web_command(void *ptr,int cmd,const char *text,const char *path) {
    Surface *v=ptr;
    WebKitWebView *web=WEBKIT_WEB_VIEW(v->widget);
    switch(cmd) {
        case 0:
            g_free(v->next_path);
            v->next_path=*path?g_strdup(path):NULL;
            webkit_web_view_load_uri(web,text);
            break;
        case 1: webkit_web_view_go_back(web);break;
        case 2: webkit_web_view_go_forward(web);break;
        case 3: webkit_web_view_reload(web);break;
        case 4: webkit_web_view_stop_loading(web);break;
        case 6: focus_parent(v);break;
        case 11:
            webkit_web_view_evaluate_javascript(web,text,-1,NULL,NULL,NULL,NULL,NULL);
            break;
        case 7: case 9: case 10:
            v->diagram=cmd==9;
            v->embedded=cmd!=10;
            webkit_web_view_load_html(web,text,NULL);
            break;
    }
}

const char *cala_web_state(void *ptr) {
    Surface *v=ptr;
    WebKitWebView *web=WEBKIT_WEB_VIEW(v->widget);
    const char *graph=g_object_get_data(G_OBJECT(web),"cala-graph");
    const char *failure=v->error?v->error:g_object_get_data(G_OBJECT(web),"cala-failure");
    g_autoptr(JsonObject) obj=json_object_new();
    json_object_set_string_member(obj,"url",webkit_web_view_get_uri(web)?:"");
    json_object_set_string_member(obj,"title",webkit_web_view_get_title(web)?:"");
    json_object_set_string_member(obj,"error",failure?:"");
    json_object_set_boolean_member(obj,"back",webkit_web_view_can_go_back(web));
    json_object_set_boolean_member(obj,"forward",webkit_web_view_can_go_forward(web));
    json_object_set_boolean_member(obj,"loading",webkit_web_view_is_loading(web));
    if(graph) {
        JsonNode *node=json_from_string(graph,NULL);
        if(node) json_object_set_member(obj,"diagram",node);
    }
    g_autoptr(JsonNode) root=json_node_new(JSON_NODE_OBJECT);
    json_node_set_object(root,obj);
    return json_to_string(root,FALSE);
}
void cala_release_string(char *s){g_free(s);}


// PDF surfaces draw only pages intersecting GTK's dirty region. Keep original
// page sizes in points; scrolling and zooming never rasterize a whole document.
static int page_at(Surface *v,double y) {
    int low=0, high=v->pages;
    while(low+1<high) {
        int mid=(low+high)/2;
        if(v->tops[mid]*v->zoom+mid*8<=y) low=mid;
        else high=mid;
    }
    return low;
}
static GtkAdjustment *scroll_y(Surface *v) {
    return gtk_scrolled_window_get_vadjustment(GTK_SCROLLED_WINDOW(v->widget));
}
static double page_top(Surface *v,int page) {return v->tops[page]*v->zoom+8*page;}
static int current_page(Surface *v) {
    GtkAdjustment *y=scroll_y(v);
    return page_at(v,gtk_adjustment_get_value(y)+gtk_adjustment_get_page_size(y)*0.5);
}
static void paper_size(Surface *v) {
    gtk_widget_set_size_request(v->paper,ceil(v->width*v->zoom)+16,ceil(page_top(v,v->pages))+8);
    gtk_widget_queue_draw(v->paper);
}
static void fit_page(GtkWidget *widget,GtkAllocation *size,gpointer data) {
    Surface *v=data;
    if(!v->fit || size->width<32 || size->height<32) return;
    double fit=MAX(0.05,MIN((size->width-16)/v->width,(size->height-16)/v->height));
    if(fabs(v->zoom-fit)>0.001) {
        v->zoom=fit;
        paper_size(v);
    }
}
static gboolean paint_pdf(GtkWidget *widget,cairo_t *ctx,gpointer data) {
    Surface *v=data;
    cairo_set_source_rgb(ctx,0.14,0.14,0.16);
    cairo_paint(ctx);
    double x1,y1,x2,y2;
    cairo_clip_extents(ctx,&x1,&y1,&x2,&y2);
    for(int i=page_at(v,MAX(0.,y1-8));i<v->pages && page_top(v,i)<y2;i++) {
        PopplerPage *page=poppler_document_get_page(v->pdf,i);
        double w,h;
        poppler_page_get_size(page,&w,&h);
        cairo_save(ctx);
        cairo_translate(ctx,(gtk_widget_get_allocated_width(widget)-w*v->zoom)/2.,page_top(v,i)+8);
        cairo_scale(ctx,v->zoom,v->zoom);
        cairo_rectangle(ctx,0,0,w,h);
        cairo_clip(ctx);
        cairo_set_source_rgb(ctx,1,1,1);
        cairo_paint(ctx);
        poppler_page_render(page,ctx);
        cairo_restore(ctx);
        g_object_unref(page);
    }
    return TRUE;
}
static void print_page(GtkPrintOperation *job,GtkPrintContext *ctx,gint number,gpointer data) {
    Surface *v=data;
    PopplerPage *page=poppler_document_get_page(v->pdf,number);
    double w,h;
    poppler_page_get_size(page,&w,&h);
    cairo_t *cr=gtk_print_context_get_cairo_context(ctx);
    double factor=MIN(gtk_print_context_get_width(ctx)/w,gtk_print_context_get_height(ctx)/h);
    cairo_scale(cr,factor,factor);
    poppler_page_render_for_printing(page,cr);
    g_object_unref(page);
}

void *cala_pdf_new(void *parent,const unsigned char *bytes,size_t length,double scale) {
    if(!init_display()) return NULL;
    g_autoptr(GBytes) owned=g_bytes_new(bytes,length);
    PopplerDocument *pdf=poppler_document_new_from_bytes(owned,NULL,NULL);
    if(!pdf) return NULL;
    int count=poppler_document_get_n_pages(pdf);
    if(!count){g_object_unref(pdf);return NULL;}
    GtkWidget *scroll=gtk_scrolled_window_new(NULL,NULL);
    GtkWidget *paper=gtk_drawing_area_new();
    gtk_container_add(GTK_CONTAINER(scroll),paper);
    Surface *v=mount_view(parent,scroll,600,scale);
    v->pdf=pdf;
    v->paper=paper;
    v->fit=TRUE;
    v->zoom=1;
    v->pages=count;
    v->tops=g_new0(double,count+1);
    for(int i=0;i<count;i++) {
        PopplerPage *page=poppler_document_get_page(pdf,i);
        double w,h;
        poppler_page_get_size(page,&w,&h);
        v->tops[i+1]=v->tops[i]+h;
        v->width=MAX(w,v->width);
        if(!i) v->height=h;
        g_object_unref(page);
    }
    g_signal_connect(paper,"draw",G_CALLBACK(paint_pdf),v);
    g_signal_connect(scroll,"size-allocate",G_CALLBACK(fit_page),v);
    paper_size(v);
    return v;
}
size_t cala_pdf_status(void *ptr,int key) {
    Surface *v=ptr;
    switch(key) {
        case 0:return v->pages;
        case 1:return current_page(v)+1;
        case 2:return lround(v->zoom*100);
        case 3:return v->visible;
    }
    return 0;
}
void cala_pdf_action(void *ptr,int action) {
    Surface *v=ptr;
    int page=current_page(v);
    if(action==5) {
        GtkPrintOperation *job=gtk_print_operation_new();
        gtk_print_operation_set_n_pages(job,v->pages);
        gtk_print_operation_set_current_page(job,page);
        g_signal_connect(job,"draw-page",G_CALLBACK(print_page),v);
        gtk_print_operation_run(job,GTK_PRINT_OPERATION_ACTION_PRINT_DIALOG,NULL,NULL);
        g_object_unref(job);
        return;
    }
    if(action==2||action==3) {
        int target=CLAMP(page+(action==3?1:-1),0,v->pages-1);
        gtk_adjustment_set_value(scroll_y(v),page_top(v,target));
        return;
    }
    v->fit=action==4;
    if(v->fit){
        GtkAllocation size;
        gtk_widget_get_allocation(v->widget,&size);
        fit_page(v->widget,&size,v);
    }else{
        v->zoom=CLAMP(v->zoom*(action==1?1.25:0.8),0.05,8.);
        paper_size(v);
    }
    GtkAdjustment *scroll=scroll_y(v);
    gtk_adjustment_set_upper(scroll,ceil(page_top(v,v->pages))+8);
    gtk_adjustment_set_value(scroll,page_top(v,page));
}
void cala_pdf_release(void *ptr){dispose(ptr);}
