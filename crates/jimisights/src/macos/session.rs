#[expect(unsafe_code, reason = "CoreGraphics console session query binding")]
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
	fn CGSessionCopyCurrentDictionary() -> cf::DictionaryRef;
}

use super::cf;

pub(super) const CONSOLE_SESSION_NOTIFICATION: &[u8] =
	b"com.apple.coregraphics.GUIConsoleSessionChanged";
const SESSION_LOGIN_DONE_KEY: &[u8] = b"kCGSessionLoginDoneKey";
const SESSION_ON_CONSOLE_KEY: &[u8] = b"kCGSSessionOnConsoleKey";
const SESSION_SCREEN_LOCKED_KEY: &[u8] = b"CGSSessionScreenIsLocked";

#[expect(
	unsafe_code,
	reason = "Queries CoreGraphics active console session, login, and screen lock state"
)]
pub(super) fn is_console_active() -> bool {
	// SAFETY: Returns an owned CFDictionary describing the current GUI session, or null.
	let dict_raw = unsafe { CGSessionCopyCurrentDictionary() };
	let Some(dict) = cf::Owned::new(dict_raw) else {
		return false;
	};
	let Some(console_key) = cf::string(SESSION_ON_CONSOLE_KEY) else {
		return false;
	};
	let on_console = cf::boolean_value(cf::dictionary_get(dict.as_ptr(), console_key.as_ptr()));
	if on_console != Some(true) {
		return false;
	}
	let Some(login_key) = cf::string(SESSION_LOGIN_DONE_KEY) else {
		return false;
	};
	let login_done = cf::boolean_value(cf::dictionary_get(dict.as_ptr(), login_key.as_ptr()));
	if login_done == Some(false) {
		return false;
	}
	let Some(locked_key) = cf::string(SESSION_SCREEN_LOCKED_KEY) else {
		return false;
	};
	let screen_locked = cf::boolean_value(cf::dictionary_get(dict.as_ptr(), locked_key.as_ptr()));
	screen_locked != Some(true)
}
