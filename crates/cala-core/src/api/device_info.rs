use super::*;
use serde::Serialize;
use tokio::sync::OnceCell;

#[derive(Clone, Serialize)]
struct DeviceInfo {
    platform: &'static str,
    kind: &'static str,
    model: Option<String>,
}

// Hardware is stable for the lifetime of this Core; don't probe on every map refresh.
static INFO: OnceCell<DeviceInfo> = OnceCell::const_new();

pub(crate) async fn warm() {
    INFO.get_or_init(detect).await;
}

// The first board can render while the OS is still identifying this machine.
pub(crate) fn kind() -> Option<&'static str> {
    INFO.get().map(|info| info.kind)
}

pub(super) async fn get() -> Json<Value> {
    Json(json!(INFO.get_or_init(detect).await))
}

fn classify(platform: &str, model: &str, chassis: Option<u32>) -> &'static str {
    let model = model.to_ascii_lowercase();
    if platform == "macos" {
        if model.contains("macbook") {
            return "laptop";
        }
        if model.contains("mac mini") || model.contains("macmini") {
            return "mini";
        }
        if model.contains("mac studio") || model.contains("mac pro") || model.contains("imac") {
            return "desktop";
        }
    }
    match chassis {
        Some(8 | 9 | 10 | 14) => "laptop",
        Some(17 | 23) => "server",
        Some(3 | 4 | 5 | 6 | 7 | 15 | 16) => "desktop",
        _ => "generic",
    }
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
async fn command_json(program: &str, args: &[&str]) -> Option<Value> {
    let output = tokio::time::timeout(
        std::time::Duration::from_secs(5),
        tokio::process::Command::new(program)
            .args(args)
            .kill_on_drop(true)
            .output(),
    )
    .await
    .ok()?
    .ok()?;
    if !output.status.success() {
        return None;
    }
    serde_json::from_slice(&output.stdout).ok()
}

async fn detect() -> DeviceInfo {
    let mut info = DeviceInfo {
        platform: std::env::consts::OS,
        kind: "generic",
        model: None,
    };
    #[cfg(target_os = "macos")]
    if let Some(data) = command_json(
        "/usr/sbin/system_profiler",
        &["SPHardwareDataType", "-json"],
    )
    .await
    {
        info.model = data["SPHardwareDataType"][0]["machine_name"]
            .as_str()
            .map(str::to_owned);
        info.kind = classify(info.platform, info.model.as_deref().unwrap_or(""), None);
    }
    #[cfg(target_os = "linux")]
    {
        info.model = tokio::fs::read_to_string("/sys/class/dmi/id/product_name")
            .await
            .ok()
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty());
        let chassis = tokio::fs::read_to_string("/sys/class/dmi/id/chassis_type")
            .await
            .ok()
            .and_then(|v| v.trim().parse().ok());
        info.kind = classify(info.platform, info.model.as_deref().unwrap_or(""), chassis);
    }
    #[cfg(target_os = "windows")]
    if let Some(data) = command_json("powershell.exe", &["-NoProfile", "-NonInteractive", "-Command", "$c=Get-CimInstance Win32_ComputerSystem; $e=Get-CimInstance Win32_SystemEnclosure; @{model=$c.Model; chassis=@($e.ChassisTypes)[0]} | ConvertTo-Json -Compress"]).await {
        info.model = data["model"].as_str().map(str::to_owned);
        info.kind = classify(info.platform, info.model.as_deref().unwrap_or(""), data["chassis"].as_u64().map(|v| v as u32));
    }
    info
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn uses_hardware_not_operating_system_to_choose_shape() {
        assert_eq!(classify("macos", "Mac mini", None), "mini");
        assert_eq!(classify("macos", "MacBook Pro", None), "laptop");
        assert_eq!(classify("macos", "Mac Studio", None), "desktop");
        assert_eq!(classify("windows", "", Some(10)), "laptop");
        assert_eq!(classify("linux", "", Some(23)), "server");
        assert_eq!(classify("windows", "", None), "generic");
        assert_eq!(classify("linux", "", None), "generic");
    }
}
