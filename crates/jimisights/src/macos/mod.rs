//! Event-driven `macOS` driver orchestrating HID input, displays, signals, trust, and power.

mod cf;
mod display;
mod event;
mod hid;
mod power;

#[expect(
	unsafe_code,
	reason = "libSystem dispatch, monotonic clock, and signal bindings"
)]
#[link(name = "System")]
unsafe extern "C" {
	static _dispatch_main_q: DispatchOpaque;
	static _dispatch_source_type_signal: DispatchOpaque;
	static _dispatch_source_type_timer: DispatchOpaque;

	fn dispatch_release(object: DispatchSourceRef);
	fn dispatch_resume(object: DispatchSourceRef);
	fn dispatch_set_context(object: DispatchSourceRef, context: *mut c_void);
	fn dispatch_source_cancel(source: DispatchSourceRef);
	fn dispatch_source_create(
		source_type: *const c_void, handle: usize, mask: usize, queue: DispatchQueueRef,
	) -> DispatchSourceRef;
	fn dispatch_source_set_event_handler_f(source: DispatchSourceRef, handler: DispatchFn);
	fn dispatch_source_set_timer(
		source: DispatchSourceRef, start: u64, interval: u64, leeway: u64,
	);
	fn dispatch_time(when: u64, delta: i64) -> u64;
	fn mach_continuous_time() -> u64;
	fn mach_timebase_info(info: *mut MachTimebaseInfo) -> i32;
	fn signal(sig: i32, handler: SigHandler) -> SigHandler;
}

use core::ffi::c_void;
use core::ptr;
use core::slice;

use jimisights_core::geometry::{DisplayTopology, map_touch_point};
use jimisights_core::pointer::StateMachine;
use jimisights_core::protocol::{InputMode, Rotation, TouchReport, decode_touch_report};

use crate::cli::Config;
use crate::write_stderr;

const ACCESSIBILITY_NOTIFICATION: &[u8] = b"com.apple.accessibility.api";
const DISPATCH_TIME_FOREVER: u64 = u64::MAX;
const DISPATCH_TIME_NOW: u64 = 0_u64;
const NS_PER_MS: u64 = 1_000_000_u64;
const POSIX_SIGNALS: [i32; 2] = [2_i32, 15_i32];
const SIG_ERR: SigHandler = ptr::without_provenance(usize::MAX);
const SIG_IGN: SigHandler = ptr::without_provenance(1_usize);
const TRUST_RECHECK_DELAY_NS: i64 = 150_000_000_i64;
const TRUST_RECHECK_LEEWAY_NS: u64 = 25_000_000_u64;

type DispatchFn = unsafe extern "C" fn(*mut c_void);

#[repr(C)]
struct DispatchOpaque {
	_byte: u8,
}

type DispatchQueueRef = *mut c_void;

struct DispatchSource(DispatchSourceRef);

impl DispatchSource {
	const fn as_ptr(&self) -> *const c_void {
		self.0.cast_const()
	}

	#[expect(
		unsafe_code,
		reason = "Creates and resumes a libdispatch source on main queue"
	)]
	fn create(
		source_type: *const c_void, handle: usize, handler: DispatchFn, context: *mut c_void,
		disarm_timer: bool,
	) -> Option<Self> {
		let queue = (&raw const _dispatch_main_q).cast_mut().cast();
		// SAFETY: Creates a suspended dispatch source targeting the main queue.
		let raw = unsafe { dispatch_source_create(source_type, handle, 0_usize, queue) };
		if raw.is_null() {
			return None;
		}
		if disarm_timer {
			// SAFETY: Leaves timer disarmed until explicitly armed on notification.
			unsafe {
				dispatch_source_set_timer(raw, DISPATCH_TIME_FOREVER, DISPATCH_TIME_FOREVER, 0_u64);
			}
		}
		if !context.is_null() {
			// SAFETY: Associates caller-managed live context pointer with `raw`.
			unsafe { dispatch_set_context(raw, context) };
		}
		// SAFETY: Registers C event handler on `raw`.
		unsafe { dispatch_source_set_event_handler_f(raw, handler) };
		// SAFETY: Resumes configured dispatch source.
		unsafe { dispatch_resume(raw) };
		Some(Self(raw))
	}
}

impl Drop for DispatchSource {
	#[expect(unsafe_code, reason = "Cancels and releases owned libdispatch source")]
	fn drop(&mut self) {
		// SAFETY: Cancels active libdispatch source prior to release.
		unsafe { dispatch_source_cancel(self.0) };
		// SAFETY: Releases owned libdispatch source.
		unsafe { dispatch_release(self.0) };
	}
}

type DispatchSourceRef = *mut c_void;

struct Driver {
	config: Config,
	topology: Option<DisplayTopology>,
	rotation: Rotation,
	device: hid::DeviceRef,
	input_buf: *mut u8,
	power_root_port: u32,
	dispatcher: event::EventDispatcher,
	trusted: bool,
	touch: StateMachine,
	time_numer: u64,
	time_denom_ms: u64,
}

impl Driver {
	fn apply_device_config(&mut self) {
		self.trusted = event::is_accessibility_trusted();
		if self.device.is_null() {
			return;
		}
		let mode = if self.trusted {
			InputMode::MacTouch
		} else {
			write_stderr(
				b"jimisights: accessibility permission not granted; running in standard HID fallback mode\n",
			);
			InputMode::StandardHid
		};
		hid::send_mode_report(self.device, mode);
		let mut params = self.config.gesture;
		params.rotation = self.rotation;
		hid::send_gesture_report(self.device, params);
	}

	fn handle_touch_report(&mut self, decoded: TouchReport) {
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
		self.dispatcher.dispatch(action);
	}

	#[expect(unsafe_code, reason = "Reads monotonic Apple Silicon hardware counter")]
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

	#[expect(unsafe_code, reason = "Queries Apple Silicon mach_timebase_info")]
	fn new(config: Config, input_buf: *mut u8) -> Self {
		let mut timebase = MachTimebaseInfo {
			numer: 1_u32,
			denom: 1_u32,
		};
		// SAFETY: Populates Apple timebase numerator and denominator.
		let status = unsafe { mach_timebase_info(&raw mut timebase) };
		let (numer, denom) = if status == 0_i32 && timebase.denom > 0_u32 {
			(u64::from(timebase.numer), u64::from(timebase.denom))
		} else {
			(1_u64, 1_u64)
		};
		Self {
			config,
			topology: None,
			rotation: Rotation::Deg0,
			device: ptr::null_mut(),
			input_buf,
			power_root_port: 0_u32,
			dispatcher: event::EventDispatcher::new(),
			trusted: event::is_accessibility_trusted(),
			touch: StateMachine::new(),
			time_numer: numer,
			time_denom_ms: denom.saturating_mul(NS_PER_MS),
		}
	}

	fn refresh_topology_cache(&mut self) {
		let (topology, rotation) = display::query_topology(
			self.config.display_vendor,
			self.config.display_model,
			self.config.explicit_display,
		);
		self.topology = topology;
		self.rotation = rotation;
	}

	fn release_held_button(&mut self) {
		let action = self.touch.reset_on_disconnect();
		self.dispatcher.dispatch(action);
	}
}

#[repr(C)]
struct MachTimebaseInfo {
	numer: u32,
	denom: u32,
}

type SigHandler = *const c_void;

struct SignalWatcher {
	sources: [Option<DispatchSource>; 2],
	previous: [SigHandler; 2],
}

impl SignalWatcher {
	#[expect(
		unsafe_code,
		reason = "Ignores SIGINT/SIGTERM and registers libdispatch sources"
	)]
	fn install() -> Self {
		let sig_type = (&raw const _dispatch_source_type_signal).cast();
		let mut previous = [SIG_ERR; 2];
		let mut sources = [None, None];
		for (idx, &sig) in POSIX_SIGNALS.iter().enumerate() {
			// SAFETY: Ignores default signal termination so libdispatch delivers it cleanly.
			let prev = unsafe { signal(sig, SIG_IGN) };
			if let Some(slot) = previous.get_mut(idx) {
				*slot = prev;
			}
			let handle = usize::try_from(sig).unwrap_or(0_usize);
			let src =
				DispatchSource::create(sig_type, handle, on_signal_dispatch, ptr::null_mut(), false);
			if let Some(slot) = sources.get_mut(idx) {
				*slot = src;
			}
		}
		Self {
			sources,
			previous,
		}
	}
}

impl Drop for SignalWatcher {
	#[expect(
		unsafe_code,
		reason = "Restores prior signal handlers after dropping sources"
	)]
	fn drop(&mut self) {
		for slot in &mut self.sources {
			*slot = None;
		}
		for (idx, &sig) in POSIX_SIGNALS.iter().enumerate() {
			if let Some(&prev) = self.previous.get(idx)
				&& prev != SIG_ERR
			{
				// SAFETY: Restores prior signal disposition on clean exit.
				let _ignored = unsafe { signal(sig, prev) };
			}
		}
	}
}

#[cold]
#[expect(
	unsafe_code,
	reason = "Arms one-shot libdispatch timer on Accessibility change"
)]
unsafe extern "C" fn on_accessibility_changed(
	_center: cf::NotificationCenterRef, observer: *mut c_void, _name: cf::StringRef,
	_object: *const c_void, _user_info: cf::DictionaryRef,
) {
	if observer.is_null() {
		return;
	}
	// SAFETY: Computes relative deadline 150ms from now.
	let deadline = unsafe { dispatch_time(DISPATCH_TIME_NOW, TRUST_RECHECK_DELAY_NS) };
	// SAFETY: Schedules single-shot fire on live `DispatchSource` passed as `observer`.
	unsafe {
		dispatch_source_set_timer(
			observer,
			deadline,
			DISPATCH_TIME_FOREVER,
			TRUST_RECHECK_LEEWAY_NS,
		);
	}
}

#[cold]
#[expect(unsafe_code, reason = "IOKit HID device match C callback")]
unsafe extern "C" fn on_device_matched(
	context: *mut c_void, _result: i32, _sender: *mut c_void, device: hid::DeviceRef,
) {
	if context.is_null() || device.is_null() {
		return;
	}
	// SAFETY: `context` points to the live stack `Driver` inside `run`.
	let driver = unsafe { &mut *context.cast::<Driver>() };
	driver.refresh_topology_cache();
	if hid::bind_device(
		&mut driver.device,
		device,
		driver.input_buf,
		on_input_report,
		context,
	) {
		driver.apply_device_config();
	}
}

#[cold]
#[expect(unsafe_code, reason = "IOKit HID device removal C callback")]
unsafe extern "C" fn on_device_removed(
	context: *mut c_void, _result: i32, _sender: *mut c_void, device: hid::DeviceRef,
) {
	if context.is_null() {
		return;
	}
	// SAFETY: `context` points to the live stack `Driver` inside `run`.
	let driver = unsafe { &mut *context.cast::<Driver>() };
	if hid::unbind_device(&mut driver.device, device, driver.input_buf) {
		driver.release_held_button();
	}
}

#[cold]
#[expect(unsafe_code, reason = "CoreGraphics display reconfiguration C callback")]
unsafe extern "C" fn on_display_reconfigured(
	_display: display::DirectDisplayId, flags: u32, user_info: *mut c_void,
) {
	if user_info.is_null() || (flags & display::BEGIN_CONFIG_FLAG) != 0_u32 {
		return;
	}
	// SAFETY: `user_info` points to the live stack `Driver` inside `run`.
	let driver = unsafe { &mut *user_info.cast::<Driver>() };
	driver.release_held_button();
	driver.refresh_topology_cache();
	if !driver.device.is_null() {
		let mut params = driver.config.gesture;
		params.rotation = driver.rotation;
		hid::send_gesture_report(driver.device, params);
	}
}

#[expect(unsafe_code, reason = "IOKit HID input report C callback")]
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
	// SAFETY: `report` points to `len` valid bytes in `HidInputBuffer`, disjoint from `Driver`.
	let bytes = unsafe { slice::from_raw_parts(report.cast_const(), len) };
	let Some(decoded) = decode_touch_report(bytes) else {
		return;
	};
	// SAFETY: `context` points to the live stack `Driver` inside `run`, disjoint from `bytes`.
	let driver = unsafe { &mut *context.cast::<Driver>() };
	driver.handle_touch_report(decoded);
}

#[cold]
#[expect(unsafe_code, reason = "IOKit root power domain C callback")]
unsafe extern "C" fn on_power_message(
	refcon: *mut c_void, _service: u32, message_type: u32, message_arg: *mut c_void,
) {
	if refcon.is_null() {
		return;
	}
	// SAFETY: `refcon` points to the live stack `Driver` inside `run`.
	let driver = unsafe { &mut *refcon.cast::<Driver>() };
	match message_type {
		power::MSG_CAN_SYSTEM_SLEEP => {
			power::allow_power_change(driver.power_root_port, message_arg);
		}
		power::MSG_SYSTEM_WILL_SLEEP => {
			driver.release_held_button();
			power::allow_power_change(driver.power_root_port, message_arg);
		}
		power::MSG_SYSTEM_HAS_POWERED_ON => {
			driver.refresh_topology_cache();
			driver.apply_device_config();
		}
		_ => {}
	}
}

#[cold]
#[expect(unsafe_code, reason = "libdispatch signal event handler")]
unsafe extern "C" fn on_signal_dispatch(_context: *mut c_void) {
	cf::run_loop_stop(cf::run_loop_main());
}

#[cold]
#[expect(unsafe_code, reason = "libdispatch trust recheck timer handler")]
unsafe extern "C" fn on_trust_recheck(context: *mut c_void) {
	if context.is_null() {
		return;
	}
	// SAFETY: `context` points to the live stack `Driver` inside `run`.
	let driver = unsafe { &mut *context.cast::<Driver>() };
	let now_trusted = event::is_accessibility_trusted();
	if now_trusted == driver.trusted {
		return;
	}
	if !now_trusted {
		driver.release_held_button();
	}
	driver.apply_device_config();
}

/// Runs the headless `macOS` HID touch driver until terminated by `SIGINT` or `SIGTERM`.
///
/// # Errors
///
/// Returns a static diagnostic byte slice if `IOKit` HID initialization fails.
#[expect(
	unsafe_code,
	reason = "Updates power_root_port via live driver_ptr without invalidating provenance"
)]
pub(crate) fn run(config: Config) -> Result<(), &'static [u8]> {
	let mut input_buf = hid::HidInputBuffer::new();
	let mut driver = Driver::new(config, input_buf.as_mut_ptr());
	driver.refresh_topology_cache();
	let driver_ptr = (&raw mut driver).cast::<c_void>();
	let run_loop = cf::run_loop_current();

	let mut hid_session =
		hid::HidSession::open(run_loop, on_device_matched, on_device_removed, driver_ptr)?;
	let signals = SignalWatcher::install();
	let timer_type = (&raw const _dispatch_source_type_timer).cast();
	let trust_timer =
		DispatchSource::create(timer_type, 0_usize, on_trust_recheck, driver_ptr, true);
	let trust_observer = trust_timer.as_ref().and_then(|timer| {
		cf::DistributedObserver::register(
			timer.as_ptr(),
			ACCESSIBILITY_NOTIFICATION,
			on_accessibility_changed,
		)
	});
	let display_watcher = display::DisplayWatcher::register(on_display_reconfigured, driver_ptr);
	let power_watcher = power::PowerWatcher::register(run_loop, on_power_message, driver_ptr);
	if let Some(watcher) = power_watcher.as_ref() {
		let port = watcher.root_port();
		// SAFETY: `driver_ptr` points to live stack `driver`; no callbacks run before `run_loop_run`.
		unsafe { (*driver_ptr.cast::<Driver>()).power_root_port = port };
	}

	cf::run_loop_run();

	drop(power_watcher);
	drop(display_watcher);
	drop(trust_observer);
	drop(trust_timer);
	drop(signals);
	hid_session.clear_callbacks();
	driver.release_held_button();
	let active = driver.device;
	if !active.is_null() {
		hid::send_mode_report(active, InputMode::StandardHid);
		let _removed = hid::unbind_device(&mut driver.device, active, driver.input_buf);
	}
	drop(hid_session);
	Ok(())
}
