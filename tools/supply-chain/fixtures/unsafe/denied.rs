//! Fixture: an `unsafe` block with a SAFETY comment but without `#[allow(unsafe_code)]`.
//! Must fail to compile under the workspace lint `unsafe_code = "deny"`.

/// Reads a byte through a raw pointer.
pub fn read(x: &u8) -> u8 {
    // SAFETY: the pointer comes from a valid reference.
    unsafe { std::ptr::read(x) }
}
