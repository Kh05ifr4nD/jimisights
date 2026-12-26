//! Headless `macOS` touch driver for `WingCool` displays.
#![no_std]
#![no_main]

mod cli;
mod macos;

#[expect(unsafe_code, reason = "Direct libSystem abort, errno, and write FFI")]
#[link(name = "System")]
unsafe extern "C" {
	fn __error() -> *mut i32;
	fn abort() -> !;
	fn write(fd: i32, buf: *const u8, count: usize) -> isize;
}

use core::ffi::{CStr, c_char};
use core::panic::PanicInfo;

use crate::cli::{Action, Error, HELP_BYTES, parse_args};

const EINTR: i32 = 4_i32;
const EXIT_FAILURE: i32 = 1_i32;
const EXIT_SUCCESS: i32 = 0_i32;
const STDERR_FD: i32 = 2_i32;
const STDOUT_FD: i32 = 1_i32;
const VERSION_BYTES: &[u8] = concat!("jimisights ", env!("CARGO_PKG_VERSION"), "\n").as_bytes();

struct ArgvIter {
	argv: *const *const c_char,
	index: usize,
	count: usize,
}

impl ArgvIter {
	fn new(arg_count: i32, arg_values: *const *const c_char) -> Self {
		let count = if arg_values.is_null() {
			0_usize
		} else {
			usize::try_from(arg_count).unwrap_or(0_usize)
		};
		Self {
			argv: arg_values,
			index: 1_usize,
			count,
		}
	}
}

impl Iterator for ArgvIter {
	type Item = &'static [u8];

	#[expect(unsafe_code, reason = "Reads C runtime argv string pointers")]
	fn next(&mut self) -> Option<Self::Item> {
		if self.index >= self.count {
			return None;
		}
		let current = self.index;
		self.index = current.saturating_add(1_usize);
		// SAFETY: `current < argc` and `argv` is non-null from the C runtime entry point.
		let slot = unsafe { self.argv.add(current) };
		// SAFETY: `slot` points to a valid `argv[current]` entry.
		let ptr = unsafe { *slot };
		if ptr.is_null() {
			return None;
		}
		// SAFETY: Each non-null `argv[i]` is a NUL-terminated C string valid for process lifetime.
		Some(unsafe { CStr::from_ptr(ptr) }.to_bytes())
	}
}

const fn hex_digit(nibble: u8) -> u8 {
	match nibble & 0x0F_u8 {
		val @ 0_u8..=9_u8 => b'0'.wrapping_add(val),
		val => b'a'.wrapping_add(val.wrapping_sub(10_u8)),
	}
}

#[expect(
	unsafe_code,
	reason = "Reads thread-local Darwin errno via libSystem __error"
)]
fn last_errno() -> i32 {
	// SAFETY: `__error` returns a thread-local pointer to `errno` in libSystem.
	let ptr = unsafe { __error() };
	if ptr.is_null() {
		return 0_i32;
	}
	// SAFETY: Non-null pointer returned by `__error` is valid and aligned for `i32`.
	unsafe { *ptr }
}

#[cold]
#[inline(never)]
pub(crate) fn log_error(msg: &[u8]) {
	write_stderr(b"jimisights: ");
	write_stderr(msg);
	write_stderr(b"\n");
}

#[unsafe(no_mangle)]
#[expect(unsafe_code, reason = "Exports C runtime main entry symbol")]
extern "C" fn main(arg_count: i32, arg_values: *const *const c_char) -> i32 {
	macos::ignore_sigpipe();
	match parse_args(ArgvIter::new(arg_count, arg_values)) {
		Ok(Action::ShowHelp) => {
			if write_all(STDOUT_FD, HELP_BYTES) {
				EXIT_SUCCESS
			} else {
				EXIT_FAILURE
			}
		}
		Ok(Action::ShowVersion) => {
			if write_all(STDOUT_FD, VERSION_BYTES) {
				EXIT_SUCCESS
			} else {
				EXIT_FAILURE
			}
		}
		Ok(Action::Run(config)) => match macos::run(config) {
			Ok(()) => EXIT_SUCCESS,
			Err(msg) => {
				log_error(msg);
				EXIT_FAILURE
			}
		},
		Err(err) => {
			report_cli_error(&err);
			EXIT_FAILURE
		}
	}
}

#[panic_handler]
#[expect(unsafe_code, reason = "Aborts immediately without unwinding")]
fn panic_handler(_info: &PanicInfo<'_>) -> ! {
	// SAFETY: Terminates immediately without unwinding or formatting machinery.
	unsafe { abort() }
}

#[cold]
fn report_cli_error(err: &Error<'_>) {
	write_stderr(b"jimisights: ");
	match *err {
		Error::Constraint(msg) => write_stderr(msg),
		Error::InvalidValue { flag, value } => {
			write_stderr(b"invalid value '");
			write_stderr_escaped(value);
			write_stderr(b"' for ");
			write_stderr_escaped(flag);
		}
		Error::MissingValue(flag) => {
			write_stderr(b"missing value for ");
			write_stderr_escaped(flag);
		}
		Error::UnknownArgument(arg) => {
			write_stderr(b"unknown argument '");
			write_stderr_escaped(arg);
			write_stderr(b"'");
		}
	}
	write_stderr(b"\n");
}

#[cold]
#[inline(never)]
fn write_all(fd: i32, mut bytes: &[u8]) -> bool {
	while !bytes.is_empty() {
		#[expect(unsafe_code, reason = "Invokes POSIX write syscall")]
		// SAFETY: `bytes.as_ptr()` is valid for `bytes.len()` bytes.
		let written = unsafe { write(fd, bytes.as_ptr(), bytes.len()) };
		if written < 0_isize {
			if last_errno() == EINTR {
				continue;
			}
			return false;
		}
		let Ok(count) = usize::try_from(written) else {
			return false;
		};
		if count == 0_usize {
			return false;
		}
		bytes = bytes.get(count..).unwrap_or(&[]);
	}
	true
}

fn write_stderr(bytes: &[u8]) {
	let _ok = write_all(STDERR_FD, bytes);
}

#[cold]
fn write_stderr_escaped(bytes: &[u8]) {
	let mut start = 0_usize;
	for (idx, &byte) in bytes.iter().enumerate() {
		if byte.is_ascii_control() {
			if let Some(chunk) = bytes.get(start..idx)
				&& !chunk.is_empty()
			{
				write_stderr(chunk);
			}
			let escaped = [b'\\', b'x', hex_digit(byte >> 4_u8), hex_digit(byte)];
			write_stderr(&escaped);
			start = idx.saturating_add(1_usize);
		}
	}
	if let Some(tail) = bytes.get(start..)
		&& !tail.is_empty()
	{
		write_stderr(tail);
	}
}
