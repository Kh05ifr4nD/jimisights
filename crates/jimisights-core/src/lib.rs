//! Verified HID protocol, display geometry, pointer state machine, and selection policies for Jimisights.
#![no_std]
#![forbid(unsafe_code)]
#![cfg_attr(
	verus_keep_ghost,
	expect(
		missing_docs,
		unstable_features,
		reason = "Verus injects nightly feature attributes and spec arrow methods during verification"
	)
)]

pub mod geometry;
pub mod pointer;
pub mod protocol;
pub mod selection;
