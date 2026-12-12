//! Username and password rules (Q5, Q6).

use super::codes::Code;

/// The shortest accepted password, in Unicode scalar values.
pub const PASSWORD_MIN: usize = 15;

/// The longest accepted password, in Unicode scalar values.
pub const PASSWORD_MAX: usize = 256;

/// Lowercases a username and checks it against `^[a-z0-9][a-z0-9._-]{0,63}$`. A name that
/// holds a non-ASCII character is refused before any case mapping.
pub fn normalize_username(input: &str) -> Result<String, Code> {
    if !input.is_ascii() || input.is_empty() || input.len() > 64 {
        return Err(Code::UsernameInvalid);
    }
    let name = input.to_ascii_lowercase();
    let mut bytes = name.bytes();
    let first_ok = matches!(bytes.next(), Some(b'a'..=b'z' | b'0'..=b'9'));
    if first_ok && bytes.all(|b| matches!(b, b'a'..=b'z' | b'0'..=b'9' | b'.' | b'_' | b'-')) {
        Ok(name)
    } else {
        Err(Code::UsernameInvalid)
    }
}

/// Checks the length of a password, counted in Unicode scalar values. There is no
/// composition rule, no normalisation and no truncation.
pub fn check_password(password: &str) -> Result<(), Code> {
    let length = password.chars().count();
    if length < PASSWORD_MIN {
        Err(Code::PasswordTooShort)
    } else if length > PASSWORD_MAX {
        Err(Code::PasswordTooLong)
    } else {
        Ok(())
    }
}
