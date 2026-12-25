//! Verified integer coordinate mapping for extended, mirrored, and rotated displays.
#[cfg(not(verus_keep_ghost))]
use vstd::prelude::verus;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

use crate::protocol::{RAW_X_MAX, RAW_Y_MAX, Rotation};

verus! {

/// Maximum supported display coordinate along either axis.
pub const COORD_MAX: i32 = 32_768;

/// Minimum supported display coordinate along either axis.
pub const COORD_MIN: i32 = -32_768;

/// Maximum supported display width or height in points/pixels.
pub const DIM_MAX: u32 = 16_384;

/// Maximum aspect cross-product denominator (`DIM_MAX * DIM_MAX`).
pub const MAX_RATIO_DEN: u64 = 0x1000_0000;

/// Axis-aligned display rectangle in global `CoreGraphics` coordinates.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DisplayRect {
    /// Minimum X coordinate (may be negative for secondary displays).
    pub origin_x: i32,
    /// Minimum Y coordinate (may be negative for secondary displays).
    pub origin_y: i32,
    /// Positive display width.
    pub width: u32,
    /// Positive display height.
    pub height: u32,
}

impl DisplayRect {
    /// Returns whether `point` lies within this rectangle inclusive of edges.
    pub open spec fn contains_point(self, point: ScreenPoint) -> bool {
        self.origin_x as int <= point.horiz as int <= self.origin_x as int + self.width as int
            && self.origin_y as int <= point.vert as int <= self.origin_y as int
            + self.height as int
    }

    /// Returns whether the rectangle has positive dimensions within verified bounds.
    pub open spec fn is_valid(self) -> bool {
        COORD_MIN <= self.origin_x <= COORD_MAX && COORD_MIN <= self.origin_y <= COORD_MAX && 1
            <= self.width <= DIM_MAX && 1 <= self.height <= DIM_MAX
    }

    /// Validated runtime constructor for `DisplayRect`.
    #[must_use]
    pub const fn try_new(origin_x: i32, origin_y: i32, width: u32, height: u32) -> (rect: Option<
        Self,
    >)
        ensures
            match rect {
                Some(valid) => valid.is_valid() && valid.origin_x == origin_x && valid.origin_y
                    == origin_y && valid.width == width && valid.height == height,
                None => true,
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
}

/// Active display layout mode used to project raw touch coordinates.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DisplayTopology {
    /// Extended (independent) display mapping onto `touch_rect`.
    Extended {
        /// Global bounds of the touchscreen display.
        touch_rect: DisplayRect,
    },
    /// Mirrored display mapping with precomputed letterbox or pillarbox crop parameters.
    Mirrored {
        /// Global bounds of the mirrored primary display.
        main_rect: DisplayRect,
        /// Precomputed aspect-ratio crop applied along one axis.
        crop: MirrorCrop,
    },
}

impl DisplayTopology {
    /// Returns whether all rectangles and precomputed mirror parameters satisfy verified bounds.
    pub open spec fn is_valid(self) -> bool {
        match self {
            Self::Extended { touch_rect } => touch_rect.is_valid(),
            Self::Mirrored { main_rect, crop } => main_rect.is_valid() && crop.is_valid(),
        }
    }

    /// Constructs a mirrored topology by precomputing letterbox/pillarbox parameters once.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "Verus verifies precomputed aspect cross-products fit cleanly in u64"
    )]
    #[must_use]
    pub const fn mirrored(
        main_rect: DisplayRect,
        touch_native_width: u32,
        touch_native_height: u32,
        rotation: Rotation,
    ) -> (topology: Self)
        requires
            main_rect.is_valid(),
            1 <= touch_native_width <= DIM_MAX,
            1 <= touch_native_height <= DIM_MAX,
        ensures
            topology.is_valid(),
            topology.target_rect() == main_rect,
    {
        let (touch_w, touch_h) = oriented_dimensions(
            touch_native_width,
            touch_native_height,
            rotation,
        );
        proof {
            assert(1 <= (touch_w as int) * (main_rect.height as int) <= MAX_RATIO_DEN as int)
                by (nonlinear_arith)
                requires
                    1 <= touch_w <= DIM_MAX,
                    1 <= main_rect.height <= DIM_MAX,
            ;
            assert(1 <= (main_rect.width as int) * (touch_h as int) <= MAX_RATIO_DEN as int)
                by (nonlinear_arith)
                requires
                    1 <= main_rect.width <= DIM_MAX,
                    1 <= touch_h <= DIM_MAX,
            ;
        }
        let touch_lhs: u64 = (touch_w as u64) * (main_rect.height as u64);
        let main_rhs: u64 = (main_rect.width as u64) * (touch_h as u64);
        let crop = if touch_lhs < main_rhs {
            MirrorCrop::LetterboxY(precompute_axis_crop(RAW_Y_MAX, touch_lhs, main_rhs))
        } else if touch_lhs > main_rhs {
            MirrorCrop::PillarboxX(precompute_axis_crop(RAW_X_MAX, main_rhs, touch_lhs))
        } else {
            MirrorCrop::None
        };
        Self::Mirrored { main_rect, crop }
    }

    /// Returns the target display rectangle onto which points are mapped.
    pub open spec fn target_rect(self) -> DisplayRect {
        match self {
            Self::Extended { touch_rect } => touch_rect,
            Self::Mirrored { main_rect, .. } => main_rect,
        }
    }
}

/// Precomputed integer crop constants along one mirrored axis.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MirrorAxisCrop {
    /// Scaled margin on each side of the active image.
    pub margin: u64,
    /// Scaled width of the active image region (`>= 1`).
    pub active_span: u64,
    /// Full aspect denominator multiplied by 2 (`2 * full_den`).
    pub double_den: u64,
}

impl MirrorAxisCrop {
    /// Returns whether all precomputed constants fit strictly within overflow-free bounds.
    pub open spec fn is_valid(self) -> bool {
        let max_span = 2 * (RAW_X_MAX as int) * (MAX_RATIO_DEN as int);
        1 <= self.active_span <= max_span && self.margin <= (RAW_X_MAX as int) * (
        MAX_RATIO_DEN as int) && self.double_den <= 2 * (MAX_RATIO_DEN as int)
    }
}

/// Aspect-ratio crop configuration for mirrored displays.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MirrorCrop {
    /// Identical aspect ratio; no margin cropping required.
    None,
    /// Vertical letterboxing (top/bottom bars cropped along Y).
    LetterboxY(MirrorAxisCrop),
    /// Horizontal pillarboxing (left/right bars cropped along X).
    PillarboxX(MirrorAxisCrop),
}

impl MirrorCrop {
    /// Returns whether enclosed precomputed crop constants satisfy verified bounds.
    pub open spec fn is_valid(self) -> bool {
        match self {
            Self::None => true,
            Self::LetterboxY(axis) | Self::PillarboxX(axis) => axis.is_valid(),
        }
    }
}

/// Integer pointer coordinate in global `CoreGraphics` display space.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ScreenPoint {
    /// Horizontal global coordinate.
    pub horiz: i32,
    /// Vertical global coordinate.
    pub vert: i32,
}

impl ScreenPoint {
    /// Returns whether both coordinates lie within the overflow-safe range for distance checks.
    pub open spec fn is_bounded(self) -> bool {
        (COORD_MIN as int) <= self.horiz as int <= (COORD_MAX as int + DIM_MAX as int) && (
        COORD_MIN as int) <= self.vert as int <= (COORD_MAX as int + DIM_MAX as int)
    }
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

/// Proves that `scale_axis` is monotonically non-decreasing in the raw reading.
pub proof fn lemma_scale_axis_monotone(
    origin: i32,
    span: u32,
    raw_lo: u16,
    raw_hi: u16,
    raw_max: u16,
)
    requires
        COORD_MIN <= origin <= COORD_MAX,
        1 <= span <= DIM_MAX,
        raw_lo <= raw_hi <= raw_max,
        1 <= raw_max <= RAW_X_MAX,
    ensures
        origin as int + ((span as int) * (raw_lo as int)) / (raw_max as int) <= origin as int + ((
        span as int) * (raw_hi as int)) / (raw_max as int),
{
    assert((span as int) * (raw_lo as int) <= (span as int) * (raw_hi as int)) by (nonlinear_arith)
        requires
            span >= 1,
            raw_lo <= raw_hi,
    ;
    assert(((span as int) * (raw_lo as int)) / (raw_max as int) <= ((span as int) * (raw_hi as int))
        / (raw_max as int)) by (nonlinear_arith)
        requires
            raw_max >= 1,
            (span as int) * (raw_lo as int) <= (span as int) * (raw_hi as int),
    ;
}

/// Maps one cropped mirrored axis using precomputed constants without panic paths.
#[expect(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::integer_division,
    clippy::integer_division_remainder_used,
    reason = "Verus verifies exact integer bounds and zero overflow in u64/i64"
)]
#[must_use]
pub const fn map_mirrored_axis(
    main_origin: i32,
    main_span: u32,
    raw: u16,
    axis: MirrorAxisCrop,
) -> (coord: i32)
    requires
        COORD_MIN <= main_origin <= COORD_MAX,
        1 <= main_span <= DIM_MAX,
        raw <= RAW_X_MAX,
        axis.is_valid(),
    ensures
        main_origin as int <= coord as int <= main_origin as int + main_span as int,
{
    let raw_u64 = raw as u64;
    proof {
        assert((axis.double_den as int) * (raw_u64 as int) <= 2 * (MAX_RATIO_DEN as int) * (
        RAW_X_MAX as int)) by (nonlinear_arith)
            requires
                axis.double_den <= 2 * MAX_RATIO_DEN,
                raw_u64 <= RAW_X_MAX,
        ;
    }
    let scaled_pos = axis.double_den * raw_u64;

    if scaled_pos <= axis.margin || axis.active_span == 0_u64 {
        main_origin
    } else if scaled_pos >= axis.margin + axis.active_span {
        main_origin + (main_span as i32)
    } else {
        let rel = scaled_pos - axis.margin;
        proof {
            assert(rel < axis.active_span);
            assert((main_span as int) * (rel as int) < (main_span as int) * (
            axis.active_span as int)) by (nonlinear_arith)
                requires
                    rel < axis.active_span,
                    main_span >= 1,
            ;
            assert((main_span as int) * (axis.active_span as int) <= (DIM_MAX as int) * (2 * (
            RAW_X_MAX as int) * (MAX_RATIO_DEN as int))) by (nonlinear_arith)
                requires
                    main_span <= DIM_MAX,
                    axis.active_span as int <= 2 * (RAW_X_MAX as int) * (MAX_RATIO_DEN as int),
            ;
        }
        let offset = ((main_span as u64) * rel) / axis.active_span;
        proof {
            assert(offset as int <= main_span as int) by (nonlinear_arith)
                requires
                    offset as int == ((main_span as int) * (rel as int)) / (
                    axis.active_span as int),
                    axis.active_span as int >= 1,
                    (main_span as int) * (rel as int) < (main_span as int) * (
                    axis.active_span as int),
            ;
        }
        main_origin + (offset as i32)
    }
}

/// Maps a raw controller coordinate `(raw_x, raw_y)` into global `CoreGraphics` display coordinates.
#[must_use]
pub const fn map_touch_point(topology: DisplayTopology, raw_x: u16, raw_y: u16) -> (point:
    ScreenPoint)
    requires
        topology.is_valid(),
    ensures
        topology.target_rect().contains_point(point),
        point.is_bounded(),
{
    let clamped_x = clamp_raw(raw_x, RAW_X_MAX);
    let clamped_y = clamp_raw(raw_y, RAW_Y_MAX);
    match topology {
        DisplayTopology::Extended { touch_rect } => {
            let horiz = scale_axis(touch_rect.origin_x, touch_rect.width, clamped_x, RAW_X_MAX);
            let vert = scale_axis(touch_rect.origin_y, touch_rect.height, clamped_y, RAW_Y_MAX);
            ScreenPoint { horiz, vert }
        },
        DisplayTopology::Mirrored { main_rect, crop } => {
            match crop {
                MirrorCrop::None => {
                    let horiz = scale_axis(
                        main_rect.origin_x,
                        main_rect.width,
                        clamped_x,
                        RAW_X_MAX,
                    );
                    let vert = scale_axis(
                        main_rect.origin_y,
                        main_rect.height,
                        clamped_y,
                        RAW_Y_MAX,
                    );
                    ScreenPoint { horiz, vert }
                },
                MirrorCrop::LetterboxY(axis) => {
                    let horiz = scale_axis(
                        main_rect.origin_x,
                        main_rect.width,
                        clamped_x,
                        RAW_X_MAX,
                    );
                    let vert = map_mirrored_axis(
                        main_rect.origin_y,
                        main_rect.height,
                        clamped_y,
                        axis,
                    );
                    ScreenPoint { horiz, vert }
                },
                MirrorCrop::PillarboxX(axis) => {
                    let horiz = map_mirrored_axis(
                        main_rect.origin_x,
                        main_rect.width,
                        clamped_x,
                        axis,
                    );
                    let vert = scale_axis(
                        main_rect.origin_y,
                        main_rect.height,
                        clamped_y,
                        RAW_Y_MAX,
                    );
                    ScreenPoint { horiz, vert }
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

#[expect(
    clippy::arithmetic_side_effects,
    reason = "Verus verifies precomputed mirror crop constants fit cleanly in u64"
)]
const fn precompute_axis_crop(raw_max: u16, active_num: u64, full_den: u64) -> (axis:
    MirrorAxisCrop)
    requires
        1 <= raw_max <= RAW_X_MAX,
        1 <= active_num < full_den,
        full_den <= MAX_RATIO_DEN,
    ensures
        axis.is_valid(),
{
    let raw_max_u64 = raw_max as u64;
    proof {
        assert((raw_max_u64 as int) * ((full_den - active_num) as int) <= (RAW_X_MAX as int) * (
        MAX_RATIO_DEN as int)) by (nonlinear_arith)
            requires
                raw_max_u64 <= RAW_X_MAX as u64,
                1 <= active_num < full_den,
                full_den <= MAX_RATIO_DEN,
        ;
        assert(1 <= 2 * (raw_max_u64 as int) * (active_num as int) <= 2 * (RAW_X_MAX as int) * (
        MAX_RATIO_DEN as int)) by (nonlinear_arith)
            requires
                1 <= raw_max_u64 <= RAW_X_MAX as u64,
                1 <= active_num < full_den,
                full_den <= MAX_RATIO_DEN,
        ;
        assert((raw_max_u64 as int) * ((full_den - active_num) as int) + 2 * (raw_max_u64 as int)
            * (active_num as int) <= (raw_max_u64 as int) * (2 * (full_den as int)))
            by (nonlinear_arith)
            requires
                1 <= raw_max_u64,
                1 <= active_num < full_den,
        ;
    }
    let margin = raw_max_u64 * (full_den - active_num);
    let active_span = 2_u64 * raw_max_u64 * active_num;
    let double_den = 2_u64 * full_den;
    MirrorAxisCrop { margin, active_span, double_den }
}

/// Linearly scales a clamped raw reading onto `[origin, origin + span]`.
#[expect(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::integer_division,
    clippy::integer_division_remainder_used,
    reason = "Verus verifies exact integer division bounds and zero overflow"
)]
#[must_use]
pub const fn scale_axis(origin: i32, span: u32, raw: u16, raw_max: u16) -> (coord: i32)
    requires
        COORD_MIN <= origin <= COORD_MAX,
        1 <= span <= DIM_MAX,
        raw <= raw_max,
        1 <= raw_max <= RAW_X_MAX,
    ensures
        origin as int <= coord as int <= origin as int + span as int,
        coord as int == origin as int + ((span as int) * (raw as int)) / (raw_max as int),
{
    proof {
        assert((span as int) * (raw as int) <= (span as int) * (raw_max as int))
            by (nonlinear_arith)
            requires
                raw <= raw_max,
        ;
        assert((span as int) * (raw_max as int) <= (DIM_MAX as int) * (RAW_X_MAX as int))
            by (nonlinear_arith)
            requires
                span <= DIM_MAX,
                raw_max <= RAW_X_MAX,
        ;
    }
    let scaled: u64 = ((span as u64) * (raw as u64)) / (raw_max as u64);
    proof {
        assert(scaled as int <= span as int) by (nonlinear_arith)
            requires
                scaled as int == ((span as int) * (raw as int)) / (raw_max as int),
                raw_max as int >= 1,
                (span as int) * (raw as int) <= (span as int) * (raw_max as int),
        ;
    }
    ((origin as i64) + (scaled as i64)) as i32
}

} // verus!
