#[expect(unsafe_code, reason = "CoreFoundation C framework bindings")]
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
	static kCFAllocatorDefault: AllocatorRef;
	static kCFBooleanTrue: TypeRef;
	static kCFRunLoopDefaultMode: StringRef;
	static kCFTypeDictionaryKeyCallBacks: Opaque;
	static kCFTypeDictionaryValueCallBacks: Opaque;

	fn CFArrayGetCount(array: ArrayRef) -> isize;
	fn CFArrayGetValueAtIndex(array: ArrayRef, idx: isize) -> *const c_void;
	fn CFDictionaryCreate(
		allocator: AllocatorRef, keys: *const *const c_void, values: *const *const c_void,
		num_values: isize, key_callbacks: *const c_void, value_callbacks: *const c_void,
	) -> DictionaryRef;
	fn CFDictionaryGetValue(dict: DictionaryRef, key: *const c_void) -> *const c_void;
	fn CFNotificationCenterAddObserver(
		center: NotificationCenterRef, observer: *const c_void, callback: NotificationCallback,
		name: StringRef, object: *const c_void, suspension_behavior: isize,
	);
	fn CFNotificationCenterGetDistributedCenter() -> NotificationCenterRef;
	fn CFNotificationCenterRemoveObserver(
		center: NotificationCenterRef, observer: *const c_void, name: StringRef,
		object: *const c_void,
	);
	fn CFNumberCreate(
		allocator: AllocatorRef, number_type: isize, value_ptr: *const c_void,
	) -> NumberRef;
	fn CFNumberGetValue(number: NumberRef, number_type: isize, value_ptr: *mut c_void) -> u8;
	fn CFRelease(cf_obj: TypeRef);
	fn CFRunLoopAddSource(run_loop: RunLoopRef, source: RunLoopSourceRef, mode: StringRef);
	fn CFRunLoopGetCurrent() -> RunLoopRef;
	fn CFRunLoopGetMain() -> RunLoopRef;
	fn CFRunLoopRemoveSource(run_loop: RunLoopRef, source: RunLoopSourceRef, mode: StringRef);
	fn CFRunLoopRun();
	fn CFRunLoopStop(run_loop: RunLoopRef);
	fn CFStringCreateWithBytes(
		alloc: AllocatorRef, bytes: *const u8, num_bytes: isize, encoding: u32,
		is_external_representation: u8,
	) -> StringRef;
}

use core::ffi::c_void;
use core::ptr::{self, NonNull};

const NOTIFICATION_DELIVER_IMMEDIATELY: isize = 4_isize;
const NUMBER_FLOAT64_TYPE: isize = 6_isize;
const NUMBER_SINT32_TYPE: isize = 3_isize;
const STRING_ENCODING_UTF8: u32 = 0x0800_0100_u32;

pub(super) type AllocatorRef = *const c_void;
pub(super) type ArrayRef = *const c_void;
pub(super) type DictionaryRef = *const c_void;

pub(super) struct DistributedObserver {
	center: NotificationCenterRef,
	context: *const c_void,
	name: Owned,
}

impl DistributedObserver {
	#[expect(
		unsafe_code,
		reason = "Registers CoreFoundation distributed notification observer"
	)]
	pub(super) fn register(
		context: *const c_void, name_bytes: &[u8], callback: NotificationCallback,
	) -> Option<Self> {
		let name = string(name_bytes)?;
		// SAFETY: Retrieves the process-lifetime distributed notification center.
		let center = unsafe { CFNotificationCenterGetDistributedCenter() };
		if center.is_null() {
			return None;
		}
		let (ctx, cb, key) = (context, callback, name.as_ptr());
		let (obj, beh) = (ptr::null(), NOTIFICATION_DELIVER_IMMEDIATELY);
		// SAFETY: Registers a valid C callback and owned notification name on `center`.
		unsafe { CFNotificationCenterAddObserver(center, ctx, cb, key, obj, beh) };
		Some(Self {
			center,
			context,
			name,
		})
	}
}

impl Drop for DistributedObserver {
	#[expect(
		unsafe_code,
		reason = "Removes CoreFoundation distributed notification observer"
	)]
	fn drop(&mut self) {
		// SAFETY: Unregisters the previously added observer before `self.name` is released.
		unsafe {
			CFNotificationCenterRemoveObserver(
				self.center,
				self.context,
				self.name.as_ptr(),
				ptr::null(),
			);
		}
	}
}

pub(super) type NotificationCallback = unsafe extern "C" fn(
	NotificationCenterRef,
	*mut c_void,
	StringRef,
	*const c_void,
	DictionaryRef,
);
pub(super) type NotificationCenterRef = *mut c_void;
pub(super) type NumberRef = *const c_void;

#[repr(C)]
struct Opaque {
	_byte: u8,
}

pub(super) struct Owned {
	raw: NonNull<c_void>,
}

impl Owned {
	pub(super) const fn as_mut_ptr(&self) -> *mut c_void {
		self.raw.as_ptr()
	}

	pub(super) const fn as_ptr(&self) -> TypeRef {
		self.raw.as_ptr().cast_const()
	}

	pub(super) const fn new(raw: TypeRef) -> Option<Self> {
		match NonNull::new(raw.cast_mut()) {
			Some(non_null) => Some(Self { raw: non_null }),
			None => None,
		}
	}
}

impl Drop for Owned {
	#[expect(unsafe_code, reason = "Releases owned CoreFoundation object")]
	fn drop(&mut self) {
		// SAFETY: `self.raw` is a non-null owned CoreFoundation reference.
		unsafe { CFRelease(self.as_ptr()) };
	}
}

pub(super) type RunLoopRef = *mut c_void;
pub(super) type RunLoopSourceRef = *mut c_void;
pub(super) type StringRef = *const c_void;
pub(super) type TypeRef = *const c_void;

#[expect(unsafe_code, reason = "Reads kCFAllocatorDefault global")]
pub(super) fn allocator_default() -> AllocatorRef {
	// SAFETY: `kCFAllocatorDefault` is an immutable CoreFoundation global symbol.
	unsafe { kCFAllocatorDefault }
}

#[expect(unsafe_code, reason = "Reads element from owned CFArray")]
pub(super) fn array_get(array: &Owned, idx: isize) -> *const c_void {
	// SAFETY: Caller supplies an index within `0..array_len(array)` for the owned CFArray.
	unsafe { CFArrayGetValueAtIndex(array.as_ptr(), idx) }
}

#[expect(unsafe_code, reason = "Reads length of owned CFArray")]
pub(super) fn array_len(array: &Owned) -> isize {
	// SAFETY: `array` wraps a valid non-null CFArrayRef.
	unsafe { CFArrayGetCount(array.as_ptr()) }
}

#[expect(unsafe_code, reason = "Reads kCFBooleanTrue global")]
pub(super) fn boolean_true() -> TypeRef {
	// SAFETY: `kCFBooleanTrue` is an immutable CoreFoundation global symbol.
	unsafe { kCFBooleanTrue }
}

#[expect(
	unsafe_code,
	reason = "Creates CoreFoundation dictionary with standard callbacks"
)]
pub(super) fn dictionary_create(keys: &[TypeRef], values: &[TypeRef]) -> Option<Owned> {
	if keys.len() != values.len() {
		return None;
	}
	let count = isize::try_from(keys.len()).ok()?;
	let alloc = allocator_default();
	let key_cb = (&raw const kCFTypeDictionaryKeyCallBacks).cast();
	let val_cb = (&raw const kCFTypeDictionaryValueCallBacks).cast();
	// SAFETY: `keys` and `values` both have `count` valid CoreFoundation object pointers.
	let raw =
		unsafe { CFDictionaryCreate(alloc, keys.as_ptr(), values.as_ptr(), count, key_cb, val_cb) };
	Owned::new(raw)
}

#[expect(unsafe_code, reason = "Looks up borrowed value in CFDictionary")]
pub(super) fn dictionary_get(dict: DictionaryRef, key: *const c_void) -> *const c_void {
	if dict.is_null() || key.is_null() {
		return ptr::null();
	}
	// SAFETY: Both `dict` and `key` are non-null CoreFoundation references.
	unsafe { CFDictionaryGetValue(dict, key) }
}

#[expect(unsafe_code, reason = "Extracts f64 value from CFNumber")]
pub(super) fn number_f64(number: NumberRef) -> Option<f64> {
	if number.is_null() {
		return None;
	}
	let mut val = 0.0_f64;
	// SAFETY: Extracts an IEEE 754 `f64` from the non-null CFNumberRef.
	let ok =
		unsafe { CFNumberGetValue(number, NUMBER_FLOAT64_TYPE, ptr::from_mut(&mut val).cast()) };
	(ok != 0_u8).then_some(val)
}

#[expect(unsafe_code, reason = "Allocates owned CFNumber from i32")]
pub(super) fn number_i32(val: i32) -> Option<Owned> {
	let alloc = allocator_default();
	// SAFETY: Passes stack pointer to `val` matching `NUMBER_SINT32_TYPE`.
	let raw = unsafe { CFNumberCreate(alloc, NUMBER_SINT32_TYPE, ptr::from_ref(&val).cast()) };
	Owned::new(raw)
}

#[expect(unsafe_code, reason = "Extracts i32 value from CFNumber")]
pub(super) fn number_read_i32(number: NumberRef) -> Option<i32> {
	if number.is_null() {
		return None;
	}
	let mut val = 0_i32;
	// SAFETY: Extracts a 32-bit signed integer from the non-null CFNumberRef.
	let ok =
		unsafe { CFNumberGetValue(number, NUMBER_SINT32_TYPE, ptr::from_mut(&mut val).cast()) };
	(ok != 0_u8).then_some(val)
}

#[expect(unsafe_code, reason = "Adds source to CoreFoundation run loop")]
pub(super) fn run_loop_add_source(run_loop: RunLoopRef, source: RunLoopSourceRef) {
	if run_loop.is_null() || source.is_null() {
		return;
	}
	let mode = run_loop_default_mode();
	// SAFETY: Attaches a valid run loop source to `run_loop` in default mode.
	unsafe { CFRunLoopAddSource(run_loop, source, mode) };
}

#[expect(unsafe_code, reason = "Fetches current thread CFRunLoop")]
pub(super) fn run_loop_current() -> RunLoopRef {
	// SAFETY: Pure query returning the current thread's CFRunLoopRef.
	unsafe { CFRunLoopGetCurrent() }
}

#[expect(unsafe_code, reason = "Reads kCFRunLoopDefaultMode global")]
pub(super) fn run_loop_default_mode() -> StringRef {
	// SAFETY: `kCFRunLoopDefaultMode` is an immutable CoreFoundation global symbol.
	unsafe { kCFRunLoopDefaultMode }
}

#[expect(unsafe_code, reason = "Fetches main thread CFRunLoop")]
pub(super) fn run_loop_main() -> RunLoopRef {
	// SAFETY: Pure query returning the process main thread's CFRunLoopRef.
	unsafe { CFRunLoopGetMain() }
}

#[expect(unsafe_code, reason = "Removes source from CoreFoundation run loop")]
pub(super) fn run_loop_remove_source(run_loop: RunLoopRef, source: RunLoopSourceRef) {
	if run_loop.is_null() || source.is_null() {
		return;
	}
	let mode = run_loop_default_mode();
	// SAFETY: Detaches `source` from `run_loop` in default mode.
	unsafe { CFRunLoopRemoveSource(run_loop, source, mode) };
}

#[expect(unsafe_code, reason = "Runs current thread CFRunLoop")]
pub(super) fn run_loop_run() {
	// SAFETY: Blocks current thread processing registered CoreFoundation sources until stopped.
	unsafe { CFRunLoopRun() };
}

#[expect(unsafe_code, reason = "Stops target CFRunLoop")]
pub(super) fn run_loop_stop(run_loop: RunLoopRef) {
	if !run_loop.is_null() {
		// SAFETY: Stops the valid target CFRunLoopRef.
		unsafe { CFRunLoopStop(run_loop) };
	}
}

#[expect(unsafe_code, reason = "Allocates owned CFString from UTF-8 bytes")]
pub(super) fn string(bytes: &[u8]) -> Option<Owned> {
	let len = isize::try_from(bytes.len()).ok()?;
	let alloc = allocator_default();
	// SAFETY: Copies UTF-8 bytes into an owned CoreFoundation string.
	let raw =
		unsafe { CFStringCreateWithBytes(alloc, bytes.as_ptr(), len, STRING_ENCODING_UTF8, 0_u8) };
	Owned::new(raw)
}
