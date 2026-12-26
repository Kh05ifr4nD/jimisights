#[expect(unsafe_code, reason = "ApplicationServices Accessibility bindings")]
#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
	fn AXIsProcessTrusted() -> u8;
	fn AXUIElementCopyAttributeValue(
		element: AxUiElementRef, attribute: cf::StringRef, value: *mut cf::TypeRef,
	) -> i32;
	fn AXUIElementCopyElementAtPosition(
		application: AxUiElementRef, coord_x: f32, coord_y: f32, element: *mut AxUiElementRef,
	) -> i32;
	fn AXUIElementCreateApplication(pid: i32) -> AxUiElementRef;
	fn AXUIElementCreateSystemWide() -> AxUiElementRef;
	fn AXUIElementGetPid(element: AxUiElementRef, pid: *mut i32) -> i32;
	fn AXUIElementGetTypeID() -> usize;
	fn AXUIElementPerformAction(element: AxUiElementRef, action: cf::StringRef) -> i32;
	fn AXUIElementSetAttributeValue(
		element: AxUiElementRef, attribute: cf::StringRef, value: cf::TypeRef,
	) -> i32;
	fn AXUIElementSetMessagingTimeout(element: AxUiElementRef, timeout_seconds: f32) -> i32;
}

#[expect(unsafe_code, reason = "CoreGraphics synthetic mouse event bindings")]
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
	fn CGEventCreateMouseEvent(
		source: EventSourceRef, mouse_type: u32, mouse_cursor_position: CgPoint, mouse_button: u32,
	) -> EventRef;
	fn CGEventPost(tap: u32, event: EventRef);
	fn CGEventSetDoubleValueField(event: EventRef, field: u32, value: f64);
	fn CGEventSetIntegerValueField(event: EventRef, field: u32, value: i64);
	fn CGEventSourceCreate(state_id: i32) -> EventSourceRef;
	fn CGPreflightPostEventAccess() -> bool;
}

use core::ffi::c_void;
use core::num::{NonZeroI64, NonZeroU8};
use core::ptr;

use jimisights_core::driver::AccessState;
use jimisights_core::geometry::DisplayPoint;
use jimisights_core::pointer::Action;
use jimisights_core::protocol::Button;

use super::cf;
use super::display::CgPoint;
use crate::log_error;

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

type AxUiElementRef = *mut c_void;

pub(super) struct EventDispatcher {
	ax_frontmost: Option<cf::Owned>,
	ax_raise: Option<cf::Owned>,
	ax_role: Option<cf::Owned>,
	ax_window: Option<cf::Owned>,
	source: Option<cf::Owned>,
	system_wide: Option<cf::Owned>,
}

impl EventDispatcher {
	pub(super) fn dispatch(&self, action: Action) -> bool {
		let (event_type, cg_button, point, click_count, pressure, fail_msg) = match action {
			Action::FocusWindow { point } => {
				self.focus_window_at(point);
				return true;
			}
			Action::Move { point } => (EVENT_MOUSE_MOVED, MOUSE_BUTTON_LEFT, point, None, None, None),
			Action::Press {
				button,
				point,
				click_count,
			} => {
				let (ev, btn) = button_codes(button, EVENT_LEFT_MOUSE_DOWN, EVENT_RIGHT_MOUSE_DOWN);
				(
					ev,
					btn,
					point,
					Some(click_count),
					Some(1.0_f64),
					Some(b"failed to synthesize mouse press event".as_slice()),
				)
			}
			Action::Drag {
				button,
				point,
				click_count,
			} => {
				let (ev, btn) =
					button_codes(button, EVENT_LEFT_MOUSE_DRAGGED, EVENT_RIGHT_MOUSE_DRAGGED);
				(ev, btn, point, Some(click_count), Some(1.0_f64), None)
			}
			Action::Release {
				button,
				point,
				click_count,
			} => {
				let (ev, btn) = button_codes(button, EVENT_LEFT_MOUSE_UP, EVENT_RIGHT_MOUSE_UP);
				(
					ev,
					btn,
					point,
					Some(click_count),
					Some(0.0_f64),
					Some(b"failed to synthesize mouse release event".as_slice()),
				)
			}
		};
		let posted = post_mouse_event(
			self.source_ptr(),
			event_type,
			cg_button,
			point,
			click_count,
			pressure,
		);
		if !posted && let Some(msg) = fail_msg {
			log_error(msg);
		}
		posted
	}

	#[cold]
	#[inline(never)]
	#[expect(
		clippy::cast_precision_loss,
		unsafe_code,
		reason = "Hit-tests AX element; DisplayPoint coordinates fit exact in f32"
	)]
	fn focus_window_at(&self, point: DisplayPoint) {
		let Some(sw) = self.system_wide.as_ref() else {
			return;
		};
		let mut element_raw: AxUiElementRef = ptr::null_mut();
		let pos_x = point.coord_x() as f32;
		let pos_y = point.coord_y() as f32;
		// SAFETY: Queries system-wide Accessibility element at `(pos_x, pos_y)`.
		let status = unsafe {
			AXUIElementCopyElementAtPosition(sw.as_mut_ptr(), pos_x, pos_y, &raw mut element_raw)
		};
		if status != 0_i32 {
			return;
		}
		let Some(element) = cf::Owned::new(element_raw.cast_const()) else {
			return;
		};
		let el_ptr = element.as_mut_ptr();
		set_ax_timeout(el_ptr);
		let raised = if let (Some(ax_window), Some(ax_role), Some(ax_raise)) = (
			self.ax_window.as_ref(),
			self.ax_role.as_ref(),
			self.ax_raise.as_ref(),
		) {
			raise_element_window(el_ptr, ax_window.as_ptr(), ax_role.as_ptr(), ax_raise.as_ptr())
		} else {
			false
		};
		if raised && let Some(ax_frontmost) = self.ax_frontmost.as_ref() {
			activate_element_app(el_ptr, ax_frontmost.as_ptr());
		}
	}

	#[expect(
		unsafe_code,
		reason = "Creates cached CoreGraphics HID event source and system-wide AX handle"
	)]
	pub(super) fn new() -> Self {
		// SAFETY: Allocates one reusable CGEventSourceRef for the driver lifetime.
		let raw_source = unsafe { CGEventSourceCreate(EVENT_SOURCE_HID_SYSTEM_STATE) };
		// SAFETY: Allocates one reusable system-wide AXUIElementRef for hit-testing.
		let raw_sw = unsafe { AXUIElementCreateSystemWide() };
		let system_wide = cf::Owned::new(raw_sw.cast_const());
		if let Some(sw) = system_wide.as_ref() {
			set_ax_timeout(sw.as_mut_ptr());
		}
		Self {
			ax_frontmost: cf::string(b"AXFrontmost"),
			ax_raise: cf::string(b"AXRaise"),
			ax_role: cf::string(b"AXRole"),
			ax_window: cf::string(b"AXWindow"),
			source: cf::Owned::new(raw_source.cast_const()),
			system_wide,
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

#[expect(
	unsafe_code,
	reason = "Resolves owning PID of Accessibility element and activates its application"
)]
fn activate_element_app(element: AxUiElementRef, ax_frontmost: cf::StringRef) {
	let mut pid = 0_i32;
	// SAFETY: Queries owning process identifier of valid AXUIElementRef.
	if unsafe { AXUIElementGetPid(element, &raw mut pid) } != 0_i32 || pid <= 0_i32 {
		return;
	}
	// SAFETY: Creates owned AXUIElementRef for the owning PID.
	let app_raw = unsafe { AXUIElementCreateApplication(pid) };
	let Some(app) = cf::Owned::new(app_raw.cast_const()) else {
		return;
	};
	let app_ptr = app.as_mut_ptr();
	set_ax_timeout(app_ptr);
	let bool_true = cf::boolean_true();
	// SAFETY: Brings the target application frontmost using valid CF handles.
	let _status = unsafe { AXUIElementSetAttributeValue(app_ptr, ax_frontmost, bool_true) };
}

const fn button_codes(button: Button, primary_ev: u32, secondary_ev: u32) -> (u32, u32) {
	match button {
		Button::Primary => (primary_ev, MOUSE_BUTTON_LEFT),
		Button::Secondary => (secondary_ev, MOUSE_BUTTON_RIGHT),
	}
}

#[expect(
	unsafe_code,
	reason = "Creates and posts CoreGraphics synthetic mouse event"
)]
fn post_mouse_event(
	source: EventSourceRef, event_type: u32, button: u32, point: DisplayPoint,
	click_count: Option<NonZeroU8>, pressure: Option<f64>,
) -> bool {
	let cg_point = CgPoint(f64::from(point.coord_x()), f64::from(point.coord_y()));
	// SAFETY: `source` is either a live cached CGEventSourceRef or null (accepted by CoreGraphics).
	let event_raw = unsafe { CGEventCreateMouseEvent(source, event_type, cg_point, button) };
	let Some(event) = cf::Owned::new(event_raw.cast_const()) else {
		return false;
	};
	let event_ptr = event.as_mut_ptr();
	if let Some(val) = pressure {
		// SAFETY: `event_ptr` is a valid owned CGEventRef.
		unsafe { CGEventSetDoubleValueField(event_ptr, EVENT_FIELD_MOUSE_PRESSURE, val) };
	}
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
	true
}

#[expect(
	unsafe_code,
	reason = "Queries macOS PostEvent and Accessibility TCC permission states"
)]
pub(super) fn query_access() -> AccessState {
	// SAFETY: Pure query against macOS CoreGraphics PostEvent permission.
	let post_event = unsafe { CGPreflightPostEventAccess() };
	// SAFETY: Pure query against macOS TCC Accessibility trust state.
	let accessibility = unsafe { AXIsProcessTrusted() } != 0_u8;
	AccessState {
		post_event,
		accessibility,
	}
}

#[expect(
	unsafe_code,
	reason = "Reads AXWindow or AXRole attribute from Accessibility element and performs AXRaise"
)]
fn raise_element_window(
	element: AxUiElementRef, ax_window: cf::StringRef, ax_role: cf::StringRef,
	ax_raise: cf::StringRef,
) -> bool {
	let mut win_raw: cf::TypeRef = ptr::null();
	// SAFETY: Queries AXWindow attribute from valid AXUIElementRef.
	let status = unsafe { AXUIElementCopyAttributeValue(element, ax_window, &raw mut win_raw) };
	if status == 0_i32
		&& let Some(win) = cf::Owned::new(win_raw)
	{
		// SAFETY: Pure query returning the static AXUIElement type identifier.
		let ax_type_id = unsafe { AXUIElementGetTypeID() };
		if cf::type_id(win.as_ptr()) == ax_type_id {
			set_ax_timeout(win.as_mut_ptr());
			// SAFETY: Verified `win` is an AXUIElementRef before performing AXRaise.
			let _raise_status = unsafe { AXUIElementPerformAction(win.as_mut_ptr(), ax_raise) };
			return true;
		}
	}
	let mut role_raw: cf::TypeRef = ptr::null();
	// SAFETY: Queries AXRole attribute from valid AXUIElementRef.
	let role_status =
		unsafe { AXUIElementCopyAttributeValue(element, ax_role, &raw mut role_raw) };
	if role_status != 0_i32 {
		return false;
	}
	let Some(role) = cf::Owned::new(role_raw) else {
		return false;
	};
	if cf::is_string(role.as_ptr()) && cf::equal(role.as_ptr(), ax_window) {
		// SAFETY: Verified `element` itself has role AXWindow before performing AXRaise.
		let _raise_status = unsafe { AXUIElementPerformAction(element, ax_raise) };
		return true;
	}
	false
}

#[expect(
	unsafe_code,
	reason = "Caps synchronous Accessibility Mach IPC timeout on hung target apps"
)]
fn set_ax_timeout(element: AxUiElementRef) {
	// SAFETY: `element` is a valid non-null AXUIElementRef.
	let _timeout = unsafe { AXUIElementSetMessagingTimeout(element, AX_MESSAGING_TIMEOUT_SECS) };
}
