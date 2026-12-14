//! macOS Accessibility: Open needs it to raise one WezTerm window instead of all of them.
use core_foundation::{
    base::TCFType, boolean::CFBoolean, dictionary::CFDictionary, dictionary::CFDictionaryRef,
    string::CFString,
};
use std::process::Command;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrustedWithOptions(options: CFDictionaryRef) -> bool;
}

const SETTINGS: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";

/// Whether minitokens may control other apps; `Ask` shows the system prompt when it may not.
pub fn trusted(ask: Ask) -> bool {
    let key = CFString::from_static_string("AXTrustedCheckOptionPrompt");
    let opts = CFDictionary::from_CFType_pairs(&[(key, CFBoolean::from(ask == Ask::Prompt))]);
    unsafe { AXIsProcessTrustedWithOptions(opts.as_concrete_TypeRef()) }
}

#[derive(PartialEq)]
pub enum Ask {
    Prompt,
    Quiet,
}

/// Prompts, and opens the Accessibility list so the switch is one click away.
pub fn request() {
    if trusted(Ask::Prompt) {
        return;
    }
    let _ = Command::new("open").arg(SETTINGS).status();
}
