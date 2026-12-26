//! Verus arithmetic, rounding, monotonicity, and mirror-centering proofs for [`super`].
use vstd::prelude::*;

use super::{
	COORD_MAX, COORD_MIN, DIM_MAX, DisplayRect, DisplayTopology, MirrorAxisCrop, MirrorCrop,
	lemma_map_touch_point_coords, spec_clamp_raw, spec_map_mirrored_axis, spec_map_touch_point,
	spec_oriented_dimensions, spec_round_scale,
};
use crate::protocol::{RAW_X_MAX, RAW_Y_MAX, Rotation};

verus! {

/// Independent rational reference model for mirrored display aspect-ratio fitting.
pub enum SpecMirrorFit {
    /// Oriented panel and main display have identical aspect ratios.
    Equal,
    /// Oriented panel is taller (`panel_h * main_w > main_h * panel_w`); letterboxed on Y.
    LetterboxY { margin: int, active_span: int, double_denom: int },
    /// Oriented panel is wider (`panel_w * main_h > main_w * panel_h`); pillarboxed on X.
    PillarboxX { margin: int, active_span: int, double_denom: int },
}

pub(crate) proof fn lemma_linear_endpoints(span: int, raw_max: int)
    requires
        1 <= span <= DIM_MAX,
        1 <= raw_max <= RAW_X_MAX,
    ensures
        spec_round_scale(span - 1, 0, raw_max) == 0,
        spec_round_scale(span - 1, raw_max, raw_max) == span - 1,
{
    assert((raw_max / 2) / raw_max == 0 && ((span - 1) * raw_max + raw_max / 2) / raw_max == span
        - 1) by (nonlinear_arith)
        requires
            1 <= span,
            1 <= raw_max,
    ;
}

/// Proves coordinate mapping is componentwise monotone in raw controller coordinates.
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
    lemma_map_touch_point_coords(&topology, raw_x_lo, raw_y_lo);
    lemma_map_touch_point_coords(&topology, raw_x_hi, raw_y_hi);
    let target = topology.spec_target_rect();
    let cx_lo = spec_clamp_raw(raw_x_lo, RAW_X_MAX);
    let cx_hi = spec_clamp_raw(raw_x_hi, RAW_X_MAX);
    let cy_lo = spec_clamp_raw(raw_y_lo, RAW_Y_MAX);
    let cy_hi = spec_clamp_raw(raw_y_hi, RAW_Y_MAX);
    lemma_round_scale_monotone(target.spec_width() as int - 1, cx_lo, cx_hi, RAW_X_MAX as int);
    lemma_round_scale_monotone(target.spec_height() as int - 1, cy_lo, cy_hi, RAW_Y_MAX as int);
    match topology.spec_crop() {
        MirrorCrop::None => {},
        MirrorCrop::LetterboxY(axis) => {
            lemma_mirrored_axis_monotone(
                target.spec_origin_y() as int,
                target.spec_height() as int,
                cy_lo,
                cy_hi,
                axis,
            );
        },
        MirrorCrop::PillarboxX(axis) => {
            lemma_mirrored_axis_monotone(
                target.spec_origin_x() as int,
                target.spec_width() as int,
                cx_lo,
                cx_hi,
                axis,
            );
        },
    }
}

pub(crate) proof fn lemma_mirror_fit_centered(
    fit: SpecMirrorFit,
    main_rect: DisplayRect,
    native_width: u32,
    native_height: u32,
    rotation: Rotation,
)
    requires
        1 <= native_width <= DIM_MAX,
        1 <= native_height <= DIM_MAX,
        1 <= main_rect.spec_width() <= DIM_MAX,
        1 <= main_rect.spec_height() <= DIM_MAX,
        fit == spec_reference_mirror_fit(main_rect, native_width, native_height, rotation),
    ensures
        spec_mirror_fit_centered(fit, main_rect, native_width, native_height, rotation),
{
    let (panel_w, panel_h) = spec_oriented_dimensions(native_width, native_height, rotation);
    let main_w = main_rect.spec_width() as int;
    let main_h = main_rect.spec_height() as int;
    let panel_lhs = (panel_w as int) * main_h;
    let main_rhs = main_w * (panel_h as int);
    let (raw_max, num, denom) = if panel_lhs < main_rhs {
        (RAW_Y_MAX as int, panel_lhs, main_rhs)
    } else {
        (RAW_X_MAX as int, main_rhs, panel_lhs)
    };
    if panel_lhs != main_rhs {
        let margin = raw_max * (denom - num);
        let active_span = 2 * raw_max * num;
        let double_denom = 2 * denom;
        assert(margin > 0 && active_span > 0 && 2 * margin + active_span == raw_max * double_denom
            && active_span * main_w * (panel_h as int) == active_span * main_rhs && active_span * (
        panel_w as int) * main_h == active_span * panel_lhs && raw_max * double_denom * (
        panel_w as int) * main_h == raw_max * double_denom * panel_lhs && raw_max * double_denom
            * main_w * (panel_h as int) == raw_max * double_denom * main_rhs && active_span * denom
            == raw_max * double_denom * num) by (nonlinear_arith)
            requires
                1 <= panel_w <= DIM_MAX,
                1 <= panel_h <= DIM_MAX,
                1 <= main_w <= DIM_MAX,
                1 <= main_h <= DIM_MAX,
                panel_lhs == (panel_w as int) * main_h,
                main_rhs == main_w * (panel_h as int),
                1 <= raw_max,
                num < denom,
                (num == panel_lhs && denom == main_rhs) || (num == main_rhs && denom == panel_lhs),
                margin == raw_max * (denom - num),
                active_span == 2 * raw_max * num,
                double_denom == 2 * denom,
        ;
    }
}

pub(crate) proof fn lemma_mirrored_axis_bound(
    origin: int,
    span: int,
    raw: int,
    axis: MirrorAxisCrop,
)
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
    assert(0 <= raw_lo <= raw_hi && double_denom * raw_lo <= double_denom * raw_hi)
        by (nonlinear_arith)
        requires
            double_denom >= 2,
            0 <= raw_lo <= raw_hi,
    ;
    let pos_lo = double_denom * raw_lo;
    let pos_hi = double_denom * raw_hi;
    if pos_lo > margin && pos_lo < margin + active_span {
        if pos_hi < margin + active_span {
            lemma_round_scale_monotone(span - 1, pos_lo - margin, pos_hi - margin, active_span);
        } else {
            lemma_round_scale_bound(span - 1, pos_lo - margin, active_span);
        }
    }
}

pub(crate) proof fn lemma_round_scale_bound(span_minus_1: int, numer: int, denom: int)
    requires
        0 <= span_minus_1,
        0 <= numer <= denom,
        denom >= 1,
    ensures
        0 <= spec_round_scale(span_minus_1, numer, denom) <= span_minus_1,
{
    assert(0 <= (span_minus_1 * numer + denom / 2) / denom <= span_minus_1) by (nonlinear_arith)
        requires
            0 <= span_minus_1,
            0 <= numer <= denom,
            denom >= 1,
    ;
}

/// Proves integer rounding deviates from ideal real projection by at most half a point.
pub proof fn lemma_round_scale_half_unit_error(span_minus_1: int, numer: int, denom: int)
    requires
        0 <= span_minus_1,
        0 <= numer <= denom,
        denom >= 1,
    ensures
        -denom <= 2 * spec_round_scale(span_minus_1, numer, denom) * denom - 2 * span_minus_1
            * numer <= denom,
{
    let scaled = span_minus_1 * numer + denom / 2;
    let quot = scaled / denom;
    let rem = scaled % denom;
    assert(scaled == quot * denom + rem && 0 <= rem < denom && denom - 1 <= 2 * (denom / 2) <= denom
        && -denom <= 2 * quot * denom - 2 * span_minus_1 * numer <= denom) by (nonlinear_arith)
        requires
            denom >= 1,
            scaled == span_minus_1 * numer + denom / 2,
            quot == scaled / denom,
            rem == scaled % denom,
    ;
}

/// Proves rounded integer scaling is monotone in its numerator.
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
    assert((span_minus_1 * num_lo + denom / 2) / denom <= (span_minus_1 * num_hi + denom / 2)
        / denom) by (nonlinear_arith)
        requires
            0 <= span_minus_1,
            num_lo <= num_hi,
            denom >= 1,
    ;
}

pub open spec fn spec_mirror_fit_centered(
    fit: SpecMirrorFit,
    main_rect: DisplayRect,
    native_width: u32,
    native_height: u32,
    rotation: Rotation,
) -> bool {
    let (panel_w, panel_h) = spec_oriented_dimensions(native_width, native_height, rotation);
    let main_w = main_rect.spec_width() as int;
    let main_h = main_rect.spec_height() as int;
    match fit {
        SpecMirrorFit::Equal => (panel_w as int) * main_h == main_w * (panel_h as int),
        SpecMirrorFit::LetterboxY { margin, active_span, double_denom } => (panel_h as int) * main_w
            > main_h * (panel_w as int) && margin > 0 && active_span > 0 && 2 * margin + active_span
            == (RAW_Y_MAX as int) * double_denom && active_span * main_w * (panel_h as int) == (
        RAW_Y_MAX as int) * double_denom * (panel_w as int) * main_h,
        SpecMirrorFit::PillarboxX { margin, active_span, double_denom } => (panel_w as int) * main_h
            > main_w * (panel_h as int) && margin > 0 && active_span > 0 && 2 * margin + active_span
            == (RAW_X_MAX as int) * double_denom && active_span * (panel_w as int) * main_h == (
        RAW_X_MAX as int) * double_denom * main_w * (panel_h as int),
    }
}

pub open spec fn spec_reference_mirror_fit(
    main_rect: DisplayRect,
    native_width: u32,
    native_height: u32,
    rotation: Rotation,
) -> SpecMirrorFit {
    let (panel_w, panel_h) = spec_oriented_dimensions(native_width, native_height, rotation);
    let panel_lhs = (panel_w as int) * (main_rect.spec_height() as int);
    let main_rhs = (main_rect.spec_width() as int) * (panel_h as int);
    if panel_lhs < main_rhs {
        SpecMirrorFit::LetterboxY {
            margin: (RAW_Y_MAX as int) * (main_rhs - panel_lhs),
            active_span: 2 * (RAW_Y_MAX as int) * panel_lhs,
            double_denom: 2 * main_rhs,
        }
    } else if panel_lhs > main_rhs {
        SpecMirrorFit::PillarboxX {
            margin: (RAW_X_MAX as int) * (panel_lhs - main_rhs),
            active_span: 2 * (RAW_X_MAX as int) * main_rhs,
            double_denom: 2 * panel_lhs,
        }
    } else {
        SpecMirrorFit::Equal
    }
}

} // verus!
