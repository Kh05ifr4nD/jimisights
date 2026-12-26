#[expect(unsafe_code, reason = "CoreGraphics display topology bindings")]
#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
	fn CGDisplayBounds(display: DirectDisplayId) -> CgRect;
	fn CGDisplayCopyAllDisplayModes(
		display: DirectDisplayId, options: cf::DictionaryRef,
	) -> cf::ArrayRef;
	fn CGDisplayIsBuiltin(display: DirectDisplayId) -> u32;
	fn CGDisplayIsInHWMirrorSet(display: DirectDisplayId) -> u32;
	fn CGDisplayIsInMirrorSet(display: DirectDisplayId) -> u32;
	fn CGDisplayMirrorsDisplay(display: DirectDisplayId) -> DirectDisplayId;
	fn CGDisplayModeGetIOFlags(mode: DisplayModeRef) -> u32;
	fn CGDisplayModeGetPixelHeight(mode: DisplayModeRef) -> usize;
	fn CGDisplayModeGetPixelWidth(mode: DisplayModeRef) -> usize;
	fn CGDisplayModelNumber(display: DirectDisplayId) -> u32;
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

use core::arch::asm;
use core::ffi::c_void;
use core::ptr;

use jimisights_core::geometry::{DisplayRect, DisplayTopology};
use jimisights_core::protocol::Rotation;
use jimisights_core::selection::{
	DisplayCandidate, DisplaySelector, PixelMode, select_better_mode,
};

use super::cf;

pub(super) const BEGIN_CONFIG_FLAG: u32 = 1_u32;
const MAX_ONLINE_DISPLAYS: usize = 16_usize;
const MODE_NATIVE_FLAG: u32 = 0x0200_0000_u32;
const ROUND_BOUND_F64: f64 = 1_073_741_824.0_f64;

#[derive(Clone, Copy)]
#[repr(C)]
pub(super) struct CgPoint(pub(super) f64, pub(super) f64);

#[derive(Clone, Copy)]
#[repr(C)]
pub(super) struct CgRect {
	pub(super) origin: CgPoint,
	pub(super) size: CgSize,
}

#[derive(Clone, Copy)]
#[repr(C)]
pub(super) struct CgSize {
	pub(super) width: f64,
	pub(super) height: f64,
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
			let _status =
				unsafe { CGDisplayRemoveReconfigurationCallback(self.callback, self.user_info) };
		}
	}
}

pub(super) type ReconfigCallback = unsafe extern "C" fn(DirectDisplayId, u32, *mut c_void);

#[cold]
#[inline(never)]
pub(super) fn cg_rect_to_display_rect(rect: CgRect) -> Option<DisplayRect> {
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
fn find_touch_display(
	vendor_id: u32, model_id: u32, explicit_display: bool,
) -> Option<DirectDisplayId> {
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
	let mut selector = DisplaySelector::new(vendor_id, model_id);
	for &display_id in active {
		// SAFETY: Queries immutable CoreGraphics EDID vendor number.
		let vendor = unsafe { CGDisplayVendorNumber(display_id) };
		// SAFETY: Queries immutable CoreGraphics EDID model number.
		let model = unsafe { CGDisplayModelNumber(display_id) };
		// SAFETY: Queries whether display is built-in.
		let is_builtin = unsafe { CGDisplayIsBuiltin(display_id) } != 0_u32;
		selector.observe(DisplayCandidate {
			display_id,
			vendor,
			model,
			is_builtin,
		});
	}
	selector.finish(explicit_display)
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
	let mut best: Option<PixelMode> = None;
	let mut idx = 0_isize;
	while idx < count {
		let mode = cf::array_get(&modes, idx);
		if !mode.is_null() {
			// SAFETY: `mode` is a valid borrowed CGDisplayModeRef element.
			let pixel_w = unsafe { CGDisplayModeGetPixelWidth(mode) };
			// SAFETY: `mode` is a valid borrowed CGDisplayModeRef element.
			let pixel_h = unsafe { CGDisplayModeGetPixelHeight(mode) };
			// SAFETY: `mode` is a valid borrowed CGDisplayModeRef element.
			let io_flags = unsafe { CGDisplayModeGetIOFlags(mode) };
			if let (Ok(width), Ok(height)) = (u32::try_from(pixel_w), u32::try_from(pixel_h)) {
				let candidate = PixelMode {
					width,
					height,
					is_native: (io_flags & MODE_NATIVE_FLAG) != 0_u32,
				};
				best = select_better_mode(best, candidate);
			}
		}
		idx = idx.saturating_add(1_isize);
	}
	best.map(|mode| (mode.width, mode.height))
}

#[cold]
#[inline(never)]
#[expect(
	unsafe_code,
	reason = "Queries CoreGraphics display bounds, mirroring, and rotation"
)]
pub(super) fn query_topology(
	vendor_id: u32, model_id: u32, explicit_display: bool,
) -> (Option<DisplayTopology>, Rotation) {
	let Some(touch_id) = find_touch_display(vendor_id, model_id, explicit_display) else {
		return (None, Rotation::Deg0);
	};
	// SAFETY: Queries immutable CoreGraphics display rotation.
	let rotation_deg = unsafe { CGDisplayRotation(touch_id) };
	let rotation = round_f64_to_i32(rotation_deg).map_or(Rotation::Deg0, Rotation::from_degrees);
	// SAFETY: Queries software mirror membership.
	let software_mirror = unsafe { CGDisplayIsInMirrorSet(touch_id) } != 0_u32;
	// SAFETY: Queries hardware mirror membership.
	let hardware_mirror = unsafe { CGDisplayIsInHWMirrorSet(touch_id) } != 0_u32;

	if software_mirror || hardware_mirror {
		// SAFETY: Resolves the actual primary display mirrored by `touch_id`.
		let mirrored_master = unsafe { CGDisplayMirrorsDisplay(touch_id) };
		let target_id = if mirrored_master != 0_u32 {
			mirrored_master
		} else {
			touch_id
		};
		// SAFETY: Queries target mirrored display bounds in global coordinates.
		let main_bounds = unsafe { CGDisplayBounds(target_id) };
		let Some(main_rect) = cg_rect_to_display_rect(main_bounds) else {
			return (None, rotation);
		};
		let (native_w, native_h) = query_native_dimensions(touch_id)
			.unwrap_or_else(|| (main_rect.width(), main_rect.height()));
		return (
			DisplayTopology::try_mirrored(main_rect, native_w, native_h, rotation),
			rotation,
		);
	}

	// SAFETY: Queries touchscreen display bounds in global coordinates.
	let touch_bounds = unsafe { CGDisplayBounds(touch_id) };
	let Some(touch_rect) = cg_rect_to_display_rect(touch_bounds) else {
		return (None, rotation);
	};
	(Some(DisplayTopology::extended(touch_rect)), rotation)
}

#[expect(
	unsafe_code,
	reason = "Uses ARM64 fcvtas for exact single-rounding f64-to-i32 conversion"
)]
fn round_f64_to_i32(val: f64) -> Option<i32> {
	if !(-ROUND_BOUND_F64..=ROUND_BOUND_F64).contains(&val) {
		return None;
	}
	// SAFETY: Pure register-only ARM64 `fcvtas` rounds finite `val` in `[-2^30, 2^30]`
	// to nearest `i32` (ties away from zero) with no memory access, stack use, or NZCV flag writes.
	let rounded = unsafe {
		let out: i32;
		asm!(
			"fcvtas {out:w}, {val:d}",
			val = in(vreg) val,
			out = lateout(reg) out,
			options(pure, nomem, nostack, preserves_flags),
		);
		out
	};
	Some(rounded)
}

#[expect(
	unsafe_code,
	reason = "Uses ARM64 fcvtas for exact single-rounding positive f64-to-u32 conversion"
)]
fn round_f64_to_u32(val: f64) -> Option<u32> {
	if !(1.0_f64..=ROUND_BOUND_F64).contains(&val) {
		return None;
	}
	// SAFETY: Pure register-only ARM64 `fcvtas` rounds finite `val` in `[1.0, 2^30]`
	// to a positive integer in `1..=2^30` whose signed and unsigned 32-bit representations match,
	// with no memory access, stack use, or NZCV flag writes.
	let rounded = unsafe {
		let out: u32;
		asm!(
			"fcvtas {out:w}, {val:d}",
			val = in(vreg) val,
			out = lateout(reg) out,
			options(pure, nomem, nostack, preserves_flags),
		);
		out
	};
	Some(rounded)
}
