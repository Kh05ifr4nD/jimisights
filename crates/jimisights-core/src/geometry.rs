//! Verified integer coordinate mapping for extended, mirrored, and rotated displays.
use core::num::NonZeroU64;

#[cfg(not(verus_keep_ghost))]
use vstd::prelude::verus;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

use crate::protocol::{RAW_X_MAX, RAW_Y_MAX, Rotation};

verus! {

const COORD_END_EXCLUSIVE: i32 = 49_152;

/// Maximum supported display origin coordinate along either axis.
pub const COORD_MAX: i32 = 32_768;

/// Minimum supported display coordinate along either axis.
pub const COORD_MIN: i32 = -32_768;

/// Maximum supported display width or height in points/pixels.
pub const DIM_MAX: u32 = 16_384;

/// Maximum aspect cross-product denominator (`DIM_MAX * DIM_MAX`).
pub const RATIO_DENOM_MAX: u64 = 0x1000_0000;

/// Bounded integer pointer coordinate in global `CoreGraphics` display space.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DisplayPoint(i32, i32);

impl DisplayPoint {
    /// Returns the origin display point `(0, 0)`.
    #[must_use]
    pub const fn const_default() -> (point: Self)
        ensures
            point.spec_coord_x() == 0,
            point.spec_coord_y() == 0,
    {
        Self(0_i32, 0_i32)
    }

    /// Returns the horizontal coordinate in global display space.
    #[must_use]
    pub const fn coord_x(self) -> (val: i32)
        ensures
            val == self.spec_coord_x(),
            COORD_MIN <= val < COORD_MAX + DIM_MAX,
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
    {
        proof {
            use_type_invariant(self);
        }
        self.1
    }

    /// Exposes verified coordinate bounds of any `DisplayPoint` to proof contexts.
    pub proof fn lemma_in_bounds(tracked &self)
        ensures
            COORD_MIN <= self.spec_coord_x() < COORD_MAX + DIM_MAX,
            COORD_MIN <= self.spec_coord_y() < COORD_MAX + DIM_MAX,
    {
        use_type_invariant(self);
    }

    /// Specification accessor for the horizontal coordinate.
    pub closed spec fn spec_coord_x(self) -> i32 {
        self.0
    }

    /// Specification accessor for the vertical coordinate.
    pub closed spec fn spec_coord_y(self) -> i32 {
        self.1
    }

    /// Validated runtime constructor for `DisplayPoint`.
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
    width: u32,
    height: u32,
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
            self.origin_x + (self.width as i32),
            self.origin_y + (self.height as i32),
        );
        let point_x = point.coord_x();
        let point_y = point.coord_y();
        point_x >= self.origin_x && point_x < end_x && point_y >= self.origin_y && point_y < end_y
    }

    /// Returns whether `point` lies within this half-open rectangle `[origin, origin + span)`.
    pub open spec fn contains_point(self, point: DisplayPoint) -> bool {
        (self.spec_origin_x() as int) <= (point.spec_coord_x() as int) && (
        point.spec_coord_x() as int) < (self.spec_origin_x() as int) + (self.spec_width() as int)
            && (self.spec_origin_y() as int) <= (point.spec_coord_y() as int) && (
        point.spec_coord_y() as int) < (self.spec_origin_y() as int) + (self.spec_height() as int)
    }

    /// Returns the positive display height.
    #[must_use]
    pub const fn height(self) -> (val: u32)
        ensures
            val == self.spec_height(),
            1 <= val <= DIM_MAX,
    {
        proof {
            use_type_invariant(self);
        }
        self.height
    }

    /// Returns the minimum horizontal origin coordinate.
    #[must_use]
    pub const fn origin_x(self) -> (val: i32)
        ensures
            val == self.spec_origin_x(),
            COORD_MIN <= val <= COORD_MAX,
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
    {
        proof {
            use_type_invariant(self);
        }
        self.origin_y
    }

    /// Specification accessor for `height`.
    pub closed spec fn spec_height(self) -> u32 {
        self.height
    }

    /// Specification accessor for `origin_x`.
    pub closed spec fn spec_origin_x(self) -> i32 {
        self.origin_x
    }

    /// Specification accessor for `origin_y`.
    pub closed spec fn spec_origin_y(self) -> i32 {
        self.origin_y
    }

    /// Specification accessor for `width`.
    pub closed spec fn spec_width(self) -> u32 {
        self.width
    }

    /// Validated runtime constructor for `DisplayRect`.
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
            > COORD_MAX || width == 0_u32 || width > DIM_MAX || height == 0_u32 || height
            > DIM_MAX {
            None
        } else {
            Some(Self { origin_x, origin_y, width, height })
        }
    }

    #[verifier::type_invariant]
    closed spec fn wf(self) -> bool {
        COORD_MIN <= self.origin_x <= COORD_MAX && COORD_MIN <= self.origin_y <= COORD_MAX && 1
            <= self.width <= DIM_MAX && 1 <= self.height <= DIM_MAX
    }

    /// Returns the positive display width.
    #[must_use]
    pub const fn width(self) -> (val: u32)
        ensures
            val == self.spec_width(),
            1 <= val <= DIM_MAX,
    {
        proof {
            use_type_invariant(self);
        }
        self.width
    }
}

/// Verified active display layout used to project raw touch coordinates.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DisplayTopology(TopologyKind);

impl DisplayTopology {
    /// Constructs an extended (independent) display topology targeting `touch_rect`.
    #[must_use]
    pub const fn extended(touch_rect: DisplayRect) -> (topology: Self)
        ensures
            topology.spec_target_rect() == touch_rect,
    {
        proof {
            use_type_invariant(touch_rect);
        }
        Self(TopologyKind::Extended { touch_rect })
    }

    /// Specification accessor for the target display rectangle.
    pub closed spec fn spec_target_rect(self) -> DisplayRect {
        match self.0 {
            TopologyKind::Extended { touch_rect } => touch_rect,
            TopologyKind::Mirrored { main_rect, .. } => main_rect,
        }
    }

    /// Constructs a mirrored topology by precomputing aspect-ratio crop constants once.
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
                    && valid.spec_target_rect() == main_rect,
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
            assert(1 <= (touch_w as int) * (main_h as int) <= RATIO_DENOM_MAX as int)
                by (nonlinear_arith)
                requires
                    1 <= touch_w <= DIM_MAX,
                    1 <= main_h <= DIM_MAX,
            ;
            assert(1 <= (main_w as int) * (touch_h as int) <= RATIO_DENOM_MAX as int)
                by (nonlinear_arith)
                requires
                    1 <= main_w <= DIM_MAX,
                    1 <= touch_h <= DIM_MAX,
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
            let Some(axis) = precompute_axis_crop(RAW_Y_MAX, touch_lhs, main_rhs) else {
                return None;
            };
            MirrorCrop::LetterboxY(axis)
        } else if touch_lhs > main_rhs {
            let Some(axis) = precompute_axis_crop(RAW_X_MAX, main_rhs, touch_lhs) else {
                return None;
            };
            MirrorCrop::PillarboxX(axis)
        } else {
            MirrorCrop::None
        };
        Some(Self(TopologyKind::Mirrored { main_rect, crop }))
    }

    #[verifier::type_invariant]
    closed spec fn wf(self) -> bool {
        match self.0 {
            TopologyKind::Extended { touch_rect } => touch_rect.wf(),
            TopologyKind::Mirrored { main_rect, crop } => main_rect.wf() && crop.spec_is_valid(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct MirrorAxisCrop {
    margin: u64,
    active_span: NonZeroU64,
    double_denom: u64,
}

impl MirrorAxisCrop {
    closed spec fn spec_is_valid(self) -> bool {
        let max_span = 2 * (RAW_X_MAX as int) * (RATIO_DENOM_MAX as int);
        1 <= (self.active_span@ as int) <= max_span && (self.margin as int) <= (RAW_X_MAX as int)
            * (RATIO_DENOM_MAX as int) && 2 <= (self.double_denom as int) <= 2 * (
        RATIO_DENOM_MAX as int)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum MirrorCrop {
    None,
    LetterboxY(MirrorAxisCrop),
    PillarboxX(MirrorAxisCrop),
}

impl MirrorCrop {
    closed spec fn spec_is_valid(self) -> bool {
        match self {
            Self::None => true,
            Self::LetterboxY(axis) | Self::PillarboxX(axis) => axis.spec_is_valid(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum TopologyKind {
    Extended { touch_rect: DisplayRect },
    Mirrored { main_rect: DisplayRect, crop: MirrorCrop },
}

/// Clamps a raw axis reading to `[0, raw_max]`.
#[must_use]
pub const fn clamp_raw(raw: u16, raw_max: u16) -> (clamped: u16)
    ensures
        clamped <= raw_max,
        raw <= raw_max ==> clamped == raw,
        raw > raw_max ==> clamped == raw_max,
{
    if raw > raw_max {
        raw_max
    } else {
        raw
    }
}

/// Proves that `spec_map_touch_point` is monotonically non-decreasing along both axes.
pub proof fn lemma_map_touch_point_monotone(
    tracked topology: DisplayTopology,
    raw_x_lo: u16,
    raw_x_hi: u16,
    raw_y_lo: u16,
    raw_y_hi: u16,
)
    requires
        raw_x_lo <= raw_x_hi,
        raw_y_lo <= raw_y_hi,
    ensures
        spec_map_touch_point(topology, raw_x_lo, raw_y_lo).spec_coord_x() <= spec_map_touch_point(
            topology,
            raw_x_hi,
            raw_y_hi,
        ).spec_coord_x(),
        spec_map_touch_point(topology, raw_x_lo, raw_y_lo).spec_coord_y() <= spec_map_touch_point(
            topology,
            raw_x_hi,
            raw_y_hi,
        ).spec_coord_y(),
{
    use_type_invariant(&topology);
    let target = topology.spec_target_rect();
    let cx_lo = if raw_x_lo > RAW_X_MAX {
        RAW_X_MAX
    } else {
        raw_x_lo
    };
    let cx_hi = if raw_x_hi > RAW_X_MAX {
        RAW_X_MAX
    } else {
        raw_x_hi
    };
    let cy_lo = if raw_y_lo > RAW_Y_MAX {
        RAW_Y_MAX
    } else {
        raw_y_lo
    };
    let cy_hi = if raw_y_hi > RAW_Y_MAX {
        RAW_Y_MAX
    } else {
        raw_y_hi
    };
    lemma_round_scale_bound(target.spec_width() as int - 1, cx_lo as int, RAW_X_MAX as int);
    lemma_round_scale_bound(target.spec_width() as int - 1, cx_hi as int, RAW_X_MAX as int);
    lemma_round_scale_bound(target.spec_height() as int - 1, cy_lo as int, RAW_Y_MAX as int);
    lemma_round_scale_bound(target.spec_height() as int - 1, cy_hi as int, RAW_Y_MAX as int);
    lemma_round_scale_monotone(
        target.spec_width() as int - 1,
        cx_lo as int,
        cx_hi as int,
        RAW_X_MAX as int,
    );
    lemma_round_scale_monotone(
        target.spec_height() as int - 1,
        cy_lo as int,
        cy_hi as int,
        RAW_Y_MAX as int,
    );
    match topology.0 {
        TopologyKind::Extended { .. } => {},
        TopologyKind::Mirrored { crop, .. } => {
            match crop {
                MirrorCrop::None => {},
                MirrorCrop::LetterboxY(axis) => {
                    lemma_mirrored_axis_bound(
                        target.spec_origin_y() as int,
                        target.spec_height() as int,
                        cy_lo as int,
                        axis,
                    );
                    lemma_mirrored_axis_bound(
                        target.spec_origin_y() as int,
                        target.spec_height() as int,
                        cy_hi as int,
                        axis,
                    );
                    lemma_mirrored_axis_monotone(
                        target.spec_origin_y() as int,
                        target.spec_height() as int,
                        cy_lo as int,
                        cy_hi as int,
                        axis,
                    );
                },
                MirrorCrop::PillarboxX(axis) => {
                    lemma_mirrored_axis_bound(
                        target.spec_origin_x() as int,
                        target.spec_width() as int,
                        cx_lo as int,
                        axis,
                    );
                    lemma_mirrored_axis_bound(
                        target.spec_origin_x() as int,
                        target.spec_width() as int,
                        cx_hi as int,
                        axis,
                    );
                    lemma_mirrored_axis_monotone(
                        target.spec_origin_x() as int,
                        target.spec_width() as int,
                        cx_lo as int,
                        cx_hi as int,
                        axis,
                    );
                },
            }
        },
    }
}

proof fn lemma_mirrored_axis_bound(origin: int, span: int, raw: int, axis: MirrorAxisCrop)
    requires
        COORD_MIN <= origin <= COORD_MAX,
        1 <= span <= DIM_MAX,
        0 <= raw <= RAW_X_MAX,
        axis.spec_is_valid(),
    ensures
        origin <= spec_map_mirrored_axis(origin, span, raw, axis) < origin + span,
{
    let active_span = axis.active_span@ as int;
    let margin = axis.margin as int;
    let scaled_pos = (axis.double_denom as int) * raw;
    if scaled_pos > margin && scaled_pos < margin + active_span {
        lemma_round_scale_bound(span - 1, scaled_pos - margin, active_span);
    }
}

proof fn lemma_mirrored_axis_monotone(
    origin: int,
    span: int,
    raw_lo: int,
    raw_hi: int,
    axis: MirrorAxisCrop,
)
    requires
        1 <= span <= DIM_MAX,
        0 <= raw_lo <= raw_hi <= RAW_X_MAX,
        axis.spec_is_valid(),
    ensures
        spec_map_mirrored_axis(origin, span, raw_lo, axis) <= spec_map_mirrored_axis(
            origin,
            span,
            raw_hi,
            axis,
        ),
{
    let active_span = axis.active_span@ as int;
    let margin = axis.margin as int;
    let double_denom = axis.double_denom as int;
    let pos_lo = double_denom * raw_lo;
    let pos_hi = double_denom * raw_hi;
    assert(pos_lo <= pos_hi) by (nonlinear_arith)
        requires
            double_denom >= 2,
            raw_lo <= raw_hi,
            pos_lo == double_denom * raw_lo,
            pos_hi == double_denom * raw_hi,
    ;
    if pos_lo > margin && pos_lo < margin + active_span {
        let rel_lo = pos_lo - margin;
        if pos_hi < margin + active_span {
            let rel_hi = pos_hi - margin;
            lemma_round_scale_monotone(span - 1, rel_lo, rel_hi, active_span);
        } else {
            lemma_round_scale_bound(span - 1, rel_lo, active_span);
        }
    }
}

proof fn lemma_round_scale_bound(span_minus_1: int, numer: int, denom: int)
    requires
        0 <= span_minus_1,
        0 <= numer <= denom,
        denom >= 1,
    ensures
        0 <= spec_round_scale(span_minus_1, numer, denom) <= span_minus_1,
{
    assert(0 <= span_minus_1 * numer + denom / 2 < (span_minus_1 + 1) * denom) by (nonlinear_arith)
        requires
            0 <= span_minus_1,
            0 <= numer <= denom,
            denom >= 1,
    ;
    assert(0 <= (span_minus_1 * numer + denom / 2) / denom <= span_minus_1) by (nonlinear_arith)
        requires
            denom >= 1,
            0 <= span_minus_1 * numer + denom / 2 < (span_minus_1 + 1) * denom,
    ;
}

/// Proves that `spec_round_scale` is monotonically non-decreasing in the numerator.
pub proof fn lemma_round_scale_monotone(span_minus_1: int, num_lo: int, num_hi: int, denom: int)
    requires
        0 <= span_minus_1,
        0 <= num_lo <= num_hi,
        denom >= 1,
    ensures
        spec_round_scale(span_minus_1, num_lo, denom) <= spec_round_scale(
            span_minus_1,
            num_hi,
            denom,
        ),
{
    assert(span_minus_1 * num_lo + denom / 2 <= span_minus_1 * num_hi + denom / 2)
        by (nonlinear_arith)
        requires
            0 <= span_minus_1,
            num_lo <= num_hi,
    ;
    assert((span_minus_1 * num_lo + denom / 2) / denom <= (span_minus_1 * num_hi + denom / 2)
        / denom) by (nonlinear_arith)
        requires
            denom >= 1,
            span_minus_1 * num_lo + denom / 2 <= span_minus_1 * num_hi + denom / 2,
    ;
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
{
    proof {
        use_type_invariant(topology);
    }
    let clamped_x = clamp_raw(raw_x, RAW_X_MAX);
    let clamped_y = clamp_raw(raw_y, RAW_Y_MAX);
    match topology.0 {
        TopologyKind::Extended { touch_rect } => {
            let coord_x = map_linear_axis(
                touch_rect.origin_x(),
                touch_rect.width(),
                clamped_x,
                RAW_X_MAX,
            );
            let coord_y = map_linear_axis(
                touch_rect.origin_y(),
                touch_rect.height(),
                clamped_y,
                RAW_Y_MAX,
            );
            DisplayPoint(coord_x, coord_y)
        },
        TopologyKind::Mirrored { main_rect, crop } => {
            let orig_x = main_rect.origin_x();
            let orig_y = main_rect.origin_y();
            let span_x = main_rect.width();
            let span_y = main_rect.height();
            match crop {
                MirrorCrop::None => {
                    let coord_x = map_linear_axis(orig_x, span_x, clamped_x, RAW_X_MAX);
                    let coord_y = map_linear_axis(orig_y, span_y, clamped_y, RAW_Y_MAX);
                    DisplayPoint(coord_x, coord_y)
                },
                MirrorCrop::LetterboxY(axis) => {
                    let coord_x = map_linear_axis(orig_x, span_x, clamped_x, RAW_X_MAX);
                    let coord_y = map_mirrored_axis(orig_y, span_y, clamped_y, axis);
                    DisplayPoint(coord_x, coord_y)
                },
                MirrorCrop::PillarboxX(axis) => {
                    let coord_x = map_mirrored_axis(orig_x, span_x, clamped_x, axis);
                    let coord_y = map_linear_axis(orig_y, span_y, clamped_y, RAW_Y_MAX);
                    DisplayPoint(coord_x, coord_y)
                },
            }
        },
    }
}

const fn oriented_dimensions(width: u32, height: u32, rotation: Rotation) -> (dims: (u32, u32))
    requires
        1 <= width <= DIM_MAX,
        1 <= height <= DIM_MAX,
    ensures
        1 <= dims.0 <= DIM_MAX,
        1 <= dims.1 <= DIM_MAX,
        (dims.0 == width && dims.1 == height) || (dims.0 == height && dims.1 == width),
        rotation.spec_is_portrait_swap() ==> dims.0 <= dims.1,
        !rotation.spec_is_portrait_swap() ==> dims.0 >= dims.1,
{
    if rotation.is_portrait_swap() {
        if height < width {
            (height, width)
        } else {
            (width, height)
        }
    } else if width < height {
        (height, width)
    } else {
        (width, height)
    }
}

const fn precompute_axis_crop(raw_max: u16, active_num: u64, full_denom: u64) -> (axis: Option<
    MirrorAxisCrop,
>)
    requires
        1 <= raw_max <= RAW_X_MAX,
        1 <= active_num < full_denom,
        full_denom <= RATIO_DENOM_MAX,
    ensures
        match axis {
            Some(valid) => valid.spec_is_valid() && (valid.margin as int) == (raw_max as int) * ((
            full_denom - active_num) as int) && (valid.active_span@ as int) == 2 * (raw_max as int)
                * (active_num as int) && (valid.double_denom as int) == 2 * (full_denom as int) && 2
                * (valid.margin as int) + (valid.active_span@ as int) == (raw_max as int) * (
            valid.double_denom as int),
            None => false,
        },
{
    let raw_max_u64 = raw_max as u64;
    proof {
        assert((raw_max_u64 as int) * ((full_denom - active_num) as int) <= (RAW_X_MAX as int) * (
        RATIO_DENOM_MAX as int)) by (nonlinear_arith)
            requires
                raw_max_u64 <= RAW_X_MAX as u64,
                1 <= active_num < full_denom,
                full_denom <= RATIO_DENOM_MAX,
        ;
        assert(1 <= 2 * (raw_max_u64 as int) * (active_num as int) <= 2 * (RAW_X_MAX as int) * (
        RATIO_DENOM_MAX as int)) by (nonlinear_arith)
            requires
                1 <= raw_max_u64 <= RAW_X_MAX as u64,
                1 <= active_num < full_denom,
                full_denom <= RATIO_DENOM_MAX,
        ;
        assert(2 * ((raw_max_u64 as int) * ((full_denom - active_num) as int)) + 2 * (
        raw_max_u64 as int) * (active_num as int) == (raw_max_u64 as int) * (2 * (
        full_denom as int))) by (nonlinear_arith)
            requires
                1 <= raw_max_u64,
                1 <= active_num < full_denom,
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
    let Some(active_span) = NonZeroU64::new(active_span_raw) else {
        return None;
    };
    Some(MirrorAxisCrop { margin, active_span, double_denom })
}

spec fn spec_map_mirrored_axis(origin: int, span: int, raw: int, axis: MirrorAxisCrop) -> int {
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

/// Specification of touch coordinate projection onto global `CoreGraphics` display space.
pub closed spec fn spec_map_touch_point(
    topology: DisplayTopology,
    raw_x: u16,
    raw_y: u16,
) -> DisplayPoint {
    let cx = if raw_x > RAW_X_MAX {
        RAW_X_MAX as int
    } else {
        raw_x as int
    };
    let cy = if raw_y > RAW_Y_MAX {
        RAW_Y_MAX as int
    } else {
        raw_y as int
    };
    match topology.0 {
        TopologyKind::Extended { touch_rect } => DisplayPoint(
            (touch_rect.spec_origin_x() as int + spec_round_scale(
                touch_rect.spec_width() as int - 1,
                cx,
                RAW_X_MAX as int,
            )) as i32,
            (touch_rect.spec_origin_y() as int + spec_round_scale(
                touch_rect.spec_height() as int - 1,
                cy,
                RAW_Y_MAX as int,
            )) as i32,
        ),
        TopologyKind::Mirrored { main_rect, crop } => {
            let orig_x = main_rect.spec_origin_x() as int;
            let orig_y = main_rect.spec_origin_y() as int;
            let span_x = main_rect.spec_width() as int;
            let span_y = main_rect.spec_height() as int;
            match crop {
                MirrorCrop::None => DisplayPoint(
                    (orig_x + spec_round_scale(span_x - 1, cx, RAW_X_MAX as int)) as i32,
                    (orig_y + spec_round_scale(span_y - 1, cy, RAW_Y_MAX as int)) as i32,
                ),
                MirrorCrop::LetterboxY(axis) => DisplayPoint(
                    (orig_x + spec_round_scale(span_x - 1, cx, RAW_X_MAX as int)) as i32,
                    spec_map_mirrored_axis(orig_y, span_y, cy, axis) as i32,
                ),
                MirrorCrop::PillarboxX(axis) => DisplayPoint(
                    spec_map_mirrored_axis(orig_x, span_x, cx, axis) as i32,
                    (orig_y + spec_round_scale(span_y - 1, cy, RAW_Y_MAX as int)) as i32,
                ),
            }
        },
    }
}

/// Specification of endpoint-symmetric nearest-integer linear scaling onto `0..=span_minus_1`.
pub open spec fn spec_round_scale(span_minus_1: int, numer: int, denom: int) -> int {
    (span_minus_1 * numer + denom / 2) / denom
}

} // verus!
