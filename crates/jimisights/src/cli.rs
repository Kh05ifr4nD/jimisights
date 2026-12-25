//! Command-line configuration parser for the touch driver.
#![forbid(unsafe_code)]

use std::ffi::OsString;
use std::fmt::{Display, Formatter, Result as FmtResult};

use jimisights_core::protocol::{DISPLAY_MODEL_ID, DISPLAY_VENDOR_ID, GestureParams};

/// Parsed command-line action.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum CliAction {
	/// Run the headless HID touch driver with `config`.
	Run(DriverConfig),
	/// Print brief usage text and exit.
	ShowHelp,
	/// Print binary version and exit.
	ShowVersion,
}

/// CLI argument parsing error.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum CliError {
	/// A flag requiring a value was given without one.
	MissingValue(String),
	/// A flag value failed numeric parsing.
	InvalidValue {
		/// Flag name.
		flag: String,
		/// Rejected value string.
		value: String,
	},
	/// Unrecognized flag or positional argument.
	UnknownArgument(String),
}

impl Display for CliError {
	fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
		match self {
			Self::MissingValue(flag) => write!(f, "missing value for {flag}"),
			Self::InvalidValue { flag, value } => {
				write!(f, "invalid value '{value}' for {flag}")
			}
			Self::UnknownArgument(arg) => write!(f, "unknown argument '{arg}'"),
		}
	}
}

/// Runtime driver parameters parsed from CLI flags.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct DriverConfig {
	/// Target display `CoreGraphics` vendor identifier.
	pub(crate) display_vendor: u32,
	/// Target display `CoreGraphics` model identifier.
	pub(crate) display_model: u32,
	/// Touch controller gesture parameters.
	pub(crate) gesture: GestureParams,
}

impl DriverConfig {
	/// Returns default driver settings matching the `Catsights` panel.
	#[must_use]
	pub(crate) const fn default_config() -> Self {
		Self {
			display_vendor: DISPLAY_VENDOR_ID,
			display_model: DISPLAY_MODEL_ID,
			gesture: GestureParams::default_params(),
		}
	}
}

/// Returns concise CLI usage help text.
#[must_use]
pub(crate) const fn help_text() -> &'static str {
	concat!(
		"Usage: jimisights [OPTIONS]\n\n",
		"Options:\n",
		"  --drag-hold-time <0..255>         Hold time before drag (default: 4)\n",
		"  --single-finger-debounce <0..255> Single-finger debounce (default: 16)\n",
		"  --gesture-debounce <0..255>       Gesture debounce (default: 12)\n",
		"  --long-press-time <0..255>        Long-press right-click time (default: 60)\n",
		"  --single-finger-scroll            Enable single-finger scroll mode\n",
		"  --no-single-finger-scroll         Disable single-finger scroll mode (default)\n",
		"  --scroll-invert                   Invert touch scroll direction\n",
		"  --no-scroll-invert                Use natural scroll direction (default)\n",
		"  --scroll-auto-focus               Focus window under cursor on scroll (default)\n",
		"  --no-scroll-auto-focus            Disable auto-focus on scroll\n",
		"  --zoom-auto-focus                 Focus window under cursor on zoom (default)\n",
		"  --no-zoom-auto-focus              Disable auto-focus on zoom\n",
		"  --display-vendor <id>             Display vendor ID, decimal or 0x hex (default: 0x0D41)\n",
		"  --display-model <id>              Display model ID, decimal or 0x hex (default: 0x0113)\n",
		"  -V, --version                     Print version\n",
		"  -h, --help                        Print help\n",
	)
}

/// Parses command-line arguments excluding `argv[0]`.
///
/// # Errors
///
/// Returns [`CliError`] if an unknown flag is supplied or a flag value is missing or malformed.
pub(crate) fn parse_args<Iter>(args: Iter) -> Result<CliAction, CliError>
where
	Iter: IntoIterator<Item = OsString>,
{
	let mut config = DriverConfig::default_config();
	let mut iter = args.into_iter();
	while let Some(raw_arg) = iter.next() {
		let arg = raw_arg.to_string_lossy().into_owned();
		match arg.as_str() {
			"-h" | "--help" => return Ok(CliAction::ShowHelp),
			"-V" | "--version" => return Ok(CliAction::ShowVersion),
			"--single-finger-scroll" => {
				config.gesture.flags = config.gesture.flags.with_single_finger_scroll(true);
			}
			"--no-single-finger-scroll" => {
				config.gesture.flags = config.gesture.flags.with_single_finger_scroll(false);
			}
			"--scroll-invert" => {
				config.gesture.flags = config.gesture.flags.with_scroll_invert(true);
			}
			"--no-scroll-invert" => {
				config.gesture.flags = config.gesture.flags.with_scroll_invert(false);
			}
			"--scroll-auto-focus" => {
				config.gesture.flags = config.gesture.flags.with_scroll_auto_focus(true);
			}
			"--no-scroll-auto-focus" => {
				config.gesture.flags = config.gesture.flags.with_scroll_auto_focus(false);
			}
			"--zoom-auto-focus" => {
				config.gesture.flags = config.gesture.flags.with_zoom_auto_focus(true);
			}
			"--no-zoom-auto-focus" => {
				config.gesture.flags = config.gesture.flags.with_zoom_auto_focus(false);
			}
			"--drag-hold-time" => {
				config.gesture.start_drag_hold_time = parse_u8_flag(&arg, iter.next())?;
			}
			"--single-finger-debounce" => {
				config.gesture.single_finger_debounce_time = parse_u8_flag(&arg, iter.next())?;
			}
			"--gesture-debounce" => {
				config.gesture.gesture_debounce_time = parse_u8_flag(&arg, iter.next())?;
			}
			"--long-press-time" => {
				config.gesture.long_press_right_click_time = parse_u8_flag(&arg, iter.next())?;
			}
			"--display-vendor" => {
				config.display_vendor = parse_u32_flag(&arg, iter.next())?;
			}
			"--display-model" => {
				config.display_model = parse_u32_flag(&arg, iter.next())?;
			}
			_ => return Err(CliError::UnknownArgument(arg)),
		}
	}
	Ok(CliAction::Run(config))
}

fn parse_u32_flag(flag: &str, raw_value: Option<OsString>) -> Result<u32, CliError> {
	let Some(os_val) = raw_value else {
		return Err(CliError::MissingValue(flag.to_owned()));
	};
	let value = os_val.to_string_lossy().into_owned();
	let parsed = value
		.strip_prefix("0x")
		.or_else(|| value.strip_prefix("0X"))
		.map_or_else(|| value.parse::<u32>(), |hex| u32::from_str_radix(hex, 16_u32));
	parsed.map_err(|_err| CliError::InvalidValue {
		flag: flag.to_owned(),
		value,
	})
}

fn parse_u8_flag(flag: &str, raw_value: Option<OsString>) -> Result<u8, CliError> {
	let Some(os_val) = raw_value else {
		return Err(CliError::MissingValue(flag.to_owned()));
	};
	let value = os_val.to_string_lossy().into_owned();
	value.parse::<u8>().map_err(|_err| CliError::InvalidValue {
		flag: flag.to_owned(),
		value,
	})
}
