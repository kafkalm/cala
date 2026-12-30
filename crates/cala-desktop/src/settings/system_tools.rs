//! Desktop permissions and pinned installation of the computer-use driver.
use super::*;
use anyhow::{Context as _, Result, ensure};
use sha2::{Digest, Sha256};
use std::{
    env,
    path::PathBuf,
    process::{Command, Stdio},
    time::Instant,
};

const DRIVER_VERSION: &str = "0.64.4";
const DRIVER_SHA: &str = "97483f4e98e7268ca575cc22d842351aaa4d6101334924e5931b36a049f39417";

fn find_driver() -> Option<PathBuf> {
    let locations = if let Some(file) = env::var_os("CALA_CUA_DRIVER_BIN") {
        vec![PathBuf::from(file)]
    } else {
        let dir = env::var_os("CUA_DRIVER_RS_INSTALL_DIR")
            .or_else(|| env::var_os("CUA_DRIVER_RS_BIN_DIR"))
            .map(PathBuf::from)
            .or_else(|| env::home_dir().map(|h| h.join(".local/bin")));
        let path = env::var_os("PATH").unwrap_or_default();
        dir.into_iter()
            .chain(env::split_paths(&path))
            .map(|dir| dir.join("cua-driver"))
            .collect()
    };
    locations
        .into_iter()
        .find(|p| p.is_absolute() && p.is_file())
}
fn microphone() -> &'static str {
    #[cfg(target_os = "macos")]
    unsafe {
        unsafe extern "C" {
            fn cala_audio_status() -> i32;
        }
        match cala_audio_status() {
            1 => "granted",
            2 => "restricted",
            0 => "pending",
            _ => "denied",
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        "granted"
    }
}
fn capture(mut command: Command, seconds: u64) -> Result<Vec<u8>> {
    use std::io::Read;
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut reader = child.stdout.take().unwrap();
    let result = std::thread::spawn(move || {
        let mut data = vec![];
        reader.read_to_end(&mut data)?;
        Ok::<_, std::io::Error>(data)
    });
    let until = Instant::now() + Duration::from_secs(seconds);
    loop {
        if let Some(status) = child.try_wait()? {
            ensure!(status.success(), "{}", status);
            return Ok(result.join().unwrap()?);
        }
        if Instant::now() >= until {
            let _ = child.kill();
            let _ = child.wait();
            anyhow::bail!("Timeout")
        }
        std::thread::sleep(Duration::from_millis(75))
    }
}
// Only the daemon's status describes the driver. A fallback helper can
// have completely different macOS grants.
fn driver_permissions(reply: &Value) -> Value {
    let attribution = reply["source"].s("attribution");
    if !attribution.is_empty() && attribution != "driver-daemon" {
        return json!({});
    }
    json!({"access":reply["accessibility"],"screen":reply["screen_recording"],
        "failed":reply["screen_recording_capturable"]==false||!reply.s("direct_capture_verification_error").is_empty()})
}
fn driver_granted(status: &Value) -> bool {
    status.yes("access") && status.yes("screen") && !status.yes("failed")
}
fn driver_status(permissions: bool) -> Result<Value> {
    let Some(path) = find_driver() else {
        return Ok(json!({"installed":false,"target":DRIVER_VERSION}));
    };
    let mut command = Command::new(path);
    if permissions {
        command.args(["permissions", "status", "--json"]);
        let reply: Value = serde_json::from_slice(&capture(command, 10)?)?;
        return Ok(driver_permissions(&reply));
    }
    command.arg("--version");
    let text = String::from_utf8(capture(command, 5)?)?;
    let re = regex::Regex::new(r"\b\d+\.\d+\.\d+\b")?;
    let current = re.find(&text).context("cua-driver --version")?.as_str();
    let components = |s: &str| {
        s.split('.')
            .filter_map(|v| v.parse::<u32>().ok())
            .collect::<Vec<_>>()
    };
    Ok(
        json!({"installed":true,"current":current,"target":DRIVER_VERSION,"available":components(current)<components(DRIVER_VERSION)}),
    )
}
fn install_driver() -> Result<()> {
    let destination =
        find_driver().or_else(|| env::var_os("CALA_CUA_DRIVER_BIN").map(PathBuf::from));
    let url = format!(
        "https://github.com/trycua/cua/releases/download/cua-driver-rs-v{DRIVER_VERSION}/_install-rust.sh"
    );
    let mut download = Command::new("/usr/bin/curl");
    download.args(["-fsSL", "--max-time", "60", &url]);
    let bytes = capture(download, 65)?;
    ensure!(
        format!("{:x}", Sha256::digest(&bytes)) == DRIVER_SHA,
        "Installer SHA256"
    );
    let mut install = Command::new("/bin/bash");
    let dir = env::temp_dir().join(format!("cala-driver-{}", uuid::Uuid::new_v4()));
    let file = dir.join("install.sh");
    install.arg(&file);
    if let Some(bin) = destination {
        ensure!(
            bin.is_absolute() && bin.file_name() == Some("cua-driver".as_ref()),
            "CUA_DRIVER_RS_BIN_DIR"
        );
        install.arg("--bin-dir").arg(bin.parent().unwrap());
    }
    install
        .args(["--no-connect", "--no-test", "--no-modify-path"])
        .env("CUA_DRIVER_RS_VERSION", DRIVER_VERSION);
    fs::create_dir(&dir)?;
    let result = fs::write(&file, bytes)
        .map_err(anyhow::Error::from)
        .and_then(|_| capture(install, 300));
    let _ = fs::remove_file(file);
    let _ = fs::remove_dir(dir);
    result.map(drop)
}
impl Cala {
    pub(super) fn supports_driver(&self) -> bool {
        cfg!(target_os = "macos")
            && self.core.as_ref().is_some_and(Core::is_local)
            && self.preferences.software.host.is_empty()
    }
    pub(super) fn driver_data(&mut self, w: &mut Window, cx: &mut Cx) {
        if !self.supports_driver() {
            return;
        }
        self.job(w,cx,|_|driver_status(false),|a,status,_,cx|{
            a.queries.insert("driver".into(),status.unwrap_or_else(|_|json!({"installed":find_driver().is_some(),"error":tr("driverVersion")})));
            cx.notify()
        })
    }
    pub(crate) fn refresh_setup_permissions(&mut self, w: &mut Window, cx: &mut Cx) {
        if cfg!(target_os = "macos") && self.page == Page::Setup(2) && w.is_window_active() {
            self.check_permissions(w, cx)
        }
    }
    pub(crate) fn poll_permissions(&mut self, tick: u32, w: &mut Window, cx: &mut Cx) {
        let sw = &self.preferences.software;
        if sw.running.contains("grant") {
            if tick.is_multiple_of(3) {
                self.check_permissions(w, cx);
            }
        } else if tick.is_multiple_of(2)
            && !w.is_window_active()
            && !sw.running.contains("microphone")
            && self.data("microphone") == "denied"
            && microphone() != "denied"
        {
            // Poll just the in-process status while System Settings is in front.
            self.check_permissions(w, cx)
        }
    }
    pub(super) fn check_permissions(&mut self, w: &mut Window, cx: &mut Cx) {
        let mic = microphone();
        if self.data("microphone") != mic {
            self.queries.insert("microphone".into(), json!(mic));
            cx.notify()
        }
        if self.supports_driver()
            && self
                .preferences
                .software
                .running
                .insert("permission-status".to_owned())
        {
            self.job(
                w,
                cx,
                |_| driver_status(true),
                |a, status, _, cx| {
                    a.preferences.software.running.remove("permission-status");
                    a.queries
                        .insert("driver-access".into(), status.unwrap_or_else(|_| json!({})));
                    cx.notify()
                },
            )
        }
    }
    pub(super) fn system_action(&mut self, action: &'static str, w: &mut Window, cx: &mut Cx) {
        if self.preferences.software.running.contains(action) {
            return;
        }
        if matches!(action, "microphone" | "grant") {
            let sw = &mut self.preferences.software;
            if sw.running.contains("grant") || sw.running.contains("microphone") {
                return;
            }
            sw.failures.remove("grant");
            sw.failures.remove("microphone");
        }
        if action == "microphone" && microphone() == "denied" {
            cx.open_url(
                "x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone",
            );
            return;
        }
        if action == "git" && !cfg!(target_os = "macos") {
            cx.open_url(if cfg!(windows) {
                "https://git-scm.com/install/windows"
            } else {
                "https://git-scm.com/install/linux"
            });
            return;
        }
        self.preferences.software.running.insert(action.into());
        self.error.clear();
        self.job(
            w,
            cx,
            move |_| {
                match action {
                    "driver" => {
                        install_driver()?;
                        let next = driver_status(false)?;
                        if !next.yes("installed") || next.yes("available") {
                            return Ok(false);
                        }
                    }
                    "grant" => {
                        let mut command = Command::new(find_driver().context("cua-driver")?);
                        command.args(["permissions", "grant"]);
                        capture(command, 420)?;
                    }
                    "microphone" => {
                        speech::permission(true);
                    }
                    "git" => {
                        let output = Command::new("/usr/bin/xcode-select")
                            .arg("--install")
                            .output()?;
                        let details = String::from_utf8_lossy(&output.stderr);
                        ensure!(
                            output.status.success() || details.contains("already installed"),
                            "{}",
                            details.trim()
                        );
                    }
                    _ => unreachable!(),
                }
                Ok(true)
            },
            move |a, result, w, cx| {
                a.preferences.software.running.remove(action);
                match result {
                    Ok(true) if action == "git" => a.preferences.software.git_notice = true,
                    Ok(false) => a.error = tr("targetVersionNotDetected"),
                    Err(_) if matches!(action, "grant" | "microphone") => {
                        a.preferences
                            .software
                            .failures
                            .insert(action.into(), tr("permissionFailed"));
                    }
                    Err(e) => a.error = format!("{} · {e}", tr("installationFailed")),
                    _ => (),
                }
                match action {
                    "driver" => a.driver_data(w, cx),
                    "git" => a.load("git", "git", w, cx),
                    _ => a.check_permissions(w, cx),
                }
                cx.notify()
            },
        )
    }
    pub(super) fn permissions_view(&self, cx: &Cx) -> Div {
        let c = self.colors;
        let mic = self.data("microphone").as_str().unwrap_or("");
        let access = self.data("driver-access");
        let sw = &self.preferences.software;
        let checking = access.is_null() && sw.running.contains("permission-status");
        let pending = sw.running.contains("grant") || sw.running.contains("microphone");
        let installed = if access.is_null() {
            self.data("driver").yes("installed")
        } else {
            access["installed"] != false
        };
        let mut content = col().flex_none();
        for driver in [true, false] {
            if driver && (!self.supports_driver() || !installed) {
                continue;
            }
            let (name, glyph, action, granted) = if driver {
                (
                    "desktopControlDriver",
                    "monitor",
                    "grant",
                    driver_granted(access),
                )
            } else {
                ("microphone", "mic", "microphone", mic == "granted")
            };
            let mut marks = row().flex_wrap().gap_x(px(16.)).gap_y(px(6.));
            if driver {
                for (id, key) in [("access", "accessibility"), ("screen", "screenRecording")] {
                    let (symbol, state) = match access[id].as_bool() {
                        Some(true) => ("circle-check", "permissionGranted"),
                        Some(false) => ("circle", "permissionMissing"),
                        None => ("circle-question-mark", "unknown"),
                    };
                    let status = tr(state);
                    marks = marks.child(
                        row()
                            .id(id)
                            .role(gpui::Role::Label)
                            .aria_label(format!("{} {status}", tr(key)))
                            .tooltip(move |w, cx| {
                                gpui_component::tooltip::Tooltip::new(status.clone()).build(w, cx)
                            })
                            .gap(px(6.))
                            .child(icon(
                                symbol,
                                14.,
                                if access.yes(id) { c.done } else { c.sub },
                            ))
                            .child(label(tr(key), ty::CONTROL, c.sub)),
                    );
                }
            } else {
                marks = marks.child(label(tr("voiceInput"), ty::CONTROL, c.sub))
            }
            let mut line = row()
                .id(("permission", driver as usize))
                .min_h(px(82.))
                .py(px(12.))
                .flex_none()
                .gap(px(12.))
                .border_b_1()
                .border_color(c.seam)
                .child(
                    row()
                        .w(px(32.))
                        .justify_center()
                        .child(icon(glyph, 21., c.text)),
                )
                .child(
                    col()
                        .flex_1()
                        .min_w_0()
                        .gap(px(5.))
                        .child(label(tr(name), ty::FIELD_ACTION, c.text))
                        .child(marks)
                        .when_some(sw.failures.get(action).filter(|_| !granted), |v, msg| {
                            v.child(
                                div()
                                    .id("permission-error")
                                    .role(gpui::Role::Alert)
                                    .text_color(c.red)
                                    .text_size(ty::CONTROL.size())
                                    .child(msg.clone()),
                            )
                        }),
                );
            let working = sw.running.contains(action);
            if working || checking || granted {
                let text = tr(if working {
                    "working"
                } else if checking {
                    "checking"
                } else {
                    "permissionGranted"
                });
                let busy = checking || working;
                line = line.child(
                    row()
                        .id("status")
                        .role(gpui::Role::Status)
                        .aria_label(text.clone())
                        .gap(px(6.))
                        .child(icon(
                            if busy {
                                "loader-circle"
                            } else {
                                "circle-check"
                            },
                            if busy { 15. } else { 16. },
                            if busy { c.sub } else { c.done },
                        ))
                        .child(label(text, ty::CAPTION, if busy { c.sub } else { c.text })),
                )
            } else if !driver && mic == "restricted" {
                line = line.child(label(tr("permissionRestricted"), ty::CONTROL, c.sub))
            } else {
                let caption = tr(if driver {
                    "configurePermissions"
                } else if mic == "pending" {
                    "requestPermission"
                } else {
                    "openSettings"
                });
                line = line.child(
                    ui::action(action, cx, move |a, w, cx| a.system_action(action, w, cx))
                        .aria_label(caption.clone())
                        .px(px(10.))
                        .min_h(px(32.))
                        .rounded(px(7.))
                        .border_1()
                        .border_color(c.seam)
                        .bg(c.card.opacity(0.36))
                        .when(pending, |v| {
                            v.tab_stop(false).cursor_default().opacity(0.48)
                        })
                        .when(!pending, |v| v.hover(move |s| s.bg(c.selected)))
                        .child(label(caption, ty::CAPTION, c.text)),
                );
            }
            content = content.child(line);
        }
        content
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::core::prelude::v1::test;
    #[test]
    fn only_the_driver_can_report_its_grants() {
        let mut reply =
            json!({"source":{"attribution":"helper"},"screen_recording":true,"accessibility":true});
        assert!(driver_permissions(&reply)["access"].is_null());
        reply["source"]["attribution"] = json!("driver-daemon");
        assert!(driver_granted(&driver_permissions(&reply)));
        reply["screen_recording_capturable"] = json!(false);
        assert!(!driver_granted(&driver_permissions(&reply)));
        reply["screen_recording_capturable"] = json!(true);
        reply["direct_capture_verification_error"] = json!("capture failed");
        assert!(!driver_granted(&driver_permissions(&reply)));
        assert!(!driver_granted(&driver_permissions(
            &json!({"accessibility":true})
        )));
    }
}
