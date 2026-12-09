//! Fixture: `#[allow(unsafe_code)]` but no `// SAFETY:` comment.
//! Must fail clippy (`undocumented_unsafe_blocks`).

/// Reads a byte through a raw pointer.
#[allow(unsafe_code)]
pub fn read(x: &u8) -> u8 {
    unsafe { std::ptr::read(x) }
}
