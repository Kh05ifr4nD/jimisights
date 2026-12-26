#[expect(unsafe_code, reason = "CoreGraphics display topology bindings")]
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
	fn CGDisplayBounds(display: DirectDisplayId) -> CgRect;
	fn CGDisplayCopyAllDisplayModes(
		display: DirectDisplayId, options: cf::DictionaryRef,
	) -> cf::ArrayRef;
	fn CGDisplayCopyDisplayMode(display: DirectDisplayId) -> DisplayModeRef;
	fn CGDisplayIsActive(display: DirectDisplayId) -> i32;
	fn CGDisplayIsInHWMirrorSet(display: DirectDisplayId) -> i32;
	fn CGDisplayIsInMirrorSet(display: DirectDisplayId) -> i32;
	fn CGDisplayMirrorsDisplay(display: DirectDisplayId) -> DirectDisplayId;
	fn CGDisplayModeGetIOFlags(mode: DisplayModeRef) -> u32;
	fn CGDisplayModeGetPixelHeight(mode: DisplayModeRef) -> usize;
	fn CGDisplayModeGetPixelWidth(mode: DisplayModeRef) -> usize;
	fn CGDisplayModelNumber(display: DirectDisplayId) -> u32;
	fn CGDisplayPrimaryDisplay(display: DirectDisplayId) -> DirectDisplayId;
	fn CGDisplayRegisterReconfigurationCallback(
		callback: ReconfigCallback, user_info: *mut c_void,
	) -> i32;
	fn CGDisplayRemoveReconfigurationCallback(
		callback: ReconfigCallback, user_info: *mut c_void,
	) -> i32;
	fn CGDisplayRotation(display: DirectDisplayId) -> f64;
	fn CGDisplayVendorNumber(display: DirectDisplayId) -> u32;
	fn CGGetOnlineDisplayList(
		max_displays: u32, online_displays: *mut DirectDisplayId, display_count: *mut u32,
	) -> i32;
}

#[expect(unsafe_code, reason = "libSystem C99 lround binding")]
#[link(name = "System")]
unsafe extern "C" {
	fn lround(val: f64) -> c_long;
}

use core::ffi::{c_long, c_void};
use core::ptr;

use jimisights_core::geometry::{DisplayRect, DisplayTopology};
use jimisights_core::protocol::Rotation;
use jimisights_core::selection::{DisplayCandidate, DisplaySelector, ModeSelector, PixelMode};

use super::cf;
use crate::log_error;

pub(super) const BEGIN_CONFIG_FLAG: u32 = 1_u32;
const K_DISPLAY_MODE_STRETCHED_FLAG: u32 = 0x0000_0800_u32;
const MAX_ONLINE_DISPLAYS: usize = 32_usize;
const MAX_ONLINE_DISPLAYS_PROBE: usize = 33_usize;
const MODE_NATIVE_FLAG: u32 = 0x0200_0000_u32;
const ROUND_BOUND_F64: f64 = 1_073_741_824.0_f64;

#[derive(Clone, Copy)]
#[repr(C)]
pub(super) struct CgPoint(pub(super) f64, pub(super) f64);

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

pub(super) type DirectDisplayId = u32;
type DisplayModeRef = *const c_void;

pub(super) struct DisplayWatcher {
	callback: ReconfigCallback,
	user_info: *mut c_void,
	registered: bool,
}

impl DisplayWatcher {
	#[expect(
		unsafe_code,
		reason = "Registers CoreGraphics display reconfiguration callback"
	)]
	pub(super) fn register(callback: ReconfigCallback, user_info: *mut c_void) -> Self {
		// SAFETY: Registers display reconfiguration callback with live context pointer.
		let registered =
			unsafe { CGDisplayRegisterReconfigurationCallback(callback, user_info) } == 0_i32;
		Self {
			callback,
			user_info,
			registered,
		}
	}
}

impl Drop for DisplayWatcher {
	#[expect(
		unsafe_code,
		reason = "Unregisters CoreGraphics display reconfiguration callback"
	)]
	fn drop(&mut self) {
		if self.registered {
			// SAFETY: Removes the previously registered callback before context leaves scope.
			let status =
				unsafe { CGDisplayRemoveReconfigurationCallback(self.callback, self.user_info) };
			if status != 0_i32 {
				log_error(b"failed to remove display reconfiguration callback");
			}
		}
	}
}

pub(super) type ReconfigCallback = unsafe extern "C" fn(DirectDisplayId, u32, *mut c_void);

#[cold]
#[inline(never)]
fn cg_rect_to_display_rect(rect: CgRect) -> Option<DisplayRect> {
	let origin_x = round_f64_to_i32(rect.origin.0)?;
	let origin_y = round_f64_to_i32(rect.origin.1)?;
	let width = round_f64_to_u32(rect.size.width)?;
	let height = round_f64_to_u32(rect.size.height)?;
	DisplayRect::try_new(origin_x, origin_y, width, height)
}

#[expect(
	unsafe_code,
	reason = "Queries CoreGraphics online display list and EDID identifiers"
)]
fn find_touch_display(vendor_id: u32, model_id: u32) -> Option<DirectDisplayId> {
	let mut displays = [0_u32; MAX_ONLINE_DISPLAYS_PROBE];
	let mut count = 0_u32;
	// SAFETY: Single-shot probe with 33 slots detects >32 displays without TOCTOU truncation.
	let status = unsafe {
		CGGetOnlineDisplayList(
			u32::try_from(MAX_ONLINE_DISPLAYS_PROBE).unwrap_or(33_u32),
			displays.as_mut_ptr(),
			&raw mut count,
		)
	};
	let valid_len = usize::try_from(count).ok()?;
	if status != 0_i32 || valid_len == 0_usize || valid_len > MAX_ONLINE_DISPLAYS {
		return None;
	}
	let active = displays.get(..valid_len)?;
	let mut selector = DisplaySelector::new(vendor_id, model_id);
	for &display_id in active {
		// SAFETY: Queries immutable CoreGraphics EDID vendor number.
		let vendor = unsafe { CGDisplayVendorNumber(display_id) };
		// SAFETY: Queries immutable CoreGraphics EDID model number.
		let model = unsafe { CGDisplayModelNumber(display_id) };
		selector.observe(DisplayCandidate {
			display_id,
			vendor,
			model,
		});
	}
	selector.finish()
}

#[expect(unsafe_code, reason = "Queries CoreGraphics active display status")]
fn is_display_active(display_id: DirectDisplayId) -> bool {
	// SAFETY: Pure query checking whether `display_id` is currently active.
	unsafe { CGDisplayIsActive(display_id) != 0_i32 }
}

#[expect(
	unsafe_code,
	reason = "Queries current CoreGraphics display mode stretched flag"
)]
fn is_mode_stretched(display_id: DirectDisplayId) -> bool {
	// SAFETY: Returns an owned CGDisplayModeRef for the active mode of `display_id`, or null.
	let mode_raw = unsafe { CGDisplayCopyDisplayMode(display_id) };
	let Some(mode) = cf::Owned::new(mode_raw) else {
		return false;
	};
	// SAFETY: `mode` wraps a valid owned CGDisplayModeRef.
	let io_flags = unsafe { CGDisplayModeGetIOFlags(mode.as_ptr()) };
	(io_flags & K_DISPLAY_MODE_STRETCHED_FLAG) != 0_u32
}

#[expect(
	unsafe_code,
	reason = "Queries CoreGraphics physical pixel modes and native flags"
)]
fn query_native_dimensions(display_id: DirectDisplayId) -> Option<(u32, u32)> {
	// SAFETY: Returns an owned CFArray of CGDisplayModeRef values.
	let modes_raw = unsafe { CGDisplayCopyAllDisplayModes(display_id, ptr::null()) };
	let modes = cf::Owned::new(modes_raw)?;
	let count = cf::array_len(&modes);
	let mut selector = ModeSelector::new();
	let mut idx = 0_isize;
	while idx < count {
		let mode = cf::array_get(&modes, idx);
		idx = idx.saturating_add(1_isize);
		if mode.is_null() {
			continue;
		}
		// SAFETY: `mode` is a valid borrowed CGDisplayModeRef element.
		let io_flags = unsafe { CGDisplayModeGetIOFlags(mode) };
		if (io_flags & K_DISPLAY_MODE_STRETCHED_FLAG) != 0_u32 {
			continue;
		}
		// SAFETY: `mode` is a valid borrowed CGDisplayModeRef element.
		let pixel_w = unsafe { CGDisplayModeGetPixelWidth(mode) };
		// SAFETY: `mode` is a valid borrowed CGDisplayModeRef element.
		let pixel_h = unsafe { CGDisplayModeGetPixelHeight(mode) };
		if let (Ok(width), Ok(height)) = (u32::try_from(pixel_w), u32::try_from(pixel_h)) {
			selector.observe(PixelMode {
				width,
				height,
				is_native: (io_flags & MODE_NATIVE_FLAG) != 0_u32,
			});
		}
	}
	selector
		.finish()
		.map(|mode| (mode.width().get(), mode.height().get()))
}

#[cold]
#[inline(never)]
#[expect(
	unsafe_code,
	reason = "Queries CoreGraphics display bounds, mirroring, and rotation"
)]
pub(super) fn query_topology(
	vendor_id: u32, model_id: u32,
) -> (Option<DisplayTopology>, Rotation) {
	let Some(touch_id) = find_touch_display(vendor_id, model_id) else {
		return (None, Rotation::Deg0);
	};
	// SAFETY: Queries immutable CoreGraphics display rotation.
	let rotation_deg = unsafe { CGDisplayRotation(touch_id) };
	let rotation = round_f64_to_i32(rotation_deg).map_or(Rotation::Deg0, Rotation::from_degrees);
	// SAFETY: Queries software mirror membership.
	let software_mirror = unsafe { CGDisplayIsInMirrorSet(touch_id) } != 0_i32;
	// SAFETY: Queries hardware mirror membership.
	let hardware_mirror = unsafe { CGDisplayIsInHWMirrorSet(touch_id) } != 0_i32;
	let mirrored = software_mirror || hardware_mirror;
	let target_id = if mirrored {
		resolve_mirror_target(touch_id, hardware_mirror)
	} else {
		touch_id
	};
	if !is_display_active(target_id) {
		return (None, Rotation::Deg0);
	}
	// SAFETY: Queries target display bounds in global coordinates.
	let bounds = unsafe { CGDisplayBounds(target_id) };
	let Some(rect) = cg_rect_to_display_rect(bounds) else {
		return (None, rotation);
	};
	let topology = if mirrored && !is_mode_stretched(touch_id) && !is_mode_stretched(target_id) {
		if let Some((native_w, native_h)) = query_native_dimensions(touch_id) {
			DisplayTopology::try_mirrored(rect, native_w, native_h, rotation)
		} else {
			DisplayTopology::try_mirrored(rect, rect.width(), rect.height(), Rotation::Deg0)
		}
	} else {
		Some(DisplayTopology::extended(rect))
	};
	(topology, rotation)
}

#[expect(
	unsafe_code,
	reason = "Resolves primary display for software or hardware mirror set"
)]
fn resolve_mirror_target(touch_id: DirectDisplayId, hardware_mirror: bool) -> DirectDisplayId {
	// SAFETY: Resolves the primary display mirrored by `touch_id`.
	let mirrored_master = unsafe { CGDisplayMirrorsDisplay(touch_id) };
	if mirrored_master != 0_u32 {
		return mirrored_master;
	}
	if hardware_mirror {
		// SAFETY: Resolves the primary display in a hardware mirror set.
		let primary = unsafe { CGDisplayPrimaryDisplay(touch_id) };
		if primary != 0_u32 && is_display_active(primary) {
			return primary;
		}
	}
	touch_id
}

fn round_f64_to_i32(val: f64) -> Option<i32> {
	round_f64_to_i32_bounded(val, -ROUND_BOUND_F64)
}

#[expect(
	unsafe_code,
	reason = "Calls libSystem C99 lround after checking finite range bounds"
)]
fn round_f64_to_i32_bounded(val: f64, min_bound: f64) -> Option<i32> {
	if !(min_bound..=ROUND_BOUND_F64).contains(&val) {
		return None;
	}
	// SAFETY: `val` is finite and within `[min_bound, 2^30]`, so `lround` fits in `i32`.
	i32::try_from(unsafe { lround(val) }).ok()
}

fn round_f64_to_u32(val: f64) -> Option<u32> {
	u32::try_from(round_f64_to_i32_bounded(val, 1.0_f64)?).ok()
}
