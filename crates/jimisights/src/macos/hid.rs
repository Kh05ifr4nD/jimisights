#[expect(unsafe_code, reason = "IOKit HID manager and device bindings")]
#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
	fn IOHIDDeviceGetProperty(device: DeviceRef, key: cf::StringRef) -> cf::TypeRef;
	fn IOHIDDeviceSetReport(
		device: DeviceRef, report_type: u32, report_id: isize, report: *const u8,
		report_length: isize,
	) -> i32;
	fn IOHIDManagerClose(manager: ManagerRef, options: u32) -> i32;
	fn IOHIDManagerCopyDevices(manager: ManagerRef) -> cf::SetRef;
	fn IOHIDManagerCreate(allocator: cf::AllocatorRef, options: u32) -> ManagerRef;
	fn IOHIDManagerOpen(manager: ManagerRef, options: u32) -> i32;
	fn IOHIDManagerRegisterDeviceMatchingCallback(
		manager: ManagerRef, callback: Option<DeviceCallback>, context: *mut c_void,
	);
	fn IOHIDManagerRegisterDeviceRemovalCallback(
		manager: ManagerRef, callback: Option<DeviceCallback>, context: *mut c_void,
	);
	fn IOHIDManagerRegisterInputReportCallback(
		manager: ManagerRef, callback: Option<ReportCallback>, context: *mut c_void,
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

use jimisights_core::driver::ConfigReport;
use jimisights_core::protocol::{
	GESTURE_REPORT_ID, GestureParams, HID_DIGITIZER_USAGE_PAGE, HID_INPUT_REPORT_LEN_MAX,
	HID_PRODUCT_ID, HID_VENDOR_ID, InputMode, MODE_REPORT_ID, TOUCH_REPORT_LEN,
	encode_gesture_report, encode_mode_report,
};

use super::cf;
use crate::log_error;

const REPORT_TYPE_FEATURE: u32 = 2_u32;

pub(super) type DeviceCallback = unsafe extern "C" fn(*mut c_void, i32, *mut c_void, DeviceRef);
pub(super) type DeviceRef = *mut c_void;

pub(super) struct HidSession {
	manager: cf::Owned,
	run_loop: cf::RunLoopRef,
	context: *mut c_void,
	opened: bool,
}

impl HidSession {
	pub(super) const fn manager_ptr(&self) -> ManagerRef {
		self.manager.as_mut_ptr()
	}

	#[expect(unsafe_code, reason = "Creates, schedules, and opens IOHIDManager")]
	pub(super) fn open(
		run_loop: cf::RunLoopRef, on_match: DeviceCallback, on_remove: DeviceCallback,
		on_report: ReportCallback, context: *mut c_void,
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
		// SAFETY: Registers manager-level input report callback with live context pointer.
		unsafe { IOHIDManagerRegisterInputReportCallback(mgr, Some(on_report), context) };
		let mode = cf::run_loop_default_mode();
		// SAFETY: Schedules `mgr` on `run_loop` in default mode.
		unsafe { IOHIDManagerScheduleWithRunLoop(mgr, run_loop, mode) };
		let mut session = Self {
			manager,
			run_loop,
			context,
			opened: false,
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
	#[expect(
		unsafe_code,
		reason = "Symmetrically clears IOHIDManager callbacks, unschedules, and closes cleanly"
	)]
	fn drop(&mut self) {
		let mgr = self.manager.as_mut_ptr();
		// SAFETY: Symmetrically unregisters manager input report callback using original `context`.
		unsafe { IOHIDManagerRegisterInputReportCallback(mgr, None, self.context) };
		// SAFETY: Symmetrically unregisters device matching callback using original `context`.
		unsafe { IOHIDManagerRegisterDeviceMatchingCallback(mgr, None, self.context) };
		// SAFETY: Symmetrically unregisters device removal callback using original `context`.
		unsafe { IOHIDManagerRegisterDeviceRemovalCallback(mgr, None, self.context) };
		let mode = cf::run_loop_default_mode();
		// SAFETY: Unschedules HID manager from `self.run_loop` prior to close/release.
		unsafe { IOHIDManagerUnscheduleFromRunLoop(mgr, self.run_loop, mode) };
		if self.opened {
			// SAFETY: Closes the open HID manager before `self.manager` invokes `CFRelease`.
			let _status = unsafe { IOHIDManagerClose(mgr, 0_u32) };
		}
	}
}

pub(super) type ManagerRef = *mut c_void;
pub(super) type ReportCallback =
	unsafe extern "C" fn(*mut c_void, i32, *mut c_void, u32, u32, *mut u8, isize);

pub(super) enum ScannedDevices {
	Ambiguous,
	Empty,
	Sole(cf::Owned),
}

#[expect(
	unsafe_code,
	reason = "Copies authoritative CFSet of currently matched HID devices"
)]
fn copy_devices(manager: ManagerRef) -> Option<cf::Owned> {
	if manager.is_null() {
		return None;
	}
	// SAFETY: `manager` is a live `IOHIDManagerRef`; returns an owned `CFSetRef` or null.
	cf::Owned::new(unsafe { IOHIDManagerCopyDevices(manager) })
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

#[expect(
	unsafe_code,
	reason = "Queries kIOHIDMaxInputReportSizeKey from IOHIDDevice"
)]
fn device_report_size_ok(device: DeviceRef) -> bool {
	if device.is_null() {
		return false;
	}
	let Some(key) = cf::string(b"MaxInputReportSize") else {
		return false;
	};
	// SAFETY: Queries borrowed property from valid matched IOHIDDeviceRef.
	let prop = unsafe { IOHIDDeviceGetProperty(device, key.as_ptr()) };
	let Some(max_size) = cf::number_read_i32(prop) else {
		return false;
	};
	let Ok(size_usize) = usize::try_from(max_size) else {
		return false;
	};
	(TOUCH_REPORT_LEN..=HID_INPUT_REPORT_LEN_MAX).contains(&size_usize)
}

#[cold]
#[inline(never)]
pub(super) fn scan_devices(manager: ManagerRef, failed_open: *const c_void) -> ScannedDevices {
	let Some(set) = copy_devices(manager) else {
		return ScannedDevices::Empty;
	};
	let count = cf::set_count(&set);
	if count <= 0_isize {
		return ScannedDevices::Empty;
	}
	if count >= 2_isize {
		return ScannedDevices::Ambiguous;
	}
	let mut sole_raw: cf::TypeRef = ptr::null();
	cf::set_apply(&set, |dev| {
		if sole_raw.is_null() {
			sole_raw = dev;
		}
	});
	if sole_raw.is_null()
		|| sole_raw == failed_open
		|| !device_report_size_ok(sole_raw.cast_mut())
	{
		return ScannedDevices::Empty;
	}
	cf::Owned::retain(sole_raw).map_or(ScannedDevices::Empty, ScannedDevices::Sole)
}

pub(super) fn send_config_report(device: DeviceRef, report: ConfigReport) -> bool {
	match report {
		ConfigReport::Mode(mode) => send_mode_report(device, mode),
		ConfigReport::Gesture(params) => send_gesture_report(device, params),
	}
}

#[cold]
#[inline(never)]
#[expect(unsafe_code, reason = "Sends HID feature report over IOKit HID")]
fn send_feature_report(
	device: DeviceRef, report_id: u8, bytes: &[u8], error_msg: &[u8],
) -> bool {
	if device.is_null() {
		return false;
	}
	let Ok(len) = isize::try_from(bytes.len()) else {
		return false;
	};
	// SAFETY: `bytes.as_ptr()` is valid for `len` bytes for the feature report write.
	let status = unsafe {
		IOHIDDeviceSetReport(
			device,
			REPORT_TYPE_FEATURE,
			isize::from(report_id),
			bytes.as_ptr(),
			len,
		)
	};
	if status != 0_i32 {
		log_error(error_msg);
		return false;
	}
	true
}

fn send_gesture_report(device: DeviceRef, params: GestureParams) -> bool {
	let report = encode_gesture_report(params);
	send_feature_report(
		device,
		GESTURE_REPORT_ID,
		&report,
		b"failed to send gesture parameters",
	)
}

fn send_mode_report(device: DeviceRef, mode: InputMode) -> bool {
	let report = encode_mode_report(mode);
	send_feature_report(device, MODE_REPORT_ID, &report, b"failed to switch input mode")
}
