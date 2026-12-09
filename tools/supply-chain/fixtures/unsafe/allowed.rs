//! Fixture: the documented procedure: `#[allow(unsafe_code)]` plus a `// SAFETY:` comment.
//! Must compile and pass clippy.

/// Reads a byte through a raw pointer.
#[allow(unsafe_code)]
pub fn read(x: &u8) -> u8 {
    // SAFETY: the pointer comes from a valid reference.
    unsafe { std::ptr::read(x) }
}
