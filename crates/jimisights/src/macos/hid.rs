//! `IOKit` HID manager lifecycle, multi-device callback guarding, and feature report transport.

#[expect(unsafe_code, reason = "IOKit HID manager and device bindings")]
#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
	fn IOHIDDeviceGetProperty(device: DeviceRef, key: cf::StringRef) -> cf::TypeRef;
	fn IOHIDDeviceRegisterInputReportCallback(
		device: DeviceRef, report: *mut u8, report_length: isize, callback: Option<ReportCallback>,
		context: *mut c_void,
	);
	fn IOHIDDeviceSetReport(
		device: DeviceRef, report_type: u32, report_id: isize, report: *const u8,
		report_length: isize,
	) -> i32;
	fn IOHIDManagerClose(manager: ManagerRef, options: u32) -> i32;
	fn IOHIDManagerCreate(allocator: cf::AllocatorRef, options: u32) -> ManagerRef;
	fn IOHIDManagerOpen(manager: ManagerRef, options: u32) -> i32;
	fn IOHIDManagerRegisterDeviceMatchingCallback(
		manager: ManagerRef, callback: Option<DeviceCallback>, context: *mut c_void,
	);
	fn IOHIDManagerRegisterDeviceRemovalCallback(
		manager: ManagerRef, callback: Option<DeviceCallback>, context: *mut c_void,
	);
	fn IOHIDManagerScheduleWithRunLoop(
		manager: ManagerRef, run_loop: cf::RunLoopRef, run_loop_mode: cf::StringRef,
	);
	fn IOHIDManagerSetDeviceMatching(manager: ManagerRef, matching: cf::DictionaryRef);
	fn IOHIDManagerUnscheduleFromRunLoop(
		manager: ManagerRef, run_loop: cf::RunLoopRef, run_loop_mode: cf::StringRef,
	);
}

use core::ffi::c_void;
use core::ptr;

use jimisights_core::protocol::{
	GESTURE_REPORT_ID, GestureParams, HID_DIGITIZER_USAGE_PAGE, HID_PRODUCT_ID, HID_VENDOR_ID,
	InputMode, MODE_REPORT_ID, encode_gesture_report, encode_mode_report,
};

use super::cf;
use crate::write_stderr;

pub(super) const HID_INPUT_BUF_LEN: usize = 128_usize;
const REPORT_TYPE_FEATURE: u32 = 2_u32;

pub(super) type DeviceCallback = unsafe extern "C" fn(*mut c_void, i32, *mut c_void, DeviceRef);
pub(super) type DeviceRef = *mut c_void;

pub(super) struct HidInputBuffer([u8; HID_INPUT_BUF_LEN]);

impl HidInputBuffer {
	pub(super) const fn as_mut_ptr(&mut self) -> *mut u8 {
		self.0.as_mut_ptr()
	}

	pub(super) const fn new() -> Self {
		Self([0_u8; HID_INPUT_BUF_LEN])
	}
}

pub(super) struct HidSession {
	manager: cf::Owned,
	run_loop: cf::RunLoopRef,
	opened: bool,
	unscheduled: bool,
}

impl HidSession {
	#[expect(
		unsafe_code,
		reason = "Clears IOHIDManager callbacks and unschedules from run loop"
	)]
	pub(super) fn clear_callbacks(&mut self) {
		if self.unscheduled {
			return;
		}
		self.unscheduled = true;
		let mgr = self.manager.as_mut_ptr();
		// SAFETY: Clears device matching callback before tearing down driver state.
		unsafe { IOHIDManagerRegisterDeviceMatchingCallback(mgr, None, ptr::null_mut()) };
		// SAFETY: Clears device removal callback before tearing down driver state.
		unsafe { IOHIDManagerRegisterDeviceRemovalCallback(mgr, None, ptr::null_mut()) };
		let mode = cf::run_loop_default_mode();
		// SAFETY: Unschedules HID manager from `self.run_loop` prior to close/release.
		unsafe { IOHIDManagerUnscheduleFromRunLoop(mgr, self.run_loop, mode) };
	}

	#[expect(unsafe_code, reason = "Creates, schedules, and opens IOHIDManager")]
	pub(super) fn open(
		run_loop: cf::RunLoopRef, on_match: DeviceCallback, on_remove: DeviceCallback,
		context: *mut c_void,
	) -> Result<Self, &'static [u8]> {
		let alloc = cf::allocator_default();
		// SAFETY: Allocates an owned IOHIDManager using the default CoreFoundation allocator.
		let raw = unsafe { IOHIDManagerCreate(alloc, 0_u32) };
		let manager =
			cf::Owned::new(raw.cast_const()).ok_or(b"IOHIDManagerCreate returned null".as_slice())?;
		let matching =
			create_matching_dict().ok_or(b"failed to build HID matching dictionary".as_slice())?;
		let mgr = manager.as_mut_ptr();
		// SAFETY: Applies the valid matching CFDictionary to `mgr`.
		unsafe { IOHIDManagerSetDeviceMatching(mgr, matching.as_ptr()) };
		// SAFETY: Registers device match callback with live context pointer.
		unsafe { IOHIDManagerRegisterDeviceMatchingCallback(mgr, Some(on_match), context) };
		// SAFETY: Registers device removal callback with live context pointer.
		unsafe { IOHIDManagerRegisterDeviceRemovalCallback(mgr, Some(on_remove), context) };
		let mode = cf::run_loop_default_mode();
		// SAFETY: Schedules `mgr` on `run_loop` in default mode.
		unsafe { IOHIDManagerScheduleWithRunLoop(mgr, run_loop, mode) };
		let mut session = Self {
			manager,
			run_loop,
			opened: false,
			unscheduled: false,
		};
		// SAFETY: Opens the configured HID manager; Drop cleans up on failure.
		let status = unsafe { IOHIDManagerOpen(mgr, 0_u32) };
		if status != 0_i32 {
			return Err(b"IOHIDManagerOpen failed");
		}
		session.opened = true;
		Ok(session)
	}
}

impl Drop for HidSession {
	#[expect(unsafe_code, reason = "Closes IOHIDManager cleanly during teardown")]
	fn drop(&mut self) {
		self.clear_callbacks();
		if self.opened {
			let mgr = self.manager.as_mut_ptr();
			// SAFETY: Closes the open HID manager before `self.manager` invokes `CFRelease`.
			let _status = unsafe { IOHIDManagerClose(mgr, 0_u32) };
		}
	}
}

type ManagerRef = *mut c_void;
pub(super) type ReportCallback =
	unsafe extern "C" fn(*mut c_void, i32, *mut c_void, u32, u32, *mut u8, isize);

#[expect(unsafe_code, reason = "Binds IOHIDDevice input report callback safely")]
pub(super) fn bind_device(
	current: &mut DeviceRef, next: DeviceRef, input_buf: *mut u8, callback: ReportCallback,
	context: *mut c_void,
) -> bool {
	if next.is_null() || input_buf.is_null() {
		return false;
	}
	if !validate_input_report_size(next) {
		write_stderr(b"jimisights: HID max input report size exceeds buffer\n");
		return false;
	}
	if !current.is_null() {
		unregister_input_callback(*current, input_buf);
	}
	*current = next;
	let (buf, ctx, cb) = (input_buf, context, Some(callback));
	let len = isize::try_from(HID_INPUT_BUF_LEN).unwrap_or(128_isize);
	// SAFETY: Registers disjoint `HidInputBuffer` outliving the run loop with `next`.
	unsafe { IOHIDDeviceRegisterInputReportCallback(next, buf, len, cb, ctx) };
	true
}

fn create_matching_dict() -> Option<cf::Owned> {
	let vendor_key = cf::string(b"VendorID")?;
	let product_key = cf::string(b"ProductID")?;
	let usage_key = cf::string(b"PrimaryUsagePage")?;
	let vendor_val = cf::number_i32(i32::from(HID_VENDOR_ID))?;
	let product_val = cf::number_i32(i32::from(HID_PRODUCT_ID))?;
	let usage_val = cf::number_i32(i32::from(HID_DIGITIZER_USAGE_PAGE))?;
	let keys = [vendor_key.as_ptr(), product_key.as_ptr(), usage_key.as_ptr()];
	let values = [vendor_val.as_ptr(), product_val.as_ptr(), usage_val.as_ptr()];
	cf::dictionary_create(&keys, &values)
}

#[cold]
#[inline(never)]
#[expect(
	unsafe_code,
	reason = "Sends 64-byte gesture feature report over IOKit HID"
)]
pub(super) fn send_gesture_report(device: DeviceRef, params: GestureParams) {
	if device.is_null() {
		return;
	}
	let report = encode_gesture_report(params);
	// SAFETY: Sends the 64-byte feature report `0x1C` to the matched HID device.
	let status = unsafe {
		IOHIDDeviceSetReport(
			device,
			REPORT_TYPE_FEATURE,
			isize::from(GESTURE_REPORT_ID),
			report.as_ptr(),
			isize::try_from(report.len()).unwrap_or(64_isize),
		)
	};
	if status != 0_i32 {
		write_stderr(b"jimisights: failed to send gesture parameters\n");
	}
}

#[cold]
#[inline(never)]
#[expect(
	unsafe_code,
	reason = "Sends 3-byte input mode feature report over IOKit HID"
)]
pub(super) fn send_mode_report(device: DeviceRef, mode: InputMode) {
	if device.is_null() {
		return;
	}
	let report = encode_mode_report(mode);
	// SAFETY: Sends the 3-byte feature report `0x21` to the matched HID device.
	let status = unsafe {
		IOHIDDeviceSetReport(
			device,
			REPORT_TYPE_FEATURE,
			isize::from(MODE_REPORT_ID),
			report.as_ptr(),
			isize::try_from(report.len()).unwrap_or(3_isize),
		)
	};
	if status != 0_i32 {
		write_stderr(b"jimisights: failed to switch input mode\n");
	}
}

pub(super) fn unbind_device(
	current: &mut DeviceRef, removed: DeviceRef, input_buf: *mut u8,
) -> bool {
	if !removed.is_null() {
		unregister_input_callback(removed, input_buf);
	}
	if *current == removed {
		*current = ptr::null_mut();
		return true;
	}
	false
}

#[expect(
	unsafe_code,
	reason = "Unregisters IOHIDDevice input report callback with NULL"
)]
fn unregister_input_callback(device: DeviceRef, input_buf: *mut u8) {
	if device.is_null() || input_buf.is_null() {
		return;
	}
	// SAFETY: Passing `None` unregisters the input report callback for `device` and `input_buf`.
	unsafe {
		IOHIDDeviceRegisterInputReportCallback(
			device,
			input_buf,
			isize::try_from(HID_INPUT_BUF_LEN).unwrap_or(128_isize),
			None,
			ptr::null_mut(),
		);
	}
}

#[expect(
	unsafe_code,
	reason = "Queries kIOHIDMaxInputReportSizeKey from IOHIDDevice"
)]
fn validate_input_report_size(device: DeviceRef) -> bool {
	let Some(key) = cf::string(b"MaxInputReportSize") else {
		return true;
	};
	// SAFETY: Queries borrowed property from valid matched IOHIDDeviceRef.
	let prop = unsafe { IOHIDDeviceGetProperty(device, key.as_ptr()) };
	let Some(max_size) = cf::number_read_i32(prop) else {
		return true;
	};
	let Ok(size_usize) = usize::try_from(max_size) else {
		return true;
	};
	size_usize.saturating_add(1_usize) <= HID_INPUT_BUF_LEN
}
