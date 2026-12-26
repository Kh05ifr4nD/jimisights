//! Verified integer coordinate mapping for extended, mirrored, and rotated displays.
#[cfg(verus_only)]
#[path = "geometry_proofs.rs"]
pub mod proofs;

#[cfg(verus_only)]
pub use proofs::{
	SpecMirrorFit, lemma_map_touch_point_monotone, lemma_round_scale_half_unit_error,
	lemma_round_scale_monotone, spec_mirror_fit_centered, spec_reference_mirror_fit,
};

use core::num::{NonZeroU32, NonZeroU64};

#[cfg(not(verus_only))]
use vstd::prelude::verus;
#[cfg(verus_only)]
use vstd::prelude::*;

#[cfg(verus_only)]
use self::proofs::{
	lemma_linear_endpoints, lemma_mirror_fit_centered, lemma_mirrored_axis_bound,
	lemma_round_scale_bound,
};
use crate::protocol::{RAW_X_MAX, RAW_Y_MAX, Rotation};

verus! {

const COORD_END_EXCLUSIVE: i32 = 49_152;

/// Maximum supported display origin coordinate along either axis.
pub const COORD_MAX: i32 = 32_768;

/// Minimum supported display coordinate along either axis.
pub const COORD_MIN: i32 = -32_768;

/// Maximum supported display width or height in points/pixels.
pub const DIM_MAX: u32 = 16_384;

#[cfg(verus_only)]
pub(crate) const RATIO_DENOM_MAX: u64 = 0x1000_0000;

/// Bounded integer pointer coordinate in global `CoreGraphics` display space.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DisplayPoint(i32, i32);

impl DisplayPoint {
    /// Returns the origin display point `(0, 0)`.
    #[must_use]
    pub const fn const_default() -> (point: Self)
        ensures
            point == Self::spec_default(),
            point.spec_coord_x() == 0,
            point.spec_coord_y() == 0,
        no_unwind
    {
        Self(0_i32, 0_i32)
    }

    /// Returns the horizontal coordinate in global display space.
    #[must_use]
    pub const fn coord_x(self) -> (val: i32)
        ensures
            val == self.spec_coord_x(),
            COORD_MIN <= val < COORD_MAX + DIM_MAX,
        no_unwind
    {
        proof {
            use_type_invariant(self);
        }
        self.0
    }

    /// Returns the vertical coordinate in global display space.
    #[must_use]
    pub const fn coord_y(self) -> (val: i32)
        ensures
            val == self.spec_coord_y(),
            COORD_MIN <= val < COORD_MAX + DIM_MAX,
        no_unwind
    {
        proof {
            use_type_invariant(self);
        }
        self.1
    }

    pub proof fn lemma_in_bounds(tracked &self)
        ensures
            COORD_MIN <= self.spec_coord_x() < COORD_MAX + DIM_MAX,
            COORD_MIN <= self.spec_coord_y() < COORD_MAX + DIM_MAX,
    {
        use_type_invariant(self);
    }

    pub closed spec fn spec_coord_x(self) -> i32 {
        self.0
    }

    pub closed spec fn spec_coord_y(self) -> i32 {
        self.1
    }

    pub closed spec fn spec_default() -> Self {
        Self(0, 0)
    }

    /// Constructs a validated `DisplayPoint`.
    #[must_use]
    pub const fn try_new(coord_x: i32, coord_y: i32) -> (point: Option<Self>)
        ensures
            match point {
                Some(valid) => valid.spec_coord_x() == coord_x && valid.spec_coord_y() == coord_y
                    && COORD_MIN <= coord_x < COORD_MAX + DIM_MAX && COORD_MIN <= coord_y
                    < COORD_MAX + DIM_MAX,
                None => !(COORD_MIN <= coord_x < COORD_MAX + DIM_MAX && COORD_MIN <= coord_y
                    < COORD_MAX + DIM_MAX),
            },
    {
        if coord_x < COORD_MIN || coord_x >= COORD_END_EXCLUSIVE || coord_y < COORD_MIN || coord_y
            >= COORD_END_EXCLUSIVE {
            None
        } else {
            Some(Self(coord_x, coord_y))
        }
    }

    #[verifier::type_invariant]
    closed spec fn wf(self) -> bool {
        COORD_MIN <= self.0 < COORD_MAX + DIM_MAX && COORD_MIN <= self.1 < COORD_MAX + DIM_MAX
    }
}

impl Default for DisplayPoint {
    fn default() -> Self {
        Self::const_default()
    }
}

/// Validated axis-aligned display rectangle in global `CoreGraphics` coordinates.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DisplayRect {
    origin_x: i32,
    origin_y: i32,
    width: NonZeroU32,
    height: NonZeroU32,
}

impl DisplayRect {
    /// Returns whether `point` lies within the half-open rectangle `[origin, origin + span)`.
    #[must_use]
    pub const fn contains(self, point: DisplayPoint) -> (inside: bool)
        ensures
            inside == self.contains_point(point),
    {
        proof {
            use_type_invariant(self);
        }
        #[expect(
						clippy::arithmetic_side_effects,
						clippy::cast_possible_wrap,
						reason = "Verus verifies origin in [-32768, 32768] and span in [1, 16384], so origin + span fits in i32"
				)]
        let (end_x, end_y) = (
            self.origin_x + (self.width.get() as i32),
            self.origin_y + (self.height.get() as i32),
        );
        let point_x = point.coord_x();
        let point_y = point.coord_y();
        point_x >= self.origin_x && point_x < end_x && point_y >= self.origin_y && point_y < end_y
    }

    pub open spec fn contains_point(self, point: DisplayPoint) -> bool {
        (self.spec_origin_x() as int) <= (point.spec_coord_x() as int) && (
        point.spec_coord_x() as int) < (self.spec_origin_x() as int) + (self.spec_width() as int)
            && (self.spec_origin_y() as int) <= (point.spec_coord_y() as int) && (
        point.spec_coord_y() as int) < (self.spec_origin_y() as int) + (self.spec_height() as int)
    }

    /// Returns whether two validated display rectangles have identical geometry.
    #[must_use]
    pub const fn equals(self, other: Self) -> (equal: bool)
        ensures
            equal == (self == other),
        no_unwind
    {
        proof {
            vstd::std_specs::nonzero::axiom_view_nonzero_from_primitive_eq(self.width);
            vstd::std_specs::nonzero::axiom_view_nonzero_from_primitive_eq(other.width);
            vstd::std_specs::nonzero::axiom_view_nonzero_from_primitive_eq(self.height);
            vstd::std_specs::nonzero::axiom_view_nonzero_from_primitive_eq(other.height);
        }
        self.origin_x == other.origin_x && self.origin_y == other.origin_y && self.width.get()
            == other.width.get() && self.height.get() == other.height.get()
    }

    /// Returns the positive display height.
    #[must_use]
    pub const fn height(self) -> (val: u32)
        ensures
            val == self.spec_height(),
            1 <= val <= DIM_MAX,
        no_unwind
    {
        proof {
            use_type_invariant(self);
        }
        self.height.get()
    }

    /// Returns the minimum horizontal origin coordinate.
    #[must_use]
    pub const fn origin_x(self) -> (val: i32)
        ensures
            val == self.spec_origin_x(),
            COORD_MIN <= val <= COORD_MAX,
        no_unwind
    {
        proof {
            use_type_invariant(self);
        }
        self.origin_x
    }

    /// Returns the minimum vertical origin coordinate.
    #[must_use]
    pub const fn origin_y(self) -> (val: i32)
        ensures
            val == self.spec_origin_y(),
            COORD_MIN <= val <= COORD_MAX,
        no_unwind
    {
        proof {
            use_type_invariant(self);
        }
        self.origin_y
    }

    pub closed spec fn spec_height(self) -> u32 {
        self.height@
    }

    pub closed spec fn spec_origin_x(self) -> i32 {
        self.origin_x
    }

    pub closed spec fn spec_origin_y(self) -> i32 {
        self.origin_y
    }

    pub closed spec fn spec_width(self) -> u32 {
        self.width@
    }

    /// Constructs a validated `DisplayRect`.
    #[must_use]
    pub const fn try_new(origin_x: i32, origin_y: i32, width: u32, height: u32) -> (rect: Option<
        Self,
    >)
        ensures
            match rect {
                Some(valid) => valid.spec_origin_x() == origin_x && valid.spec_origin_y()
                    == origin_y && valid.spec_width() == width && valid.spec_height() == height
                    && COORD_MIN <= origin_x <= COORD_MAX && COORD_MIN <= origin_y <= COORD_MAX && 1
                    <= width <= DIM_MAX && 1 <= height <= DIM_MAX,
                None => !(COORD_MIN <= origin_x <= COORD_MAX && COORD_MIN <= origin_y <= COORD_MAX
                    && 1 <= width <= DIM_MAX && 1 <= height <= DIM_MAX),
            },
    {
        if origin_x < COORD_MIN || origin_x > COORD_MAX || origin_y < COORD_MIN || origin_y
            > COORD_MAX || width > DIM_MAX || height > DIM_MAX {
            return None;
        }
        let (Some(valid_width), Some(valid_height)) = (
            NonZeroU32::new(width),
            NonZeroU32::new(height),
        ) else {
            return None;
        };
        Some(Self { origin_x, origin_y, width: valid_width, height: valid_height })
    }

    #[verifier::type_invariant]
    closed spec fn wf(self) -> bool {
        COORD_MIN <= self.origin_x <= COORD_MAX && COORD_MIN <= self.origin_y <= COORD_MAX && 1
            <= self.width@ <= DIM_MAX && 1 <= self.height@ <= DIM_MAX
    }

    /// Returns the positive display width.
    #[must_use]
    pub const fn width(self) -> (val: u32)
        ensures
            val == self.spec_width(),
            1 <= val <= DIM_MAX,
        no_unwind
    {
        proof {
            use_type_invariant(self);
        }
        self.width.get()
    }
}

/// Verified active display layout used to project raw touch coordinates.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DisplayTopology {
    target_rect: DisplayRect,
    crop: MirrorCrop,
}

impl DisplayTopology {
    /// Returns whether two display topologies have identical target rectangle and mirror crop.
    #[must_use]
    pub const fn equals(self, other: Self) -> (equal: bool)
        ensures
            equal == (self == other),
        no_unwind
    {
        self.target_rect.equals(other.target_rect) && self.crop.equals(other.crop)
    }

    /// Constructs an extended (independent) display topology targeting `touch_rect`.
    #[must_use]
    pub const fn extended(touch_rect: DisplayRect) -> (topology: Self)
        ensures
            topology.spec_target_rect() == touch_rect,
            topology.spec_mirror_fit() == SpecMirrorFit::Equal,
            spec_endpoints_aligned(topology, touch_rect),
    {
        proof {
            use_type_invariant(touch_rect);
            lemma_linear_endpoints(touch_rect.spec_width() as int, RAW_X_MAX as int);
            lemma_linear_endpoints(touch_rect.spec_height() as int, RAW_Y_MAX as int);
        }
        Self { target_rect: touch_rect, crop: MirrorCrop::None }
    }

    #[cfg(verus_only)]
    pub(crate) closed spec fn spec_crop(self) -> MirrorCrop {
        self.crop
    }

    #[cfg(verus_only)]
    pub closed spec fn spec_mirror_fit(self) -> SpecMirrorFit {
        match self.crop {
            MirrorCrop::None => SpecMirrorFit::Equal,
            MirrorCrop::LetterboxY(axis) => SpecMirrorFit::LetterboxY {
                margin: axis.margin as int,
                active_span: axis.active_span@ as int,
                double_denom: axis.double_denom as int,
            },
            MirrorCrop::PillarboxX(axis) => SpecMirrorFit::PillarboxX {
                margin: axis.margin as int,
                active_span: axis.active_span@ as int,
                double_denom: axis.double_denom as int,
            },
        }
    }

    pub closed spec fn spec_target_rect(self) -> DisplayRect {
        self.target_rect
    }

    /// Constructs a mirrored display topology with aspect-ratio cropping.
    #[must_use]
    pub const fn try_mirrored(
        main_rect: DisplayRect,
        native_width: u32,
        native_height: u32,
        rotation: Rotation,
    ) -> (topology: Option<Self>)
        ensures
            match topology {
                Some(valid) => 1 <= native_width <= DIM_MAX && 1 <= native_height <= DIM_MAX
                    && valid.spec_target_rect() == main_rect && valid.spec_mirror_fit()
                    == spec_reference_mirror_fit(main_rect, native_width, native_height, rotation)
                    && spec_mirror_fit_centered(
                    valid.spec_mirror_fit(),
                    main_rect,
                    native_width,
                    native_height,
                    rotation,
                ) && spec_endpoints_aligned(valid, main_rect),
                None => !(1 <= native_width <= DIM_MAX && 1 <= native_height <= DIM_MAX),
            },
    {
        if native_width == 0_u32 || native_width > DIM_MAX || native_height == 0_u32
            || native_height > DIM_MAX {
            return None;
        }
        proof {
            use_type_invariant(main_rect);
        }
        let (touch_w, touch_h) = oriented_dimensions(native_width, native_height, rotation);
        let main_w = main_rect.width();
        let main_h = main_rect.height();
        proof {
            assert(1 <= (touch_w as int) * (main_h as int) <= RATIO_DENOM_MAX as int && 1 <= (
            main_w as int) * (touch_h as int) <= RATIO_DENOM_MAX as int) by (nonlinear_arith)
                requires
                    1 <= touch_w <= DIM_MAX,
                    1 <= touch_h <= DIM_MAX,
                    1 <= main_w <= DIM_MAX,
                    1 <= main_h <= DIM_MAX,
            ;
        }
        #[expect(
						clippy::arithmetic_side_effects,
						reason = "Verus verifies aspect cross-products <= DIM_MAX^2 <= RATIO_DENOM_MAX"
				)]
        let (touch_lhs, main_rhs) = (
            (touch_w as u64) * (main_h as u64),
            (main_w as u64) * (touch_h as u64),
        );
        let crop = if touch_lhs < main_rhs {
            MirrorCrop::LetterboxY(precompute_axis_crop(RAW_Y_MAX, touch_lhs, main_rhs))
        } else if touch_lhs > main_rhs {
            MirrorCrop::PillarboxX(precompute_axis_crop(RAW_X_MAX, main_rhs, touch_lhs))
        } else {
            MirrorCrop::None
        };
        let valid = Self { target_rect: main_rect, crop };
        proof {
            lemma_linear_endpoints(main_rect.spec_width() as int, RAW_X_MAX as int);
            lemma_linear_endpoints(main_rect.spec_height() as int, RAW_Y_MAX as int);
            lemma_mirror_fit_centered(
                valid.spec_mirror_fit(),
                main_rect,
                native_width,
                native_height,
                rotation,
            );
        }
        Some(valid)
    }

    #[verifier::type_invariant]
    closed spec fn wf(self) -> bool {
        self.target_rect.wf() && self.crop.spec_is_valid()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct MirrorAxisCrop {
    pub(crate) margin: u64,
    pub(crate) active_span: NonZeroU64,
    pub(crate) double_denom: u64,
}

impl MirrorAxisCrop {
    const fn equals(self, other: Self) -> (equal: bool)
        ensures
            equal == (self == other),
        no_unwind
    {
        proof {
            vstd::std_specs::nonzero::axiom_view_nonzero_from_primitive_eq(self.active_span);
            vstd::std_specs::nonzero::axiom_view_nonzero_from_primitive_eq(other.active_span);
        }
        self.margin == other.margin && self.active_span.get() == other.active_span.get()
            && self.double_denom == other.double_denom
    }

    pub(crate) open spec fn spec_is_valid(self) -> bool {
        let max_span = 2 * (RAW_X_MAX as int) * (RATIO_DENOM_MAX as int);
        1 <= (self.active_span@ as int) <= max_span && (self.margin as int) <= (RAW_X_MAX as int)
            * (RATIO_DENOM_MAX as int) && 2 <= (self.double_denom as int) <= 2 * (
        RATIO_DENOM_MAX as int)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum MirrorCrop {
    None,
    LetterboxY(MirrorAxisCrop),
    PillarboxX(MirrorAxisCrop),
}

impl MirrorCrop {
    const fn equals(self, other: Self) -> (equal: bool)
        ensures
            equal == (self == other),
        no_unwind
    {
        match (self, other) {
            (Self::None, Self::None) => true,
            (Self::LetterboxY(lhs), Self::LetterboxY(rhs))
            | (Self::PillarboxX(lhs), Self::PillarboxX(rhs)) => lhs.equals(rhs),
            _ => false,
        }
    }

    pub(crate) open spec fn spec_is_valid(self) -> bool {
        match self {
            Self::None => true,
            Self::LetterboxY(axis) | Self::PillarboxX(axis) => axis.spec_is_valid(),
        }
    }
}

const fn clamp_raw(raw: u16, raw_max: u16) -> (clamped: u16)
    ensures
        clamped <= raw_max,
        raw <= raw_max ==> clamped == raw,
        raw > raw_max ==> clamped == raw_max,
    no_unwind
{
    if raw > raw_max {
        raw_max
    } else {
        raw
    }
}

#[cfg(verus_only)]
pub(crate) proof fn lemma_map_touch_point_coords(
    tracked topology: &DisplayTopology,
    raw_x: u16,
    raw_y: u16,
)
    ensures
        ({
            let pt = spec_map_touch_point(*topology, raw_x, raw_y);
            let target = topology.spec_target_rect();
            let cx = spec_clamp_raw(raw_x, RAW_X_MAX);
            let cy = spec_clamp_raw(raw_y, RAW_Y_MAX);
            let orig_x = target.spec_origin_x() as int;
            let orig_y = target.spec_origin_y() as int;
            let span_x = target.spec_width() as int;
            let span_y = target.spec_height() as int;
            COORD_MIN <= orig_x <= COORD_MAX && COORD_MIN <= orig_y <= COORD_MAX && 1 <= span_x
                <= DIM_MAX && 1 <= span_y <= DIM_MAX && topology.spec_crop().spec_is_valid()
                && pt.spec_coord_x() as int == match topology.spec_crop() {
                MirrorCrop::PillarboxX(axis) => spec_map_mirrored_axis(orig_x, span_x, cx, axis),
                MirrorCrop::None | MirrorCrop::LetterboxY(_) => orig_x + spec_round_scale(
                    span_x - 1,
                    cx,
                    RAW_X_MAX as int,
                ),
            } && pt.spec_coord_y() as int == match topology.spec_crop() {
                MirrorCrop::LetterboxY(axis) => spec_map_mirrored_axis(orig_y, span_y, cy, axis),
                MirrorCrop::None | MirrorCrop::PillarboxX(_) => orig_y + spec_round_scale(
                    span_y - 1,
                    cy,
                    RAW_Y_MAX as int,
                ),
            }
        }),
{
    use_type_invariant(topology);
    let target = topology.target_rect;
    let cx = spec_clamp_raw(raw_x, RAW_X_MAX);
    let cy = spec_clamp_raw(raw_y, RAW_Y_MAX);
    let orig_x = target.spec_origin_x() as int;
    let orig_y = target.spec_origin_y() as int;
    let span_x = target.spec_width() as int;
    let span_y = target.spec_height() as int;
    lemma_round_scale_bound(span_x - 1, cx, RAW_X_MAX as int);
    lemma_round_scale_bound(span_y - 1, cy, RAW_Y_MAX as int);
    match topology.crop {
        MirrorCrop::None => {},
        MirrorCrop::LetterboxY(axis) => {
            lemma_mirrored_axis_bound(orig_y, span_y, cy, axis);
        },
        MirrorCrop::PillarboxX(axis) => {
            lemma_mirrored_axis_bound(orig_x, span_x, cx, axis);
        },
    }
}

const fn map_linear_axis(origin: i32, span: u32, raw: u16, raw_max: u16) -> (coord: i32)
    requires
        COORD_MIN <= origin <= COORD_MAX,
        1 <= span <= DIM_MAX,
        raw <= raw_max,
        1 <= raw_max <= RAW_X_MAX,
    ensures
        origin as int <= coord as int,
        (coord as int) < origin as int + span as int,
        coord as int == origin as int + spec_round_scale(
            span as int - 1,
            raw as int,
            raw_max as int,
        ),
    no_unwind
{
    proof {
        assert(((span as int - 1) * (raw as int) + (raw_max as int) / 2) <= (DIM_MAX as int) * (
        RAW_X_MAX as int) + (RAW_X_MAX as int)) by (nonlinear_arith)
            requires
                1 <= span <= DIM_MAX,
                raw <= raw_max,
                1 <= raw_max <= RAW_X_MAX,
        ;
        lemma_round_scale_bound(span as int - 1, raw as int, raw_max as int);
    }
    #[expect(
				clippy::arithmetic_side_effects,
				clippy::cast_possible_truncation,
				clippy::integer_division,
				clippy::integer_division_remainder_used,
				reason = "Verus verifies exact integer rounding bounds in u64/i32 with zero overflow"
		)]
    {
        let span_minus_1 = (span - 1_u32) as u64;
        let half = (raw_max / 2_u16) as u64;
        let offset = (span_minus_1 * (raw as u64) + half) / (raw_max as u64);
        origin + (offset as i32)
    }
}

const fn map_mirrored_axis(origin: i32, span: u32, raw: u16, axis: MirrorAxisCrop) -> (coord: i32)
    requires
        COORD_MIN <= origin <= COORD_MAX,
        1 <= span <= DIM_MAX,
        raw <= RAW_X_MAX,
        axis.spec_is_valid(),
    ensures
        origin as int <= coord as int,
        (coord as int) < origin as int + span as int,
        coord as int == spec_map_mirrored_axis(origin as int, span as int, raw as int, axis),
    no_unwind
{
    let active_span = axis.active_span.get();
    let raw_u64 = raw as u64;
    proof {
        assert((axis.double_denom as int) * (raw_u64 as int) <= 2 * (RATIO_DENOM_MAX as int) * (
        RAW_X_MAX as int)) by (nonlinear_arith)
            requires
                axis.double_denom <= 2 * RATIO_DENOM_MAX,
                raw_u64 <= RAW_X_MAX,
        ;
    }
    #[expect(
				clippy::arithmetic_side_effects,
				clippy::cast_possible_truncation,
				clippy::integer_division,
				clippy::integer_division_remainder_used,
				reason = "Verus verifies NonZeroU64 active_span >= 1 and exact rounding bounds in u64/i32"
		)]
    {
        let span_minus_1 = (span - 1_u32) as u64;
        let scaled_pos = axis.double_denom * raw_u64;
        if scaled_pos <= axis.margin {
            origin
        } else if scaled_pos >= axis.margin + active_span {
            origin + (span_minus_1 as i32)
        } else {
            let rel = scaled_pos - axis.margin;
            proof {
                assert(rel < active_span);
                assert((span_minus_1 as int) * (rel as int) + (active_span as int) / 2 < (
                DIM_MAX as int) * (2 * (RAW_X_MAX as int) * (RATIO_DENOM_MAX as int)))
                    by (nonlinear_arith)
                    requires
                        span_minus_1 < DIM_MAX,
                        1 <= rel < active_span,
                        active_span as int <= 2 * (RAW_X_MAX as int) * (RATIO_DENOM_MAX as int),
                ;
                lemma_round_scale_bound(span_minus_1 as int, rel as int, active_span as int);
            }
            let offset = (span_minus_1 * rel + (active_span / 2_u64)) / active_span;
            origin + (offset as i32)
        }
    }
}

/// Maps a raw controller coordinate `(raw_x, raw_y)` into global `CoreGraphics` display coordinates.
#[must_use]
pub const fn map_touch_point(topology: DisplayTopology, raw_x: u16, raw_y: u16) -> (point:
    DisplayPoint)
    ensures
        topology.spec_target_rect().contains_point(point),
        point == spec_map_touch_point(topology, raw_x, raw_y),
    no_unwind
{
    proof {
        use_type_invariant(topology);
    }
    let clamped_x = clamp_raw(raw_x, RAW_X_MAX);
    let clamped_y = clamp_raw(raw_y, RAW_Y_MAX);
    let orig_x = topology.target_rect.origin_x();
    let orig_y = topology.target_rect.origin_y();
    let span_x = topology.target_rect.width();
    let span_y = topology.target_rect.height();
    let coord_x = match topology.crop {
        MirrorCrop::PillarboxX(axis) => map_mirrored_axis(orig_x, span_x, clamped_x, axis),
        MirrorCrop::None | MirrorCrop::LetterboxY(_) => {
            map_linear_axis(orig_x, span_x, clamped_x, RAW_X_MAX)
        },
    };
    let coord_y = match topology.crop {
        MirrorCrop::LetterboxY(axis) => map_mirrored_axis(orig_y, span_y, clamped_y, axis),
        MirrorCrop::None | MirrorCrop::PillarboxX(_) => {
            map_linear_axis(orig_y, span_y, clamped_y, RAW_Y_MAX)
        },
    };
    DisplayPoint(coord_x, coord_y)
}

#[verifier::external_body]
const fn nonzero_u64_min() -> NonZeroU64 {
    NonZeroU64::MIN
}

const fn oriented_dimensions(width: u32, height: u32, rotation: Rotation) -> (dims: (u32, u32))
    requires
        1 <= width <= DIM_MAX,
        1 <= height <= DIM_MAX,
    ensures
        1 <= dims.0 <= DIM_MAX,
        1 <= dims.1 <= DIM_MAX,
        dims == spec_oriented_dimensions(width, height, rotation),
{
    if rotation.is_portrait_swap() {
        (height, width)
    } else {
        (width, height)
    }
}

const fn precompute_axis_crop(raw_max: u16, active_num: u64, full_denom: u64) -> (axis:
    MirrorAxisCrop)
    requires
        1 <= raw_max <= RAW_X_MAX,
        1 <= active_num < full_denom,
        full_denom <= RATIO_DENOM_MAX,
    ensures
        axis.spec_is_valid(),
        (axis.margin as int) == (raw_max as int) * ((full_denom - active_num) as int),
        (axis.active_span@ as int) == 2 * (raw_max as int) * (active_num as int),
        (axis.double_denom as int) == 2 * (full_denom as int),
        2 * (axis.margin as int) + (axis.active_span@ as int) == (raw_max as int) * (
        axis.double_denom as int),
{
    let raw_max_u64 = raw_max as u64;
    proof {
        assert((raw_max_u64 as int) * ((full_denom - active_num) as int) <= (RAW_X_MAX as int) * (
        RATIO_DENOM_MAX as int) && 1 <= 2 * (raw_max_u64 as int) * (active_num as int) <= 2 * (
        RAW_X_MAX as int) * (RATIO_DENOM_MAX as int) && 2 * ((raw_max_u64 as int) * ((full_denom
            - active_num) as int)) + 2 * (raw_max_u64 as int) * (active_num as int) == (
        raw_max_u64 as int) * (2 * (full_denom as int))) by (nonlinear_arith)
            requires
                1 <= raw_max_u64 <= RAW_X_MAX as u64,
                1 <= active_num < full_denom,
                full_denom <= RATIO_DENOM_MAX,
        ;
    }
    #[expect(
				clippy::arithmetic_side_effects,
				reason = "Verus verifies precomputed mirror crop constants fit cleanly in u64"
		)]
    let (margin, active_span_raw, double_denom) = (
        raw_max_u64 * (full_denom - active_num),
        2_u64 * raw_max_u64 * active_num,
        2_u64 * full_denom,
    );
    let active_span = match NonZeroU64::new(active_span_raw) {
        Some(valid) => valid,
        None => nonzero_u64_min(),
    };
    MirrorAxisCrop { margin, active_span, double_denom }
}

pub(crate) open spec fn spec_clamp_raw(raw: u16, raw_max: u16) -> int {
    if raw > raw_max {
        raw_max as int
    } else {
        raw as int
    }
}

pub open spec fn spec_endpoints_aligned(topology: DisplayTopology, rect: DisplayRect) -> bool {
    let lo = spec_map_touch_point(topology, 0, 0);
    let hi = spec_map_touch_point(topology, RAW_X_MAX, RAW_Y_MAX);
    lo.spec_coord_x() == rect.spec_origin_x() && lo.spec_coord_y() == rect.spec_origin_y()
        && hi.spec_coord_x() as int == rect.spec_origin_x() as int + rect.spec_width() as int - 1
        && hi.spec_coord_y() as int == rect.spec_origin_y() as int + rect.spec_height() as int - 1
}

pub(crate) open spec fn spec_map_mirrored_axis(
    origin: int,
    span: int,
    raw: int,
    axis: MirrorAxisCrop,
) -> int {
    let span_minus_1 = span - 1;
    let active_span = axis.active_span@ as int;
    let scaled_pos = (axis.double_denom as int) * raw;
    if scaled_pos <= axis.margin as int {
        origin
    } else if scaled_pos >= axis.margin as int + active_span {
        origin + span_minus_1
    } else {
        origin + spec_round_scale(span_minus_1, scaled_pos - axis.margin as int, active_span)
    }
}

pub closed spec fn spec_map_touch_point(
    topology: DisplayTopology,
    raw_x: u16,
    raw_y: u16,
) -> DisplayPoint {
    let cx = spec_clamp_raw(raw_x, RAW_X_MAX);
    let cy = spec_clamp_raw(raw_y, RAW_Y_MAX);
    let orig_x = topology.target_rect.spec_origin_x() as int;
    let orig_y = topology.target_rect.spec_origin_y() as int;
    let span_x = topology.target_rect.spec_width() as int;
    let span_y = topology.target_rect.spec_height() as int;
    let coord_x = match topology.crop {
        MirrorCrop::PillarboxX(axis) => spec_map_mirrored_axis(orig_x, span_x, cx, axis),
        MirrorCrop::None | MirrorCrop::LetterboxY(_) => {
            orig_x + spec_round_scale(span_x - 1, cx, RAW_X_MAX as int)
        },
    };
    let coord_y = match topology.crop {
        MirrorCrop::LetterboxY(axis) => spec_map_mirrored_axis(orig_y, span_y, cy, axis),
        MirrorCrop::None | MirrorCrop::PillarboxX(_) => {
            orig_y + spec_round_scale(span_y - 1, cy, RAW_Y_MAX as int)
        },
    };
    DisplayPoint(coord_x as i32, coord_y as i32)
}

pub open spec fn spec_oriented_dimensions(
    native_width: u32,
    native_height: u32,
    rotation: Rotation,
) -> (u32, u32) {
    if rotation.spec_is_portrait_swap() {
        (native_height, native_width)
    } else {
        (native_width, native_height)
    }
}

pub open spec fn spec_round_scale(span_minus_1: int, numer: int, denom: int) -> int {
    (span_minus_1 * numer + denom / 2) / denom
}

} // verus!
