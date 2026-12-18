//! Resizes the window on Linux Wayland compositors where GTK3 ignores window.resize().

use std::process::Command;

#[cfg(target_os = "linux")]
fn driftwm_resize(width: u32, height: u32) {
    let pid = std::process::id();
    let Ok(out) = Command::new("driftwm")
        .args(["msg", "--json", "state"])
        .output()
    else {
        return;
    };
    if !out.status.success() {
        return;
    }
    let Ok(json) = serde_json::from_slice::<serde_json::Value>(&out.stdout) else {
        return;
    };
    let Some(win) = json["Ok"]["State"]["windows"]
        .as_array()
        .and_then(|list| list.iter().find(|w| w["pid"].as_u64() == Some(pid as u64)))
    else {
        return;
    };
    let Some(id) = win["id"].as_u64() else {
        return;
    };
    let old_w = win["size"][0].as_f64().unwrap_or(width as f64);
    let old_h = win["size"][1].as_f64().unwrap_or(height as f64);
    let cx = win["position"][0].as_f64().unwrap_or(0.0);
    let cy = win["position"][1].as_f64().unwrap_or(0.0);
    if (old_w - width as f64).abs() < 1.0 && (old_h - height as f64).abs() < 1.0 {
        return;
    }
    let id_str = id.to_string();
    let _ = Command::new("driftwm")
        .args([
            "msg",
            "resize",
            "--id",
            &id_str,
            &width.to_string(),
            &height.to_string(),
        ])
        .output();
    // Keep the top-left corner fixed (driftwm positions are window centers, Y-up).
    let new_cx = (cx + (width as f64 - old_w) / 2.0).round() as i64;
    let new_cy = (cy - (height as f64 - old_h) / 2.0).round() as i64;
    let _ = Command::new("driftwm")
        .args([
            "msg",
            "move",
            "--id",
            &id_str,
            "--",
            &new_cx.to_string(),
            &new_cy.to_string(),
        ])
        .output();
}

#[cfg(target_os = "linux")]
pub const WATCH_SCRIPT: &str = r#"
(() => {
  let lastW = 0, lastH = 0, timer = 0;
  const sync = () => {
    const el = document.getElementById('mini');
    const invoke = globalThis.__TAURI__?.core?.invoke;
    if (!el || !invoke) return;
    const cs = getComputedStyle(document.body);
    const w = Math.ceil(el.offsetWidth + parseFloat(cs.paddingLeft) + parseFloat(cs.paddingRight));
    const h = Math.ceil(el.offsetHeight + parseFloat(cs.paddingTop) + parseFloat(cs.paddingBottom));
    if (w < 100 || h < 60 || (w === lastW && h === lastH)) return;
    lastW = w;
    lastH = h;
    invoke('resize_window', { width: w, height: h }).catch(() => {});
  };
  const schedule = () => { clearTimeout(timer); timer = setTimeout(sync, 40); };
  const attach = () => {
    const el = document.getElementById('mini');
    if (!el) return;
    new ResizeObserver(schedule).observe(el);
    new MutationObserver(schedule).observe(document.body, { attributes: true, attributeFilter: ['style'] });
    schedule();
  };
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', attach);
  else attach();
})();
"#;

#[tauri::command(async)]
pub fn resize_window(window: tauri::WebviewWindow, width: u32, height: u32) {
    #[cfg(target_os = "linux")]
    {
        if std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.eq_ignore_ascii_case("driftwm"))
            || std::env::var_os("DRIFTWM_SOCKET").is_some()
        {
            driftwm_resize(width, height);
            return;
        }
        let _ = window.set_size(tauri::LogicalSize::new(width as f64, height as f64));
    }
    #[cfg(not(target_os = "linux"))]
    let _ = (window, width, height);
}
