mod cf;
mod dispatch;
mod display;
mod event;
mod hid;
mod power;
mod session;

use core::cell::{Cell, RefCell};
use core::ffi::c_void;
use core::ptr;
use core::slice;
use core::sync::atomic::Ordering;

use jimisights_core::driver::{
	AccessState, ConfigReport, ConfigSeq, Controller, DeviceGeneration, DeviceSnapshot,
	DriverEvent, Effect, EffectBatch,
};
use jimisights_core::geometry::DisplayTopology;
use jimisights_core::pointer::Action;
use jimisights_core::protocol::{
	Rotation, TOUCH_REPORT_ID, TOUCH_REPORT_LEN, TouchReport, decode_touch_report,
};

use self::dispatch::{
	ACCESSIBILITY_NOTIFICATION, DEVICES_DIRTY, DISPLAY_DIRTY, DispatchSource, DispatchSourceRef,
	DrainGuard, MainHostGuard, SCREEN_LOCKED_NOTIFICATION, SCREEN_UNLOCKED_NOTIFICATION, SIGINT,
	SIGTERM, SignalSlot, arm_retry_timer, arm_trust_timer, disarm_timer_ref, dispatch_async_main,
	has_main_host, monotonic_ms, observer_tag, schedule_devices_dirty, with_main_host,
};
use crate::cli::Config;
use crate::log_error;

const CTRL_ACCESS_DIRTY: u8 = 0x01_u8;
const CTRL_CONFIG_RETRY: u8 = 0x02_u8;
const CTRL_DID_WAKE: u8 = 0x04_u8;
const CTRL_SESSION_DIRTY: u8 = 0x08_u8;
const CTRL_SESSION_LOCKED: u8 = 0x10_u8;
const CTRL_SHUTDOWN: u8 = 0x20_u8;

pub(super) struct EventLoopHost {
	state: RefCell<HostState>,
	display_vendor: u32,
	display_model: u32,
	last_open_failed: Cell<*const c_void>,
	deferred_neutral: Cell<Option<(DeviceGeneration, TouchReport)>>,
	in_drain: Cell<bool>,
	control_bits: Cell<u8>,
	pending_sleep_id: Cell<Option<isize>>,
	power_root_port: Cell<u32>,
	hid_manager: Cell<hid::ManagerRef>,
	trust_timer: Cell<DispatchSourceRef>,
	config_retry_timer: Cell<DispatchSourceRef>,
	dispatcher: event::EventDispatcher,
}

impl EventLoopHost {
	fn apply_device_scan(&self, scanned: hid::ScannedDevices) -> ScanTransition {
		let Ok(mut state) = self.state.try_borrow_mut() else {
			let unused_new = match scanned {
				hid::ScannedDevices::Sole(dev) => Some(dev),
				hid::ScannedDevices::Ambiguous | hid::ScannedDevices::Empty => None,
			};
			return ScanTransition {
				batch: None,
				unused_new,
				old_active: None,
			};
		};
		match scanned {
			hid::ScannedDevices::Sole(new_owned) => {
				let same_device = state
					.active
					.as_ref()
					.is_some_and(|(_, cur)| cur.as_ptr() == new_owned.as_ptr());
				if same_device {
					return ScanTransition {
						batch: None,
						unused_new: Some(new_owned),
						old_active: None,
					};
				}
				let generation = state.next_generation;
				state.next_generation = generation.next();
				let old_active = state.active.replace((generation, new_owned));
				let snap = DeviceSnapshot::Sole { generation };
				let batch = state.controller.step(DriverEvent::DevicesChanged(snap));
				ScanTransition {
					batch: Some(batch),
					unused_new: None,
					old_active,
				}
			}
			hid::ScannedDevices::Empty => {
				let old_active = state.active.take();
				let batch = state
					.controller
					.step(DriverEvent::DevicesChanged(DeviceSnapshot::Empty));
				ScanTransition {
					batch: Some(batch),
					unused_new: None,
					old_active,
				}
			}
			hid::ScannedDevices::Ambiguous => {
				let old_active = state.active.take();
				let batch = state
					.controller
					.step(DriverEvent::DevicesChanged(DeviceSnapshot::Ambiguous));
				ScanTransition {
					batch: Some(batch),
					unused_new: None,
					old_active,
				}
			}
		}
	}

	fn clear_control_bit(&self, bit: u8) {
		self.control_bits.set(self.control_bits.get() & !bit);
	}

	fn clear_runtime_handles(&self) {
		disarm_timer_ref(self.trust_timer.get());
		disarm_timer_ref(self.config_retry_timer.get());
		self.trust_timer.set(ptr::null_mut());
		self.config_retry_timer.set(ptr::null_mut());
		self.power_root_port.set(0_u32);
	}

	fn drain(&self) {
		if self.in_drain.get() {
			return;
		}
		self.in_drain.set(true);
		let _guard = DrainGuard(&self.in_drain);
		self.drain_loop();
	}

	fn drain_loop(&self) {
		loop {
			while self.drain_one_control() {}
			let Some((generation, report)) = self.deferred_neutral.take() else {
				break;
			};
			self.process_deferred_touch(generation, report);
		}
	}

	fn drain_one_control(&self) -> bool {
		if let Some(sleep_id) = self.pending_sleep_id.take() {
			self.clear_control_bit(CTRL_DID_WAKE);
			self.step_event(DriverEvent::SystemWillSleep);
			power::allow_power_change(self.power_root_port.get(), sleep_id);
			return true;
		}
		if self.take_control_bit(CTRL_SHUTDOWN) {
			self.step_event(DriverEvent::Shutdown);
			cf::run_loop_stop(cf::run_loop_main());
			return true;
		}
		if DISPLAY_DIRTY.swap(false, Ordering::AcqRel) {
			let (topology, rotation) =
				display::query_topology(self.display_vendor, self.display_model);
			self.step_event(DriverEvent::DisplayChanged {
				rotation,
				topology,
			});
			return true;
		}
		if self.take_control_bit(CTRL_ACCESS_DIRTY) {
			let access = event::query_access();
			self.step_event(DriverEvent::AccessChanged { access });
			return true;
		}
		if self.take_control_bit(CTRL_SESSION_LOCKED) {
			self.step_event(DriverEvent::SessionChanged { active: false });
			return true;
		}
		if self.take_control_bit(CTRL_SESSION_DIRTY) {
			let active = session::is_console_active();
			self.step_event(DriverEvent::SessionChanged { active });
			return true;
		}
		if DEVICES_DIRTY.swap(false, Ordering::AcqRel) {
			self.reconcile_devices();
			return true;
		}
		if self.take_control_bit(CTRL_DID_WAKE) {
			self.step_event(DriverEvent::SystemDidWake);
			return true;
		}
		if self.take_control_bit(CTRL_CONFIG_RETRY) {
			self.step_event(DriverEvent::ConfigRetryTick);
			return true;
		}
		false
	}

	fn execute_batch(
		&self, batch: &EffectBatch, fallback: Option<&(DeviceGeneration, cf::Owned)>,
	) {
		let mut release_failed = false;
		for idx in 0_usize..batch.len() {
			let Some(effect) = batch.get(idx) else {
				continue;
			};
			if let Effect::Pointer(act) = effect {
				self.execute_pointer(act, &mut release_failed);
			} else {
				self.execute_control_effect(effect, fallback);
			}
		}
	}

	#[cold]
	#[inline(never)]
	fn execute_control_effect(
		&self, effect: Effect, fallback: Option<&(DeviceGeneration, cf::Owned)>,
	) {
		match effect {
			Effect::ArmConfigRetry { delay_ms } => {
				if !arm_retry_timer(self.config_retry_timer.get(), delay_ms) {
					log_error(b"failed to arm configuration retry timer");
					self.step_silent(DriverEvent::ConfigTimerFailed);
				}
			}
			Effect::CancelConfigRetry => disarm_timer_ref(self.config_retry_timer.get()),
			Effect::SendConfig {
				generation,
				report,
				seq,
			} => self.send_config(generation, report, seq, fallback),
			Effect::WarnNoPostEventAccess => {
				log_error(b"missing PostEvent permission; grant Accessibility/Input Monitoring");
			}
			Effect::Pointer(_) => {}
		}
	}

	fn execute_pointer(&self, act: Action, release_failed: &mut bool) {
		if matches!(act, Action::Press { .. }) && *release_failed {
			self.step_silent(DriverEvent::PressFailed);
			return;
		}
		if !self.dispatcher.dispatch(act) {
			match act {
				Action::Release { .. } => *release_failed = true,
				Action::Press { .. } => self.step_silent(DriverEvent::PressFailed),
				Action::Drag { .. } | Action::FocusWindow { .. } | Action::Move { .. } => {}
			}
		}
	}

	fn finalize_shutdown(&self) {
		self.post_control(CTRL_SHUTDOWN);
		self.clear_runtime_handles();
		self.deferred_neutral.set(None);
		let old_active = self
			.state
			.try_borrow_mut()
			.ok()
			.and_then(|mut state| state.active.take());
		drop(old_active);
	}

	fn handle_touch_report(&self, sender: *const c_void, report: TouchReport) {
		if self.in_drain.get() {
			if matches!(report, TouchReport::Pointer { button: None, .. }) {
				self.stash_deferred_neutral(sender, report);
			}
			return;
		}
		let control_pending = DEVICES_DIRTY.load(Ordering::Acquire)
			|| DISPLAY_DIRTY.load(Ordering::Acquire)
			|| self.control_bits.get() != 0_u8
			|| self.pending_sleep_id.get().is_some();
		if control_pending {
			self.drain();
		}
		self.in_drain.set(true);
		let _guard = DrainGuard(&self.in_drain);
		self.process_touch_if_active(sender, report);
		self.drain_loop();
	}

	fn new(config: Config, initial: InitialEnv) -> Self {
		let mut controller = Controller::new(config.gesture);
		let _display_batch = controller.step(DriverEvent::DisplayChanged {
			rotation: initial.rotation,
			topology: initial.topology,
		});
		let _access_batch = controller.step(DriverEvent::AccessChanged {
			access: initial.access,
		});
		let _session_batch = controller.step(DriverEvent::SessionChanged {
			active: initial.session_active,
		});
		Self {
			state: RefCell::new(HostState {
				controller,
				active: None,
				next_generation: DeviceGeneration::initial(),
			}),
			display_vendor: config.display_vendor,
			display_model: config.display_model,
			last_open_failed: Cell::new(ptr::null()),
			deferred_neutral: Cell::new(None),
			in_drain: Cell::new(false),
			control_bits: Cell::new(0_u8),
			pending_sleep_id: Cell::new(None),
			power_root_port: Cell::new(0_u32),
			hid_manager: Cell::new(ptr::null_mut()),
			trust_timer: Cell::new(ptr::null_mut()),
			config_retry_timer: Cell::new(ptr::null_mut()),
			dispatcher: event::EventDispatcher::new(),
		}
	}

	#[cold]
	#[inline(never)]
	fn post_control(&self, bit: u8) {
		self.control_bits.set(self.control_bits.get() | bit);
		self.drain();
	}

	fn process_deferred_touch(&self, generation: DeviceGeneration, report: TouchReport) {
		let need_ts = self.state.try_borrow().ok().and_then(|state| {
			state.active.as_ref().and_then(|(active_gen, _)| {
				active_gen
					.equals(generation)
					.then(|| state.controller.needs_timestamp(generation, report))
			})
		});
		let Some(sample_ts) = need_ts else {
			return;
		};
		let now_ms = if sample_ts { monotonic_ms() } else { 0_u64 };
		self.step_event(DriverEvent::TouchInput {
			generation,
			now_ms,
			report,
		});
	}

	fn process_touch_if_active(&self, sender: *const c_void, report: TouchReport) {
		let matched = self.state.try_borrow().ok().and_then(|state| {
			state.active.as_ref().and_then(|(gen_id, owned)| {
				(owned.as_ptr() == sender)
					.then(|| (*gen_id, state.controller.needs_timestamp(*gen_id, report)))
			})
		});
		let Some((generation, need_ts)) = matched else {
			return;
		};
		let now_ms = if need_ts { monotonic_ms() } else { 0_u64 };
		self.step_event(DriverEvent::TouchInput {
			generation,
			now_ms,
			report,
		});
	}

	#[cold]
	#[inline(never)]
	fn reconcile_devices(&self) {
		let mgr = self.hid_manager.get();
		if mgr.is_null() {
			return;
		}
		let scanned = hid::scan_devices(mgr, self.last_open_failed.get());
		let transition = self.apply_device_scan(scanned);
		drop(transition.unused_new);
		if let Some(batch) = transition.batch {
			self.execute_batch(&batch, transition.old_active.as_ref());
		}
		drop(transition.old_active);
	}

	fn retain_config_device(
		&self, generation: DeviceGeneration, fallback: Option<&(DeviceGeneration, cf::Owned)>,
	) -> Option<cf::Owned> {
		if let Some((fb_gen, fb_dev)) = fallback
			&& fb_gen.equals(generation)
		{
			return cf::Owned::retain(fb_dev.as_ptr());
		}
		let raw_ptr = self.state.try_borrow().ok().and_then(|state| {
			state
				.active
				.as_ref()
				.and_then(|(active_gen, owned)| active_gen.equals(generation).then_some(owned.as_ptr()))
		});
		raw_ptr.and_then(cf::Owned::retain)
	}

	#[cold]
	#[inline(never)]
	fn send_config(
		&self, generation: DeviceGeneration, report: ConfigReport, seq: ConfigSeq,
		fallback: Option<&(DeviceGeneration, cf::Owned)>,
	) {
		let Some(dev_guard) = self.retain_config_device(generation, fallback) else {
			return;
		};
		let ok = hid::send_config_report(dev_guard.as_mut_ptr(), report);
		drop(dev_guard);
		self.step_event(DriverEvent::ConfigOutcome {
			generation,
			ok,
			seq,
		});
	}

	fn stash_deferred_neutral(&self, sender: *const c_void, report: TouchReport) {
		let Ok(state) = self.state.try_borrow() else {
			return;
		};
		if let Some((gen_id, owned)) = state.active.as_ref()
			&& owned.as_ptr() == sender
		{
			self.deferred_neutral.set(Some((*gen_id, report)));
		}
	}

	fn step_event(&self, event: DriverEvent) {
		let Ok(batch) = self
			.state
			.try_borrow_mut()
			.map(|mut state| state.controller.step(event))
		else {
			return;
		};
		self.execute_batch(&batch, None);
	}

	fn step_silent(&self, event: DriverEvent) {
		if let Ok(mut state) = self.state.try_borrow_mut() {
			let _empty = state.controller.step(event);
		}
	}

	fn take_control_bit(&self, bit: u8) -> bool {
		let bits = self.control_bits.get();
		if (bits & bit) == 0_u8 {
			return false;
		}
		self.control_bits.set(bits & !bit);
		true
	}
}

struct HostState {
	controller: Controller,
	active: Option<(DeviceGeneration, cf::Owned)>,
	next_generation: DeviceGeneration,
}

#[derive(Clone, Copy)]
struct InitialEnv {
	topology: Option<DisplayTopology>,
	rotation: Rotation,
	access: AccessState,
	session_active: bool,
}

struct ScanTransition {
	batch: Option<EffectBatch>,
	unused_new: Option<cf::Owned>,
	old_active: Option<(DeviceGeneration, cf::Owned)>,
}

pub(crate) fn ignore_sigpipe() {
	dispatch::ignore_sigpipe();
}

#[expect(
	unsafe_code,
	reason = "libdispatch C callback for configuration retry timer"
)]
unsafe extern "C" fn on_config_retry(_ctx: *mut c_void) {
	with_main_host(|host| host.post_control(CTRL_CONFIG_RETRY));
}

#[expect(unsafe_code, reason = "IOKit HID device match C callback")]
unsafe extern "C" fn on_device_matched(
	_ctx: *mut c_void, result: i32, _sender: *mut c_void, device: hid::DeviceRef,
) {
	if device.is_null() {
		return;
	}
	with_main_host(|host| {
		let dev_ptr = device.cast_const();
		if result != 0_i32 {
			host.last_open_failed.set(dev_ptr);
		} else if host.last_open_failed.get() == dev_ptr {
			host.last_open_failed.set(ptr::null());
		}
	});
	schedule_devices_dirty(on_devices_dirty_main);
}

#[expect(unsafe_code, reason = "IOKit HID device removal C callback")]
unsafe extern "C" fn on_device_removed(
	_ctx: *mut c_void, _result: i32, _sender: *mut c_void, device: hid::DeviceRef,
) {
	if device.is_null() {
		return;
	}
	with_main_host(|host| {
		if host.last_open_failed.get() == device.cast_const() {
			host.last_open_failed.set(ptr::null());
		}
	});
	schedule_devices_dirty(on_devices_dirty_main);
}

#[expect(
	unsafe_code,
	reason = "libdispatch C callback for coalesced HID device refresh"
)]
unsafe extern "C" fn on_devices_dirty_main(_ctx: *mut c_void) {
	with_main_host(EventLoopHost::drain);
}

#[expect(unsafe_code, reason = "CoreGraphics display reconfiguration C callback")]
unsafe extern "C" fn on_display_reconfigured(
	_display: display::DirectDisplayId, flags: u32, _user_info: *mut c_void,
) {
	if (flags & display::BEGIN_CONFIG_FLAG) != 0_u32 || !has_main_host() {
		return;
	}
	if !DISPLAY_DIRTY.swap(true, Ordering::AcqRel) {
		dispatch_async_main(on_display_refresh_main);
	}
}

#[expect(
	unsafe_code,
	reason = "libdispatch C callback for coalesced display refresh"
)]
unsafe extern "C" fn on_display_refresh_main(_ctx: *mut c_void) {
	with_main_host(EventLoopHost::drain);
}

#[expect(unsafe_code, reason = "IOKit HID input report C callback")]
unsafe extern "C" fn on_input_report(
	_ctx: *mut c_void, result: i32, sender: *mut c_void, report_type: u32, report_id: u32,
	report: *mut u8, report_length: isize,
) {
	let min_len = isize::try_from(TOUCH_REPORT_LEN).unwrap_or(6_isize);
	if result != 0_i32
		|| report_type != 0_u32
		|| report_id != u32::from(TOUCH_REPORT_ID)
		|| sender.is_null()
		|| report.is_null()
		|| report_length < min_len
	{
		return;
	}
	// SAFETY: Verified non-null `report` with `report_length >= TOUCH_REPORT_LEN`.
	let frame = unsafe { slice::from_raw_parts(report.cast_const(), TOUCH_REPORT_LEN) };
	let Some(decoded) = decode_touch_report(frame) else {
		return;
	};
	with_main_host(|host| host.handle_touch_report(sender.cast_const(), decoded));
}

#[expect(unsafe_code, reason = "IOKit power management C callback")]
unsafe extern "C" fn on_power_message(
	_refcon: *mut c_void, _service: u32, message_type: u32, message_arg: *mut c_void,
) {
	let notif_id = message_arg.addr().cast_signed();
	with_main_host(|host| match message_type {
		power::MSG_CAN_SYSTEM_SLEEP => {
			power::allow_power_change(host.power_root_port.get(), notif_id);
		}
		power::MSG_SYSTEM_WILL_SLEEP => {
			if let Some(prev) = host.pending_sleep_id.replace(Some(notif_id)) {
				power::allow_power_change(host.power_root_port.get(), prev);
			}
			host.drain();
		}
		power::MSG_SYSTEM_HAS_POWERED_ON => {
			host.clear_control_bit(CTRL_SESSION_LOCKED);
			DISPLAY_DIRTY.store(true, Ordering::Release);
			host.post_control(CTRL_DID_WAKE | CTRL_ACCESS_DIRTY | CTRL_SESSION_DIRTY);
		}
		_ => {}
	});
}

#[expect(
	unsafe_code,
	reason = "CoreFoundation screen lock distributed notification callback"
)]
unsafe extern "C" fn on_screen_locked(
	_center: cf::NotificationCenterRef, _observer: *mut c_void, _name: cf::StringRef,
	_object: *const c_void, _info: cf::DictionaryRef,
) {
	with_main_host(|host| {
		host.clear_control_bit(CTRL_SESSION_DIRTY);
		host.post_control(CTRL_SESSION_LOCKED);
	});
}

#[expect(
	unsafe_code,
	reason = "CoreFoundation screen unlock distributed notification callback"
)]
unsafe extern "C" fn on_screen_unlocked(
	_center: cf::NotificationCenterRef, _observer: *mut c_void, _name: cf::StringRef,
	_object: *const c_void, _info: cf::DictionaryRef,
) {
	with_main_host(|host| {
		host.clear_control_bit(CTRL_SESSION_LOCKED);
		host.post_control(CTRL_SESSION_DIRTY);
	});
}

#[expect(
	unsafe_code,
	reason = "CoreFoundation Darwin console session notification callback"
)]
unsafe extern "C" fn on_session_notification(
	_center: cf::NotificationCenterRef, _observer: *mut c_void, _name: cf::StringRef,
	_object: *const c_void, _info: cf::DictionaryRef,
) {
	with_main_host(|host| {
		host.clear_control_bit(CTRL_SESSION_LOCKED);
		host.post_control(CTRL_SESSION_DIRTY);
	});
}

#[expect(unsafe_code, reason = "libdispatch signal source C callback")]
unsafe extern "C" fn on_signal(_ctx: *mut c_void) {
	with_main_host(|host| host.post_control(CTRL_SHUTDOWN));
}

#[expect(
	unsafe_code,
	reason = "CoreFoundation TCC Accessibility notification callback"
)]
unsafe extern "C" fn on_trust_notification(
	_center: cf::NotificationCenterRef, _observer: *mut c_void, _name: cf::StringRef,
	_object: *const c_void, _info: cf::DictionaryRef,
) {
	with_main_host(|host| arm_trust_timer(host.trust_timer.get()));
}

#[expect(unsafe_code, reason = "libdispatch timer C callback for TCC recheck")]
unsafe extern "C" fn on_trust_recheck(_ctx: *mut c_void) {
	with_main_host(|host| host.post_control(CTRL_ACCESS_DIRTY));
}

#[cold]
#[inline(never)]
pub(crate) fn run(config: Config) -> Result<(), &'static [u8]> {
	let (topology, rotation) =
		display::query_topology(config.display_vendor, config.display_model);
	let initial = InitialEnv {
		topology,
		rotation,
		access: event::query_access(),
		session_active: session::is_console_active(),
	};
	let host = EventLoopHost::new(config, initial);
	let _host_guard = MainHostGuard::install(&host);
	let _signals = [
		SignalSlot::install(SIGINT, on_signal),
		SignalSlot::install(SIGTERM, on_signal),
	];
	let run_loop = cf::run_loop_main();
	let hid_session = hid::HidSession::open(
		run_loop,
		on_device_matched,
		on_device_removed,
		on_input_report,
		ptr::null_mut(),
	)?;
	host.hid_manager.set(hid_session.manager_ptr());
	run_event_loop(&host, run_loop);
	host.finalize_shutdown();
	host.hid_manager.set(ptr::null_mut());
	drop(hid_session);
	Ok(())
}

#[cold]
#[inline(never)]
fn run_event_loop(host: &EventLoopHost, run_loop: cf::RunLoopRef) {
	let trust_timer = DispatchSource::create_timer(on_trust_recheck);
	let config_retry_timer = DispatchSource::create_timer(on_config_retry);
	let tag = observer_tag();
	let _trust_observer =
		cf::DistributedObserver::register(tag, ACCESSIBILITY_NOTIFICATION, on_trust_notification);
	let _display_watcher =
		display::DisplayWatcher::register(on_display_reconfigured, ptr::null_mut());
	let _lock_observer =
		cf::DistributedObserver::register(tag, SCREEN_LOCKED_NOTIFICATION, on_screen_locked);
	let _unlock_observer =
		cf::DistributedObserver::register(tag, SCREEN_UNLOCKED_NOTIFICATION, on_screen_unlocked);
	let _session_observer = cf::DarwinObserver::register(
		tag,
		session::CONSOLE_SESSION_NOTIFICATION,
		on_session_notification,
	);
	let power_watcher =
		power::PowerWatcher::register(run_loop, on_power_message, ptr::null_mut());
	if let Some(timer) = trust_timer.as_ref() {
		host.trust_timer.set(timer.as_mut_ptr());
	}
	if let Some(timer) = config_retry_timer.as_ref() {
		host.config_retry_timer.set(timer.as_mut_ptr());
	}
	if let Some(watcher) = power_watcher.as_ref() {
		host.power_root_port.set(watcher.root_port());
	}
	DISPLAY_DIRTY.store(true, Ordering::Release);
	DEVICES_DIRTY.store(true, Ordering::Release);
	host.post_control(CTRL_ACCESS_DIRTY | CTRL_SESSION_DIRTY);
	let already_shutting_down = host
		.state
		.try_borrow()
		.is_ok_and(|state| state.controller.is_shutting_down());
	if !already_shutting_down {
		cf::run_loop_run();
	}
	host.clear_runtime_handles();
}
