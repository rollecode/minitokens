//! Resizes the window on Linux Wayland compositors where GTK3 ignores window.resize().

use std::process::Command;
#[cfg(target_os = "linux")]
use std::sync::atomic::{AtomicI32, Ordering};

#[cfg(target_os = "linux")]
static LAST_PAD: AtomicI32 = AtomicI32::new(0);

#[cfg(target_os = "linux")]
#[derive(Clone, Copy)]
struct BoxSize {
    w: f64,
    h: f64,
    pad: i32,
}

#[cfg(target_os = "linux")]
fn anchored_center(center: (f64, f64), old: BoxSize, new: BoxSize) -> (i64, i64) {
    let pad_delta = (new.pad - old.pad) as f64;
    let new_cx = (center.0 + (new.w - old.w) / 2.0 - pad_delta).round() as i64;
    let new_cy = (center.1 - (new.h - old.h) / 2.0 + pad_delta).round() as i64;
    (new_cx, new_cy)
}

#[cfg(target_os = "linux")]
fn driftwm_resize(width: u32, height: u32, pad: u32) -> bool {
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
    let old = BoxSize {
        w: win["size"][0].as_f64().unwrap_or(width as f64),
        h: win["size"][1].as_f64().unwrap_or(height as f64),
        pad: LAST_PAD.swap(pad as i32, Ordering::AcqRel),
    };
    let new = BoxSize {
        w: width as f64,
        h: height as f64,
        pad: pad as i32,
    };
    let cx = win["position"][0].as_f64().unwrap_or(0.0);
    let cy = win["position"][1].as_f64().unwrap_or(0.0);
    if (old.w - new.w).abs() < 1.0 && (old.h - new.h).abs() < 1.0 && old.pad == new.pad {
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
        LAST_PAD.store(old.pad, Ordering::Release);
        return false;
    }
    // Keep the card's top-left corner fixed (driftwm positions are window centers, Y-up).
    let (new_cx, new_cy) = anchored_center((cx, cy), old, new);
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

#[cfg(target_os = "linux")]
pub const WATCH_SCRIPT: &str = r#"
(() => {
  const GLOW_PAD = 60;
  let lastW = 0, lastH = 0, lastPad = -1, timer = 0;
  const applyPad = (pad) => {
    const want = `${pad}px`;
    if (document.body.style.padding !== want) document.body.style.padding = want;
    document.documentElement.style.overflow = 'visible';
    document.body.style.overflow = 'visible';
  };
  const sync = async () => {
    const el = document.getElementById('mini');
    const invoke = globalThis.__TAURI__?.core?.invoke;
    if (!el || !invoke) return;
    const pad = el.dataset.glow ? GLOW_PAD : 0;
    const w = Math.ceil(el.offsetWidth + 2 * pad);
    const h = Math.ceil(el.offsetHeight + 2 * pad);
    if (w < 100 || h < 60) return;
    if (w === lastW && h === lastH && pad === lastPad) {
      applyPad(pad);
      return;
    }
    const ok = await invoke('resize_window', { width: w, height: h, pad }).catch(() => false);
    if (ok) {
      lastW = w;
      lastH = h;
      lastPad = pad;
      applyPad(pad);
      return;
    }
    // Pinned window cannot resize or move: keep padding constant so the card never jumps.
    const fixedPad = window.innerWidth >= el.offsetWidth + 2 * GLOW_PAD ? GLOW_PAD : 0;
    applyPad(fixedPad);
  };
  const schedule = () => { clearTimeout(timer); timer = setTimeout(sync, 40); };
  const attach = () => {
    const el = document.getElementById('mini');
    if (!el) return;
    new ResizeObserver(schedule).observe(el);
    new MutationObserver(schedule).observe(el, { attributes: true, attributeFilter: ['data-glow'] });
    new MutationObserver(schedule).observe(document.body, { attributes: true, attributeFilter: ['style'] });
    schedule();
  };
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', attach);
  else attach();
})();
"#;

#[tauri::command(async)]
pub fn resize_window(
    window: tauri::WebviewWindow,
    width: u32,
    height: u32,
    pad: Option<u32>,
) -> bool {
    #[cfg(target_os = "linux")]
    {
        if std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.eq_ignore_ascii_case("driftwm"))
            || std::env::var_os("DRIFTWM_SOCKET").is_some()
        {
            return driftwm_resize(width, height, pad.unwrap_or(0));
        }
        window
            .set_size(tauri::LogicalSize::new(width as f64, height as f64))
            .is_ok()
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (window, width, height, pad);
        false
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::{BoxSize, anchored_center};

    #[test]
    fn glow_padding_keeps_card_top_left_fixed() {
        let base = BoxSize {
            w: 300.0,
            h: 260.0,
            pad: 0,
        };
        let glow = BoxSize {
            w: 420.0,
            h: 420.0,
            pad: 60,
        };
        let (cx, cy) = anchored_center((1000.0, -500.0), base, glow);
        assert_eq!((cx, cy), (1000, -520));
        let (cx2, cy2) = anchored_center((cx as f64, cy as f64), glow, base);
        assert_eq!((cx2, cy2), (1000, -500));
    }
}
