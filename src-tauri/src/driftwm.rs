//! Resizes this app's window through driftwm's IPC, the only resize driftwm honours once it has sized a window.

use std::process::Command;

use serde_json::Value;

#[derive(Debug, PartialEq)]
struct Own {
    id: u64,
    size: (f64, f64),
    center: (f64, f64),
    pinned: bool,
}

fn msg(args: &[&str]) -> Option<Vec<u8>> {
    let out = Command::new("driftwm")
        .arg("msg")
        .args(args)
        .output()
        .ok()?;
    out.status.success().then_some(out.stdout)
}

fn state() -> Option<Value> {
    serde_json::from_slice(&msg(&["--json", "state"])?).ok()
}

/// How long the fallback waits for a camera pan, such as Open's focus, to finish.
const SETTLE_TRIES: u32 = 40;
const SETTLE_STEP: std::time::Duration = std::time::Duration::from_millis(25);

fn camera(state: &Value) -> Option<(f64, f64)> {
    let c = &state["Ok"]["State"]["camera"];
    Some((c[0].as_f64()?, c[1].as_f64()?))
}

/// Unpinning and pinning convert through the camera, so a pan in between pins the window elsewhere.
fn wait_for_still_camera() {
    let mut last = state().as_ref().and_then(camera);
    for _ in 0..SETTLE_TRIES {
        std::thread::sleep(SETTLE_STEP);
        let now = state().as_ref().and_then(camera);
        if now == last {
            return;
        }
        last = now;
    }
}

fn own_window(state: &Value, pid: u32) -> Option<Own> {
    let lists = state["Ok"]["State"].as_object()?;
    ["windows", "pinned"].iter().find_map(|key| {
        let w = lists
            .get(*key)?
            .as_array()?
            .iter()
            .find(|w| w["pid"].as_u64() == Some(pid as u64))?;
        Some(Own {
            id: w["id"].as_u64()?,
            size: (w["size"][0].as_f64()?, w["size"][1].as_f64()?),
            center: (w["position"][0].as_f64()?, w["position"][1].as_f64()?),
            pinned: *key == "pinned",
        })
    })
}

/// The new center that keeps the top-left corner fixed (driftwm positions are window centers, Y-up).
fn anchored_center(center: (f64, f64), old: (f64, f64), new: (f64, f64)) -> (i64, i64) {
    let new_cx = (center.0 + (new.0 - old.0) / 2.0).round() as i64;
    let new_cy = (center.1 - (new.1 - old.1) / 2.0).round() as i64;
    (new_cx, new_cy)
}

/// Move first, then resize: `move` places by the committed size and `resize` keeps the center of the
/// requested one, both still the old size here, so the top-left corner ends where it was without racing the client.
fn canvas_steps(own: &Own, width: u32, height: u32) -> [Vec<String>; 2] {
    let id = own.id.to_string();
    let (cx, cy) = anchored_center(own.center, own.size, (width as f64, height as f64));
    [
        vec![
            "move".into(),
            "--id".into(),
            id.clone(),
            "--".into(),
            cx.to_string(),
            cy.to_string(),
        ],
        vec![
            "resize".into(),
            "--id".into(),
            id,
            width.to_string(),
            height.to_string(),
        ],
    ]
}

fn resize_on_canvas(own: &Own, width: u32, height: u32) -> bool {
    canvas_steps(own, width, height).iter().all(|step| {
        let args: Vec<&str> = step.iter().map(String::as_str).collect();
        msg(&args).is_some()
    })
}

/// A pinned window resizes from its top-left corner; driftwm before pinned `msg resize` refuses it,
/// so there it comes off the pin for the resize and goes back at the same spot.
pub fn resize(width: u32, height: u32) -> bool {
    let pid = std::process::id();
    let Some(own) = state().and_then(|s| own_window(&s, pid)) else {
        return false;
    };
    if (own.size.0 - width as f64).abs() < 1.0 && (own.size.1 - height as f64).abs() < 1.0 {
        return true;
    }
    if !own.pinned {
        return resize_on_canvas(&own, width, height);
    }
    let id = own.id.to_string();
    if msg(&[
        "resize",
        "--id",
        &id,
        &width.to_string(),
        &height.to_string(),
    ])
    .is_some()
    {
        return true;
    }
    wait_for_still_camera();
    if msg(&["pin", "--id", &id, "off"]).is_none() {
        return false;
    }
    // Unpinned, the window keeps its spot on screen but gets a canvas position.
    let resized = state()
        .and_then(|s| own_window(&s, pid))
        .is_some_and(|canvas| resize_on_canvas(&canvas, width, height));
    msg(&["pin", "--id", &id, "on"]).is_some() && resized
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downward_resize_keeps_top_left_fixed() {
        let (cx, cy) = anchored_center((1000.0, -500.0), (420.0, 380.0), (420.0, 500.0));
        assert_eq!((cx, cy), (1000, -560));
        let (cx2, cy2) = anchored_center((cx as f64, cy as f64), (420.0, 500.0), (420.0, 380.0));
        assert_eq!((cx2, cy2), (1000, -500));
    }

    #[test]
    fn moves_before_resizing() {
        let own = Own {
            id: 7,
            size: (420.0, 226.0),
            center: (1000.0, -500.0),
            pinned: false,
        };
        let [first, second] = canvas_steps(&own, 420, 404);
        assert_eq!(first, ["move", "--id", "7", "--", "1000", "-589"]);
        assert_eq!(second, ["resize", "--id", "7", "420", "404"]);
    }

    #[test]
    fn reads_the_camera() {
        let state: Value =
            serde_json::from_str(r#"{"Ok":{"State":{"camera":[5134.9,-3645.4]}}}"#).unwrap();
        assert_eq!(camera(&state), Some((5134.9, -3645.4)));
    }

    #[test]
    fn finds_own_window_when_pinned() {
        let state: Value = serde_json::from_str(
            r#"{"Ok":{"State":{"windows":[{"id":1,"pid":10,"size":[100,100],"position":[0,0]}],
            "pinned":[{"id":2,"pid":20,"size":[420,226],"position":[1736,699]}]}}}"#,
        )
        .unwrap();
        let own = own_window(&state, 20).unwrap();
        assert_eq!(
            own,
            Own {
                id: 2,
                size: (420.0, 226.0),
                center: (1736.0, 699.0),
                pinned: true
            }
        );
        assert!(!own_window(&state, 10).unwrap().pinned);
        assert!(own_window(&state, 30).is_none());
    }
}
