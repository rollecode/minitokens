//! Fits the window to the card on Linux, where the page cannot resize its own window.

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

/// Sizes the window around a fixed 60 px glow room on all 4 sides; the page leaves its window alone when it sees `__MINITOKENS__.sizesWindow`.
#[cfg(target_os = "linux")]
pub const WATCH_SCRIPT: &str = r#"
(() => {
  const GLOW_PAD = 60;
  globalThis.__MINITOKENS__ = { sizesWindow: true };
  let lastW = 0, lastH = 0, timer = 0;
  const sync = () => {
    const el = document.getElementById('mini');
    const invoke = globalThis.__TAURI__?.core?.invoke;
    if (!el || !invoke) return;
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
    document.body.style.padding = `${GLOW_PAD}px`;
    document.documentElement.style.overflow = 'visible';
    document.body.style.overflow = 'visible';
    new ResizeObserver(schedule).observe(el);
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
        let driftwm = std::env::var("XDG_CURRENT_DESKTOP")
            .is_ok_and(|d| d.eq_ignore_ascii_case("driftwm"))
            || std::env::var_os("DRIFTWM_SOCKET").is_some();
        if driftwm {
            return crate::driftwm::resize(width, height);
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
