//! Thin `#![no_std]` `macOS` FFI shell bridging `IOKit`, `CoreGraphics`, and `ApplicationServices`.
#![cfg(target_os = "macos")]
#![expect(unsafe_code, reason = "Direct C FFI calls into macOS system frameworks")]

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
	fn AXIsProcessTrusted() -> u8;
	fn AXUIElementCreateApplication(pid: i32) -> AxUiElementRef;
	fn AXUIElementSetAttributeValue(
		element: AxUiElementRef, attribute: CfStringRef, value: CfTypeRef,
	) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
	static kCFAllocatorDefault: CfAllocatorRef;
	static kCFBooleanTrue: CfTypeRef;
	static kCFRunLoopDefaultMode: CfStringRef;
	static kCFTypeDictionaryKeyCallBacks: CfOpaque;
	static kCFTypeDictionaryValueCallBacks: CfOpaque;

	fn CFArrayGetCount(array: CfArrayRef) -> isize;
	fn CFArrayGetValueAtIndex(array: CfArrayRef, idx: isize) -> *const c_void;
	fn CFDictionaryCreate(
		allocator: CfAllocatorRef, keys: *const *const c_void, values: *const *const c_void,
		num_values: isize, key_callbacks: *const c_void, value_callbacks: *const c_void,
	) -> CfDictionaryRef;
	fn CFDictionaryGetValue(dict: CfDictionaryRef, key: *const c_void) -> *const c_void;
	fn CFNumberCreate(
		allocator: CfAllocatorRef, number_type: isize, value_ptr: *const c_void,
	) -> CfNumberRef;
	fn CFNumberGetValue(number: CfNumberRef, number_type: isize, value_ptr: *mut c_void) -> u8;
	fn CFRelease(cf_obj: CfTypeRef);
	fn CFRunLoopAddTimer(run_loop: CfRunLoopRef, timer: CfRunLoopTimerRef, mode: CfStringRef);
	fn CFRunLoopGetCurrent() -> CfRunLoopRef;
	fn CFRunLoopRun();
	fn CFRunLoopStop(run_loop: CfRunLoopRef);
	fn CFRunLoopTimerCreate(
		allocator: CfAllocatorRef, fire_date: f64, interval: f64, flags: usize, order: isize,
		callout: CfRunLoopTimerCallBack, context: *mut CfRunLoopTimerContext,
	) -> CfRunLoopTimerRef;
	fn CFRunLoopTimerInvalidate(timer: CfRunLoopTimerRef);
	fn CFStringCreateWithBytes(
		alloc: CfAllocatorRef, bytes: *const u8, num_bytes: isize, encoding: u32,
		is_external_representation: u8,
	) -> CfStringRef;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
	static kCGWindowBounds: CfStringRef;
	static kCGWindowOwnerPID: CfStringRef;

	fn CGDisplayBounds(display: CgDirectDisplayId) -> CgRect;
	fn CGDisplayCopyAllDisplayModes(
		display: CgDirectDisplayId, options: CfDictionaryRef,
	) -> CfArrayRef;
	fn CGDisplayIsBuiltin(display: CgDirectDisplayId) -> u32;
	fn CGDisplayIsInHWMirrorSet(display: CgDirectDisplayId) -> u32;
	fn CGDisplayIsInMirrorSet(display: CgDirectDisplayId) -> u32;
	fn CGDisplayModeGetHeight(mode: CgDisplayModeRef) -> usize;
	fn CGDisplayModeGetWidth(mode: CgDisplayModeRef) -> usize;
	fn CGDisplayModelNumber(display: CgDirectDisplayId) -> u32;
	fn CGDisplayRegisterReconfigurationCallback(
		callback: CgDisplayReconfigCallback, user_info: *mut c_void,
	) -> i32;
	fn CGDisplayRemoveReconfigurationCallback(
		callback: CgDisplayReconfigCallback, user_info: *mut c_void,
	) -> i32;
	fn CGDisplayRotation(display: CgDirectDisplayId) -> f64;
	fn CGDisplayVendorNumber(display: CgDirectDisplayId) -> u32;
	fn CGEventCreateMouseEvent(
		source: CgEventSourceRef, mouse_type: u32, mouse_cursor_position: CgPoint,
		mouse_button: u32,
	) -> CgEventRef;
	fn CGEventPost(tap: u32, event: CgEventRef);
	fn CGEventSetDoubleValueField(event: CgEventRef, field: u32, value: f64);
	fn CGEventSetIntegerValueField(event: CgEventRef, field: u32, value: i64);
	fn CGEventSourceCreate(state_id: i32) -> CgEventSourceRef;
	fn CGGetOnlineDisplayList(
		max_displays: u32, online_displays: *mut CgDirectDisplayId, display_count: *mut u32,
	) -> i32;
	fn CGMainDisplayID() -> CgDirectDisplayId;
	fn CGRectMakeWithDictionaryRepresentation(dict: CfDictionaryRef, rect: *mut CgRect) -> u8;
	fn CGWindowListCopyWindowInfo(option: u32, relative_to_window: u32) -> CfArrayRef;
}

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
	fn IOHIDDeviceRegisterInputReportCallback(
		device: IoHidDeviceRef, report: *mut u8, report_length: isize,
		callback: IoHidReportCallback, context: *mut c_void,
	);
	fn IOHIDDeviceSetReport(
		device: IoHidDeviceRef, report_type: u32, report_id: isize, report: *const u8,
		report_length: isize,
	) -> i32;
	fn IOHIDManagerClose(manager: IoHidManagerRef, options: u32) -> i32;
	fn IOHIDManagerCreate(allocator: CfAllocatorRef, options: u32) -> IoHidManagerRef;
	fn IOHIDManagerOpen(manager: IoHidManagerRef, options: u32) -> i32;
	fn IOHIDManagerRegisterDeviceMatchingCallback(
		manager: IoHidManagerRef, callback: IoHidDeviceCallback, context: *mut c_void,
	);
	fn IOHIDManagerRegisterDeviceRemovalCallback(
		manager: IoHidManagerRef, callback: IoHidDeviceCallback, context: *mut c_void,
	);
	fn IOHIDManagerScheduleWithRunLoop(
		manager: IoHidManagerRef, run_loop: CfRunLoopRef, run_loop_mode: CfStringRef,
	);
	fn IOHIDManagerSetDeviceMatching(manager: IoHidManagerRef, matching: CfDictionaryRef);
}

#[link(name = "System")]
unsafe extern "C" {
	fn mach_continuous_time() -> u64;
	fn mach_timebase_info(info: *mut MachTimebaseInfo) -> i32;
	fn signal(sig: i32, handler: extern "C" fn(i32)) -> usize;
}

use core::ffi::c_void;
use core::ptr;
use core::slice;
use core::sync::atomic::{AtomicBool, Ordering};

use jimisights_core::geometry::{DisplayRect, DisplayTopology, ScreenPoint, map_touch_point};
use jimisights_core::protocol::{
	DIGITIZER_USAGE_PAGE, GESTURE_REPORT_ID, GESTURE_REPORT_LEN, GestureParams, InputMode,
	MODE_REPORT_ID, PRODUCT_ID, Rotation, TouchReport, VENDOR_ID, encode_gesture_report,
	encode_mode_report, parse_touch_report,
};
use jimisights_core::touch::{MouseButton, PointerAction, StateMachine};

use crate::cli::DriverConfig;
use crate::write_stderr;

const CF_NUMBER_SINT32_TYPE: isize = 3_isize;
const CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100_u32;
const CG_DISPLAY_BEGIN_CONFIG_FLAG: u32 = 1_u32;
const CG_EVENT_LEFT_MOUSE_DOWN: u32 = 1_u32;
const CG_EVENT_LEFT_MOUSE_DRAGGED: u32 = 6_u32;
const CG_EVENT_LEFT_MOUSE_UP: u32 = 2_u32;
const CG_EVENT_MOUSE_MOVED: u32 = 5_u32;
const CG_EVENT_RIGHT_MOUSE_DOWN: u32 = 3_u32;
const CG_EVENT_RIGHT_MOUSE_DRAGGED: u32 = 7_u32;
const CG_EVENT_RIGHT_MOUSE_UP: u32 = 4_u32;
const CG_EVENT_SOURCE_HID_SYSTEM_STATE: i32 = 1_i32;
const CG_MOUSE_BUTTON_LEFT: u32 = 0_u32;
const CG_MOUSE_BUTTON_RIGHT: u32 = 1_u32;
const CG_MOUSE_EVENT_CLICK_STATE: u32 = 1_u32;
const CG_MOUSE_EVENT_PRESSURE: u32 = 2_u32;
const CG_SESSION_EVENT_TAP: u32 = 1_u32;
const CG_WINDOW_LIST_EXCLUDE_DESKTOP: u32 = 16_u32;
const CG_WINDOW_LIST_ON_SCREEN_ONLY: u32 = 1_u32;
const IO_HID_REPORT_TYPE_FEATURE: u32 = 2_u32;
const MAX_ONLINE_DISPLAYS: usize = 16_usize;
const NS_PER_MS: u64 = 1_000_000_u64;
const POSIX_SIGINT: i32 = 2_i32;
const POSIX_SIGTERM: i32 = 15_i32;

static STOP_REQUESTED: AtomicBool = AtomicBool::new(false);

type AxUiElementRef = *mut c_void;
type CfAllocatorRef = *const c_void;
type CfArrayRef = *const c_void;
type CfDictionaryRef = *const c_void;
type CfNumberRef = *const c_void;

#[repr(C)]
struct CfOpaque {
	_private: [u8; 0],
}

struct CfOwned {
	raw: CfTypeRef,
}

impl CfOwned {
	const fn as_ptr(&self) -> CfTypeRef {
		self.raw
	}

	const fn new(raw: CfTypeRef) -> Option<Self> {
		if raw.is_null() {
			None
		} else {
			Some(Self { raw })
		}
	}
}

impl Drop for CfOwned {
	fn drop(&mut self) {
		// SAFETY: `self.raw` is a non-null owned CoreFoundation reference.
		unsafe { CFRelease(self.raw) };
	}
}

type CfRunLoopRef = *mut c_void;
type CfRunLoopTimerCallBack = unsafe extern "C" fn(CfRunLoopTimerRef, *mut c_void);

#[repr(C)]
struct CfRunLoopTimerContext {
	version: isize,
	info: *mut c_void,
	retain: Option<unsafe extern "C" fn(*const c_void) -> *const c_void>,
	release: Option<unsafe extern "C" fn(*const c_void)>,
	copy_description: Option<unsafe extern "C" fn(*const c_void) -> CfStringRef>,
}

type CfRunLoopTimerRef = *mut c_void;
type CfStringRef = *const c_void;
type CfTypeRef = *const c_void;
type CgDirectDisplayId = u32;
type CgDisplayModeRef = *const c_void;
type CgDisplayReconfigCallback = unsafe extern "C" fn(CgDirectDisplayId, u32, *mut c_void);
type CgEventRef = *mut c_void;
type CgEventSourceRef = *mut c_void;

#[derive(Clone, Copy)]
#[repr(C)]
struct CgPoint {
	horiz: f64,
	vert: f64,
}

#[derive(Clone, Copy)]
#[repr(C)]
struct CgRect {
	origin: CgPoint,
	size: CgSize,
}

#[derive(Clone, Copy)]
#[repr(C)]
struct CgSize {
	width: f64,
	height: f64,
}

struct DriverState {
	config: DriverConfig,
	topology: Option<DisplayTopology>,
	rotation: Rotation,
	device: IoHidDeviceRef,
	event_source: Option<CfOwned>,
	trusted: bool,
	report_buf: [u8; GESTURE_REPORT_LEN],
	touch: StateMachine,
	time_numer: u64,
	time_denom_ms: u64,
}

impl DriverState {
	fn apply_device_config(&mut self) {
		if self.device.is_null() {
			return;
		}
		self.trusted = is_accessibility_trusted();
		let mode = if self.trusted {
			InputMode::MacTouch
		} else {
			write_stderr(
				b"jimisights: accessibility permission not granted; running in standard HID fallback mode\n",
			);
			InputMode::StandardHid
		};
		send_mode_report(self.device, mode);
		let mut params = self.config.gesture;
		params.rotation = self.rotation;
		send_gesture_report(self.device, params);
	}

	fn event_source_ptr(&self) -> CgEventSourceRef {
		self
			.event_source
			.as_ref()
			.map_or(ptr::null_mut(), |owned| owned.as_ptr().cast_mut())
	}

	fn handle_input_report(&mut self, report: &[u8]) {
		let Some(decoded) = parse_touch_report(report) else {
			return;
		};
		let Some(topology) = self.topology else {
			return;
		};
		let (raw_x, raw_y) = match decoded {
			TouchReport::FocusUnderCursor { raw_x, raw_y }
			| TouchReport::Pointer { raw_x, raw_y, .. } => (raw_x, raw_y),
		};
		let point = map_touch_point(topology, raw_x, raw_y);
		let now_ms = if self.touch.needs_timestamp(decoded) {
			self.monotonic_ms()
		} else {
			0_u64
		};
		let action = self.touch.step(decoded, point, now_ms);
		dispatch_pointer_action(self.event_source_ptr(), action);
	}

	fn monotonic_ms(&self) -> u64 {
		// SAFETY: Reads monotonic Apple Silicon hardware counter via libSystem.
		let ticks = unsafe { mach_continuous_time() };
		let denom = u128::from(self.time_denom_ms);
		let scaled = u128::from(ticks)
			.saturating_mul(u128::from(self.time_numer))
			.checked_div(denom)
			.unwrap_or(0_u128);
		u64::try_from(scaled).unwrap_or(u64::MAX)
	}

	fn new(config: DriverConfig) -> Self {
		// SAFETY: Allocates one reusable CGEventSourceRef for the process lifetime.
		let source_raw = unsafe { CGEventSourceCreate(CG_EVENT_SOURCE_HID_SYSTEM_STATE) };
		let mut timebase = MachTimebaseInfo {
			numer: 1_u32,
			denom: 1_u32,
		};
		// SAFETY: Populates Apple timebase numerator and denominator.
		let tb_status = unsafe { mach_timebase_info(&raw mut timebase) };
		let (numer, denom) = if tb_status == 0_i32 && timebase.denom > 0_u32 {
			(u64::from(timebase.numer), u64::from(timebase.denom))
		} else {
			(1_u64, 1_u64)
		};
		Self {
			config,
			topology: None,
			rotation: Rotation::Deg0,
			device: ptr::null_mut(),
			event_source: CfOwned::new(source_raw.cast_const()),
			trusted: is_accessibility_trusted(),
			report_buf: [0_u8; GESTURE_REPORT_LEN],
			touch: StateMachine::new(),
			time_numer: numer,
			time_denom_ms: denom.saturating_mul(NS_PER_MS),
		}
	}

	fn refresh_display_topology(&mut self) {
		let (topology, rotation) =
			query_display_topology(self.config.display_vendor, self.config.display_model);
		self.topology = topology;
		self.rotation = rotation;
		if !self.device.is_null() {
			let mut params = self.config.gesture;
			params.rotation = self.rotation;
			send_gesture_report(self.device, params);
		}
	}

	fn release_held_button(&mut self) {
		let action = self.touch.reset_on_disconnect();
		dispatch_pointer_action(self.event_source_ptr(), action);
	}
}

type IoHidDeviceCallback = unsafe extern "C" fn(*mut c_void, i32, *mut c_void, IoHidDeviceRef);
type IoHidDeviceRef = *mut c_void;
type IoHidManagerRef = *mut c_void;
type IoHidReportCallback =
	unsafe extern "C" fn(*mut c_void, i32, *mut c_void, u32, u32, *mut u8, isize);

#[repr(C)]
struct MachTimebaseInfo {
	numer: u32,
	denom: u32,
}

fn cf_number_i32(val: i32) -> Option<CfOwned> {
	// SAFETY: Passes stack pointer to `val` matching `CF_NUMBER_SINT32_TYPE`.
	let raw = unsafe {
		CFNumberCreate(
			kCFAllocatorDefault,
			CF_NUMBER_SINT32_TYPE,
			ptr::from_ref(&val).cast(),
		)
	};
	CfOwned::new(raw)
}

fn cf_string(bytes: &[u8]) -> Option<CfOwned> {
	let len = isize::try_from(bytes.len()).ok()?;
	// SAFETY: Copies UTF-8 bytes into an owned CoreFoundation string.
	let raw = unsafe {
		CFStringCreateWithBytes(
			kCFAllocatorDefault,
			bytes.as_ptr(),
			len,
			CF_STRING_ENCODING_UTF8,
			0_u8,
		)
	};
	CfOwned::new(raw)
}

fn cg_rect_to_display_rect(rect: CgRect) -> Option<DisplayRect> {
	if !rect.origin.horiz.is_finite()
		|| !rect.origin.vert.is_finite()
		|| !rect.size.width.is_finite()
		|| !rect.size.height.is_finite()
		|| rect.size.width < 1.0_f64
		|| rect.size.height < 1.0_f64
	{
		return None;
	}
	let origin_x = round_f64_to_i32(rect.origin.horiz);
	let origin_y = round_f64_to_i32(rect.origin.vert);
	let width = round_f64_to_u32(rect.size.width);
	let height = round_f64_to_u32(rect.size.height);
	DisplayRect::try_new(origin_x, origin_y, width, height)
}

fn create_matching_dict() -> Option<CfOwned> {
	let vendor_key = cf_string(b"VendorID")?;
	let product_key = cf_string(b"ProductID")?;
	let usage_key = cf_string(b"PrimaryUsagePage")?;
	let vendor_val = cf_number_i32(i32::from(VENDOR_ID))?;
	let product_val = cf_number_i32(i32::from(PRODUCT_ID))?;
	let usage_val = cf_number_i32(i32::from(DIGITIZER_USAGE_PAGE))?;

	let keys = [vendor_key.as_ptr(), product_key.as_ptr(), usage_key.as_ptr()];
	let values = [vendor_val.as_ptr(), product_val.as_ptr(), usage_val.as_ptr()];
	// SAFETY: Creates a CFDictionary retaining all 3 key/value pairs.
	let dict = unsafe {
		CFDictionaryCreate(
			kCFAllocatorDefault,
			keys.as_ptr(),
			values.as_ptr(),
			3_isize,
			(&raw const kCFTypeDictionaryKeyCallBacks).cast(),
			(&raw const kCFTypeDictionaryValueCallBacks).cast(),
		)
	};
	CfOwned::new(dict)
}

fn dispatch_pointer_action(source: CgEventSourceRef, action: PointerAction) {
	match action {
		PointerAction::None => {}
		PointerAction::FocusWindow { point } => focus_window_under(point),
		PointerAction::MouseMoved { point } => {
			post_mouse_event(
				source,
				CG_EVENT_MOUSE_MOVED,
				CG_MOUSE_BUTTON_LEFT,
				point,
				0_u8,
				0.0_f64,
			);
		}
		PointerAction::ButtonDown {
			button,
			point,
			click_count,
		} => {
			let (event_type, cg_button) = match button {
				MouseButton::Left => (CG_EVENT_LEFT_MOUSE_DOWN, CG_MOUSE_BUTTON_LEFT),
				MouseButton::Right => (CG_EVENT_RIGHT_MOUSE_DOWN, CG_MOUSE_BUTTON_RIGHT),
			};
			post_mouse_event(source, event_type, cg_button, point, click_count, 1.0_f64);
		}
		PointerAction::ButtonDragged {
			button,
			point,
			click_count,
		} => {
			let (event_type, cg_button) = match button {
				MouseButton::Left => (CG_EVENT_LEFT_MOUSE_DRAGGED, CG_MOUSE_BUTTON_LEFT),
				MouseButton::Right => (CG_EVENT_RIGHT_MOUSE_DRAGGED, CG_MOUSE_BUTTON_RIGHT),
			};
			post_mouse_event(source, event_type, cg_button, point, click_count, 1.0_f64);
		}
		PointerAction::ButtonUp {
			button,
			point,
			click_count,
		} => {
			let (event_type, cg_button) = match button {
				MouseButton::Left => (CG_EVENT_LEFT_MOUSE_UP, CG_MOUSE_BUTTON_LEFT),
				MouseButton::Right => (CG_EVENT_RIGHT_MOUSE_UP, CG_MOUSE_BUTTON_RIGHT),
			};
			post_mouse_event(source, event_type, cg_button, point, click_count, 0.0_f64);
		}
	}
}

fn find_touch_display(vendor_id: u32, model_id: u32) -> Option<CgDirectDisplayId> {
	let mut displays = [0_u32; MAX_ONLINE_DISPLAYS];
	let mut count = 0_u32;
	// SAFETY: Writes at most `MAX_ONLINE_DISPLAYS` online display IDs into `displays`.
	let status = unsafe {
		CGGetOnlineDisplayList(
			u32::try_from(MAX_ONLINE_DISPLAYS).unwrap_or(16_u32),
			displays.as_mut_ptr(),
			&raw mut count,
		)
	};
	if status != 0_i32 {
		return None;
	}
	let valid_len = usize::try_from(count)
		.unwrap_or(0_usize)
		.min(MAX_ONLINE_DISPLAYS);
	let active = displays.get(..valid_len)?;
	for &display_id in active {
		// SAFETY: Queries immutable CoreGraphics EDID vendor number.
		let found_vendor = unsafe { CGDisplayVendorNumber(display_id) };
		// SAFETY: Queries immutable CoreGraphics EDID model number.
		let found_model = unsafe { CGDisplayModelNumber(display_id) };
		if found_vendor == vendor_id && found_model == model_id {
			return Some(display_id);
		}
	}
	let mut external_candidate = None;
	for &display_id in active {
		// SAFETY: Queries whether display is built-in.
		let is_builtin = unsafe { CGDisplayIsBuiltin(display_id) } != 0_u32;
		if !is_builtin {
			if external_candidate.is_some() {
				return None;
			}
			external_candidate = Some(display_id);
		}
	}
	external_candidate
}

#[cold]
#[inline(never)]
fn focus_window_under(point: ScreenPoint) {
	let options = CG_WINDOW_LIST_ON_SCREEN_ONLY | CG_WINDOW_LIST_EXCLUDE_DESKTOP;
	// SAFETY: Returns an owned CFArray of window info dictionaries.
	let list_raw = unsafe { CGWindowListCopyWindowInfo(options, 0_u32) };
	let Some(list) = CfOwned::new(list_raw) else {
		return;
	};
	let Some(ax_frontmost) = cf_string(b"AXFrontmost") else {
		return;
	};
	// SAFETY: Reads array length of valid CFArray.
	let count = unsafe { CFArrayGetCount(list.as_ptr()) };
	let target_x = f64::from(point.horiz);
	let target_y = f64::from(point.vert);

	let mut idx = 0_isize;
	while idx < count {
		// SAFETY: `0 <= idx < count` for the owned CFArray.
		let entry = unsafe { CFArrayGetValueAtIndex(list.as_ptr(), idx) };
		if let Some(pid) = window_pid_at(entry, target_x, target_y) {
			// SAFETY: Creates an owned AXUIElement for the owning PID.
			let app = unsafe { AXUIElementCreateApplication(pid) };
			if let Some(app_guard) = CfOwned::new(app.cast_const()) {
				// SAFETY: Brings the target application frontmost using valid CF handles.
				let _status = unsafe {
					AXUIElementSetAttributeValue(
						app_guard.as_ptr().cast_mut(),
						ax_frontmost.as_ptr(),
						kCFBooleanTrue,
					)
				};
			}
			return;
		}
		idx = idx.saturating_add(1_isize);
	}
}

extern "C" fn handle_signal(_sig: i32) {
	STOP_REQUESTED.store(true, Ordering::Relaxed);
}

fn is_accessibility_trusted() -> bool {
	// SAFETY: Pure query against macOS TCC Accessibility trust state.
	unsafe { AXIsProcessTrusted() != 0_u8 }
}

unsafe extern "C" fn on_device_matched(
	context: *mut c_void, _result: i32, _sender: *mut c_void, device: IoHidDeviceRef,
) {
	if context.is_null() || device.is_null() {
		return;
	}
	// SAFETY: `context` points to the live stack `DriverState` inside `run`.
	let state = unsafe { &mut *context.cast::<DriverState>() };
	state.device = device;
	state.refresh_display_topology();
	state.apply_device_config();
	// SAFETY: Registers report buffer inside `state` which outlives the run loop.
	unsafe {
		IOHIDDeviceRegisterInputReportCallback(
			device,
			state.report_buf.as_mut_ptr(),
			isize::try_from(GESTURE_REPORT_LEN).unwrap_or(64_isize),
			on_input_report,
			context,
		);
	}
}

unsafe extern "C" fn on_device_removed(
	context: *mut c_void, _result: i32, _sender: *mut c_void, device: IoHidDeviceRef,
) {
	if context.is_null() {
		return;
	}
	// SAFETY: `context` points to the live stack `DriverState` inside `run`.
	let state = unsafe { &mut *context.cast::<DriverState>() };
	if state.device == device {
		state.device = ptr::null_mut();
		state.release_held_button();
	}
}

unsafe extern "C" fn on_display_reconfigured(
	_display: CgDirectDisplayId, flags: u32, user_info: *mut c_void,
) {
	if user_info.is_null() || (flags & CG_DISPLAY_BEGIN_CONFIG_FLAG) != 0_u32 {
		return;
	}
	// SAFETY: `user_info` points to the live stack `DriverState` inside `run`.
	let state = unsafe { &mut *user_info.cast::<DriverState>() };
	state.refresh_display_topology();
}

unsafe extern "C" fn on_housekeeping_tick(_timer: CfRunLoopTimerRef, info: *mut c_void) {
	if STOP_REQUESTED.load(Ordering::Relaxed) {
		// SAFETY: Fetches the current thread's active run loop.
		let current = unsafe { CFRunLoopGetCurrent() };
		// SAFETY: Stops the active run loop from the run loop thread itself.
		unsafe { CFRunLoopStop(current) };
		return;
	}
	if info.is_null() {
		return;
	}
	// SAFETY: `info` points to the live stack `DriverState` inside `run`.
	let state = unsafe { &mut *info.cast::<DriverState>() };
	let now_trusted = is_accessibility_trusted();
	if now_trusted != state.trusted {
		state.apply_device_config();
	}
}

unsafe extern "C" fn on_input_report(
	context: *mut c_void, _result: i32, _sender: *mut c_void, _report_type: u32, _report_id: u32,
	report: *mut u8, report_length: isize,
) {
	if context.is_null() || report.is_null() || report_length <= 0_isize {
		return;
	}
	let Ok(len) = usize::try_from(report_length) else {
		return;
	};
	// SAFETY: `context` points to the live stack `DriverState` inside `run`.
	let state = unsafe { &mut *context.cast::<DriverState>() };
	// SAFETY: `report` points to `len` valid input bytes provided by IOKit for this callback.
	let bytes = unsafe { slice::from_raw_parts(report.cast_const(), len) };
	state.handle_input_report(bytes);
}

fn post_mouse_event(
	source: CgEventSourceRef, event_type: u32, button: u32, point: ScreenPoint, click_count: u8,
	pressure: f64,
) {
	let cg_point = CgPoint {
		horiz: f64::from(point.horiz),
		vert: f64::from(point.vert),
	};
	// SAFETY: `source` is either a live cached CGEventSourceRef or null (accepted by CoreGraphics).
	let event_raw = unsafe { CGEventCreateMouseEvent(source, event_type, cg_point, button) };
	let Some(event) = CfOwned::new(event_raw.cast_const()) else {
		return;
	};
	let event_ptr = event.as_ptr().cast_mut();
	// SAFETY: `event_ptr` is a valid CGEventRef.
	unsafe { CGEventSetDoubleValueField(event_ptr, CG_MOUSE_EVENT_PRESSURE, pressure) };
	if click_count > 0_u8 {
		// SAFETY: `event_ptr` is a valid CGEventRef.
		unsafe {
			CGEventSetIntegerValueField(
				event_ptr,
				CG_MOUSE_EVENT_CLICK_STATE,
				i64::from(click_count),
			);
		}
	}
	// SAFETY: Posts the valid CGEventRef to the session event tap.
	unsafe { CGEventPost(CG_SESSION_EVENT_TAP, event_ptr) };
}

fn query_display_topology(
	vendor_id: u32, model_id: u32,
) -> (Option<DisplayTopology>, Rotation) {
	let Some(touch_id) = find_touch_display(vendor_id, model_id) else {
		return (None, Rotation::Deg0);
	};
	// SAFETY: Queries immutable CoreGraphics display rotation.
	let rotation_deg = unsafe { CGDisplayRotation(touch_id) };
	// SAFETY: Queries software mirror membership.
	let software_mirror = unsafe { CGDisplayIsInMirrorSet(touch_id) } != 0_u32;
	// SAFETY: Queries hardware mirror membership.
	let hardware_mirror = unsafe { CGDisplayIsInHWMirrorSet(touch_id) } != 0_u32;
	let is_mirrored = software_mirror || hardware_mirror;
	// SAFETY: Queries display bounds in global coordinates.
	let touch_bounds = unsafe { CGDisplayBounds(touch_id) };
	// SAFETY: Queries main display identifier.
	let main_id = unsafe { CGMainDisplayID() };
	// SAFETY: Queries main display bounds in global coordinates.
	let main_bounds = unsafe { CGDisplayBounds(main_id) };

	let rotation = if rotation_deg.is_finite() {
		Rotation::from_degrees(round_f64_to_i32(rotation_deg))
	} else {
		Rotation::Deg0
	};

	if is_mirrored {
		let Some(main_rect) = cg_rect_to_display_rect(main_bounds) else {
			return (None, rotation);
		};
		let (native_w, native_h) =
			query_native_dimensions(touch_id).unwrap_or((main_rect.width, main_rect.height));
		return (
			Some(DisplayTopology::mirrored(
				main_rect,
				native_w,
				native_h,
				rotation,
			)),
			rotation,
		);
	}

	let Some(touch_rect) = cg_rect_to_display_rect(touch_bounds) else {
		return (None, rotation);
	};
	(Some(DisplayTopology::Extended { touch_rect }), rotation)
}

fn query_native_dimensions(display_id: CgDirectDisplayId) -> Option<(u32, u32)> {
	// SAFETY: Returns an owned CFArray of CGDisplayModeRef values.
	let modes_raw = unsafe { CGDisplayCopyAllDisplayModes(display_id, ptr::null()) };
	let modes = CfOwned::new(modes_raw)?;
	// SAFETY: Reads count of valid CFArray.
	let count = unsafe { CFArrayGetCount(modes.as_ptr()) };
	let mut max_w = 0_u32;
	let mut max_h = 0_u32;
	let mut idx = 0_isize;
	while idx < count {
		// SAFETY: `0 <= idx < count` for the owned CFArray.
		let mode = unsafe { CFArrayGetValueAtIndex(modes.as_ptr(), idx) };
		if !mode.is_null() {
			// SAFETY: `mode` is a valid CGDisplayModeRef element.
			let mode_w = unsafe { CGDisplayModeGetWidth(mode) };
			// SAFETY: `mode` is a valid CGDisplayModeRef element.
			let mode_h = unsafe { CGDisplayModeGetHeight(mode) };
			if let (Ok(width_u32), Ok(height_u32)) = (u32::try_from(mode_w), u32::try_from(mode_h))
				&& width_u32 >= max_w
				&& height_u32 >= max_h
			{
				max_w = width_u32;
				max_h = height_u32;
			}
		}
		idx = idx.saturating_add(1_isize);
	}
	let rect = DisplayRect::try_new(0_i32, 0_i32, max_w, max_h)?;
	Some((rect.width, rect.height))
}

#[expect(
	clippy::cast_possible_truncation,
	reason = "Caller verifies finite display coordinates bounded by DisplayRect::try_new"
)]
const fn round_f64_to_i32(val: f64) -> i32 {
	if val >= 0.0_f64 {
		(val + 0.5_f64) as i32
	} else {
		(val - 0.5_f64) as i32
	}
}

#[expect(
	clippy::cast_possible_truncation,
	clippy::cast_sign_loss,
	reason = "Caller verifies finite non-negative display span bounded by DisplayRect::try_new"
)]
const fn round_f64_to_u32(val: f64) -> u32 {
	(val + 0.5_f64) as u32
}

/// Runs the headless `macOS` HID touch driver until terminated by `SIGINT` or `SIGTERM`.
///
/// # Errors
///
/// Returns a static diagnostic byte slice if `IOKit` HID initialization fails.
pub(crate) fn run(config: DriverConfig) -> Result<(), &'static [u8]> {
	STOP_REQUESTED.store(false, Ordering::Relaxed);
	// SAFETY: `handle_signal` only executes an async-signal-safe atomic store.
	let _prev_int = unsafe { signal(POSIX_SIGINT, handle_signal) };
	// SAFETY: `handle_signal` only executes an async-signal-safe atomic store.
	let _prev_term = unsafe { signal(POSIX_SIGTERM, handle_signal) };

	let mut state = DriverState::new(config);
	state.refresh_display_topology();
	let state_ptr = (&raw mut state).cast::<c_void>();

	// SAFETY: Allocates an IOHIDManager using the default CoreFoundation allocator.
	let manager = unsafe { IOHIDManagerCreate(kCFAllocatorDefault, 0_u32) };
	if manager.is_null() {
		return Err(b"IOHIDManagerCreate returned null");
	}
	let Some(_manager_guard) = CfOwned::new(manager.cast_const()) else {
		return Err(b"IOHIDManagerCreate returned null");
	};

	let matching =
		create_matching_dict().ok_or(b"failed to build HID matching dictionary".as_slice())?;

	// SAFETY: Applies the valid matching CFDictionary to `manager`.
	unsafe { IOHIDManagerSetDeviceMatching(manager, matching.as_ptr()) };
	// SAFETY: Registers device match callback with live stack `state_ptr`.
	unsafe { IOHIDManagerRegisterDeviceMatchingCallback(manager, on_device_matched, state_ptr) };
	// SAFETY: Registers device removal callback with live stack `state_ptr`.
	unsafe { IOHIDManagerRegisterDeviceRemovalCallback(manager, on_device_removed, state_ptr) };
	// SAFETY: Retrieves current thread run loop.
	let run_loop = unsafe { CFRunLoopGetCurrent() };
	// SAFETY: Schedules `manager` on `run_loop` in default mode.
	unsafe { IOHIDManagerScheduleWithRunLoop(manager, run_loop, kCFRunLoopDefaultMode) };

	// SAFETY: Opens the configured HID manager.
	let open_status = unsafe { IOHIDManagerOpen(manager, 0_u32) };
	if open_status != 0_i32 {
		return Err(b"IOHIDManagerOpen failed");
	}

	// SAFETY: Registers display reconfiguration callback for live geometry/rotation updates.
	let reconfig_registered =
		unsafe { CGDisplayRegisterReconfigurationCallback(on_display_reconfigured, state_ptr) }
			== 0_i32;

	let mut timer_ctx = CfRunLoopTimerContext {
		version: 0_isize,
		info: state_ptr,
		retain: None,
		release: None,
		copy_description: None,
	};
	// SAFETY: Creates a 250ms housekeeping timer checking stop signals and Accessibility state.
	let timer = unsafe {
		CFRunLoopTimerCreate(
			kCFAllocatorDefault,
			0.0_f64,
			0.25_f64,
			0_usize,
			0_isize,
			on_housekeeping_tick,
			&raw mut timer_ctx,
		)
	};
	let timer_guard = CfOwned::new(timer.cast_const());
	if !timer.is_null() {
		// SAFETY: Attaches the valid timer to `run_loop`.
		unsafe { CFRunLoopAddTimer(run_loop, timer, kCFRunLoopDefaultMode) };
	}

	// SAFETY: Blocks until `CFRunLoopStop` is called from `on_housekeeping_tick`.
	unsafe { CFRunLoopRun() };

	if !timer.is_null() {
		// SAFETY: Invalidates the timer before `state` leaves scope.
		unsafe { CFRunLoopTimerInvalidate(timer) };
	}
	drop(timer_guard);

	if reconfig_registered {
		// SAFETY: Unregisters the display reconfiguration callback before `state` leaves scope.
		let _remove_status =
			unsafe { CGDisplayRemoveReconfigurationCallback(on_display_reconfigured, state_ptr) };
	}

	state.release_held_button();
	if !state.device.is_null() {
		send_mode_report(state.device, InputMode::StandardHid);
	}
	// SAFETY: Closes the HID manager cleanly before releasing it.
	let _close_status = unsafe { IOHIDManagerClose(manager, 0_u32) };
	Ok(())
}

fn send_gesture_report(device: IoHidDeviceRef, params: GestureParams) {
	let report = encode_gesture_report(params);
	// SAFETY: Sends the 64-byte feature report `0x1C` to the matched HID device.
	let status = unsafe {
		IOHIDDeviceSetReport(
			device,
			IO_HID_REPORT_TYPE_FEATURE,
			isize::from(GESTURE_REPORT_ID),
			report.as_ptr(),
			isize::try_from(report.len()).unwrap_or(64_isize),
		)
	};
	if status != 0_i32 {
		write_stderr(b"jimisights: failed to send gesture parameters\n");
	}
}

fn send_mode_report(device: IoHidDeviceRef, mode: InputMode) {
	let report = encode_mode_report(mode);
	// SAFETY: Sends the 3-byte feature report `0x21` to the matched HID device.
	let status = unsafe {
		IOHIDDeviceSetReport(
			device,
			IO_HID_REPORT_TYPE_FEATURE,
			isize::from(MODE_REPORT_ID),
			report.as_ptr(),
			isize::try_from(report.len()).unwrap_or(3_isize),
		)
	};
	if status != 0_i32 {
		write_stderr(b"jimisights: failed to switch input mode\n");
	}
}

fn window_pid_at(entry: CfDictionaryRef, target_x: f64, target_y: f64) -> Option<i32> {
	if entry.is_null() {
		return None;
	}
	// SAFETY: Looks up standard CoreGraphics window bounds dictionary key.
	let bounds_dict = unsafe { CFDictionaryGetValue(entry, kCGWindowBounds) };
	if bounds_dict.is_null() {
		return None;
	}
	let mut rect = CgRect {
		origin: CgPoint {
			horiz: 0.0_f64,
			vert: 0.0_f64,
		},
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
	let inside = target_x >= rect.origin.horiz
		&& target_x <= rect.origin.horiz + rect.size.width
		&& target_y >= rect.origin.vert
		&& target_y <= rect.origin.vert + rect.size.height;
	if !inside {
		return None;
	}
	// SAFETY: Looks up the integer PID owning this window.
	let pid_num = unsafe { CFDictionaryGetValue(entry, kCGWindowOwnerPID) };
	if pid_num.is_null() {
		return None;
	}
	let mut pid = 0_i32;
	// SAFETY: Extracts an `i32` PID from the CFNumber.
	let got_pid =
		unsafe { CFNumberGetValue(pid_num, CF_NUMBER_SINT32_TYPE, ptr::from_mut(&mut pid).cast()) };
	if got_pid == 0_u8 || pid <= 0_i32 {
		return None;
	}
	Some(pid)
}
