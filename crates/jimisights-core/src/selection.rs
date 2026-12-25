//! Verified display, pixel mode, and window selection policies.
#[cfg(not(verus_keep_ghost))]
use vstd::prelude::verus;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
use crate::geometry::RATIO_DENOM_MAX;
use crate::geometry::{DIM_MAX, DisplayPoint, DisplayRect};

verus! {

/// Online display candidate queried from the host display server.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DisplayCandidate {
    /// Platform display identifier.
    pub display_id: u32,
    /// Display EDID vendor identifier.
    pub vendor: u32,
    /// Display EDID model identifier.
    pub model: u32,
    /// Whether the display is built into the host machine.
    pub is_builtin: bool,
}

/// Display pixel mode candidate reported by the host display server.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PixelMode {
    /// Pixel width of the display mode.
    pub width: u32,
    /// Pixel height of the display mode.
    pub height: u32,
    /// Whether the mode is flagged as the panel native mode.
    pub is_native: bool,
}

/// On-screen window candidate used to select the frontmost window under a point.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WindowCandidate {
    /// Process identifier owning the window.
    pub owner_pid: i32,
    /// Window server stacking layer (`0` for standard application windows).
    pub layer: i32,
    /// Whether the window has strictly positive alpha opacity.
    pub alpha_positive: bool,
    /// Global `CoreGraphics` bounds of the window.
    pub bounds: DisplayRect,
}

const fn mode_is_better(cand: PixelMode, best: PixelMode) -> (better: bool)
    requires
        spec_mode_valid(cand),
        spec_mode_valid(best),
    ensures
        better == spec_mode_better(cand, best),
{
    if cand.is_native != best.is_native {
        return cand.is_native;
    }
    proof {
        assert((cand.width as int) * (cand.height as int) <= RATIO_DENOM_MAX as int)
            by (nonlinear_arith)
            requires
                1 <= cand.width <= DIM_MAX,
                1 <= cand.height <= DIM_MAX,
        ;
        assert((best.width as int) * (best.height as int) <= RATIO_DENOM_MAX as int)
            by (nonlinear_arith)
            requires
                1 <= best.width <= DIM_MAX,
                1 <= best.height <= DIM_MAX,
        ;
    }
    #[expect(
				clippy::arithmetic_side_effects,
				reason = "Verus verifies pixel mode areas <= DIM_MAX^2 <= RATIO_DENOM_MAX"
		)]
    let (cand_area, best_area) = (
        (cand.width as u64) * (cand.height as u64),
        (best.width as u64) * (best.height as u64),
    );
    cand_area > best_area || (cand_area == best_area && cand.width > best.width)
}

/// Selects the optimal valid display mode prioritizing `is_native`, then pixel area, then width.
#[must_use]
pub const fn select_native_mode(modes: &[PixelMode]) -> (selected: Option<(u32, u32)>)
    ensures
        match selected {
            Some((width, height)) => 1 <= width <= DIM_MAX && 1 <= height <= DIM_MAX && exists|
                win_idx: int,
            |
                0 <= win_idx < modes.len() && spec_mode_valid(#[trigger] modes@[win_idx])
                    && modes@[win_idx].width == width && modes@[win_idx].height == height && forall|
                    pos: int,
                |
                    0 <= pos < modes.len() && spec_mode_valid(#[trigger] modes@[pos])
                        ==> !spec_mode_better(modes@[pos], modes@[win_idx]),
            None => forall|pos: int|
                0 <= pos < modes.len() ==> !spec_mode_valid(#[trigger] modes@[pos]),
        },
{
    let mut best: Option<PixelMode> = None;
    let ghost mut best_idx: int = 0;
    let mut idx = 0_usize;
    while idx < modes.len()
        invariant
            0 <= idx <= modes.len(),
            match best {
                None => forall|pos: int|
                    0 <= pos < idx ==> !spec_mode_valid(#[trigger] modes@[pos]),
                Some(win) => 0 <= best_idx < idx && modes@[best_idx] == win && spec_mode_valid(win)
                    && forall|pos: int|
                    0 <= pos < idx && spec_mode_valid(#[trigger] modes@[pos]) ==> !spec_mode_better(
                        modes@[pos],
                        win,
                    ),
            },
        decreases modes.len() - idx,
    {
        #[expect(clippy::indexing_slicing, reason = "Verus verifies idx < modes.len()")]
        let entry = modes[idx];
        let valid_dims = entry.width != 0_u32 && entry.width <= DIM_MAX && entry.height != 0_u32
            && entry.height <= DIM_MAX;
        if valid_dims {
            let is_better = match best {
                None => true,
                Some(current) => mode_is_better(entry, current),
            };
            if is_better {
                proof {
                    if let Some(current) = best {
                        assert forall|pos: int|
                            0 <= pos < idx && spec_mode_valid(
                                #[trigger] modes@[pos],
                            ) implies !spec_mode_better(modes@[pos], entry) by {
                            assert(!spec_mode_better(modes@[pos], current));
                        };
                    }
                    best_idx = idx as int;
                }
                best = Some(entry);
            }
        }
        #[expect(clippy::arithmetic_side_effects, reason = "Verus verifies idx < modes.len()")]
        {
            idx += 1_usize;
        }
    }
    match best {
        Some(win) => Some((win.width, win.height)),
        None => None,
    }
}

/// Selects the touch display identifier by exact `(vendor, model)` match with optional single-external fallback.
#[must_use]
pub const fn select_touch_display(
    candidates: &[DisplayCandidate],
    target_vendor: u32,
    target_model: u32,
    allow_single_external_fallback: bool,
) -> (selected: Option<u32>)
    ensures
        (exists|pos: int|
            0 <= pos < candidates.len() && (#[trigger] candidates@[pos]).vendor == target_vendor
                && candidates@[pos].model == target_model) ==> exists|first: int|
            0 <= first < candidates.len() && (#[trigger] candidates@[first]).vendor == target_vendor
                && candidates@[first].model == target_model && selected == Some(
                candidates@[first].display_id,
            ) && forall|prev: int|
                0 <= prev < first ==> !((#[trigger] candidates@[prev]).vendor == target_vendor
                    && candidates@[prev].model == target_model),
        (forall|pos: int|
            0 <= pos < candidates.len() ==> !((#[trigger] candidates@[pos]).vendor == target_vendor
                && candidates@[pos].model == target_model)) ==> if !allow_single_external_fallback {
            selected is None
        } else {
            match selected {
                Some(found_id) => exists|ext_idx: int|
                    0 <= ext_idx < candidates.len() && !(#[trigger] candidates@[ext_idx]).is_builtin
                        && candidates@[ext_idx].display_id == found_id && forall|other: int|
                        0 <= other < candidates.len() && other != ext_idx ==> (
                        #[trigger] candidates@[other]).is_builtin,
                None => (forall|pos: int|
                    0 <= pos < candidates.len() ==> (#[trigger] candidates@[pos]).is_builtin)
                    || exists|first: int, second: int|
                    0 <= first < second < candidates.len() && !(
                    #[trigger] candidates@[first]).is_builtin && !(
                    #[trigger] candidates@[second]).is_builtin,
            }
        },
{
    let mut idx = 0_usize;
    while idx < candidates.len()
        invariant
            0 <= idx <= candidates.len(),
            forall|pos: int|
                0 <= pos < idx ==> !((#[trigger] candidates@[pos]).vendor == target_vendor
                    && candidates@[pos].model == target_model),
        decreases candidates.len() - idx,
    {
        #[expect(clippy::indexing_slicing, reason = "Verus verifies idx < candidates.len()")]
        let entry = candidates[idx];
        if entry.vendor == target_vendor && entry.model == target_model {
            return Some(entry.display_id);
        }
        #[expect(clippy::arithmetic_side_effects, reason = "Verus verifies idx < candidates.len()")]
        {
            idx += 1_usize;
        }
    }
    if !allow_single_external_fallback {
        return None;
    }
    let mut external_id: Option<u32> = None;
    let ghost mut external_idx: int = 0;
    let mut scan = 0_usize;
    while scan < candidates.len()
        invariant
            0 <= scan <= candidates.len(),
            forall|pos: int|
                0 <= pos < candidates.len() ==> !((#[trigger] candidates@[pos]).vendor
                    == target_vendor && candidates@[pos].model == target_model),
            match external_id {
                None => forall|pos: int|
                    0 <= pos < scan ==> (#[trigger] candidates@[pos]).is_builtin,
                Some(found) => 0 <= external_idx < scan && !candidates@[external_idx].is_builtin
                    && candidates@[external_idx].display_id == found && forall|other: int|
                    0 <= other < scan && other != external_idx ==> (
                    #[trigger] candidates@[other]).is_builtin,
            },
        decreases candidates.len() - scan,
    {
        #[expect(clippy::indexing_slicing, reason = "Verus verifies scan < candidates.len()")]
        let entry = candidates[scan];
        if !entry.is_builtin {
            if external_id.is_some() {
                proof {
                    assert(0 <= external_idx < scan as int && !candidates@[external_idx].is_builtin
                        && !candidates@[scan as int].is_builtin);
                }
                return None;
            }
            proof {
                external_idx = scan as int;
            }
            external_id = Some(entry.display_id);
        }
        #[expect(clippy::arithmetic_side_effects, reason = "Verus verifies scan < candidates.len()")]
        {
            scan += 1_usize;
        }
    }
    external_id
}

/// Strict total-preorder preference comparing two valid display pixel modes.
pub open spec fn spec_mode_better(cand: PixelMode, best: PixelMode) -> bool {
    let cand_area = (cand.width as int) * (cand.height as int);
    let best_area = (best.width as int) * (best.height as int);
    (cand.is_native && !best.is_native) || (cand.is_native == best.is_native && (cand_area
        > best_area || (cand_area == best_area && cand.width > best.width)))
}

/// Returns whether a pixel mode has dimensions within verified bounds `1..=DIM_MAX`.
pub open spec fn spec_mode_valid(mode: PixelMode) -> bool {
    1 <= mode.width <= DIM_MAX && 1 <= mode.height <= DIM_MAX
}

/// Returns whether `window` is a visible standard application window containing `point`.
#[must_use]
pub const fn window_matches_point(window: WindowCandidate, point: DisplayPoint) -> (matched: bool)
    ensures
        matched == (window.owner_pid > 0 && window.layer == 0 && window.alpha_positive
            && window.bounds.contains_point(point)),
{
    window.owner_pid > 0_i32 && window.layer == 0_i32 && window.alpha_positive
        && window.bounds.contains(point)
}

} // verus!
