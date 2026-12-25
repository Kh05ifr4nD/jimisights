//! Verified pointer state machine enforcing button pairing, drag hysteresis, and disconnect release.
#[cfg(not(verus_keep_ghost))]
use vstd::prelude::verus;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

use crate::geometry::DisplayPoint;
#[cfg(verus_keep_ghost)]
use crate::geometry::{COORD_MAX, COORD_MIN, DIM_MAX};
use crate::protocol::{Button, TouchReport};

verus! {

/// Upper bound on multi-click count emitted for rapid consecutive taps.
pub const CLICK_COUNT_MAX: u8 = 3;

/// Squared Euclidean pixel distance (`16^2`) required before emitting drag events.
pub const DRAG_THRESHOLD_SQ: u64 = 256;

/// Squared Euclidean pixel radius (`14^2`) within which taps increment click count.
pub const MULTI_CLICK_RADIUS_SQ: u64 = 196;

/// Maximum elapsed milliseconds between release and next press for multi-click chaining.
pub const MULTI_CLICK_WINDOW_MS: u64 = 500;

/// Host-side pointer action produced by stepping [`StateMachine`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    /// Suppress sub-threshold jitter or no-op transition.
    None,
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
        click_count: u8,
    },
    /// Drag while a mouse button is held.
    Drag {
        /// Button held.
        button: Button,
        /// Global display coordinate.
        point: DisplayPoint,
        /// Multi-click count (`1..=3`).
        click_count: u8,
    },
    /// Release the currently held mouse button.
    Release {
        /// Button released.
        button: Button,
        /// Global display coordinate.
        point: DisplayPoint,
        /// Multi-click count (`1..=3`).
        click_count: u8,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct LastClick {
    button: Button,
    down_point: DisplayPoint,
    up_ms: u64,
    count: u8,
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
        /// Whether motion has crossed the drag threshold.
        dragging: bool,
    },
}

/// Verified state machine translating decoded touch reports into paired pointer actions.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct StateMachine {
    press: PressState,
    click_count: u8,
    last_click: Option<LastClick>,
    last_point: DisplayPoint,
}

impl StateMachine {
    const fn begin_press(&mut self, button: Button, point: DisplayPoint, now_ms: u64) -> (action:
        Action)
        requires
            old(self).spec_press_state() is Idle,
        ensures
            final(self).spec_press_state() == (PressState::Pressed {
                button,
                down_point: point,
                dragging: false,
            }),
            final(self).spec_last_point() == old(self).spec_last_point(),
            final(self).last_click == old(self).last_click,
            1 <= final(self).spec_click_count() <= CLICK_COUNT_MAX,
            action == (Action::Press {
                button,
                point,
                click_count: final(self).spec_click_count(),
            }),
            final(self).spec_click_count() == old(self).spec_next_click_count(
                button,
                point,
                now_ms,
            ),
    {
        proof {
            use_type_invariant(&*self);
        }
        let next_count = if let Some(prev) = self.last_click {
            let same_button =
                matches!(
								(prev.button, button),
								(Button::Primary, Button::Primary) | (Button::Secondary, Button::Secondary)
						);
            let within_window = now_ms >= prev.up_ms && {
                #[expect(
										clippy::arithmetic_side_effects,
										reason = "Verus verifies now_ms >= prev.up_ms"
								)]
                let elapsed = now_ms - prev.up_ms;
                elapsed <= MULTI_CLICK_WINDOW_MS
            };
            let within_radius = distance_sq(point, prev.down_point) <= MULTI_CLICK_RADIUS_SQ;
            if same_button && within_window && within_radius && prev.count < CLICK_COUNT_MAX {
                #[expect(
										clippy::arithmetic_side_effects,
										reason = "Verus verifies prev.count < CLICK_COUNT_MAX"
								)]
                let incremented = prev.count + 1_u8;
                incremented
            } else {
                1_u8
            }
        } else {
            1_u8
        };
        self.click_count = next_count;
        self.press = PressState::Pressed { button, down_point: point, dragging: false };
        Action::Press { button, point, click_count: next_count }
    }

    const fn end_press(
        &mut self,
        held: Button,
        down_point: DisplayPoint,
        dragging: bool,
        point: DisplayPoint,
        now_ms: u64,
    ) -> (action: Action)
        requires
            old(self).spec_press_state() == (PressState::Pressed {
                button: held,
                down_point,
                dragging,
            }),
        ensures
            final(self).is_idle(),
            final(self).spec_last_point() == old(self).spec_last_point(),
            1 <= old(self).spec_click_count() <= CLICK_COUNT_MAX,
            action == (Action::Release {
                button: held,
                point,
                click_count: old(self).spec_click_count(),
            }),
            if dragging {
                final(self).spec_click_count() == 0 && final(self).last_click is None
            } else {
                final(self).spec_click_count() == old(self).spec_click_count()
                    && final(self).last_click == Some(
                    LastClick {
                        button: held,
                        down_point,
                        up_ms: now_ms,
                        count: old(self).spec_click_count(),
                    },
                )
            },
    {
        proof {
            use_type_invariant(&*self);
        }
        let count = self.click_count;
        self.press = PressState::Idle;
        if dragging {
            self.last_click = None;
            self.click_count = 0_u8;
        } else {
            self.last_click = Some(LastClick { button: held, down_point, up_ms: now_ms, count });
        }
        Action::Release { button: held, point, click_count: count }
    }

    /// Returns whether no mouse button is currently held.
    pub open spec fn is_idle(self) -> bool {
        self.spec_press_state() is Idle
    }

    /// Returns whether stepping `report` will inspect `now_ms`.
    #[must_use]
    pub const fn needs_timestamp(&self, report: TouchReport) -> (needed: bool)
        ensures
            needed == self.spec_needs_timestamp(report),
    {
        match report {
            TouchReport::FocusUnderCursor { .. } => false,
            TouchReport::Pointer { button, .. } => {
                matches!(
										(self.press, button),
										(PressState::Idle, Some(_)) | (PressState::Pressed { dragging: false, .. }, None)
								)
            },
        }
    }

    /// Creates a fresh state machine in the `Idle` state.
    #[must_use]
    pub const fn new() -> (machine: Self)
        ensures
            machine.is_idle(),
            machine.spec_click_count() == 0,
            !machine.spec_has_last_click(),
    {
        Self {
            press: PressState::Idle,
            click_count: 0_u8,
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

    /// Releases any held button on device disconnect, display change, or system sleep.
    pub const fn reset_on_disconnect(&mut self) -> (action: Action)
        ensures
            final(self).is_idle(),
            final(self).spec_click_count() == 0,
            !final(self).spec_has_last_click(),
            match old(self).spec_press_state() {
                PressState::Idle => action is None,
                PressState::Pressed { button, .. } => action == (Action::Release {
                    button,
                    point: old(self).spec_last_point(),
                    click_count: old(self).spec_click_count(),
                }) && 1 <= old(self).spec_click_count() <= CLICK_COUNT_MAX,
            },
    {
        proof {
            use_type_invariant(&*self);
        }
        match self.press {
            PressState::Idle => {
                self.last_click = None;
                self.click_count = 0_u8;
                Action::None
            },
            PressState::Pressed { button, .. } => {
                let point = self.last_point;
                let count = self.click_count;
                self.press = PressState::Idle;
                self.last_click = None;
                self.click_count = 0_u8;
                Action::Release { button, point, click_count: count }
            },
        }
    }

    /// Specification accessor for the active click count.
    pub closed spec fn spec_click_count(self) -> u8 {
        self.click_count
    }

    /// Specification accessor reporting whether a prior non-drag click is retained.
    pub closed spec fn spec_has_last_click(self) -> bool {
        self.last_click is Some
    }

    /// Specification accessor for the last recorded pointer coordinate.
    pub closed spec fn spec_last_point(self) -> DisplayPoint {
        self.last_point
    }

    /// Specification of whether stepping `report` inspects `now_ms`.
    pub open spec fn spec_needs_timestamp(self, report: TouchReport) -> bool {
        match report {
            TouchReport::FocusUnderCursor { .. } => false,
            TouchReport::Pointer { button, .. } => {
                match (self.spec_press_state(), button) {
                    (PressState::Idle, Some(_))
                    | (PressState::Pressed { dragging: false, .. }, None) => true,
                    _ => false,
                }
            },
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
                ) <= MULTI_CLICK_RADIUS_SQ as int && prev.count < CLICK_COUNT_MAX {
                    (prev.count + 1) as u8
                } else {
                    1_u8
                }
            },
            None => 1_u8,
        }
    }

    /// Specification accessor for the internal press state.
    pub closed spec fn spec_press_state(self) -> PressState {
        self.press
    }

    /// Pure transition specification of [`StateMachine::step`].
    pub closed spec fn spec_step(self, report: TouchReport, point: DisplayPoint, now_ms: u64) -> (
        Self,
        Action,
    ) {
        match report {
            TouchReport::FocusUnderCursor { .. } => {
                match self.press {
                    PressState::Idle => (self, Action::FocusWindow { point }),
                    PressState::Pressed { .. } => (self, Action::None),
                }
            },
            TouchReport::Pointer { button, .. } => {
                let with_point = Self { last_point: point, ..self };
                match (self.press, button) {
                    (PressState::Idle, None) => (with_point, Action::Move { point }),
                    (PressState::Idle, Some(next_btn)) => {
                        let next_count = self.spec_next_click_count(next_btn, point, now_ms);
                        let next_state = Self {
                            press: PressState::Pressed {
                                button: next_btn,
                                down_point: point,
                                dragging: false,
                            },
                            click_count: next_count,
                            ..with_point
                        };
                        (
                            next_state,
                            Action::Press { button: next_btn, point, click_count: next_count },
                        )
                    },
                    (PressState::Pressed { button: held, down_point, dragging }, None) => {
                        let count = self.click_count;
                        let next_state = if dragging {
                            Self {
                                press: PressState::Idle,
                                click_count: 0_u8,
                                last_click: None,
                                ..with_point
                            }
                        } else {
                            Self {
                                press: PressState::Idle,
                                last_click: Some(
                                    LastClick { button: held, down_point, up_ms: now_ms, count },
                                ),
                                ..with_point
                            }
                        };
                        (next_state, Action::Release { button: held, point, click_count: count })
                    },
                    (PressState::Pressed { button: held, down_point, dragging }, Some(_)) => {
                        let moved_far = spec_distance_sq(point, down_point)
                            >= DRAG_THRESHOLD_SQ as int;
                        if dragging || moved_far {
                            let next_state = Self {
                                press: PressState::Pressed {
                                    button: held,
                                    down_point,
                                    dragging: true,
                                },
                                ..with_point
                            };
                            (
                                next_state,
                                Action::Drag { button: held, point, click_count: self.click_count },
                            )
                        } else {
                            (with_point, Action::None)
                        }
                    },
                }
            },
        }
    }

    /// Advances the state machine by one decoded touch report at `point` and timestamp `now_ms`.
    pub const fn step(&mut self, report: TouchReport, point: DisplayPoint, now_ms: u64) -> (action:
        Action)
        ensures
            (*final(self), action) == old(self).spec_step(report, point, now_ms),
            match report {
                TouchReport::FocusUnderCursor { .. } => {
                    final(self).spec_press_state() == old(self).spec_press_state()
                        && final(self).spec_last_point() == old(self).spec_last_point()
                        && match old(self).spec_press_state() {
                        PressState::Idle => action == (Action::FocusWindow { point }),
                        PressState::Pressed { .. } => action is None,
                    }
                },
                TouchReport::Pointer { button, .. } => {
                    final(self).spec_last_point() == point && match (
                        old(self).spec_press_state(),
                        button,
                    ) {
                        (PressState::Idle, None) => {
                            action == (Action::Move { point }) && final(self).is_idle()
                        },
                        (PressState::Idle, Some(next_btn)) => {
                            final(self).spec_press_state() == (PressState::Pressed {
                                button: next_btn,
                                down_point: point,
                                dragging: false,
                            }) && 1 <= final(self).spec_click_count() <= CLICK_COUNT_MAX && action
                                == (Action::Press {
                                button: next_btn,
                                point,
                                click_count: final(self).spec_click_count(),
                            })
                        },
                        (PressState::Pressed { button: held, dragging, .. }, None) => {
                            final(self).is_idle() && action == (Action::Release {
                                button: held,
                                point,
                                click_count: old(self).spec_click_count(),
                            }) && 1 <= old(self).spec_click_count() <= CLICK_COUNT_MAX && (dragging
                                ==> !final(self).spec_has_last_click())
                        },
                        (PressState::Pressed { button: held, down_point, dragging }, Some(_)) => {
                            let moved_far = spec_distance_sq(point, down_point)
                                >= DRAG_THRESHOLD_SQ as int;
                            if dragging || moved_far {
                                final(self).spec_press_state() == (PressState::Pressed {
                                    button: held,
                                    down_point,
                                    dragging: true,
                                }) && action == (Action::Drag {
                                    button: held,
                                    point,
                                    click_count: old(self).spec_click_count(),
                                })
                            } else {
                                final(self).spec_press_state() == old(self).spec_press_state()
                                    && action is None
                            }
                        },
                    }
                },
            },
    {
        proof {
            use_type_invariant(&*self);
        }
        match report {
            TouchReport::FocusUnderCursor { .. } => {
                match self.press {
                    PressState::Idle => Action::FocusWindow { point },
                    PressState::Pressed { .. } => Action::None,
                }
            },
            TouchReport::Pointer { button, .. } => {
                self.last_point = point;
                match (self.press, button) {
                    (PressState::Idle, None) => Action::Move { point },
                    (PressState::Idle, Some(next_btn)) => {
                        self.begin_press(next_btn, point, now_ms)
                    },
                    (PressState::Pressed { button: held, down_point, dragging }, None) => {
                        self.end_press(held, down_point, dragging, point, now_ms)
                    },
                    (PressState::Pressed { button: held, down_point, dragging }, Some(_)) => {
                        self.update_drag(held, down_point, dragging, point)
                    },
                }
            },
        }
    }

    const fn update_drag(
        &mut self,
        held: Button,
        down_point: DisplayPoint,
        dragging: bool,
        point: DisplayPoint,
    ) -> (action: Action)
        requires
            old(self).spec_press_state() == (PressState::Pressed {
                button: held,
                down_point,
                dragging,
            }),
        ensures
            final(self).spec_click_count() == old(self).spec_click_count(),
            final(self).spec_last_point() == old(self).spec_last_point(),
            final(self).last_click == old(self).last_click,
            if dragging || spec_distance_sq(point, down_point) >= DRAG_THRESHOLD_SQ as int {
                final(self).spec_press_state() == (PressState::Pressed {
                    button: held,
                    down_point,
                    dragging: true,
                }) && action == (Action::Drag {
                    button: held,
                    point,
                    click_count: old(self).spec_click_count(),
                })
            } else {
                final(self).spec_press_state() == old(self).spec_press_state() && action is None
            },
    {
        proof {
            use_type_invariant(&*self);
        }
        let moved_far = distance_sq(point, down_point) >= DRAG_THRESHOLD_SQ;
        if dragging || moved_far {
            self.press = PressState::Pressed { button: held, down_point, dragging: true };
            Action::Drag { button: held, point, click_count: self.click_count }
        } else {
            Action::None
        }
    }

    #[verifier::type_invariant]
    closed spec fn wf(self) -> bool {
        self.click_count <= CLICK_COUNT_MAX && match self.press {
            PressState::Idle => true,
            PressState::Pressed { .. } => 1 <= self.click_count <= CLICK_COUNT_MAX,
        } && match self.last_click {
            None => true,
            Some(prev) => 1 <= prev.count <= CLICK_COUNT_MAX,
        }
    }
}

impl Default for StateMachine {
    fn default() -> Self {
        Self::new()
    }
}

/// Computes squared Euclidean distance between two verified display points without overflow.
#[must_use]
pub const fn distance_sq(lhs: DisplayPoint, rhs: DisplayPoint) -> (dist_sq: u64)
    ensures
        dist_sq as int == spec_distance_sq(lhs, rhs),
{
    let lhs_x = lhs.coord_x();
    let rhs_x = rhs.coord_x();
    let lhs_y = lhs.coord_y();
    let rhs_y = rhs.coord_y();
    let delta_x = lhs_x.abs_diff(rhs_x) as u64;
    let delta_y = lhs_y.abs_diff(rhs_y) as u64;
    proof {
        let ghost max_diff: int = (COORD_MAX as int) + (DIM_MAX as int) - (COORD_MIN as int);
        assert(max_diff * max_diff <= (u64::MAX as int) / 2) by (nonlinear_arith)
            requires
                max_diff == (COORD_MAX as int) + (DIM_MAX as int) - (COORD_MIN as int),
        ;
        assert((delta_x as int) * (delta_x as int) == (lhs_x as int - rhs_x as int) * (lhs_x as int
            - rhs_x as int) && (delta_x as int) * (delta_x as int) <= max_diff * max_diff)
            by (nonlinear_arith)
            requires
                COORD_MIN <= lhs_x < COORD_MAX + DIM_MAX,
                COORD_MIN <= rhs_x < COORD_MAX + DIM_MAX,
                max_diff == (COORD_MAX as int) + (DIM_MAX as int) - (COORD_MIN as int),
                delta_x as int == if lhs_x < rhs_x {
                    rhs_x as int - lhs_x as int
                } else {
                    lhs_x as int - rhs_x as int
                },
        ;
        assert((delta_y as int) * (delta_y as int) == (lhs_y as int - rhs_y as int) * (lhs_y as int
            - rhs_y as int) && (delta_y as int) * (delta_y as int) <= max_diff * max_diff)
            by (nonlinear_arith)
            requires
                COORD_MIN <= lhs_y < COORD_MAX + DIM_MAX,
                COORD_MIN <= rhs_y < COORD_MAX + DIM_MAX,
                max_diff == (COORD_MAX as int) + (DIM_MAX as int) - (COORD_MIN as int),
                delta_y as int == if lhs_y < rhs_y {
                    rhs_y as int - lhs_y as int
                } else {
                    lhs_y as int - rhs_y as int
                },
        ;
    }
    #[expect(
				clippy::arithmetic_side_effects,
				reason = "Verus verifies squared coordinate deltas <= (COORD_MAX + DIM_MAX - COORD_MIN)^2 << u64::MAX / 2"
		)]
    { delta_x * delta_x + delta_y * delta_y }
}

/// Proves that `now_ms` has no effect on [`StateMachine::step`] whenever `spec_needs_timestamp` is false.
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

/// Specification of squared Euclidean distance between two display points.
pub open spec fn spec_distance_sq(lhs: DisplayPoint, rhs: DisplayPoint) -> int {
    (lhs.spec_coord_x() as int - rhs.spec_coord_x() as int) * (lhs.spec_coord_x() as int
        - rhs.spec_coord_x() as int) + (lhs.spec_coord_y() as int - rhs.spec_coord_y() as int) * (
    lhs.spec_coord_y() as int - rhs.spec_coord_y() as int)
}

} // verus!
