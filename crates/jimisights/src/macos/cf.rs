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
	fn CFBooleanGetTypeID() -> usize;
	fn CFBooleanGetValue(boolean: TypeRef) -> u8;
	fn CFDictionaryCreate(
		allocator: AllocatorRef, keys: *const *const c_void, values: *const *const c_void,
		num_values: isize, key_callbacks: *const c_void, value_callbacks: *const c_void,
	) -> DictionaryRef;
	fn CFDictionaryGetTypeID() -> usize;
	fn CFDictionaryGetValue(dict: DictionaryRef, key: *const c_void) -> *const c_void;
	fn CFEqual(cf1: TypeRef, cf2: TypeRef) -> u8;
	fn CFGetTypeID(cf: TypeRef) -> usize;
	fn CFNotificationCenterAddObserver(
		center: NotificationCenterRef, observer: *const c_void, callback: NotificationCallback,
		name: StringRef, object: *const c_void, suspension_behavior: isize,
	);
	fn CFNotificationCenterGetDarwinNotifyCenter() -> NotificationCenterRef;
	fn CFNotificationCenterGetDistributedCenter() -> NotificationCenterRef;
	fn CFNotificationCenterRemoveObserver(
		center: NotificationCenterRef, observer: *const c_void, name: StringRef,
		object: *const c_void,
	);
	fn CFNumberCreate(
		allocator: AllocatorRef, number_type: isize, value_ptr: *const c_void,
	) -> NumberRef;
	fn CFNumberGetTypeID() -> usize;
	fn CFNumberGetValue(number: NumberRef, number_type: isize, value_ptr: *mut c_void) -> u8;
	fn CFRelease(cf_obj: TypeRef);
	fn CFRetain(cf_obj: TypeRef) -> TypeRef;
	fn CFRunLoopAddSource(run_loop: RunLoopRef, source: RunLoopSourceRef, mode: StringRef);
	fn CFRunLoopGetMain() -> RunLoopRef;
	fn CFRunLoopRemoveSource(run_loop: RunLoopRef, source: RunLoopSourceRef, mode: StringRef);
	fn CFRunLoopRun();
	fn CFRunLoopStop(run_loop: RunLoopRef);
	fn CFSetApplyFunction(the_set: SetRef, applier: SetApplierFunction, context: *mut c_void);
	fn CFSetGetCount(the_set: SetRef) -> isize;
	fn CFStringCreateWithBytes(
		alloc: AllocatorRef, bytes: *const u8, num_bytes: isize, encoding: u32,
		is_external_representation: u8,
	) -> StringRef;
	fn CFStringGetTypeID() -> usize;
}

use core::ffi::c_void;
use core::ptr::{self, NonNull};

const DARWIN_SUSPENSION_BEHAVIOR: isize = 1_isize;
const NOTIFICATION_DELIVER_IMMEDIATELY: isize = 4_isize;
const NUMBER_SINT32_TYPE: isize = 3_isize;
const STRING_ENCODING_UTF8: u32 = 0x0800_0100_u32;

pub(super) type AllocatorRef = *const c_void;
pub(super) type ArrayRef = *const c_void;

pub(super) struct DarwinObserver {
	center: NotificationCenterRef,
	context: *const c_void,
	name: Owned,
}

impl DarwinObserver {
	#[expect(
		unsafe_code,
		reason = "Registers CoreFoundation Darwin notification center observer"
	)]
	pub(super) fn register(
		context: *const c_void, name_bytes: &[u8], callback: NotificationCallback,
	) -> Option<Self> {
		let name = string(name_bytes)?;
		// SAFETY: Retrieves the process-lifetime Darwin notification center.
		let center = unsafe { CFNotificationCenterGetDarwinNotifyCenter() };
		if center.is_null() {
			return None;
		}
		let (ctx, cb, key) = (context, callback, name.as_ptr());
		let (obj, beh) = (ptr::null(), DARWIN_SUSPENSION_BEHAVIOR);
		// SAFETY: Registers a valid C callback and owned notification name with null object on Darwin center.
		unsafe { CFNotificationCenterAddObserver(center, ctx, cb, key, obj, beh) };
		Some(Self {
			center,
			context,
			name,
		})
	}
}

impl Drop for DarwinObserver {
	#[expect(
		unsafe_code,
		reason = "Removes CoreFoundation Darwin notification center observer"
	)]
	fn drop(&mut self) {
		// SAFETY: Unregisters the previously added Darwin observer before `self.name` is released.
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

	#[expect(
		unsafe_code,
		reason = "Retains a borrowed CoreFoundation object into an owned handle"
	)]
	pub(super) fn retain(raw: TypeRef) -> Option<Self> {
		if raw.is_null() {
			return None;
		}
		// SAFETY: `raw` is a valid non-null borrowed CoreFoundation object reference.
		Self::new(unsafe { CFRetain(raw) })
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
pub(super) type SetApplierFunction = unsafe extern "C" fn(*const c_void, *mut c_void);
pub(super) type SetRef = *const c_void;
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
	reason = "Validates CFBoolean type ID and reads boolean value"
)]
pub(super) fn boolean_value(value: TypeRef) -> Option<bool> {
	if value.is_null() {
		return None;
	}
	// SAFETY: Pure query returning the static CFBoolean type identifier.
	let bool_type_id = unsafe { CFBooleanGetTypeID() };
	if type_id(value) != bool_type_id {
		return None;
	}
	// SAFETY: Verified `value` has CFBoolean type before calling `CFBooleanGetValue`.
	Some(unsafe { CFBooleanGetValue(value) != 0_u8 })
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

#[expect(
	unsafe_code,
	reason = "Validates CFDictionary type ID and looks up borrowed value"
)]
pub(super) fn dictionary_get(dict: DictionaryRef, key: *const c_void) -> *const c_void {
	if dict.is_null() || key.is_null() {
		return ptr::null();
	}
	// SAFETY: Pure query returning the static CFDictionary type identifier.
	let dict_type_id = unsafe { CFDictionaryGetTypeID() };
	if type_id(dict) != dict_type_id {
		return ptr::null();
	}
	// SAFETY: Verified `dict` is a CFDictionaryRef and `key` is non-null.
	unsafe { CFDictionaryGetValue(dict, key) }
}

#[expect(
	unsafe_code,
	reason = "Compares two non-null CoreFoundation objects via CFEqual"
)]
pub(super) fn equal(lhs: TypeRef, rhs: TypeRef) -> bool {
	if lhs.is_null() || rhs.is_null() {
		return false;
	}
	// SAFETY: Both `lhs` and `rhs` are valid non-null CoreFoundation object references.
	unsafe { CFEqual(lhs, rhs) != 0_u8 }
}

#[expect(unsafe_code, reason = "Validates CFString runtime type identifier")]
pub(super) fn is_string(value: TypeRef) -> bool {
	if value.is_null() {
		return false;
	}
	// SAFETY: Pure query returning the static CFString type identifier.
	let str_type_id = unsafe { CFStringGetTypeID() };
	type_id(value) == str_type_id
}

#[expect(unsafe_code, reason = "Allocates owned CFNumber from i32")]
pub(super) fn number_i32(val: i32) -> Option<Owned> {
	let alloc = allocator_default();
	// SAFETY: Passes stack pointer to `val` matching `NUMBER_SINT32_TYPE`.
	let raw = unsafe { CFNumberCreate(alloc, NUMBER_SINT32_TYPE, ptr::from_ref(&val).cast()) };
	Owned::new(raw)
}

#[expect(
	unsafe_code,
	reason = "Validates CFNumber type ID and extracts i32 value"
)]
pub(super) fn number_read_i32(number: NumberRef) -> Option<i32> {
	if number.is_null() {
		return None;
	}
	// SAFETY: Pure query returning the static CFNumber type identifier.
	let num_type_id = unsafe { CFNumberGetTypeID() };
	if type_id(number) != num_type_id {
		return None;
	}
	let mut val = 0_i32;
	// SAFETY: Verified `number` has CFNumber type before calling `CFNumberGetValue`.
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

#[expect(
	unsafe_code,
	reason = "Iterates all elements of owned CFSet via CFSetApplyFunction"
)]
pub(super) fn set_apply<F: FnMut(*const c_void)>(set: &Owned, mut visitor: F) {
	#[expect(
		unsafe_code,
		reason = "CFSetApplyFunction C trampoline invoking Rust closure"
	)]
	unsafe extern "C" fn trampoline<F: FnMut(*const c_void)>(
		value: *const c_void, context: *mut c_void,
	) {
		// SAFETY: `context` points to live stack `visitor` for the duration of `CFSetApplyFunction`.
		let callback = unsafe { &mut *context.cast::<F>() };
		callback(value);
	}
	let ctx = ptr::from_mut(&mut visitor).cast::<c_void>();
	// SAFETY: `set` is a valid non-null CFSetRef and `ctx` lives for the entire synchronous traversal.
	unsafe { CFSetApplyFunction(set.as_ptr(), trampoline::<F>, ctx) };
}

#[expect(unsafe_code, reason = "Reads element count of owned CFSet")]
pub(super) fn set_count(set: &Owned) -> isize {
	// SAFETY: `set` wraps a valid non-null CFSetRef.
	unsafe { CFSetGetCount(set.as_ptr()) }
}

#[cold]
#[inline(never)]
#[expect(unsafe_code, reason = "Allocates owned CFString from UTF-8 bytes")]
pub(super) fn string(bytes: &[u8]) -> Option<Owned> {
	let len = isize::try_from(bytes.len()).ok()?;
	let alloc = allocator_default();
	// SAFETY: Copies UTF-8 bytes into an owned CoreFoundation string.
	let raw =
		unsafe { CFStringCreateWithBytes(alloc, bytes.as_ptr(), len, STRING_ENCODING_UTF8, 0_u8) };
	Owned::new(raw)
}

#[expect(unsafe_code, reason = "Queries CoreFoundation runtime type ID")]
pub(super) fn type_id(value: TypeRef) -> usize {
	if value.is_null() {
		return 0_usize;
	}
	// SAFETY: `value` is a non-null CoreFoundation object reference.
	unsafe { CFGetTypeID(value) }
}
