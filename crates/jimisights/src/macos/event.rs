#[expect(unsafe_code, reason = "ApplicationServices Accessibility bindings")]
#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
	fn AXIsProcessTrusted() -> u8;
	fn AXUIElementCreateApplication(pid: i32) -> AxUiElementRef;
	fn AXUIElementSetAttributeValue(
		element: AxUiElementRef, attribute: cf::StringRef, value: cf::TypeRef,
	) -> i32;
	fn AXUIElementSetMessagingTimeout(element: AxUiElementRef, timeout_seconds: f32) -> i32;
}

#[expect(unsafe_code, reason = "CoreGraphics event and window list bindings")]
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
	static kCGWindowAlpha: cf::StringRef;
	static kCGWindowBounds: cf::StringRef;
	static kCGWindowLayer: cf::StringRef;
	static kCGWindowOwnerPID: cf::StringRef;

	fn CGEventCreateMouseEvent(
		source: EventSourceRef, mouse_type: u32, mouse_cursor_position: CgPoint, mouse_button: u32,
	) -> EventRef;
	fn CGEventPost(tap: u32, event: EventRef);
	fn CGEventSetDoubleValueField(event: EventRef, field: u32, value: f64);
	fn CGEventSetIntegerValueField(event: EventRef, field: u32, value: i64);
	fn CGEventSourceCreate(state_id: i32) -> EventSourceRef;
	fn CGRectMakeWithDictionaryRepresentation(dict: cf::DictionaryRef, rect: *mut CgRect) -> u8;
	fn CGWindowListCopyWindowInfo(option: u32, relative_to_window: u32) -> cf::ArrayRef;
}

use core::ffi::c_void;
use core::num::{NonZeroI64, NonZeroU8};
use core::ptr;

use jimisights_core::geometry::DisplayPoint;
use jimisights_core::pointer::Action;
use jimisights_core::protocol::Button;
use jimisights_core::selection::{WindowCandidate, window_matches_point};

use super::cf;
use super::display::{CgPoint, CgRect, CgSize, cg_rect_to_display_rect};

const AX_MESSAGING_TIMEOUT_SECS: f32 = 0.05_f32;
const EVENT_FIELD_MOUSE_CLICK_STATE: u32 = 1_u32;
const EVENT_FIELD_MOUSE_PRESSURE: u32 = 2_u32;
const EVENT_LEFT_MOUSE_DOWN: u32 = 1_u32;
const EVENT_LEFT_MOUSE_DRAGGED: u32 = 6_u32;
const EVENT_LEFT_MOUSE_UP: u32 = 2_u32;
const EVENT_MOUSE_MOVED: u32 = 5_u32;
const EVENT_RIGHT_MOUSE_DOWN: u32 = 3_u32;
const EVENT_RIGHT_MOUSE_DRAGGED: u32 = 7_u32;
const EVENT_RIGHT_MOUSE_UP: u32 = 4_u32;
const EVENT_SOURCE_HID_SYSTEM_STATE: i32 = 1_i32;
const EVENT_TAP_SESSION: u32 = 1_u32;
const MOUSE_BUTTON_LEFT: u32 = 0_u32;
const MOUSE_BUTTON_RIGHT: u32 = 1_u32;
const WINDOW_LIST_EXCLUDE_DESKTOP: u32 = 16_u32;
const WINDOW_LIST_ON_SCREEN_ONLY: u32 = 1_u32;

type AxUiElementRef = *mut c_void;

pub(super) struct EventDispatcher {
	ax_frontmost: Option<cf::Owned>,
	source: Option<cf::Owned>,
}

impl EventDispatcher {
	pub(super) fn dispatch(&self, action: Action) {
		let (event_type, cg_button, point, click_count, pressure) = match action {
			Action::None => return,
			Action::FocusWindow { point } => {
				if let Some(attr) = self.ax_frontmost.as_ref() {
					focus_window_under(attr.as_ptr(), point);
				}
				return;
			}
			Action::Move { point } => (EVENT_MOUSE_MOVED, MOUSE_BUTTON_LEFT, point, None, 0.0_f64),
			Action::Press {
				button,
				point,
				click_count,
			} => {
				let (ev, btn) = match button {
					Button::Primary => (EVENT_LEFT_MOUSE_DOWN, MOUSE_BUTTON_LEFT),
					Button::Secondary => (EVENT_RIGHT_MOUSE_DOWN, MOUSE_BUTTON_RIGHT),
				};
				(ev, btn, point, Some(click_count), 1.0_f64)
			}
			Action::Drag {
				button,
				point,
				click_count,
			} => {
				let (ev, btn) = match button {
					Button::Primary => (EVENT_LEFT_MOUSE_DRAGGED, MOUSE_BUTTON_LEFT),
					Button::Secondary => (EVENT_RIGHT_MOUSE_DRAGGED, MOUSE_BUTTON_RIGHT),
				};
				(ev, btn, point, Some(click_count), 1.0_f64)
			}
			Action::Release {
				button,
				point,
				click_count,
			} => {
				let (ev, btn) = match button {
					Button::Primary => (EVENT_LEFT_MOUSE_UP, MOUSE_BUTTON_LEFT),
					Button::Secondary => (EVENT_RIGHT_MOUSE_UP, MOUSE_BUTTON_RIGHT),
				};
				(ev, btn, point, Some(click_count), 0.0_f64)
			}
		};
		post_mouse_event(
			self.source_ptr(),
			event_type,
			cg_button,
			point,
			click_count,
			pressure,
		);
	}

	#[expect(unsafe_code, reason = "Creates cached CoreGraphics HID event source")]
	pub(super) fn new() -> Self {
		// SAFETY: Allocates one reusable CGEventSourceRef for the driver lifetime.
		let raw = unsafe { CGEventSourceCreate(EVENT_SOURCE_HID_SYSTEM_STATE) };
		Self {
			ax_frontmost: cf::string(b"AXFrontmost"),
			source: cf::Owned::new(raw.cast_const()),
		}
	}

	fn source_ptr(&self) -> EventSourceRef {
		self
			.source
			.as_ref()
			.map_or(ptr::null_mut(), cf::Owned::as_mut_ptr)
	}
}

type EventRef = *mut c_void;
type EventSourceRef = *mut c_void;

struct WindowKeys {
	alpha: cf::StringRef,
	bounds: cf::StringRef,
	layer: cf::StringRef,
	owner_pid: cf::StringRef,
}

impl WindowKeys {
	#[expect(unsafe_code, reason = "Loads immutable CoreGraphics window key globals")]
	fn load() -> Self {
		// SAFETY: Immutable CoreGraphics global dictionary key constant.
		let alpha = unsafe { kCGWindowAlpha };
		// SAFETY: Immutable CoreGraphics global dictionary key constant.
		let bounds = unsafe { kCGWindowBounds };
		// SAFETY: Immutable CoreGraphics global dictionary key constant.
		let layer = unsafe { kCGWindowLayer };
		// SAFETY: Immutable CoreGraphics global dictionary key constant.
		let owner_pid = unsafe { kCGWindowOwnerPID };
		Self {
			alpha,
			bounds,
			layer,
			owner_pid,
		}
	}
}

#[cold]
#[inline(never)]
#[expect(
	unsafe_code,
	reason = "Queries window list and activates owning app via Accessibility"
)]
fn focus_window_under(ax_frontmost: cf::StringRef, point: DisplayPoint) {
	let options = WINDOW_LIST_ON_SCREEN_ONLY | WINDOW_LIST_EXCLUDE_DESKTOP;
	// SAFETY: Returns an owned CFArray of on-screen window info dictionaries.
	let list_raw = unsafe { CGWindowListCopyWindowInfo(options, 0_u32) };
	let Some(list) = cf::Owned::new(list_raw) else {
		return;
	};
	let keys = WindowKeys::load();
	let count = cf::array_len(&list);
	let mut idx = 0_isize;
	while idx < count {
		let entry = cf::array_get(&list, idx);
		if let Some(candidate) = read_window_candidate(entry, &keys)
			&& window_matches_point(candidate, point)
		{
			// SAFETY: Creates an owned AXUIElement for the owning PID.
			let app = unsafe { AXUIElementCreateApplication(candidate.owner_pid) };
			if let Some(app_guard) = cf::Owned::new(app.cast_const()) {
				let app_ptr = app_guard.as_mut_ptr();
				// SAFETY: Caps synchronous Accessibility Mach IPC timeout on hung target apps.
				let _timeout_status =
					unsafe { AXUIElementSetMessagingTimeout(app_ptr, AX_MESSAGING_TIMEOUT_SECS) };
				let bool_true = cf::boolean_true();
				// SAFETY: Brings the target application frontmost using valid CF handles.
				let _status = unsafe { AXUIElementSetAttributeValue(app_ptr, ax_frontmost, bool_true) };
			}
			return;
		}
		idx = idx.saturating_add(1_isize);
	}
}

#[expect(unsafe_code, reason = "Queries macOS TCC Accessibility trust status")]
pub(super) fn is_accessibility_trusted() -> bool {
	// SAFETY: Pure query against macOS TCC Accessibility trust state.
	unsafe { AXIsProcessTrusted() != 0_u8 }
}

#[expect(
	unsafe_code,
	reason = "Creates and posts CoreGraphics synthetic mouse event"
)]
fn post_mouse_event(
	source: EventSourceRef, event_type: u32, button: u32, point: DisplayPoint,
	click_count: Option<NonZeroU8>, pressure: f64,
) {
	let cg_point = CgPoint(f64::from(point.coord_x()), f64::from(point.coord_y()));
	// SAFETY: `source` is either a live cached CGEventSourceRef or null (accepted by CoreGraphics).
	let event_raw = unsafe { CGEventCreateMouseEvent(source, event_type, cg_point, button) };
	let Some(event) = cf::Owned::new(event_raw.cast_const()) else {
		return;
	};
	let event_ptr = event.as_mut_ptr();
	// SAFETY: `event_ptr` is a valid owned CGEventRef.
	unsafe { CGEventSetDoubleValueField(event_ptr, EVENT_FIELD_MOUSE_PRESSURE, pressure) };
	if let Some(clicks) = click_count {
		// SAFETY: `event_ptr` is a valid owned CGEventRef.
		unsafe {
			CGEventSetIntegerValueField(
				event_ptr,
				EVENT_FIELD_MOUSE_CLICK_STATE,
				NonZeroI64::from(clicks).get(),
			);
		}
	}
	// SAFETY: Posts the valid CGEventRef to the session event tap.
	unsafe { CGEventPost(EVENT_TAP_SESSION, event_ptr) };
}

#[expect(
	unsafe_code,
	reason = "Reads CoreGraphics window metadata dictionary keys"
)]
fn read_window_candidate(
	entry: cf::DictionaryRef, keys: &WindowKeys,
) -> Option<WindowCandidate> {
	if entry.is_null() {
		return None;
	}
	let owner_pid = cf::number_read_i32(cf::dictionary_get(entry, keys.owner_pid))?;
	if owner_pid <= 0_i32 {
		return None;
	}
	let layer = cf::number_read_i32(cf::dictionary_get(entry, keys.layer))?;
	if layer != 0_i32 {
		return None;
	}
	let alpha_positive = cf::number_f64(cf::dictionary_get(entry, keys.alpha))
		.is_some_and(|val| val.is_finite() && val > 0.0_f64);
	if !alpha_positive {
		return None;
	}
	let bounds_dict = cf::dictionary_get(entry, keys.bounds);
	if bounds_dict.is_null() {
		return None;
	}
	let mut rect = CgRect {
		origin: CgPoint(0.0_f64, 0.0_f64),
		size: CgSize {
			width: 0.0_f64,
			height: 0.0_f64,
		},
	};
	// SAFETY: Populates `rect` from the CoreGraphics bounds dictionary.
	let ok = unsafe { CGRectMakeWithDictionaryRepresentation(bounds_dict, &raw mut rect) };
	if ok == 0_u8 {
		return None;
	}
	let bounds = cg_rect_to_display_rect(rect)?;
	Some(WindowCandidate {
		owner_pid,
		layer,
		alpha_positive,
		bounds,
	})
}
