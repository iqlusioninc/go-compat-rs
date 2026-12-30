//! Run-time conversions for selected Go compiler targets.
//!
//! A compiled Go program can observe target-specific results for floating-point
//! inputs outside the integer range. Choose the *Go* target explicitly, even
//! when running the Rust code on a different architecture. This does not model
//! compile-time constant evaluation.
#![no_std]

/// The Go 1.26 gc compiler on amd64 with its default conversion behavior.
pub mod amd64 {
    // Both the positive cutoff and its negation are exactly representable.
    const CUTOFF: f64 = 9_223_372_036_854_775_808.0;

    /// Truncate toward zero. The amd64 signed conversion instruction
    /// produces `i64::MIN` on overflow, infinities and NaNs.
    ///
    /// ```
    /// use go_compat_gc::amd64::f64_to_i64;
    /// assert_eq!(f64_to_i64(-3.75), -3);
    /// assert_eq!(f64_to_i64(f64::NAN), i64::MIN);
    /// ```
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the input is in range and gc truncates toward zero"
    )]
    pub fn f64_to_i64(value: f64) -> i64 {
        if (-CUTOFF..CUTOFF).contains(&value) {
            value as i64
        } else {
            i64::MIN
        }
    }

    /// Convert a run-time Go float64 to uint64. Below 2^63, gc uses a
    /// signed conversion and keeps its bits. Above that boundary it
    /// subtracts 2^63 before the signed conversion and sets the high bit.
    ///
    /// ```
    /// use go_compat_gc::amd64::f64_to_u64;
    /// assert_eq!(f64_to_u64(-1.0), u64::MAX);
    /// assert_eq!(f64_to_u64(18_446_744_073_709_551_616.0), 1 << 63);
    /// ```
    #[must_use]
    pub fn f64_to_u64(value: f64) -> u64 {
        if value < CUTOFF {
            f64_to_i64(value).cast_unsigned()
        } else {
            f64_to_i64(value - CUTOFF).cast_unsigned() | (1 << 63)
        }
    }
}

/// Go 1.26 gc on arm64 with `GOARM64=v8.0`.
///
/// The signed and unsigned instructions truncate in-range inputs toward
/// zero, saturate on overflow and return zero for NaNs. Rust's saturating
/// float-to-integer casts implement those rules on every Rust target.
pub mod arm64 {
    /// Convert a run-time Go float64 to int64.
    ///
    /// ```
    /// use go_compat_gc::arm64::f64_to_i64;
    /// assert_eq!(f64_to_i64(-3.75), -3);
    /// assert_eq!(f64_to_i64(f64::INFINITY), i64::MAX);
    /// assert_eq!(f64_to_i64(f64::NAN), 0);
    /// ```
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        reason = "gc on arm64 truncates and saturates like Rust"
    )]
    pub fn f64_to_i64(value: f64) -> i64 {
        value as i64
    }

    /// Convert a run-time Go float64 to uint64.
    ///
    /// ```
    /// use go_compat_gc::arm64::f64_to_u64;
    /// assert_eq!(f64_to_u64(-1.0), 0);
    /// assert_eq!(f64_to_u64(f64::INFINITY), u64::MAX);
    /// ```
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "arm64 gc truncates fractions and saturates negative inputs to zero"
    )]
    pub fn f64_to_u64(value: f64) -> u64 {
        value as u64
    }
}
