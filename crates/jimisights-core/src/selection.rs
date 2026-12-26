//! Verified display and pixel mode selection policies.
use core::num::NonZeroU32;

#[cfg(not(verus_only))]
use vstd::prelude::verus;
#[cfg(verus_only)]
use vstd::prelude::*;

use crate::geometry::DIM_MAX;
#[cfg(verus_only)]
use crate::geometry::RATIO_DENOM_MAX;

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
}

/// Zero-allocation streaming display selector requiring a unique `(vendor, model)` match.
#[derive(Debug, Eq, PartialEq)]
pub struct DisplaySelector {
    target_vendor: u32,
    target_model: u32,
    matched: MatchState,
}

impl DisplaySelector {
    /// Finalizes selection, returning `Some(display_id)` iff exactly one display matched.
    #[must_use]
    pub const fn finish(self) -> (selected: Option<u32>)
        ensures
            selected == self.spec_finish(),
    {
        match self.matched {
            MatchState::Unique(found_id) => Some(found_id),
            MatchState::None | MatchState::Ambiguous => None,
        }
    }

    /// Creates a streaming display selector targeting `(target_vendor, target_model)`.
    #[must_use]
    pub const fn new(target_vendor: u32, target_model: u32) -> (selector: Self)
        ensures
            selector == Self::spec_new(target_vendor, target_model),
    {
        Self { target_vendor, target_model, matched: MatchState::None }
    }

    /// Observes one online display candidate in platform enumeration order.
    pub const fn observe(&mut self, candidate: DisplayCandidate)
        ensures
            *final(self) == old(self).spec_observe(candidate),
    {
        if candidate.vendor != self.target_vendor || candidate.model != self.target_model {
            return;
        }
        self.matched = match self.matched {
            MatchState::None => MatchState::Unique(candidate.display_id),
            MatchState::Unique(found_id) => {
                if candidate.display_id == found_id {
                    MatchState::Unique(found_id)
                } else {
                    MatchState::Ambiguous
                }
            },
            MatchState::Ambiguous => MatchState::Ambiguous,
        };
    }

    pub closed spec fn spec_finish(self) -> Option<u32> {
        match self.matched {
            MatchState::Unique(found_id) => Some(found_id),
            MatchState::None | MatchState::Ambiguous => None,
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
        Self { target_vendor, target_model, matched: MatchState::None }
    }

    pub closed spec fn spec_observe(self, candidate: DisplayCandidate) -> Self {
        let matched = if candidate.vendor == self.target_vendor && candidate.model
            == self.target_model {
            match self.matched {
                MatchState::None => MatchState::Unique(candidate.display_id),
                MatchState::Unique(found_id) => {
                    if candidate.display_id == found_id {
                        MatchState::Unique(found_id)
                    } else {
                        MatchState::Ambiguous
                    }
                },
                MatchState::Ambiguous => MatchState::Ambiguous,
            }
        } else {
            self.matched
        };
        Self { matched, ..self }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum MatchState {
    None,
    Unique(u32),
    Ambiguous,
}

/// Zero-precondition streaming pixel mode selector prioritizing `is_native`, area, then width.
#[derive(Debug, Eq, PartialEq)]
pub struct ModeSelector {
    best: Option<ValidatedPixelMode>,
}

impl ModeSelector {
    /// Finalizes selection and returns the optimal validated pixel mode, if any was observed.
    #[must_use]
    pub const fn finish(self) -> (selected: Option<ValidatedPixelMode>)
        ensures
            selected == self.spec_finish(),
    {
        self.best
    }

    /// Creates an empty streaming pixel mode selector.
    #[must_use]
    pub const fn new() -> (selector: Self)
        ensures
            selector == Self::spec_new(),
            selector.spec_finish() is None,
    {
        Self { best: None }
    }

    /// Observes one candidate pixel mode, ignoring out-of-range dimensions and retaining the best valid mode.
    pub const fn observe(&mut self, candidate: PixelMode)
        ensures
            *final(self) == old(self).spec_observe(candidate),
    {
        let Some(valid_cand) = ValidatedPixelMode::try_new(candidate) else {
            return;
        };
        match self.best {
            None => {
                self.best = Some(valid_cand);
            },
            Some(cur) => {
                if valid_cand.is_better_than(cur) {
                    self.best = Some(valid_cand);
                }
            },
        }
    }

    pub closed spec fn spec_finish(self) -> Option<ValidatedPixelMode> {
        self.best
    }

    pub closed spec fn spec_fold(modes: Seq<PixelMode>) -> Self
        decreases modes.len(),
    {
        if modes.len() == 0 {
            Self::spec_new()
        } else {
            Self::spec_fold(modes.drop_last()).spec_observe(modes.last())
        }
    }

    pub closed spec fn spec_new() -> Self {
        Self { best: None }
    }

    pub closed spec fn spec_observe(self, candidate: PixelMode) -> Self {
        match ValidatedPixelMode::spec_try_new(candidate) {
            None => self,
            Some(valid_cand) => {
                let best = match self.best {
                    None => Some(valid_cand),
                    Some(cur) => if spec_mode_better(
                        valid_cand.spec_as_pixel_mode(),
                        cur.spec_as_pixel_mode(),
                    ) {
                        Some(valid_cand)
                    } else {
                        Some(cur)
                    },
                };
                Self { best }
            },
        }
    }
}

impl Default for ModeSelector {
    fn default() -> Self {
        Self::new()
    }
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

/// Verified display pixel mode whose dimensions are guaranteed within `1..=DIM_MAX`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ValidatedPixelMode {
    width: NonZeroU32,
    height: NonZeroU32,
    is_native: bool,
}

impl ValidatedPixelMode {
    /// Returns the validated positive pixel height (`1..=DIM_MAX`).
    #[must_use]
    pub const fn height(self) -> (val: NonZeroU32)
        ensures
            val == self.spec_height_nz(),
            1 <= val@ <= DIM_MAX,
    {
        proof {
            use_type_invariant(self);
        }
        self.height
    }

    const fn is_better_than(self, other: Self) -> (better: bool)
        ensures
            better == spec_mode_better(self.spec_as_pixel_mode(), other.spec_as_pixel_mode()),
    {
        proof {
            use_type_invariant(self);
            use_type_invariant(other);
        }
        if self.is_native != other.is_native {
            return self.is_native;
        }
        let cand_w = self.width.get();
        let cand_h = self.height.get();
        let best_w = other.width.get();
        let best_h = other.height.get();
        proof {
            assert((cand_w as int) * (cand_h as int) <= RATIO_DENOM_MAX as int) by (nonlinear_arith)
                requires
                    1 <= cand_w <= DIM_MAX,
                    1 <= cand_h <= DIM_MAX,
            ;
            assert((best_w as int) * (best_h as int) <= RATIO_DENOM_MAX as int) by (nonlinear_arith)
                requires
                    1 <= best_w <= DIM_MAX,
                    1 <= best_h <= DIM_MAX,
            ;
        }
        #[expect(
						clippy::arithmetic_side_effects,
						reason = "Verus verifies validated pixel mode areas <= DIM_MAX^2 <= RATIO_DENOM_MAX"
				)]
        let (cand_area, best_area) = (
            (cand_w as u64) * (cand_h as u64),
            (best_w as u64) * (best_h as u64),
        );
        cand_area > best_area || (cand_area == best_area && cand_w > best_w)
    }

    /// Returns whether this mode is flagged as the panel native mode.
    #[must_use]
    pub const fn is_native(self) -> (native: bool)
        ensures
            native == self.spec_is_native(),
    {
        self.is_native
    }

    pub open spec fn spec_as_pixel_mode(self) -> PixelMode {
        PixelMode {
            width: self.spec_width_nz()@,
            height: self.spec_height_nz()@,
            is_native: self.spec_is_native(),
        }
    }

    pub closed spec fn spec_height_nz(self) -> NonZeroU32 {
        self.height
    }

    pub closed spec fn spec_is_native(self) -> bool {
        self.is_native
    }

    pub closed spec fn spec_try_new(mode: PixelMode) -> Option<Self> {
        if spec_mode_valid(mode) {
            Some(
                Self {
                    width: vstd::std_specs::nonzero::nonzero_from_primitive(mode.width),
                    height: vstd::std_specs::nonzero::nonzero_from_primitive(mode.height),
                    is_native: mode.is_native,
                },
            )
        } else {
            None
        }
    }

    pub closed spec fn spec_width_nz(self) -> NonZeroU32 {
        self.width
    }

    /// Validates a raw [`PixelMode`] into a bounded [`ValidatedPixelMode`].
    #[must_use]
    pub const fn try_new(mode: PixelMode) -> (validated: Option<Self>)
        ensures
            validated == Self::spec_try_new(mode),
            match validated {
                Some(valid) => spec_mode_valid(mode) && valid.spec_as_pixel_mode() == mode,
                None => !spec_mode_valid(mode),
            },
    {
        proof {
            broadcast use vstd::std_specs::nonzero::group_nonzero_axioms;

        }
        if mode.width > DIM_MAX || mode.height > DIM_MAX {
            return None;
        }
        let (Some(width), Some(height)) = (
            NonZeroU32::new(mode.width),
            NonZeroU32::new(mode.height),
        ) else {
            return None;
        };
        Some(Self { width, height, is_native: mode.is_native })
    }

    #[verifier::type_invariant]
    closed spec fn wf(self) -> bool {
        1 <= self.width@ <= DIM_MAX && 1 <= self.height@ <= DIM_MAX
    }

    /// Returns the validated positive pixel width (`1..=DIM_MAX`).
    #[must_use]
    pub const fn width(self) -> (val: NonZeroU32)
        ensures
            val == self.spec_width_nz(),
            1 <= val@ <= DIM_MAX,
    {
        proof {
            use_type_invariant(self);
        }
        self.width
    }
}

/// Proves streaming [`DisplaySelector`] accepts a unique exact match and rejects zero or ambiguous matches.
pub proof fn lemma_display_selector_equiv(
    candidates: Seq<DisplayCandidate>,
    target_vendor: u32,
    target_model: u32,
)
    ensures
        ({
            let selected = DisplaySelector::spec_fold(
                candidates,
                target_vendor,
                target_model,
            ).spec_finish();
            match selected {
                Some(found_id) => (exists|match_idx: int|
                    0 <= match_idx < candidates.len() && spec_candidate_matches(
                        #[trigger] candidates[match_idx],
                        target_vendor,
                        target_model,
                    ) && candidates[match_idx].display_id == found_id) && forall|other: int|
                    0 <= other < candidates.len() && spec_candidate_matches(
                        #[trigger] candidates[other],
                        target_vendor,
                        target_model,
                    ) ==> candidates[other].display_id == found_id,
                None => (forall|pos: int|
                    0 <= pos < candidates.len() ==> !spec_candidate_matches(
                        #[trigger] candidates[pos],
                        target_vendor,
                        target_model,
                    )) || exists|first: int, second: int|
                    0 <= first < second < candidates.len() && spec_candidate_matches(
                        #[trigger] candidates[first],
                        target_vendor,
                        target_model,
                    ) && spec_candidate_matches(
                        #[trigger] candidates[second],
                        target_vendor,
                        target_model,
                    ) && candidates[first].display_id != candidates[second].display_id,
            }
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
                && match sel.matched {
                MatchState::None => forall|pos: int|
                    0 <= pos < candidates.len() ==> !spec_candidate_matches(
                        #[trigger] candidates[pos],
                        target_vendor,
                        target_model,
                    ),
                MatchState::Unique(found_id) => (exists|match_idx: int|
                    0 <= match_idx < candidates.len() && spec_candidate_matches(
                        #[trigger] candidates[match_idx],
                        target_vendor,
                        target_model,
                    ) && candidates[match_idx].display_id == found_id) && forall|other: int|
                    0 <= other < candidates.len() && spec_candidate_matches(
                        #[trigger] candidates[other],
                        target_vendor,
                        target_model,
                    ) ==> candidates[other].display_id == found_id,
                MatchState::Ambiguous => exists|first: int, second: int|
                    0 <= first < second < candidates.len() && spec_candidate_matches(
                        #[trigger] candidates[first],
                        target_vendor,
                        target_model,
                    ) && spec_candidate_matches(
                        #[trigger] candidates[second],
                        target_vendor,
                        target_model,
                    ) && candidates[first].display_id != candidates[second].display_id,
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
        let last_matches = spec_candidate_matches(last, target_vendor, target_model);
        match prev_sel.matched {
            MatchState::None => {
                if last_matches {
                    assert(0 <= last_idx < candidates.len() && candidates[last_idx] == last);
                    assert forall|other: int|
                        0 <= other < candidates.len() && spec_candidate_matches(
                            #[trigger] candidates[other],
                            target_vendor,
                            target_model,
                        ) implies candidates[other].display_id == last.display_id by {
                        if other < last_idx {
                            assert(candidates[other] == prefix[other]);
                        } else {
                            assert(candidates[other] == last);
                        }
                    };
                } else {
                    assert forall|pos: int|
                        0 <= pos < candidates.len() implies !spec_candidate_matches(
                        #[trigger] candidates[pos],
                        target_vendor,
                        target_model,
                    ) by {
                        if pos < last_idx {
                            assert(candidates[pos] == prefix[pos]);
                        } else {
                            assert(candidates[pos] == last);
                        }
                    };
                }
            },
            MatchState::Unique(found_id) => {
                let match_idx = choose|match_idx: int|
                    0 <= match_idx < prefix.len() && spec_candidate_matches(
                        #[trigger] prefix[match_idx],
                        target_vendor,
                        target_model,
                    ) && prefix[match_idx].display_id == found_id;
                if last_matches && last.display_id != found_id {
                    assert(0 <= match_idx < last_idx < candidates.len() && candidates[match_idx]
                        == prefix[match_idx] && candidates[last_idx] == last);
                } else {
                    assert(0 <= match_idx < candidates.len() && candidates[match_idx]
                        == prefix[match_idx]);
                    assert forall|other: int|
                        0 <= other < candidates.len() && spec_candidate_matches(
                            #[trigger] candidates[other],
                            target_vendor,
                            target_model,
                        ) implies candidates[other].display_id == found_id by {
                        if other < last_idx {
                            assert(candidates[other] == prefix[other]);
                        } else {
                            assert(candidates[other] == last);
                        }
                    };
                }
            },
            MatchState::Ambiguous => {
                let (first, second) = choose|first: int, second: int|
                    0 <= first < second < prefix.len() && spec_candidate_matches(
                        #[trigger] prefix[first],
                        target_vendor,
                        target_model,
                    ) && spec_candidate_matches(
                        #[trigger] prefix[second],
                        target_vendor,
                        target_model,
                    ) && prefix[first].display_id != prefix[second].display_id;
                assert(0 <= first < second < candidates.len() && candidates[first] == prefix[first]
                    && candidates[second] == prefix[second]);
            },
        }
    }
}

/// Proves that folding [`ModeSelector`] across any sequence yields the optimal valid pixel mode.
pub proof fn lemma_mode_selector_fold_optimal(modes: Seq<PixelMode>)
    ensures
        match ModeSelector::spec_fold(modes).spec_finish() {
            Some(win) => spec_mode_valid(win.spec_as_pixel_mode()) && (exists|win_idx: int|
                0 <= win_idx < modes.len() && (#[trigger] modes[win_idx])
                    == win.spec_as_pixel_mode()) && forall|pos: int|
                0 <= pos < modes.len() && spec_mode_valid(#[trigger] modes[pos])
                    ==> !spec_mode_better(modes[pos], win.spec_as_pixel_mode()),
            None => forall|pos: int|
                0 <= pos < modes.len() ==> !spec_mode_valid(#[trigger] modes[pos]),
        },
    decreases modes.len(),
{
    broadcast use vstd::std_specs::nonzero::group_nonzero_axioms;

    if modes.len() > 0 {
        let prefix = modes.drop_last();
        let last_idx = modes.len() - 1;
        let last = modes.last();
        lemma_mode_selector_fold_optimal(prefix);
        let prev = ModeSelector::spec_fold(prefix).spec_finish();
        let next = ModeSelector::spec_fold(modes).spec_finish();
        match next {
            Some(win) => {
                if spec_mode_valid(last) && match prev {
                    None => true,
                    Some(cur) => spec_mode_better(last, cur.spec_as_pixel_mode()),
                } {
                    assert(win.spec_as_pixel_mode() == last);
                    assert(0 <= last_idx < modes.len() && modes[last_idx] == last);
                    assert forall|pos: int|
                        0 <= pos < modes.len() && spec_mode_valid(
                            #[trigger] modes[pos],
                        ) implies !spec_mode_better(modes[pos], last) by {
                        if pos < last_idx {
                            assert(modes[pos] == prefix[pos]);
                            if let Some(cur) = prev {
                                assert(!spec_mode_better(prefix[pos], cur.spec_as_pixel_mode()));
                            }
                        }
                    };
                } else {
                    let cur = prev.unwrap();
                    let win_idx = choose|win_idx: int|
                        0 <= win_idx < prefix.len() && (#[trigger] prefix[win_idx])
                            == cur.spec_as_pixel_mode();
                    assert(win == cur);
                    assert(0 <= win_idx < modes.len() && modes[win_idx]
                        == cur.spec_as_pixel_mode());
                    assert forall|pos: int|
                        0 <= pos < modes.len() && spec_mode_valid(
                            #[trigger] modes[pos],
                        ) implies !spec_mode_better(modes[pos], cur.spec_as_pixel_mode()) by {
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

pub open spec fn spec_candidate_matches(
    candidate: DisplayCandidate,
    target_vendor: u32,
    target_model: u32,
) -> bool {
    candidate.vendor == target_vendor && candidate.model == target_model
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

} // verus!
