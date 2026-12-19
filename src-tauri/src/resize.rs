//! Resizes the window on Linux Wayland compositors where GTK3 ignores window.resize().

#[cfg(target_os = "linux")]
use std::process::Command;

#[cfg(target_os = "linux")]
fn anchored_center(center: (f64, f64), old: (f64, f64), new: (f64, f64)) -> (i64, i64) {
    let new_cx = (center.0 + (new.0 - old.0) / 2.0).round() as i64;
    let new_cy = (center.1 - (new.1 - old.1) / 2.0).round() as i64;
    (new_cx, new_cy)
}

#[cfg(target_os = "linux")]
fn driftwm_resize(width: u32, height: u32) -> bool {
    let pid = std::process::id();
    let Ok(out) = Command::new("driftwm")
        .args(["msg", "--json", "state"])
        .output()
    else {
        return false;
    };
    if !out.status.success() {
        return false;
    }
    let Ok(json) = serde_json::from_slice::<serde_json::Value>(&out.stdout) else {
        return false;
    };
    // Pinned windows live in .pinned and refuse canvas resize/move.
    let Some(win) = json["Ok"]["State"]["windows"]
        .as_array()
        .and_then(|list| list.iter().find(|w| w["pid"].as_u64() == Some(pid as u64)))
    else {
        return false;
    };
    let Some(id) = win["id"].as_u64() else {
        return false;
    };
    let old_w = win["size"][0].as_f64().unwrap_or(width as f64);
    let old_h = win["size"][1].as_f64().unwrap_or(height as f64);
    let cx = win["position"][0].as_f64().unwrap_or(0.0);
    let cy = win["position"][1].as_f64().unwrap_or(0.0);
    if (old_w - width as f64).abs() < 1.0 && (old_h - height as f64).abs() < 1.0 {
        return true;
    }
    let id_str = id.to_string();
    let resized = Command::new("driftwm")
        .args([
            "msg",
            "resize",
            "--id",
            &id_str,
            &width.to_string(),
            &height.to_string(),
        ])
        .output()
        .is_ok_and(|o| o.status.success());
    if !resized {
        return false;
    }
    // Keep the top-left corner fixed (driftwm positions are window centers, Y-up).
    let (new_cx, new_cy) = anchored_center((cx, cy), (old_w, old_h), (width as f64, height as f64));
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
    true
}

/// Cross button dismisses an active glowing alert instead of closing the app.
pub const DISMISS_ON_CLOSE_SCRIPT: &str = r#"
document.addEventListener('click', (e) => {
  const btn = e.target?.closest?.('button[aria-label="Close"]');
  if (!btn) return;
  const mini = document.getElementById('mini');
  const settings = document.querySelector('.mini-settings');
  if (!mini?.dataset?.glow || (settings && !settings.hidden)) return;
  const dismiss = [...document.querySelectorAll('.mini-prompts button.mini-small')]
    .find((b) => b.textContent?.trim() === 'Dismiss');
  if (!dismiss) return;
  e.preventDefault();
  e.stopImmediatePropagation();
  dismiss.click();
}, true);
"#;

/// Keeps symmetric transparent glow room on all 4 sides so pinned and canvas windows glow cleanly without jumping.
#[cfg(target_os = "linux")]
pub const WATCH_SCRIPT: &str = r#"
(() => {
  const GLOW_PAD = 60;
  let lastW = 0, lastH = 0, timer = 0;
  const keepPad = () => {
    const want = `${GLOW_PAD}px`;
    if (document.body.style.padding !== want) document.body.style.padding = want;
    document.documentElement.style.overflow = 'visible';
    document.body.style.overflow = 'visible';
  };
  const sync = () => {
    const el = document.getElementById('mini');
    const invoke = globalThis.__TAURI__?.core?.invoke;
    if (!el || !invoke) return;
    keepPad();
    const w = Math.ceil(el.offsetWidth + 2 * GLOW_PAD);
    const h = Math.ceil(el.offsetHeight + 2 * GLOW_PAD);
    if (w < 100 || h < 60 || (w === lastW && h === lastH)) return;
    lastW = w;
    lastH = h;
    invoke('resize_window', { width: w, height: h }).catch(() => {});
  };
  const schedule = () => { clearTimeout(timer); timer = setTimeout(sync, 40); };
  const attach = () => {
    const el = document.getElementById('mini');
    if (!el) return;
    keepPad();
    new ResizeObserver(schedule).observe(el);
    new MutationObserver(schedule).observe(document.body, { attributes: true, attributeFilter: ['style'] });
    schedule();
  };
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', attach);
  else attach();
})();
"#;

#[tauri::command(async)]
pub fn resize_window(window: tauri::WebviewWindow, width: u32, height: u32) -> bool {
    #[cfg(target_os = "linux")]
    {
        if std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.eq_ignore_ascii_case("driftwm"))
            || std::env::var_os("DRIFTWM_SOCKET").is_some()
        {
            return driftwm_resize(width, height);
        }
        window
            .set_size(tauri::LogicalSize::new(width as f64, height as f64))
            .is_ok()
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (window, width, height);
        false
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::anchored_center;

    #[test]
    fn downward_resize_keeps_top_left_fixed() {
        // Window 420x380 at center (1000, -500) grows to 420x500 (+120 height).
        let (cx, cy) = anchored_center((1000.0, -500.0), (420.0, 380.0), (420.0, 500.0));
        assert_eq!((cx, cy), (1000, -560));
        // Shrinks back to 420x380 -> returns to (1000, -500).
        let (cx2, cy2) = anchored_center((cx as f64, cy as f64), (420.0, 500.0), (420.0, 380.0));
        assert_eq!((cx2, cy2), (1000, -500));
    }
}
