//! Desktop file dialogs. GPUI's generic path prompt has no starting
//! directory or type filter. Use the window's native sheet where available.
use super::*;
use std::path::PathBuf;

pub(crate) enum PathChoice {
    Files,
    Project,
    Worktree(PathBuf),
    ExtensionFolder,
    ExtensionZip,
}

impl PathChoice {
    fn directory(&self) -> bool {
        !matches!(self, Self::Files | Self::ExtensionZip)
    }
    fn multiple(&self) -> bool {
        matches!(self, Self::Files)
    }
}

impl Cala {
    pub(crate) fn choose_paths(
        &self,
        choice: PathChoice,
        w: &mut Window,
        cx: &mut Cx,
        done: impl FnOnce(&mut Cala, Vec<PathBuf>, &mut Window, &mut Cx) + 'static,
    ) {
        #[cfg(any(target_os = "macos", cala_gtk))]
        let native = browser::native_parent(w)
            .and_then(|parent| platform::open(parent, &choice, &self.prefs));
        #[cfg(not(any(target_os = "macos", cala_gtk)))]
        let native: Option<async_channel::Receiver<Vec<PathBuf>>> = None;
        let fallback = native.is_none().then(|| {
            cx.prompt_for_paths(PathPromptOptions {
                files: !choice.directory(),
                directories: choice.directory(),
                multiple: choice.multiple(),
                prompt: None,
            })
        });
        cx.spawn_in(w, async move |this, cx| {
            let paths = match (native, fallback) {
                (Some(rx), _) => rx.recv().await.ok(),
                (_, Some(rx)) => rx.await.ok().and_then(Result::ok).flatten(),
                _ => None,
            };
            if let Some(paths) = paths.filter(|paths| !paths.is_empty()) {
                let _ = this.update_in(cx, |a, w, cx| {
                    if matches!(choice, PathChoice::Project) {
                        a.prefs.last_workdir = paths.first().cloned();
                        a.prefs.save();
                    }
                    done(a, paths, w, cx);
                    cx.notify()
                });
            }
        })
        .detach()
    }
}

#[cfg(any(target_os = "macos", cala_gtk))]
mod platform {
    use super::*;
    use std::ffi::{CStr, CString, OsStr, c_char, c_void};
    use std::os::unix::ffi::OsStrExt;

    struct Selection {
        paths: Vec<PathBuf>,
        send: async_channel::Sender<Vec<PathBuf>>,
    }

    // Both platforms invoke this on the window thread. Each selected path
    // is borrowed for one callback, then NULL finishes or cancels the sheet.
    unsafe extern "C" fn receive(ctx: *mut c_void, path: *const c_char) {
        let selection = ctx.cast::<Selection>();
        if path.is_null() {
            let result = unsafe { Box::from_raw(selection) };
            let _ = result.send.try_send(result.paths);
        } else {
            let bytes = unsafe { CStr::from_ptr(path) }.to_bytes();
            unsafe { &mut *selection }
                .paths
                .push(OsStr::from_bytes(bytes).into());
        }
    }

    pub(super) fn open(
        parent: *mut c_void,
        choice: &PathChoice,
        prefs: &Preferences,
    ) -> Option<async_channel::Receiver<Vec<PathBuf>>> {
        unsafe extern "C" {
            fn cala_choose_paths(
                parent: *mut c_void,
                directory: bool,
                multiple: bool,
                create: bool,
                zip: bool,
                initial: *const c_char,
                ctx: *mut c_void,
                receive: unsafe extern "C" fn(*mut c_void, *const c_char),
            ) -> bool;
        }
        let dir = match choice {
            PathChoice::Project => prefs.last_workdir.clone().or_else(std::env::home_dir),
            PathChoice::Worktree(root) => Some(root.clone()),
            _ => None,
        }
        .and_then(|path| CString::new(path.as_os_str().as_bytes()).ok());
        let (send, recv) = async_channel::bounded(1);
        let ptr = Box::into_raw(Box::new(Selection {
            paths: Vec::new(),
            send,
        }));
        let started = unsafe {
            cala_choose_paths(
                parent,
                choice.directory(),
                choice.multiple(),
                matches!(choice, PathChoice::Worktree(_)),
                matches!(choice, PathChoice::ExtensionZip),
                dir.as_ref().map_or(std::ptr::null(), |path| path.as_ptr()),
                ptr.cast(),
                receive,
            )
        };
        if started {
            Some(recv)
        } else {
            // The platform did not take ownership or install a callback.
            unsafe { drop(Box::from_raw(ptr)) };
            None
        }
    }
}
