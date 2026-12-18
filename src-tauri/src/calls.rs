//! Whether a meeting is on: another app uses the microphone or the camera.
#[cfg(target_os = "macos")]
mod platform {
    use std::ffi::c_void;
    use std::ptr::null;

    use core_foundation::{
        base::TCFType,
        string::{CFString, CFStringRef},
    };

    /// CoreAudio and CoreMediaIO share this layout.
    #[repr(C)]
    struct Address {
        selector: u32,
        scope: u32,
        element: u32,
    }

    #[link(name = "CoreAudio", kind = "framework")]
    unsafe extern "C" {
        fn AudioObjectGetPropertyDataSize(
            id: u32,
            address: *const Address,
            qualifier_size: u32,
            qualifier: *const c_void,
            size: *mut u32,
        ) -> i32;
        fn AudioObjectGetPropertyData(
            id: u32,
            address: *const Address,
            qualifier_size: u32,
            qualifier: *const c_void,
            size: *mut u32,
            data: *mut c_void,
        ) -> i32;
    }

    #[link(name = "CoreMediaIO", kind = "framework")]
    unsafe extern "C" {
        fn CMIOObjectGetPropertyDataSize(
            id: u32,
            address: *const Address,
            qualifier_size: u32,
            qualifier: *const c_void,
            size: *mut u32,
        ) -> i32;
        fn CMIOObjectGetPropertyData(
            id: u32,
            address: *const Address,
            qualifier_size: u32,
            qualifier: *const c_void,
            size: u32,
            used: *mut u32,
            data: *mut c_void,
        ) -> i32;
    }

    const SYSTEM: u32 = 1;
    const ID_SIZE: u32 = size_of::<u32>() as u32;

    const AUDIO_PROCESSES: &[u8; 4] = b"prs#";
    const USES_MICROPHONE: &[u8; 4] = b"piri";
    const BUNDLE_ID: &[u8; 4] = b"pbid";
    const CAMERAS: &[u8; 4] = b"dev#";
    const CAMERA_RUNS: &[u8; 4] = b"gone";

    /// Siri and dictation listen all the time, which is no meeting.
    const LISTENERS: [&str; 2] = ["com.apple.CoreSpeech", "com.apple.assistantd"];

    pub fn on() -> bool {
        microphone_used() || camera_used()
    }

    fn address(selector: &[u8; 4]) -> Address {
        Address {
            selector: u32::from_be_bytes(*selector),
            scope: u32::from_be_bytes(*b"glob"),
            element: 0,
        }
    }

    fn microphone_used() -> bool {
        audio_processes()
            .into_iter()
            .any(|id| uses_microphone(id) && !LISTENERS.contains(&bundle_id(id).as_str()))
    }

    fn audio_processes() -> Vec<u32> {
        let at = address(AUDIO_PROCESSES);
        let mut size = 0;
        if unsafe { AudioObjectGetPropertyDataSize(SYSTEM, &at, 0, null(), &mut size) } != 0 {
            return vec![];
        }
        let mut ids = vec![0u32; (size / ID_SIZE) as usize];
        let data = ids.as_mut_ptr().cast();
        if unsafe { AudioObjectGetPropertyData(SYSTEM, &at, 0, null(), &mut size, data) } != 0 {
            return vec![];
        }
        ids.truncate((size / ID_SIZE) as usize);
        ids
    }

    fn uses_microphone(id: u32) -> bool {
        let at = address(USES_MICROPHONE);
        let (mut size, mut used) = (ID_SIZE, 0u32);
        let data = (&raw mut used).cast();
        let status = unsafe { AudioObjectGetPropertyData(id, &at, 0, null(), &mut size, data) };
        status == 0 && used != 0
    }

    fn bundle_id(id: u32) -> String {
        let at = address(BUNDLE_ID);
        let (mut size, mut name) = (size_of::<CFStringRef>() as u32, null() as CFStringRef);
        let data = (&raw mut name).cast();
        let status = unsafe { AudioObjectGetPropertyData(id, &at, 0, null(), &mut size, data) };
        if status != 0 || name.is_null() {
            return String::new();
        }
        unsafe { CFString::wrap_under_create_rule(name) }.to_string()
    }

    fn camera_used() -> bool {
        let at = address(CAMERAS);
        let (mut size, mut used) = (0, 0);
        if unsafe { CMIOObjectGetPropertyDataSize(SYSTEM, &at, 0, null(), &mut size) } != 0 {
            return false;
        }
        let mut ids = vec![0u32; (size / ID_SIZE) as usize];
        let data = ids.as_mut_ptr().cast();
        if unsafe { CMIOObjectGetPropertyData(SYSTEM, &at, 0, null(), size, &mut used, data) } != 0
        {
            return false;
        }
        ids.truncate((used / ID_SIZE) as usize);
        ids.into_iter().any(camera_runs)
    }

    fn camera_runs(id: u32) -> bool {
        let at = address(CAMERA_RUNS);
        let (mut used, mut runs) = (0, 0u32);
        let data = (&raw mut runs).cast();
        let status =
            unsafe { CMIOObjectGetPropertyData(id, &at, 0, null(), ID_SIZE, &mut used, data) };
        status == 0 && runs != 0
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn lists_audio_processes() {
            println!(
                "mic {} camera {}",
                super::microphone_used(),
                super::camera_used()
            );
            for id in super::audio_processes() {
                assert!(!super::bundle_id(id).contains('\0'));
            }
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod platform {
    use std::process::Command;

    const MEDIA_CLASSES: [&str; 3] = ["Stream/Input/Audio", "Stream/Input/Video", "Video/Source"];

    pub fn on() -> bool {
        let Ok(out) = Command::new("pw-dump").output() else {
            return false;
        };
        if !out.status.success() {
            return false;
        }
        active(&String::from_utf8_lossy(&out.stdout))
    }

    fn active(text: &str) -> bool {
        let Ok(items) = serde_json::from_str::<Vec<serde_json::Value>>(text) else {
            return false;
        };
        items.iter().any(|item| {
            item["type"].as_str() == Some("PipeWire:Interface:Node")
                && item["info"]["state"].as_str() == Some("running")
                && item["info"]["props"]["media.class"]
                    .as_str()
                    .is_some_and(|c| MEDIA_CLASSES.contains(&c))
        })
    }

    #[cfg(test)]
    mod tests {
        use super::active;

        #[test]
        fn detects_running_mic_or_camera() {
            let running = r#"[{"type":"PipeWire:Interface:Node","info":{"state":"running","props":{"media.class":"Stream/Input/Audio"}}}]"#;
            let suspended = r#"[{"type":"PipeWire:Interface:Node","info":{"state":"suspended","props":{"media.class":"Stream/Input/Audio"}}}]"#;
            let playback = r#"[{"type":"PipeWire:Interface:Node","info":{"state":"running","props":{"media.class":"Stream/Output/Audio"}}}]"#;
            assert!(active(running));
            assert!(!active(suspended));
            assert!(!active(playback));
            assert!(!active("not json"));
        }
    }
}

pub use platform::on;
