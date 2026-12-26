//! Verified display, pixel mode, and window selection policies.
#[cfg(not(verus_only))]
use vstd::prelude::verus;
#[cfg(verus_only)]
use vstd::prelude::*;

#[cfg(verus_only)]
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

/// Zero-allocation streaming display selector matching `(vendor, model)` with optional single-external fallback.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DisplaySelector {
    target_vendor: u32,
    target_model: u32,
    exact_match: Option<u32>,
    external: ExternalFallback,
}

impl DisplaySelector {
    /// Finalizes display selection, disabling single-external fallback when `explicit_display` is set.
    #[must_use]
    pub const fn finish(self, explicit_display: bool) -> (selected: Option<u32>)
        ensures
            selected == self.spec_finish(explicit_display),
    {
        if self.exact_match.is_some() {
            self.exact_match
        } else if explicit_display {
            None
        } else {
            match self.external {
                ExternalFallback::Unique(found_id) => Some(found_id),
                ExternalFallback::None | ExternalFallback::Ambiguous => None,
            }
        }
    }

    /// Creates a streaming display selector targeting `(target_vendor, target_model)`.
    #[must_use]
    pub const fn new(target_vendor: u32, target_model: u32) -> (selector: Self)
        ensures
            selector == Self::spec_new(target_vendor, target_model),
    {
        Self { target_vendor, target_model, exact_match: None, external: ExternalFallback::None }
    }

    /// Observes one online display candidate in platform enumeration order.
    pub const fn observe(&mut self, candidate: DisplayCandidate)
        ensures
            *final(self) == old(self).spec_observe(candidate),
    {
        if self.exact_match.is_none() && candidate.vendor == self.target_vendor && candidate.model
            == self.target_model {
            self.exact_match = Some(candidate.display_id);
        }
        if !candidate.is_builtin {
            self.external = match self.external {
                ExternalFallback::None => ExternalFallback::Unique(candidate.display_id),
                ExternalFallback::Unique(_) | ExternalFallback::Ambiguous => {
                    ExternalFallback::Ambiguous
                },
            };
        }
    }

    pub closed spec fn spec_finish(self, explicit_display: bool) -> Option<u32> {
        match self.exact_match {
            Some(found_id) => Some(found_id),
            None => if explicit_display {
                None
            } else {
                match self.external {
                    ExternalFallback::Unique(found_id) => Some(found_id),
                    ExternalFallback::None | ExternalFallback::Ambiguous => None,
                }
            },
        }
    }

    pub closed spec fn spec_fold(
        candidates: Seq<DisplayCandidate>,
        target_vendor: u32,
        target_model: u32,
    ) -> Self
        decreases candidates.len(),
    {
        if candidates.len() == 0 {
            Self::spec_new(target_vendor, target_model)
        } else {
            Self::spec_fold(candidates.drop_last(), target_vendor, target_model).spec_observe(
                candidates.last(),
            )
        }
    }

    pub closed spec fn spec_new(target_vendor: u32, target_model: u32) -> Self {
        Self { target_vendor, target_model, exact_match: None, external: ExternalFallback::None }
    }

    pub closed spec fn spec_observe(self, candidate: DisplayCandidate) -> Self {
        let exact_match = match self.exact_match {
            Some(found_id) => Some(found_id),
            None => if candidate.vendor == self.target_vendor && candidate.model
                == self.target_model {
                Some(candidate.display_id)
            } else {
                None
            },
        };
        let external = if candidate.is_builtin {
            self.external
        } else {
            match self.external {
                ExternalFallback::None => ExternalFallback::Unique(candidate.display_id),
                ExternalFallback::Unique(_) | ExternalFallback::Ambiguous => {
                    ExternalFallback::Ambiguous
                },
            }
        };
        Self { exact_match, external, ..self }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ExternalFallback {
    None,
    Unique(u32),
    Ambiguous,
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

/// Proves streaming [`DisplaySelector`] matches the full batch display selection specification.
pub proof fn lemma_display_selector_equiv(
    candidates: Seq<DisplayCandidate>,
    target_vendor: u32,
    target_model: u32,
    explicit_display: bool,
)
    ensures
        ({
            let selected = DisplaySelector::spec_fold(
                candidates,
                target_vendor,
                target_model,
            ).spec_finish(explicit_display);
            ((exists|pos: int|
                0 <= pos < candidates.len() && (#[trigger] candidates[pos]).vendor == target_vendor
                    && candidates[pos].model == target_model) ==> exists|first: int|
                0 <= first < candidates.len() && (#[trigger] candidates[first]).vendor
                    == target_vendor && candidates[first].model == target_model && selected == Some(
                    candidates[first].display_id,
                ) && forall|prev: int|
                    0 <= prev < first ==> !((#[trigger] candidates[prev]).vendor == target_vendor
                        && candidates[prev].model == target_model)) && ((forall|pos: int|
                0 <= pos < candidates.len() ==> !((#[trigger] candidates[pos]).vendor
                    == target_vendor && candidates[pos].model == target_model))
                ==> if explicit_display {
                selected is None
            } else {
                match selected {
                    Some(found_id) => exists|ext_idx: int|
                        0 <= ext_idx < candidates.len() && !(
                        #[trigger] candidates[ext_idx]).is_builtin && candidates[ext_idx].display_id
                            == found_id && forall|other: int|
                            0 <= other < candidates.len() && other != ext_idx ==> (
                            #[trigger] candidates[other]).is_builtin,
                    None => (forall|pos: int|
                        0 <= pos < candidates.len() ==> (#[trigger] candidates[pos]).is_builtin)
                        || exists|first: int, second: int|
                        0 <= first < second < candidates.len() && !(
                        #[trigger] candidates[first]).is_builtin && !(
                        #[trigger] candidates[second]).is_builtin,
                }
            })
        }),
{
    lemma_display_selector_state(candidates, target_vendor, target_model);
}

proof fn lemma_display_selector_state(
    candidates: Seq<DisplayCandidate>,
    target_vendor: u32,
    target_model: u32,
)
    ensures
        ({
            let sel = DisplaySelector::spec_fold(candidates, target_vendor, target_model);
            sel.target_vendor == target_vendor && sel.target_model == target_model
                && match sel.exact_match {
                Some(found_id) => exists|first: int|
                    0 <= first < candidates.len() && (#[trigger] candidates[first]).vendor
                        == target_vendor && candidates[first].model == target_model
                        && candidates[first].display_id == found_id && forall|prev: int|
                        0 <= prev < first ==> !((#[trigger] candidates[prev]).vendor
                            == target_vendor && candidates[prev].model == target_model),
                None => forall|pos: int|
                    0 <= pos < candidates.len() ==> !((#[trigger] candidates[pos]).vendor
                        == target_vendor && candidates[pos].model == target_model),
            } && match sel.external {
                ExternalFallback::None => forall|pos: int|
                    0 <= pos < candidates.len() ==> (#[trigger] candidates[pos]).is_builtin,
                ExternalFallback::Unique(found_id) => exists|ext_idx: int|
                    0 <= ext_idx < candidates.len() && !(#[trigger] candidates[ext_idx]).is_builtin
                        && candidates[ext_idx].display_id == found_id && forall|other: int|
                        0 <= other < candidates.len() && other != ext_idx ==> (
                        #[trigger] candidates[other]).is_builtin,
                ExternalFallback::Ambiguous => exists|first: int, second: int|
                    0 <= first < second < candidates.len() && !(
                    #[trigger] candidates[first]).is_builtin && !(
                    #[trigger] candidates[second]).is_builtin,
            }
        }),
    decreases candidates.len(),
{
    if candidates.len() > 0 {
        let prefix = candidates.drop_last();
        let last_idx = candidates.len() - 1;
        let last = candidates.last();
        lemma_display_selector_state(prefix, target_vendor, target_model);
        let prev_sel = DisplaySelector::spec_fold(prefix, target_vendor, target_model);
        match prev_sel.exact_match {
            Some(found_id) => {
                let first = choose|first: int|
                    0 <= first < prefix.len() && (#[trigger] prefix[first]).vendor == target_vendor
                        && prefix[first].model == target_model && prefix[first].display_id
                        == found_id && forall|prev: int|
                        0 <= prev < first ==> !((#[trigger] prefix[prev]).vendor == target_vendor
                            && prefix[prev].model == target_model);
                assert(0 <= first < candidates.len() && candidates[first] == prefix[first]);
                assert forall|prev: int| 0 <= prev < first implies !((
                #[trigger] candidates[prev]).vendor == target_vendor && candidates[prev].model
                    == target_model) by {
                    assert(candidates[prev] == prefix[prev]);
                };
            },
            None => {
                if last.vendor == target_vendor && last.model == target_model {
                    assert(0 <= last_idx < candidates.len() && candidates[last_idx] == last);
                    assert forall|prev: int| 0 <= prev < last_idx implies !((
                    #[trigger] candidates[prev]).vendor == target_vendor && candidates[prev].model
                        == target_model) by {
                        assert(candidates[prev] == prefix[prev]);
                    };
                } else {
                    assert forall|pos: int| 0 <= pos < candidates.len() implies !((
                    #[trigger] candidates[pos]).vendor == target_vendor && candidates[pos].model
                        == target_model) by {
                        if pos < last_idx {
                            assert(candidates[pos] == prefix[pos]);
                        } else {
                            assert(candidates[pos] == last);
                        }
                    };
                }
            },
        }
        match prev_sel.external {
            ExternalFallback::None => {
                if !last.is_builtin {
                    assert(0 <= last_idx < candidates.len() && candidates[last_idx] == last);
                    assert forall|other: int|
                        0 <= other < candidates.len() && other != last_idx implies (
                    #[trigger] candidates[other]).is_builtin by {
                        assert(candidates[other] == prefix[other]);
                    };
                } else {
                    assert forall|pos: int| 0 <= pos < candidates.len() implies (
                    #[trigger] candidates[pos]).is_builtin by {
                        if pos < last_idx {
                            assert(candidates[pos] == prefix[pos]);
                        } else {
                            assert(candidates[pos] == last);
                        }
                    };
                }
            },
            ExternalFallback::Unique(found_id) => {
                let ext_idx = choose|ext_idx: int|
                    0 <= ext_idx < prefix.len() && !(#[trigger] prefix[ext_idx]).is_builtin
                        && prefix[ext_idx].display_id == found_id && forall|other: int|
                        0 <= other < prefix.len() && other != ext_idx ==> (
                        #[trigger] prefix[other]).is_builtin;
                if !last.is_builtin {
                    assert(0 <= ext_idx < last_idx < candidates.len()
                        && !candidates[ext_idx].is_builtin && !candidates[last_idx].is_builtin);
                } else {
                    assert(0 <= ext_idx < candidates.len() && candidates[ext_idx]
                        == prefix[ext_idx]);
                    assert forall|other: int|
                        0 <= other < candidates.len() && other != ext_idx implies (
                    #[trigger] candidates[other]).is_builtin by {
                        if other < last_idx {
                            assert(candidates[other] == prefix[other]);
                        } else {
                            assert(candidates[other] == last);
                        }
                    };
                }
            },
            ExternalFallback::Ambiguous => {
                let (first, second) = choose|first: int, second: int|
                    0 <= first < second < prefix.len() && !(#[trigger] prefix[first]).is_builtin
                        && !(#[trigger] prefix[second]).is_builtin;
                assert(0 <= first < second < candidates.len() && !candidates[first].is_builtin
                    && !candidates[second].is_builtin);
            },
        }
    }
}

/// Proves that folding [`select_better_mode`] across any sequence yields the optimal valid pixel mode.
pub proof fn lemma_select_better_mode_fold_optimal(modes: Seq<PixelMode>)
    ensures
        match spec_fold_better_mode(modes) {
            Some(win) => spec_mode_valid(win) && (exists|win_idx: int|
                0 <= win_idx < modes.len() && (#[trigger] modes[win_idx]) == win) && forall|
                pos: int,
            |
                0 <= pos < modes.len() && spec_mode_valid(#[trigger] modes[pos])
                    ==> !spec_mode_better(modes[pos], win),
            None => forall|pos: int|
                0 <= pos < modes.len() ==> !spec_mode_valid(#[trigger] modes[pos]),
        },
    decreases modes.len(),
{
    if modes.len() > 0 {
        let prefix = modes.drop_last();
        let last_idx = modes.len() - 1;
        let last = modes.last();
        lemma_select_better_mode_fold_optimal(prefix);
        let prev = spec_fold_better_mode(prefix);
        let next = spec_select_better_mode(prev, last);
        match next {
            Some(win) => {
                if spec_mode_valid(last) && match prev {
                    None => true,
                    Some(cur) => spec_mode_better(last, cur),
                } {
                    assert(0 <= last_idx < modes.len() && modes[last_idx] == last);
                    assert forall|pos: int|
                        0 <= pos < modes.len() && spec_mode_valid(
                            #[trigger] modes[pos],
                        ) implies !spec_mode_better(modes[pos], last) by {
                        if pos < last_idx {
                            assert(modes[pos] == prefix[pos]);
                            if let Some(cur) = prev {
                                assert(!spec_mode_better(prefix[pos], cur));
                            }
                        }
                    };
                } else {
                    let cur = prev.unwrap();
                    let win_idx = choose|win_idx: int|
                        0 <= win_idx < prefix.len() && (#[trigger] prefix[win_idx]) == cur;
                    assert(0 <= win_idx < modes.len() && modes[win_idx] == cur);
                    assert forall|pos: int|
                        0 <= pos < modes.len() && spec_mode_valid(
                            #[trigger] modes[pos],
                        ) implies !spec_mode_better(modes[pos], cur) by {
                        if pos < last_idx {
                            assert(modes[pos] == prefix[pos]);
                        } else {
                            assert(modes[pos] == last);
                        }
                    };
                }
            },
            None => {
                assert forall|pos: int| 0 <= pos < modes.len() implies !spec_mode_valid(
                    #[trigger] modes[pos],
                ) by {
                    if pos < last_idx {
                        assert(modes[pos] == prefix[pos]);
                    } else {
                        assert(modes[pos] == last);
                    }
                };
            },
        }
    }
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

/// Streams one pixel mode candidate into the running optimal choice, prioritizing `is_native`, pixel area, then width.
#[must_use]
pub const fn select_better_mode(current: Option<PixelMode>, candidate: PixelMode) -> (best: Option<
    PixelMode,
>)
    requires
        match current {
            Some(cur) => spec_mode_valid(cur),
            None => true,
        },
    ensures
        best == spec_select_better_mode(current, candidate),
        match best {
            Some(win) => spec_mode_valid(win) && (spec_mode_valid(candidate) ==> !spec_mode_better(
                candidate,
                win,
            )) && match current {
                Some(cur) => !spec_mode_better(cur, win),
                None => true,
            },
            None => current is None && !spec_mode_valid(candidate),
        },
{
    let valid_dims = candidate.width != 0_u32 && candidate.width <= DIM_MAX && candidate.height
        != 0_u32 && candidate.height <= DIM_MAX;
    if !valid_dims {
        return current;
    }
    match current {
        None => Some(candidate),
        Some(cur) => if mode_is_better(candidate, cur) {
            Some(candidate)
        } else {
            Some(cur)
        },
    }
}

pub open spec fn spec_fold_better_mode(modes: Seq<PixelMode>) -> Option<PixelMode>
    decreases modes.len(),
{
    if modes.len() == 0 {
        None
    } else {
        spec_select_better_mode(spec_fold_better_mode(modes.drop_last()), modes.last())
    }
}

pub open spec fn spec_mode_better(cand: PixelMode, best: PixelMode) -> bool {
    let cand_area = (cand.width as int) * (cand.height as int);
    let best_area = (best.width as int) * (best.height as int);
    (cand.is_native && !best.is_native) || (cand.is_native == best.is_native && (cand_area
        > best_area || (cand_area == best_area && cand.width > best.width)))
}

pub open spec fn spec_mode_valid(mode: PixelMode) -> bool {
    1 <= mode.width <= DIM_MAX && 1 <= mode.height <= DIM_MAX
}

pub open spec fn spec_select_better_mode(
    current: Option<PixelMode>,
    candidate: PixelMode,
) -> Option<PixelMode> {
    if !spec_mode_valid(candidate) {
        current
    } else {
        match current {
            None => Some(candidate),
            Some(cur) => if spec_mode_better(candidate, cur) {
                Some(candidate)
            } else {
                Some(cur)
            },
        }
    }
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
