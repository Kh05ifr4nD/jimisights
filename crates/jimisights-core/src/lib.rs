//! Verified HID protocol, display geometry, selection policies, pointer state machine, and Sans-IO driver controller for Jimisights.
#![no_std]
#![forbid(unsafe_code)]
#![cfg_attr(
	verus_only,
	expect(
		missing_docs,
		unstable_features,
		reason = "Verus injects nightly feature attributes and spec arrow methods during verification"
	)
)]

pub mod driver;
pub mod geometry;
pub mod pointer;
pub mod protocol;
pub mod selection;
