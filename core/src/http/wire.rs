//! The bodies of the login routes. Requests refuse unknown fields; the same shapes are in
//! `schemas/api/auth.schema.json`.

use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SetupBody {
    pub setup_token: String,
    pub username: String,
    pub password: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoginBody {
    pub username: String,
    pub password: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PasswordChangeBody {
    pub current_password: String,
    pub new_password: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewAccountBody {
    pub username: String,
    pub password: String,
}

#[derive(Serialize)]
pub struct SetupStatus {
    pub setup_required: bool,
    pub transport: &'static str,
}

#[derive(Serialize)]
pub struct SessionView {
    pub username: String,
    pub expires_at: String,
    pub transport: &'static str,
}

#[derive(Serialize)]
pub struct AccountView {
    pub username: String,
    pub created_at: String,
}

#[derive(Serialize)]
pub struct AccountList {
    pub accounts: Vec<AccountView>,
}

#[derive(Serialize)]
pub struct ProblemBody {
    #[serde(rename = "type")]
    pub kind: &'static str,
    pub title: &'static str,
    pub status: u16,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<&'static str>,
}
