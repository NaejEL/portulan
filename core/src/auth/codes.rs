//! The closed list of problem codes (the `code` member of an RFC 9457 problem). The same
//! list is the `enum` of `code` in `schemas/api/auth.schema.json`; a test compares them.

/// A problem code of the login API.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Code {
    AuthRequired,
    AuthInvalidCredentials,
    AuthRateLimited,
    SetupInvalidToken,
    SetupAlreadyDone,
    UsernameInvalid,
    PasswordTooShort,
    PasswordTooLong,
    AccountExists,
    AccountNotFound,
    AccountLast,
    RequestMalformed,
    RequestTooLarge,
    RequestUnsupportedMediaType,
    RequestForbiddenOrigin,
}

impl Code {
    /// Every code, in the order of the schema.
    pub const ALL: [Code; 15] = [
        Code::AuthRequired,
        Code::AuthInvalidCredentials,
        Code::AuthRateLimited,
        Code::SetupInvalidToken,
        Code::SetupAlreadyDone,
        Code::UsernameInvalid,
        Code::PasswordTooShort,
        Code::PasswordTooLong,
        Code::AccountExists,
        Code::AccountNotFound,
        Code::AccountLast,
        Code::RequestMalformed,
        Code::RequestTooLarge,
        Code::RequestUnsupportedMediaType,
        Code::RequestForbiddenOrigin,
    ];

    /// The code as written in a response.
    pub const fn as_str(self) -> &'static str {
        match self {
            Code::AuthRequired => "auth.required",
            Code::AuthInvalidCredentials => "auth.invalid_credentials",
            Code::AuthRateLimited => "auth.rate_limited",
            Code::SetupInvalidToken => "setup.invalid_token",
            Code::SetupAlreadyDone => "setup.already_done",
            Code::UsernameInvalid => "username.invalid",
            Code::PasswordTooShort => "password.too_short",
            Code::PasswordTooLong => "password.too_long",
            Code::AccountExists => "account.exists",
            Code::AccountNotFound => "account.not_found",
            Code::AccountLast => "account.last",
            Code::RequestMalformed => "request.malformed",
            Code::RequestTooLarge => "request.too_large",
            Code::RequestUnsupportedMediaType => "request.unsupported_media_type",
            Code::RequestForbiddenOrigin => "request.forbidden_origin",
        }
    }
}
