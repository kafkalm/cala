// Event to first visible pixel change on the private Xvfb display.
// cc -O2 scripts/desktop/x11-probe.c -o /tmp/cala-x11-probe -lX11 -lXtst -lXrandr
#include <X11/Xlib.h>
#include <X11/Xutil.h>
#include <X11/keysym.h>
#include <X11/extensions/Xrandr.h>
#include <X11/extensions/XTest.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>

static Display *display;
static Window root;
static int left, top;

static double now(void) {
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return 1000.0*t.tv_sec + 1e-6*t.tv_nsec;
}

static XImage *read_area(int typing) {
    // Exclude tooltips, scroll track, clocks, send button and bottom status.
    XImage *im = typing
        ? XGetImage(display, root, left+990, top+754, 326, 31, AllPlanes, ZPixmap)
        : XGetImage(display, root, left+991, top+264, 352, 192, AllPlanes, ZPixmap);
    if (!im || im->bits_per_pixel!=32 || im->green_mask!=0xff00) {
        fprintf(stderr, "Expected Xvfb RGB24\n");
        exit(2);
    }
    return im;
}

static int changed(const XImage *a, const XImage *b, int typing) {
    int min=a->width, max=0, count=0;
    for (int y=0; y<a->height; y++) {
        const unsigned char *p=(unsigned char*)a->data+y*a->bytes_per_line;
        const unsigned char *q=(unsigned char*)b->data+y*b->bytes_per_line;
        for (int x=0; x<a->width; x++) {
            if (abs(p[x*4+1]-q[x*4+1])<=32) continue;
            if (min>x) min=x;
            if (max<x) max=x;
            count++;
        }
    }
    // Blinking an insertion caret alone changes only one or two columns.
    return typing ? max-min>=5 && count>=20 : count>=500;
}

static void focus_check(Window win, int index) {
    Window focus;
    int revert;
    XGetInputFocus(display, &focus, &revert);
    if (focus != win) {
        fprintf(stderr, "Test window lost focus before input %d\n", index);
        exit(3);
    }
}

static void click_button(unsigned button) {
    XTestFakeButtonEvent(display, button, True, CurrentTime);
    XTestFakeButtonEvent(display, button, False, CurrentTime);
    XFlush(display);
}

// Keep the wheel schedule independent of each client's drawing speed. Record
// visible changes in the message body only, not compositor or display FPS.
static void sustained(Window win, unsigned button) {
    const double period = 1000.0 / 60.0;
    enum { n = 120 };
    double input[n], last = 0, max_gap = 0, due = 0;
    int sent = 0, changes = 0, samples = 0;
    XImage *prior = read_area(0);
    usleep(350000);
    XImage *stable = read_area(0);
    if (changed(prior, stable, 0)) {
        fprintf(stderr, "The message body is moving before the first wheel event\n");
        exit(4);
    }
    XDestroyImage(stable);
    double t = now();
    printf("{\"changes\":[");
    while (sent < n || last - input[n-1] < 450) {
        if (sent < n && now() - t >= due) {
            focus_check(win, sent);
            double at = now() - t;
            input[sent++] = at;
            click_button(button);
            due += period;
            if (due <= at) due = at + period;
        }
        XImage *sample = read_area(0);
        double at = now() - t;
        if (at-last > max_gap) max_gap = at-last;
        last = at;
        samples++;
        if (changed(prior, sample, 0)) {
            printf("%s%.3f", changes++ ? "," : "", at);
            XDestroyImage(prior);
            prior = sample;
        } else {
            XDestroyImage(sample);
        }
        usleep(1000);
    }
    XDestroyImage(prior);
    focus_check(win, n);
    printf("],\"maxReadGap\":%.3f,\"reads\":%d,\"inputs\":[", max_gap, samples);
    for (int i=0; i<n; i++) printf("%s%.3f", i ? "," : "", input[i]);
    puts("]}");
}

// Xvfb's default mode has no timings. Install a 60 Hz mode on the
// disposable display so software using RandR can choose its actual period.
static int rate(int configure) {
    XRRScreenResources *screen = XRRGetScreenResourcesCurrent(display, root);
    if (!screen || screen->noutput != 1) return 2;
    RROutput output = screen->outputs[0];
    XRROutputInfo *info = XRRGetOutputInfo(display, screen, output);
    if (!info || !info->crtc) return 2;
    XRRCrtcInfo *crtc = XRRGetCrtcInfo(display, screen, info->crtc);
    if (!crtc) return 2;
    for (int i = 0; i < screen->nmode; i++) {
        XRRModeInfo m = screen->modes[i];
        if (m.id != crtc->mode) continue;
        double hz = m.hTotal && m.vTotal ? (double)m.dotClock / m.hTotal / m.vTotal : 0;
        printf("RandR %u x %u at %.3f Hz\n", m.width, m.height, hz);
        if (!configure || hz == 60) return 0;
        if (hz != 0 || m.width != 1664 || m.height != 1040 ||
            strcmp(info->name,"screen") || screen->nmode != 1) return 2;
        XRRModeInfo mode = {
            .width=1664, .height=1040, .hSyncStart=1728, .hSyncEnd=1816, .hTotal=1920,
            .vSyncStart=1043, .vSyncEnd=1049, .vTotal=1100, .dotClock=1920*1100*60,
            .name="1664x1040x60", .nameLength=12
        };
        RRMode id = XRRCreateMode(display, root, &mode);
        XRRAddOutputMode(display, output, id);
        screen = XRRGetScreenResourcesCurrent(display, root);
        Status ret = XRRSetCrtcConfig(display, screen, info->crtc, CurrentTime,
                                      0, 0, id, RR_Rotate_0, &output, 1);
        if (ret != Success || XRRGetCrtcInfo(display, screen, info->crtc)->mode != id) return 2;
        return rate(0);
    }
    return 2;
}

// Across a clear horizontal band, the panel's red and green channels
// are 251 in both clients, versus 249-250 for the underlying empty lanes.
// Report actual pixel counts, not progress inferred from animation clocks.
static int panel_width(void) {
    XImage *row=XGetImage(display,root,left+269,top+605,1161,1,AllPlanes,ZPixmap);
    if (!row || row->red_mask!=0xff0000 || row->green_mask!=0xff00) exit(2);
    int width=0;
    for (int x=0;x<row->width;x++) {
        if ((XGetPixel(row,x,0)&0xffff00)==0xfbfb00) width++;
    }
    XDestroyImage(row);
    return width;
}

static void motion(Window win) {
    const int points[][2]={{1150,302},{1403,87},{1403,87},{995,86}};
    const char *names[]={"open","expand","collapse","close"};
    printf("{");
    for (int i=0;i<4;i++) {
        XTestFakeMotionEvent(display,-1,left+points[i][0],top+points[i][1],CurrentTime);
        XFlush(display);
        usleep(180000);
        focus_check(win,i);
        int last=panel_width(), reads=0;
        double previous=0, gap=0;
        printf("%s\"%s\":{\"trace\":[[0,%d]",i?",":"",names[i],last);
        double start=now();
        click_button(1);
        while (previous<900) {
            int width=panel_width();
            double at=now()-start;
            if (at-previous>gap) gap=at-previous;
            if (width!=last) printf(",[%.3f,%d]",at,width);
            last=width;
            previous=at;
            reads++;
            usleep(3000);
        }
        printf("],\"reads\":%d,\"maxGap\":%.3f}",reads,gap);
        focus_check(win,i);
    }
    printf("}\n");
}

int main(int argc, char **argv) {
    const char *allowed=getenv("CALA_X11_TEST_DISPLAY");
    if ((argc!=4 && argc!=2) || !allowed || !getenv("DISPLAY") || strcmp(getenv("DISPLAY"),allowed)) return 2;
    display=XOpenDisplay(allowed);
    if (!display) return 2;
    root=DefaultRootWindow(display);
    if (argc==2) {
        int result = rate(!strcmp(argv[1],"--xvfb-60hz"));
        XCloseDisplay(display);
        return result;
    }
    Window win=strtoul(argv[1],NULL,0), child;
    if (!XTranslateCoordinates(display, win, root, 0, atoi(argv[2]), &left,&top,&child)) return 2;
    if (!strcmp(argv[3],"motion")) {
        motion(win);
        XCloseDisplay(display);
        return 0;
    }
    if (!strcmp(argv[3],"rise") || !strcmp(argv[3],"fall")) {
        sustained(win, !strcmp(argv[3],"rise") ? 4 : 5);
        XCloseDisplay(display);
        return 0;
    }
    int typing=!strcmp(argv[3],"type");
    int n=typing?54:30;
    printf("[");
    for (int i=0; i<n; ++i) {
        focus_check(win, i);
        XImage *before=read_area(typing);
        KeyCode key=XKeysymToKeycode(display,i>=18&&i<36?XK_BackSpace:XK_w);
        unsigned button=i<n/2?4:5;
        double start=now();
        if (typing) {
            XTestFakeKeyEvent(display,key,True,CurrentTime);
            XTestFakeKeyEvent(display,key,False,CurrentTime);
        } else {
            click_button(button);
        }
        XFlush(display);
        for (;;) {
            XImage *sample=read_area(typing);
            double elapsed=now()-start;
            int ok=changed(before,sample,typing);
            XDestroyImage(sample);
            if (ok) {
                printf("%s%.3f",i?",":"",elapsed);
                break;
            }
            if (elapsed>1500) {
                fprintf(stderr,"No visible change on %s event %d\n",argv[3],i);
                return 4;
            }
            usleep(2000);
        }
        XDestroyImage(before);
        double remain=(typing?140.:400.)-(now()-start);
        if (remain>0) usleep((unsigned)(remain*1000));
    }
    puts("]");
    XCloseDisplay(display);
    return 0;
}
