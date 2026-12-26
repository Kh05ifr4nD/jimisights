#[expect(unsafe_code, reason = "IOKit power management notification bindings")]
#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
	fn IOAllowPowerChange(kernel_port: u32, notification_id: isize) -> i32;
	fn IODeregisterForSystemPower(notifier: *mut u32) -> i32;
	fn IONotificationPortDestroy(notify: NotificationPortRef);
	fn IONotificationPortGetRunLoopSource(notify: NotificationPortRef) -> cf::RunLoopSourceRef;
	fn IORegisterForSystemPower(
		refcon: *mut c_void, port_ref: *mut NotificationPortRef, callback: ServiceInterestCallback,
		notifier: *mut u32,
	) -> u32;
	fn IOServiceClose(connect: u32) -> i32;
}

use core::ffi::c_void;
use core::ptr;

use super::cf;

pub(super) const MSG_CAN_SYSTEM_SLEEP: u32 = 0xE000_0270_u32;
pub(super) const MSG_SYSTEM_HAS_POWERED_ON: u32 = 0xE000_0300_u32;
pub(super) const MSG_SYSTEM_WILL_SLEEP: u32 = 0xE000_0280_u32;

type NotificationPortRef = *mut c_void;

pub(super) struct PowerWatcher {
	root_port: u32,
	notify_port: NotificationPortRef,
	notifier: u32,
	run_loop: cf::RunLoopRef,
}

impl PowerWatcher {
	#[expect(
		unsafe_code,
		reason = "Registers IOKit root power domain sleep/wake notifications with full rollback"
	)]
	pub(super) fn register(
		run_loop: cf::RunLoopRef, callback: ServiceInterestCallback, refcon: *mut c_void,
	) -> Option<Self> {
		let mut notify_port: NotificationPortRef = ptr::null_mut();
		let mut notifier = 0_u32;
		// SAFETY: Registers power notifications using live stack pointers for output handles.
		let root_port = unsafe {
			IORegisterForSystemPower(refcon, &raw mut notify_port, callback, &raw mut notifier)
		};
		if root_port != 0_u32 && !notify_port.is_null() && notifier != 0_u32 {
			// SAFETY: Retrieves borrowed CFRunLoopSourceRef for `notify_port`.
			let source = unsafe { IONotificationPortGetRunLoopSource(notify_port) };
			if !source.is_null() {
				cf::run_loop_add_source(run_loop, source);
				return Some(Self {
					root_port,
					notify_port,
					notifier,
					run_loop,
				});
			}
		}
		if notifier != 0_u32 {
			// SAFETY: Deregisters notifier handle on registration failure (Apple QA1340 step 1).
			let _dereg_status = unsafe { IODeregisterForSystemPower(&raw mut notifier) };
		}
		if root_port != 0_u32 {
			// SAFETY: Closes root power domain connection on failure (Apple QA1340 step 2).
			let _close_status = unsafe { IOServiceClose(root_port) };
		}
		if !notify_port.is_null() {
			// SAFETY: Destroys notification port after deregistration and close (Apple QA1340 step 3).
			unsafe { IONotificationPortDestroy(notify_port) };
		}
		None
	}

	pub(super) const fn root_port(&self) -> u32 {
		self.root_port
	}
}

impl Drop for PowerWatcher {
	#[expect(
		unsafe_code,
		reason = "Tears down IOKit power notifications in Apple QA1340 order"
	)]
	fn drop(&mut self) {
		// SAFETY: Retrieves borrowed CFRunLoopSourceRef for removal before destruction.
		let source = unsafe { IONotificationPortGetRunLoopSource(self.notify_port) };
		cf::run_loop_remove_source(self.run_loop, source);
		// SAFETY: Deregisters root power domain notifier handle.
		let _dereg_status = unsafe { IODeregisterForSystemPower(&raw mut self.notifier) };
		// SAFETY: Closes root power domain IOService connection.
		let _close_status = unsafe { IOServiceClose(self.root_port) };
		// SAFETY: Destroys the IOKit notification port after source removal and deregistration.
		unsafe { IONotificationPortDestroy(self.notify_port) };
	}
}

pub(super) type ServiceInterestCallback =
	unsafe extern "C" fn(*mut c_void, u32, u32, *mut c_void);

#[expect(
	unsafe_code,
	reason = "Acknowledges pending IOKit system sleep transition"
)]
pub(super) fn allow_power_change(root_port: u32, notification_id: isize) {
	if root_port == 0_u32 {
		return;
	}
	// SAFETY: Passes valid root power port and kernel notification ID from callback.
	let _status = unsafe { IOAllowPowerChange(root_port, notification_id) };
}
