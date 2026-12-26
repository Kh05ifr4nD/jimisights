#[expect(
	unsafe_code,
	reason = "libSystem dispatch, monotonic clock, and signal bindings"
)]
#[link(name = "System")]
unsafe extern "C" {
	static _dispatch_main_q: DispatchOpaque;
	static _dispatch_source_type_signal: DispatchOpaque;
	static _dispatch_source_type_timer: DispatchOpaque;

	fn clock_gettime_nsec_np(clock_id: u32) -> u64;
	fn dispatch_async_f(queue: DispatchQueueRef, context: *mut c_void, work: DispatchFn);
	fn dispatch_release(object: DispatchSourceRef);
	fn dispatch_resume(object: DispatchSourceRef);
	fn dispatch_source_cancel(source: DispatchSourceRef);
	fn dispatch_source_create(
		source_type: *const c_void, handle: usize, mask: usize, queue: DispatchQueueRef,
	) -> DispatchSourceRef;
	fn dispatch_source_set_event_handler_f(source: DispatchSourceRef, handler: DispatchFn);
	fn dispatch_source_set_timer(
		source: DispatchSourceRef, start: u64, interval: u64, leeway: u64,
	);
	fn dispatch_time(when: u64, delta: i64) -> u64;
	fn signal(sig: i32, handler: SigHandler) -> SigHandler;
}

use core::cell::Cell;
use core::ffi::c_void;
use core::marker::PhantomData;
use core::ptr;
use core::sync::atomic::{AtomicBool, AtomicPtr, Ordering};

use super::EventLoopHost;

pub(super) const ACCESSIBILITY_NOTIFICATION: &[u8] = b"com.apple.accessibility.api";
const CLOCK_MONOTONIC_RAW: u32 = 4_u32;
pub(super) static DEVICES_DIRTY: AtomicBool = AtomicBool::new(false);
const DISPATCH_TIME_FOREVER: u64 = u64::MAX;
const DISPATCH_TIME_NOW: u64 = 0_u64;
pub(super) static DISPLAY_DIRTY: AtomicBool = AtomicBool::new(false);
static MAIN_HOST: AtomicPtr<EventLoopHost> = AtomicPtr::new(ptr::null_mut());
const NS_PER_MS: u64 = 1_000_000_u64;
static OBSERVER_TAG: u8 = 0_u8;
const RETRY_TIMER_LEEWAY_NS: u64 = 10_000_000_u64;
pub(super) const SCREEN_LOCKED_NOTIFICATION: &[u8] = b"com.apple.screenIsLocked";
pub(super) const SCREEN_UNLOCKED_NOTIFICATION: &[u8] = b"com.apple.screenIsUnlocked";
pub(super) const SIGINT: i32 = 2_i32;
const SIGPIPE: i32 = 13_i32;
pub(super) const SIGTERM: i32 = 15_i32;
const SIG_ERR: SigHandler = ptr::without_provenance(usize::MAX);
const SIG_IGN: SigHandler = ptr::without_provenance(1_usize);
const TRUST_RECHECK_DELAY_NS: i64 = 150_000_000_i64;
const TRUST_RECHECK_LEEWAY_NS: u64 = 25_000_000_u64;

pub(super) type DispatchFn = unsafe extern "C" fn(*mut c_void);

#[repr(C)]
struct DispatchOpaque {
	_byte: u8,
}

type DispatchQueueRef = *mut c_void;

pub(super) struct DispatchSource(DispatchSourceRef);

impl DispatchSource {
	pub(super) const fn as_mut_ptr(&self) -> DispatchSourceRef {
		self.0
	}

	#[cold]
	#[inline(never)]
	#[expect(
		unsafe_code,
		reason = "Creates and resumes a libdispatch source on main queue"
	)]
	fn create(
		source_type: *const c_void, handle: usize, handler: DispatchFn, disarm_timer: bool,
	) -> Option<Self> {
		let queue = (&raw const _dispatch_main_q).cast_mut().cast();
		// SAFETY: Creates a suspended dispatch source targeting the main queue.
		let raw = unsafe { dispatch_source_create(source_type, handle, 0_usize, queue) };
		if raw.is_null() {
			return None;
		}
		if disarm_timer {
			disarm_timer_ref(raw);
		}
		// SAFETY: Registers C event handler on `raw`.
		unsafe { dispatch_source_set_event_handler_f(raw, handler) };
		// SAFETY: Resumes configured dispatch source.
		unsafe { dispatch_resume(raw) };
		Some(Self(raw))
	}

	pub(super) fn create_signal(handle: usize, handler: DispatchFn) -> Option<Self> {
		let sig_type = (&raw const _dispatch_source_type_signal).cast();
		Self::create(sig_type, handle, handler, false)
	}

	pub(super) fn create_timer(handler: DispatchFn) -> Option<Self> {
		let timer_type = (&raw const _dispatch_source_type_timer).cast();
		Self::create(timer_type, 0_usize, handler, true)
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

pub(super) type DispatchSourceRef = *mut c_void;

pub(super) struct DrainGuard<'host>(pub(super) &'host Cell<bool>);

impl Drop for DrainGuard<'_> {
	fn drop(&mut self) {
		self.0.set(false);
	}
}

pub(super) struct MainHostGuard<'host>(PhantomData<&'host EventLoopHost>);

impl<'host> MainHostGuard<'host> {
	pub(super) fn install(host: &'host EventLoopHost) -> Self {
		DISPLAY_DIRTY.store(false, Ordering::Release);
		DEVICES_DIRTY.store(false, Ordering::Release);
		MAIN_HOST.store(ptr::from_ref(host).cast_mut(), Ordering::Release);
		Self(PhantomData)
	}
}

impl Drop for MainHostGuard<'_> {
	fn drop(&mut self) {
		MAIN_HOST.store(ptr::null_mut(), Ordering::Release);
		DISPLAY_DIRTY.store(false, Ordering::Release);
		DEVICES_DIRTY.store(false, Ordering::Release);
	}
}

type SigHandler = *const c_void;

pub(super) struct SignalSlot {
	sig: i32,
	source: Option<DispatchSource>,
	previous: SigHandler,
}

impl SignalSlot {
	#[cold]
	#[inline(never)]
	pub(super) fn install(sig: i32, handler: DispatchFn) -> Self {
		#[expect(
			unsafe_code,
			reason = "Ignores default SIGINT/SIGTERM disposition for libdispatch"
		)]
		// SAFETY: Ignores default signal termination so libdispatch delivers it cleanly.
		let prev = unsafe { signal(sig, SIG_IGN) };
		if prev == SIG_ERR {
			return Self {
				sig,
				source: None,
				previous: SIG_ERR,
			};
		}
		let handle = usize::try_from(sig).unwrap_or(0_usize);
		let source = DispatchSource::create_signal(handle, handler);
		let previous = if source.is_some() {
			prev
		} else {
			restore_signal(sig, prev);
			SIG_ERR
		};
		Self {
			sig,
			source,
			previous,
		}
	}
}

impl Drop for SignalSlot {
	fn drop(&mut self) {
		self.source = None;
		restore_signal(self.sig, self.previous);
	}
}

#[cold]
#[inline(never)]
#[expect(unsafe_code, reason = "Arms a one-shot libdispatch timer on main queue")]
pub(super) fn arm_one_shot_timer(
	timer: DispatchSourceRef, delay_ns: i64, leeway_ns: u64,
) -> bool {
	if timer.is_null() {
		return false;
	}
	// SAFETY: Computes relative dispatch deadline from current time.
	let deadline = unsafe { dispatch_time(DISPATCH_TIME_NOW, delay_ns) };
	// SAFETY: Arms live timer source for a single firing with `DISPATCH_TIME_FOREVER` interval.
	unsafe { dispatch_source_set_timer(timer, deadline, DISPATCH_TIME_FOREVER, leeway_ns) };
	true
}

pub(super) fn arm_retry_timer(timer: DispatchSourceRef, delay_ms: u64) -> bool {
	let delta_ns = i64::try_from(delay_ms.saturating_mul(NS_PER_MS)).unwrap_or(i64::MAX);
	arm_one_shot_timer(timer, delta_ns, RETRY_TIMER_LEEWAY_NS)
}

pub(super) fn arm_trust_timer(timer: DispatchSourceRef) {
	let _armed = arm_one_shot_timer(timer, TRUST_RECHECK_DELAY_NS, TRUST_RECHECK_LEEWAY_NS);
}

#[expect(unsafe_code, reason = "Disarms a libdispatch timer source")]
pub(super) fn disarm_timer_ref(timer: DispatchSourceRef) {
	if timer.is_null() {
		return;
	}
	// SAFETY: Leaves timer disarmed indefinitely until explicitly re-armed.
	unsafe {
		dispatch_source_set_timer(timer, DISPATCH_TIME_FOREVER, DISPATCH_TIME_FOREVER, 0_u64);
	}
}

#[expect(
	unsafe_code,
	reason = "Submits a context-free work callback to the main libdispatch queue"
)]
pub(super) fn dispatch_async_main(work: DispatchFn) {
	let main_queue = (&raw const _dispatch_main_q).cast_mut().cast();
	// SAFETY: Dispatches `work` with null context onto the process main dispatch queue.
	unsafe { dispatch_async_f(main_queue, ptr::null_mut(), work) };
}

pub(super) fn has_main_host() -> bool {
	!MAIN_HOST.load(Ordering::Acquire).is_null()
}

#[expect(unsafe_code, reason = "Ignores SIGPIPE at process startup")]
pub(super) fn ignore_sigpipe() {
	// SAFETY: Sets SIGPIPE disposition to SIG_IGN so writes to closed pipes return EPIPE cleanly.
	let _prev = unsafe { signal(SIGPIPE, SIG_IGN) };
}

#[expect(
	clippy::integer_division,
	clippy::integer_division_remainder_used,
	unsafe_code,
	reason = "Queries monotonic raw nanoseconds via libSystem and divides by non-zero NS_PER_MS"
)]
pub(super) fn monotonic_ms() -> u64 {
	// SAFETY: Pure monotonic clock query for macOS `CLOCK_MONOTONIC_RAW`.
	let nanos = unsafe { clock_gettime_nsec_np(CLOCK_MONOTONIC_RAW) };
	nanos / NS_PER_MS
}

pub(super) const fn observer_tag() -> *const c_void {
	(&raw const OBSERVER_TAG).cast()
}

#[expect(unsafe_code, reason = "Restores a saved POSIX signal disposition")]
fn restore_signal(sig: i32, prev: SigHandler) {
	if prev != SIG_ERR {
		// SAFETY: Restores `prev` saved from an earlier `signal(sig, SIG_IGN)` call.
		let _ignored = unsafe { signal(sig, prev) };
	}
}

pub(super) fn schedule_devices_dirty(work: DispatchFn) {
	if !DEVICES_DIRTY.swap(true, Ordering::AcqRel) {
		dispatch_async_main(work);
	}
}

#[expect(
	unsafe_code,
	reason = "Borrows live main-thread EventLoopHost from process static"
)]
pub(super) fn with_main_host(action: impl FnOnce(&EventLoopHost)) {
	let ptr = MAIN_HOST.load(Ordering::Acquire);
	if ptr.is_null() {
		return;
	}
	// SAFETY: `MAIN_HOST` is only non-null on the main thread while stack `EventLoopHost` is live.
	let host = unsafe { &*ptr };
	action(host);
}
