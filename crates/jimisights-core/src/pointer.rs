//! Verified pointer state machine enforcing button pairing, drag hysteresis, multi-click bounds, and disconnect release.
#[cfg(verus_only)]
#[path = "pointer_proofs.rs"]
pub mod proofs;

#[cfg(verus_only)]
pub use proofs::{
	lemma_reset_button_balance_delta, lemma_step_button_balance_delta, spec_action_button_delta,
	spec_action_pair_seq, spec_button_balance, spec_held_indicator,
};

use core::num::NonZeroU8;

#[cfg(not(verus_only))]
use vstd::prelude::verus;
#[cfg(verus_only)]
use vstd::prelude::*;

use crate::geometry::DisplayPoint;
#[cfg(verus_only)]
use crate::geometry::{COORD_MAX, COORD_MIN, DIM_MAX};
use crate::protocol::{Button, TouchReport};

verus! {

/// Upper bound on multi-click count emitted for rapid consecutive taps.
pub const CLICK_COUNT_MAX: u8 = 3;

/// Squared Euclidean pixel distance (`16^2`) required before emitting drag events.
pub const DRAG_THRESHOLD_SQ: u64 = 256;

/// Maximum hold duration in milliseconds for a press-release cycle to qualify as a multi-click tap.
pub const MULTI_CLICK_HOLD_MAX_MS: u64 = 500;

/// Maximum squared pixel distance (`14^2`) between consecutive taps to count as a multi-click.
pub const MULTI_CLICK_RADIUS_SQ: u64 = 196;

/// Maximum interval in milliseconds between consecutive taps to count as a multi-click.
pub const MULTI_CLICK_WINDOW_MS: u64 = 500;

/// Host-side pointer action produced by stepping [`StateMachine`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    /// Bring the window beneath `point` to the front.
    FocusWindow {
        /// Global display coordinate.
        point: DisplayPoint,
    },
    /// Move pointer without any button held.
    Move {
        /// Global display coordinate.
        point: DisplayPoint,
    },
    /// Press a mouse button.
    Press {
        /// Button pressed.
        button: Button,
        /// Global display coordinate.
        point: DisplayPoint,
        /// Multi-click count (`1..=3`).
        click_count: NonZeroU8,
    },
    /// Drag while a mouse button is held.
    Drag {
        /// Button held.
        button: Button,
        /// Global display coordinate.
        point: DisplayPoint,
        /// Multi-click count (`1..=3`).
        click_count: NonZeroU8,
    },
    /// Release the currently held mouse button.
    Release {
        /// Button released.
        button: Button,
        /// Global display coordinate.
        point: DisplayPoint,
        /// Multi-click count (`1..=3`).
        click_count: NonZeroU8,
    },
}

/// Zero-allocation pair of pointer actions emitted atomically by one transition.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ActionPair {
    /// No pointer action emitted.
    None,
    /// Single pointer action emitted.
    One(Action),
    /// Two ordered pointer actions emitted atomically.
    Two(Action, Action),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct LastClick {
    button: Button,
    down_point: DisplayPoint,
    up_ms: u64,
    count: NonZeroU8,
}

/// Internal button contact state of [`StateMachine`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PressState {
    /// No button currently pressed.
    Idle,
    /// One button currently pressed.
    Pressed {
        /// Active button.
        button: Button,
        /// Position where the press began.
        down_point: DisplayPoint,
        /// Monotonic timestamp in milliseconds when the press began.
        down_ms: u64,
        /// Whether motion has crossed the drag threshold.
        dragging: bool,
    },
}

/// Verified state machine translating decoded touch reports into paired pointer actions.
#[derive(Debug, Eq, PartialEq)]
pub struct StateMachine {
    press: PressState,
    click_count: NonZeroU8,
    last_click: Option<LastClick>,
    last_point: DisplayPoint,
}

impl StateMachine {
    const fn begin_press(&mut self, button: Button, point: DisplayPoint, now_ms: u64) -> (action:
        Action)
        requires
            old(self).spec_press_state() is Idle,
        ensures
            (*final(self), action) == old(self).spec_begin_press(button, point, now_ms),
        no_unwind
    {
        proof {
            use_type_invariant(&*self);
            broadcast use vstd::std_specs::nonzero::group_nonzero_axioms;

        }
        let next_raw = if let Some(prev) = self.last_click {
            let matching_btn = same_button(prev.button, button);
            let within_window = now_ms >= prev.up_ms && {
                #[expect(
										clippy::arithmetic_side_effects,
										reason = "Verus verifies now_ms >= prev.up_ms"
								)]
                let elapsed = now_ms - prev.up_ms;
                elapsed <= MULTI_CLICK_WINDOW_MS
            };
            let within_radius = distance_sq(point, prev.down_point) <= MULTI_CLICK_RADIUS_SQ;
            if matching_btn && within_window && within_radius && prev.count.get()
                < CLICK_COUNT_MAX {
                #[expect(
										clippy::arithmetic_side_effects,
										reason = "Verus verifies prev.count < CLICK_COUNT_MAX"
								)]
                let incremented = prev.count.get() + 1_u8;
                incremented
            } else {
                1_u8
            }
        } else {
            1_u8
        };
        let next_count = nonzero_click_count(next_raw);
        self.click_count = next_count;
        self.press = PressState::Pressed {
            button,
            down_point: point,
            down_ms: now_ms,
            dragging: false,
        };
        Action::Press { button, point, click_count: next_count }
    }

    /// Aborts an unposted press without emitting a release, returning to `Idle` and clearing multi-click history.
    pub const fn cancel_press(&mut self)
        ensures
            *final(self) == old(self).spec_cancel_press(),
            final(self).is_idle(),
            final(self).spec_click_count() == 1,
            !final(self).spec_has_last_click(),
        no_unwind
    {
        let _unused = self.release_for_switch(self.last_point);
    }

    const fn end_press(
        &mut self,
        held: Button,
        down_point: DisplayPoint,
        down_ms: u64,
        dragging: bool,
        point: DisplayPoint,
        now_ms: u64,
    ) -> (action: Action)
        requires
            old(self).spec_press_state() == (PressState::Pressed {
                button: held,
                down_point,
                down_ms,
                dragging,
            }),
        ensures
            (*final(self), action) == old(self).spec_end_press(
                held,
                down_point,
                down_ms,
                dragging,
                point,
                now_ms,
            ),
        no_unwind
    {
        proof {
            use_type_invariant(&*self);
            broadcast use vstd::std_specs::nonzero::group_nonzero_axioms;

        }
        let count = self.click_count;
        self.press = PressState::Idle;
        let within_hold = now_ms >= down_ms && {
            #[expect(
								clippy::arithmetic_side_effects,
								reason = "Verus verifies now_ms >= down_ms"
						)]
            let elapsed = now_ms - down_ms;
            elapsed <= MULTI_CLICK_HOLD_MAX_MS
        };
        let qualifies_click = !dragging && within_hold && distance_sq(point, down_point)
            <= MULTI_CLICK_RADIUS_SQ;
        if qualifies_click {
            self.last_click = Some(LastClick { button: held, down_point, up_ms: now_ms, count });
        } else {
            self.last_click = None;
            self.click_count = nonzero_click_count(1_u8);
        }
        Action::Release { button: held, point, click_count: count }
    }

    pub open spec fn is_idle(self) -> bool {
        self.spec_press_state() is Idle
    }

    /// Returns whether stepping `report` will inspect `now_ms`.
    #[must_use]
    pub const fn needs_timestamp(&self, report: TouchReport) -> (needed: bool)
        ensures
            needed == self.spec_needs_timestamp(report),
        no_unwind
    {
        match report {
            TouchReport::FocusUnderCursor { .. } => false,
            TouchReport::Pointer { button, .. } => {
                match (self.press, button) {
                    (PressState::Idle, Some(_))
                    | (PressState::Pressed { dragging: false, .. }, None) => true,
                    (PressState::Pressed { button: held, .. }, Some(next_btn)) => {
                        !same_button(held, next_btn)
                    },
                    (PressState::Idle | PressState::Pressed { dragging: true, .. }, None) => false,
                }
            },
        }
    }

    /// Creates a fresh state machine in the `Idle` state.
    #[must_use]
    pub const fn new() -> (machine: Self)
        ensures
            machine == Self::spec_new(),
            machine.is_idle(),
            machine.spec_click_count() == 1,
            !machine.spec_has_last_click(),
        no_unwind
    {
        proof {
            broadcast use vstd::std_specs::nonzero::group_nonzero_axioms;

        }
        Self {
            press: PressState::Idle,
            click_count: nonzero_click_count(1_u8),
            last_click: None,
            last_point: DisplayPoint::const_default(),
        }
    }

    /// Returns the current press state.
    #[must_use]
    pub const fn press_state(&self) -> (state: PressState)
        ensures
            state == self.spec_press_state(),
    {
        self.press
    }

    /// Releases a held button interrupted by another button at `point`, clearing multi-click history.
    pub const fn release_for_switch(&mut self, point: DisplayPoint) -> (action: Option<Action>)
        ensures
            (*final(self), action) == old(self).spec_release_for_switch(point),
            final(self).is_idle(),
            final(self).spec_click_count() == 1,
            !final(self).spec_has_last_click(),
            final(self).spec_last_point() == point,
            match old(self).spec_press_state() {
                PressState::Idle => action is None,
                PressState::Pressed { button, .. } => action == Some(
                    Action::Release { button, point, click_count: old(self).spec_click_count_nz() },
                ) && 1 <= old(self).spec_click_count() <= CLICK_COUNT_MAX,
            },
        no_unwind
    {
        proof {
            use_type_invariant(&*self);
            broadcast use vstd::std_specs::nonzero::group_nonzero_axioms;

        }
        self.last_point = point;
        match self.press {
            PressState::Idle => {
                self.last_click = None;
                self.click_count = nonzero_click_count(1_u8);
                None
            },
            PressState::Pressed { button, .. } => {
                let count = self.click_count;
                self.press = PressState::Idle;
                self.last_click = None;
                self.click_count = nonzero_click_count(1_u8);
                Some(Action::Release { button, point, click_count: count })
            },
        }
    }

    /// Releases any held button on device disconnect, display change, permission loss, or system sleep.
    pub const fn reset_on_disconnect(&mut self) -> (action: Option<Action>)
        ensures
            (*final(self), action) == old(self).spec_reset_on_disconnect(),
            final(self).is_idle(),
            final(self).spec_click_count() == 1,
            !final(self).spec_has_last_click(),
            match old(self).spec_press_state() {
                PressState::Idle => action is None,
                PressState::Pressed { button, .. } => action == Some(
                    Action::Release {
                        button,
                        point: old(self).spec_last_point(),
                        click_count: old(self).spec_click_count_nz(),
                    },
                ) && 1 <= old(self).spec_click_count() <= CLICK_COUNT_MAX,
            },
        no_unwind
    {
        self.release_for_switch(self.last_point)
    }

    closed spec fn spec_begin_press(self, button: Button, point: DisplayPoint, now_ms: u64) -> (
        Self,
        Action,
    ) {
        let next_raw = self.spec_next_click_count(button, point, now_ms);
        let next_count = vstd::std_specs::nonzero::nonzero_from_primitive(next_raw);
        let next_state = Self {
            press: PressState::Pressed {
                button,
                down_point: point,
                down_ms: now_ms,
                dragging: false,
            },
            click_count: next_count,
            ..self
        };
        (next_state, Action::Press { button, point, click_count: next_count })
    }

    pub closed spec fn spec_cancel_press(self) -> Self {
        self.spec_reset_on_disconnect().0
    }

    pub closed spec fn spec_click_count(self) -> u8 {
        self.click_count@
    }

    pub closed spec fn spec_click_count_nz(self) -> NonZeroU8 {
        self.click_count
    }

    closed spec fn spec_end_press(
        self,
        held: Button,
        down_point: DisplayPoint,
        down_ms: u64,
        dragging: bool,
        point: DisplayPoint,
        now_ms: u64,
    ) -> (Self, Action) {
        let count = self.click_count;
        let next_state = if spec_qualifies_as_click(down_point, down_ms, dragging, point, now_ms) {
            Self {
                press: PressState::Idle,
                last_click: Some(LastClick { button: held, down_point, up_ms: now_ms, count }),
                ..self
            }
        } else {
            Self {
                press: PressState::Idle,
                click_count: vstd::std_specs::nonzero::nonzero_from_primitive(1_u8),
                last_click: None,
                ..self
            }
        };
        (next_state, Action::Release { button: held, point, click_count: count })
    }

    pub closed spec fn spec_has_last_click(self) -> bool {
        self.last_click is Some
    }

    pub open spec fn spec_held_button(self) -> Option<Button> {
        match self.spec_press_state() {
            PressState::Idle => None,
            PressState::Pressed { button, .. } => Some(button),
        }
    }

    pub closed spec fn spec_last_point(self) -> DisplayPoint {
        self.last_point
    }

    pub open spec fn spec_needs_timestamp(self, report: TouchReport) -> bool {
        match report {
            TouchReport::FocusUnderCursor { .. } => false,
            TouchReport::Pointer { button, .. } => {
                match (self.spec_press_state(), button) {
                    (PressState::Idle, Some(_))
                    | (PressState::Pressed { dragging: false, .. }, None) => true,
                    (PressState::Pressed { button: held, .. }, Some(next_btn)) => held != next_btn,
                    _ => false,
                }
            },
        }
    }

    pub closed spec fn spec_new() -> Self {
        Self {
            press: PressState::Idle,
            click_count: vstd::std_specs::nonzero::nonzero_from_primitive(1_u8),
            last_click: None,
            last_point: DisplayPoint::spec_default(),
        }
    }

    closed spec fn spec_next_click_count(
        self,
        button: Button,
        point: DisplayPoint,
        now_ms: u64,
    ) -> u8 {
        match self.last_click {
            Some(prev) => {
                if prev.button == button && now_ms >= prev.up_ms && (now_ms as int
                    - prev.up_ms as int) <= MULTI_CLICK_WINDOW_MS as int && spec_distance_sq(
                    point,
                    prev.down_point,
                ) <= MULTI_CLICK_RADIUS_SQ as int && prev.count@ < CLICK_COUNT_MAX {
                    (prev.count@ + 1) as u8
                } else {
                    1_u8
                }
            },
            None => 1_u8,
        }
    }

    pub closed spec fn spec_press_state(self) -> PressState {
        self.press
    }

    pub closed spec fn spec_release_for_switch(self, point: DisplayPoint) -> (
        Self,
        Option<Action>,
    ) {
        let reset_state = Self {
            press: PressState::Idle,
            click_count: vstd::std_specs::nonzero::nonzero_from_primitive(1_u8),
            last_click: None,
            last_point: point,
        };
        match self.press {
            PressState::Idle => (reset_state, None),
            PressState::Pressed { button, .. } => (
                reset_state,
                Some(Action::Release { button, point, click_count: self.click_count }),
            ),
        }
    }

    pub closed spec fn spec_reset_on_disconnect(self) -> (Self, Option<Action>) {
        self.spec_release_for_switch(self.last_point)
    }

    pub closed spec fn spec_step(self, report: TouchReport, point: DisplayPoint, now_ms: u64) -> (
        Self,
        ActionPair,
    ) {
        match report {
            TouchReport::FocusUnderCursor { .. } => {
                match self.press {
                    PressState::Idle => (self, ActionPair::One(Action::FocusWindow { point })),
                    PressState::Pressed { .. } => (self, ActionPair::None),
                }
            },
            TouchReport::Pointer { button, .. } => {
                let with_point = Self { last_point: point, ..self };
                match (self.press, button) {
                    (PressState::Idle, None) => (
                        with_point,
                        ActionPair::One(Action::Move { point }),
                    ),
                    (PressState::Idle, Some(next_btn)) => {
                        let (next_state, press) = with_point.spec_begin_press(
                            next_btn,
                            point,
                            now_ms,
                        );
                        (next_state, ActionPair::One(press))
                    },
                    (PressState::Pressed { button: held, down_point, down_ms, dragging }, None) => {
                        let (next_state, rel) = with_point.spec_end_press(
                            held,
                            down_point,
                            down_ms,
                            dragging,
                            point,
                            now_ms,
                        );
                        (next_state, ActionPair::One(rel))
                    },
                    (
                        PressState::Pressed { button: held, down_point, down_ms, dragging },
                        Some(next_btn),
                    ) => {
                        if held == next_btn {
                            if dragging {
                                (
                                    with_point,
                                    ActionPair::One(
                                        Action::Drag {
                                            button: held,
                                            point,
                                            click_count: self.click_count,
                                        },
                                    ),
                                )
                            } else if spec_distance_sq(point, down_point)
                                >= DRAG_THRESHOLD_SQ as int {
                                let next_state = Self {
                                    press: PressState::Pressed {
                                        button: held,
                                        down_point,
                                        down_ms,
                                        dragging: true,
                                    },
                                    ..with_point
                                };
                                (
                                    next_state,
                                    ActionPair::One(
                                        Action::Drag {
                                            button: held,
                                            point,
                                            click_count: self.click_count,
                                        },
                                    ),
                                )
                            } else {
                                (with_point, ActionPair::None)
                            }
                        } else {
                            let (released, rel) = with_point.spec_end_press(
                                held,
                                down_point,
                                down_ms,
                                dragging,
                                point,
                                now_ms,
                            );
                            let (pressed, press) = released.spec_begin_press(
                                next_btn,
                                point,
                                now_ms,
                            );
                            (pressed, ActionPair::Two(rel, press))
                        }
                    },
                }
            },
        }
    }

    /// Advances the state machine by one decoded touch report at `point` and timestamp `now_ms`.
    pub const fn step(&mut self, report: TouchReport, point: DisplayPoint, now_ms: u64) -> (pair:
        ActionPair)
        ensures
            (*final(self), pair) == old(self).spec_step(report, point, now_ms),
        no_unwind
    {
        proof {
            use_type_invariant(&*self);
            broadcast use vstd::std_specs::nonzero::group_nonzero_axioms;

        }
        match report {
            TouchReport::FocusUnderCursor { .. } => {
                match self.press {
                    PressState::Idle => ActionPair::One(Action::FocusWindow { point }),
                    PressState::Pressed { .. } => ActionPair::None,
                }
            },
            TouchReport::Pointer { button, .. } => self.step_pointer(button, point, now_ms),
        }
    }

    const fn step_pointer(
        &mut self,
        button: Option<Button>,
        point: DisplayPoint,
        now_ms: u64,
    ) -> (pair: ActionPair)
        ensures
            (*final(self), pair) == old(self).spec_step(
                TouchReport::Pointer { button, raw_x: 0_u16, raw_y: 0_u16 },
                point,
                now_ms,
            ),
        no_unwind
    {
        proof {
            use_type_invariant(&*self);
            broadcast use vstd::std_specs::nonzero::group_nonzero_axioms;

        }
        self.last_point = point;
        match (self.press, button) {
            (PressState::Idle, None) => ActionPair::One(Action::Move { point }),
            (PressState::Idle, Some(next_btn)) => {
                ActionPair::One(self.begin_press(next_btn, point, now_ms))
            },
            (PressState::Pressed { button: held, down_point, down_ms, dragging }, None) => {
                ActionPair::One(self.end_press(held, down_point, down_ms, dragging, point, now_ms))
            },
            (
                PressState::Pressed { button: held, down_point, down_ms, dragging },
                Some(next_btn),
            ) => {
                if same_button(held, next_btn) {
                    self.update_drag(held, down_point, down_ms, dragging, point)
                } else {
                    let release = self.end_press(
                        held,
                        down_point,
                        down_ms,
                        dragging,
                        point,
                        now_ms,
                    );
                    let press = self.begin_press(next_btn, point, now_ms);
                    ActionPair::Two(release, press)
                }
            },
        }
    }

    const fn update_drag(
        &mut self,
        held: Button,
        down_point: DisplayPoint,
        down_ms: u64,
        dragging: bool,
        point: DisplayPoint,
    ) -> (pair: ActionPair)
        requires
            old(self).spec_press_state() == (PressState::Pressed {
                button: held,
                down_point,
                down_ms,
                dragging,
            }),
        ensures
            final(self).click_count == old(self).click_count,
            final(self).spec_last_point() == old(self).spec_last_point(),
            final(self).last_click == old(self).last_click,
            if dragging || spec_distance_sq(point, down_point) >= DRAG_THRESHOLD_SQ as int {
                final(self).spec_press_state() == (PressState::Pressed {
                    button: held,
                    down_point,
                    down_ms,
                    dragging: true,
                }) && pair == ActionPair::One(
                    Action::Drag { button: held, point, click_count: old(self).click_count },
                )
            } else {
                final(self).spec_press_state() == old(self).spec_press_state() && pair is None
            },
        no_unwind
    {
        proof {
            use_type_invariant(&*self);
        }
        if dragging {
            return ActionPair::One(
                Action::Drag { button: held, point, click_count: self.click_count },
            );
        }
        if distance_sq(point, down_point) >= DRAG_THRESHOLD_SQ {
            self.press = PressState::Pressed { button: held, down_point, down_ms, dragging: true };
            ActionPair::One(Action::Drag { button: held, point, click_count: self.click_count })
        } else {
            ActionPair::None
        }
    }

    #[verifier::type_invariant]
    closed spec fn wf(self) -> bool {
        1 <= self.click_count@ <= CLICK_COUNT_MAX && match self.last_click {
            None => true,
            Some(prev) => 1 <= prev.count@ <= CLICK_COUNT_MAX,
        }
    }
}

impl Default for StateMachine {
    fn default() -> Self {
        Self::new()
    }
}

const fn distance_sq(lhs: DisplayPoint, rhs: DisplayPoint) -> (dist_sq: u64)
    ensures
        dist_sq as int == spec_distance_sq(lhs, rhs),
    no_unwind
{
    let lhs_x = lhs.coord_x();
    let rhs_x = rhs.coord_x();
    let lhs_y = lhs.coord_y();
    let rhs_y = rhs.coord_y();
    #[expect(
				clippy::arithmetic_side_effects,
				clippy::cast_sign_loss,
				reason = "Verus verifies |dx|, |dy| <= 81_920 so dx^2 + dy^2 is non-negative and fits in i64/u64"
		)]
    {
        let delta_x = (lhs_x as i64) - (rhs_x as i64);
        let delta_y = (lhs_y as i64) - (rhs_y as i64);
        proof {
            let ghost max_diff: int = (COORD_MAX as int) + (DIM_MAX as int) - (COORD_MIN as int);
            assert(max_diff * max_diff <= (i64::MAX as int) / 2 && 0 <= (delta_x as int) * (
            delta_x as int) <= max_diff * max_diff && 0 <= (delta_y as int) * (delta_y as int)
                <= max_diff * max_diff) by (nonlinear_arith)
                requires
                    max_diff == (COORD_MAX as int) + (DIM_MAX as int) - (COORD_MIN as int),
                    -max_diff <= delta_x <= max_diff,
                    -max_diff <= delta_y <= max_diff,
            ;
        }
        let sum_sq = delta_x * delta_x + delta_y * delta_y;
        sum_sq as u64
    }
}

/// Proves a `TouchReport::Pointer` transition never emits [`Action::FocusWindow`].
#[cfg(verus_only)]
pub proof fn lemma_pointer_report_never_focus_window(
    state: StateMachine,
    report: TouchReport,
    point: DisplayPoint,
    now_ms: u64,
)
    requires
        report is Pointer,
    ensures
        ({
            let (_, pair) = state.spec_step(report, point, now_ms);
            match pair {
                ActionPair::None => true,
                ActionPair::One(act) => !(act is FocusWindow),
                ActionPair::Two(first, second) => !(first is FocusWindow) && !(
                second is FocusWindow),
            }
        }),
{
}

/// Exposes postconditions of [`StateMachine::spec_release_for_switch`] across module boundaries.
#[cfg(verus_only)]
pub proof fn lemma_release_for_switch_spec(state: StateMachine, point: DisplayPoint)
    ensures
        ({
            let (next, action) = state.spec_release_for_switch(point);
            next.is_idle() && !next.spec_has_last_click() && next.spec_click_count() == 1
                && next.spec_last_point() == point && match state.spec_held_button() {
                None => action is None,
                Some(held) => action == Some(
                    Action::Release {
                        button: held,
                        point,
                        click_count: state.spec_click_count_nz(),
                    },
                ),
            }
        }),
{
    broadcast use vstd::std_specs::nonzero::group_nonzero_axioms;

}

/// Exposes postconditions of [`StateMachine::spec_reset_on_disconnect`] and [`StateMachine::spec_cancel_press`] across module boundaries.
#[cfg(verus_only)]
pub proof fn lemma_reset_on_disconnect_spec(state: StateMachine)
    ensures
        ({
            let (next, action) = state.spec_reset_on_disconnect();
            next == state.spec_cancel_press() && next.is_idle() && !next.spec_has_last_click()
                && next.spec_click_count() == 1 && match state.spec_held_button() {
                None => action is None,
                Some(held) => action == Some(
                    Action::Release {
                        button: held,
                        point: state.spec_last_point(),
                        click_count: state.spec_click_count_nz(),
                    },
                ),
            }
        }),
{
    broadcast use vstd::std_specs::nonzero::group_nonzero_axioms;

}

/// Proves a single non-button-switch [`StateMachine::spec_step`] never emits `ActionPair::Two` and characterizes button transitions.
#[cfg(verus_only)]
pub proof fn lemma_step_single_button_post(
    state: StateMachine,
    report: TouchReport,
    point: DisplayPoint,
    now_ms: u64,
)
    requires
        match (state.spec_held_button(), report) {
            (Some(held), TouchReport::Pointer { button: Some(next_btn), .. }) => held == next_btn,
            _ => true,
        },
    ensures
        ({
            let (next, pair) = state.spec_step(report, point, now_ms);
            !(pair is Two) && (state.is_idle() && report is Pointer && report->button is Some
                ==> match pair {
                ActionPair::One(Action::Press { button, point: p, .. }) => button
                    == report->button.unwrap() && p == point,
                _ => false,
            }) && match pair {
                ActionPair::None => next.spec_held_button() == state.spec_held_button(),
                ActionPair::One(act) => match act {
                    Action::Release { button, .. } => {
                        state.spec_held_button() == Some(button) && next.is_idle()
                    },
                    Action::Press { button, click_count, .. } => {
                        state.is_idle() && next.spec_held_button() == Some(button) && (
                        !state.spec_has_last_click() ==> click_count@ == 1
                            && !next.spec_has_last_click() && next.spec_click_count() == 1)
                    },
                    Action::Drag { button, .. } => {
                        state.spec_held_button() == Some(button) && next.spec_held_button() == Some(
                            button,
                        )
                    },
                    Action::Move { .. } | Action::FocusWindow { .. } => {
                        state.is_idle() && next.is_idle()
                    },
                },
                ActionPair::Two(_, _) => false,
            }
        }),
{
    broadcast use vstd::std_specs::nonzero::group_nonzero_axioms;

}

/// Proves `now_ms` has zero effect whenever [`StateMachine::spec_needs_timestamp`] is `false`.
pub proof fn lemma_step_timestamp_noninterference(
    state: StateMachine,
    report: TouchReport,
    point: DisplayPoint,
    first_ms: u64,
    second_ms: u64,
)
    requires
        !state.spec_needs_timestamp(report),
    ensures
        state.spec_step(report, point, first_ms) == state.spec_step(report, point, second_ms),
{
}

/// Proves button transitions for `ActionPair::None` and `ActionPair::Two(release, press)` across module boundaries.
#[cfg(verus_only)]
pub proof fn lemma_step_two_releases_held(
    state: StateMachine,
    report: TouchReport,
    point: DisplayPoint,
    now_ms: u64,
)
    ensures
        ({
            let (next, pair) = state.spec_step(report, point, now_ms);
            match pair {
                ActionPair::Two(first, second) => match state.spec_held_button() {
                    Some(held) => match (first, second) {
                        (
                            Action::Release { button: rel_btn, .. },
                            Action::Press { button: prs_btn, .. },
                        ) => {
                            rel_btn == held && prs_btn != held && next.spec_held_button() == Some(
                                prs_btn,
                            )
                        },
                        _ => false,
                    },
                    None => false,
                },
                ActionPair::None => next.spec_held_button() == state.spec_held_button(),
                ActionPair::One(_) => match (state.spec_held_button(), report) {
                    (Some(held), TouchReport::Pointer { button: Some(next_btn), .. }) => {
                        held == next_btn
                    },
                    _ => true,
                },
            }
        }),
{
}

const fn nonzero_click_count(raw: u8) -> (count: NonZeroU8)
    requires
        1 <= raw <= CLICK_COUNT_MAX,
    ensures
        count@ == raw,
    no_unwind
{
    match NonZeroU8::new(raw) {
        Some(valid) => valid,
        None => nonzero_u8_min(),
    }
}

#[verifier::external_body]
const fn nonzero_u8_min() -> NonZeroU8
    no_unwind
{
    NonZeroU8::MIN
}

const fn same_button(lhs: Button, rhs: Button) -> (equal: bool)
    ensures
        equal == (lhs == rhs),
    no_unwind
{
    matches!(
				(lhs, rhs),
				(Button::Primary, Button::Primary) | (Button::Secondary, Button::Secondary)
		)
}

pub open spec fn spec_distance_sq(lhs: DisplayPoint, rhs: DisplayPoint) -> int {
    (lhs.spec_coord_x() as int - rhs.spec_coord_x() as int) * (lhs.spec_coord_x() as int
        - rhs.spec_coord_x() as int) + (lhs.spec_coord_y() as int - rhs.spec_coord_y() as int) * (
    lhs.spec_coord_y() as int - rhs.spec_coord_y() as int)
}

pub open spec fn spec_qualifies_as_click(
    down_point: DisplayPoint,
    down_ms: u64,
    dragging: bool,
    point: DisplayPoint,
    now_ms: u64,
) -> bool {
    !dragging && now_ms >= down_ms && (now_ms as int - down_ms as int)
        <= MULTI_CLICK_HOLD_MAX_MS as int && spec_distance_sq(point, down_point)
        <= MULTI_CLICK_RADIUS_SQ as int
}

} // verus!
