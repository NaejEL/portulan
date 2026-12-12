//! The login routes and their checks. See `docs/api/auth.md` for the contract.

use super::wire::{
    AccountList, AccountView, LoginBody, NewAccountBody, PasswordChangeBody, ProblemBody, SessionView, SetupBody,
    SetupStatus,
};
use super::{Request, Response};
use crate::auth::token::{constant_time_eq, hash_token, is_token_form, new_token};
use crate::auth::{
    ABSOLUTE_LIFETIME_SECS, AccountRecord, AccountStore, Code, CreateOutcome, DeleteOutcome, Hasher, IDLE_TIMEOUT_SECS,
    RateLimiter, SessionRecord, StoreError, check_password, normalize_username,
};
use crate::clock::{Clock, Moment};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::io::Write;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The largest request body: 16 KiB (Q15).
pub const MAX_BODY_BYTES: usize = 16 * 1024;

/// How the core is started.
#[derive(Clone, Copy, Debug, Default)]
pub struct Config {
    /// The insecure-HTTP mode (Q9): the cookie loses `Secure` and the API reports
    /// `"transport": "insecure"`. Passwords and cookies then travel in clear.
    pub insecure_http: bool,
}

/// What a mounted handler returns.
#[derive(Clone, Debug)]
pub struct HandlerResponse {
    pub status: u16,
    pub content_type: String,
    pub body: Vec<u8>,
}

/// A handler mounted under a prefix of `/api/v1/`: it gets the method, the path, the body
/// bytes and the username of the session. Its error bodies are its own.
type Handler = Box<dyn Fn(&str, &str, &[u8], &str) -> HandlerResponse + Send + Sync>;

/// An error response, before it is written.
struct Problem {
    status: u16,
    code: Option<Code>,
    retry_after: Option<u64>,
    allow: Option<&'static str>,
}

type Outcome<T> = Result<T, Problem>;

impl Problem {
    fn of(code: Code) -> Problem {
        let status = match code {
            Code::AuthRequired | Code::AuthInvalidCredentials => 401,
            Code::AuthRateLimited => 429,
            Code::SetupInvalidToken | Code::RequestForbiddenOrigin => 403,
            Code::SetupAlreadyDone | Code::AccountExists | Code::AccountLast => 409,
            Code::UsernameInvalid | Code::PasswordTooShort | Code::PasswordTooLong => 422,
            Code::AccountNotFound => 404,
            Code::RequestMalformed => 400,
            Code::RequestTooLarge => 413,
            Code::RequestUnsupportedMediaType => 415,
        };
        Problem { status, code: Some(code), retry_after: None, allow: None }
    }

    fn plain(status: u16) -> Problem {
        Problem { status, code: None, retry_after: None, allow: None }
    }

    fn method_not_allowed(allow: &'static str) -> Problem {
        Problem { status: 405, code: None, retry_after: None, allow: Some(allow) }
    }
}

impl From<Code> for Problem {
    fn from(code: Code) -> Problem {
        Problem::of(code)
    }
}

impl From<StoreError> for Problem {
    fn from(e: StoreError) -> Problem {
        eprintln!("error: {e}");
        Problem::plain(500)
    }
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        201 => "Created",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        413 => "Content Too Large",
        415 => "Unsupported Media Type",
        422 => "Unprocessable Content",
        429 => "Too Many Requests",
        _ => "Internal Server Error",
    }
}

fn state_changing(method: &str) -> bool {
    matches!(method, "POST" | "PUT" | "PATCH" | "DELETE")
}

fn json<T: Serialize>(status: u16, value: &T, cookie: Option<String>) -> Outcome<Response> {
    let body = serde_json::to_vec(value).map_err(|e| {
        eprintln!("error: {e}");
        Problem::plain(500)
    })?;
    let mut headers = vec![
        ("Content-Type".to_owned(), "application/json".to_owned()),
        ("Cache-Control".to_owned(), "no-store".to_owned()),
    ];
    headers.extend(cookie.map(|c| ("Set-Cookie".to_owned(), c)));
    Ok(Response { status, headers, body })
}

fn no_content(cookie: Option<String>) -> Response {
    let mut headers = vec![("Cache-Control".to_owned(), "no-store".to_owned())];
    headers.extend(cookie.map(|c| ("Set-Cookie".to_owned(), c)));
    Response { status: 204, headers, body: Vec::new() }
}

fn problem_response(p: &Problem) -> Response {
    let body = ProblemBody { kind: "about:blank", title: reason(p.status), status: p.status, code: p.code.map(Code::as_str) };
    let mut headers = vec![
        ("Content-Type".to_owned(), "application/problem+json".to_owned()),
        ("Cache-Control".to_owned(), "no-store".to_owned()),
    ];
    if let Some(seconds) = p.retry_after {
        headers.push(("Retry-After".to_owned(), seconds.to_string()));
    }
    if let Some(allow) = p.allow {
        headers.push(("Allow".to_owned(), allow.to_owned()));
    }
    Response { status: p.status, headers, body: serde_json::to_vec(&body).unwrap_or_default() }
}

struct Authed {
    username: String,
    token_hash: String,
}

/// The login routes, behind a function from request to response.
pub struct Api {
    store: Arc<dyn AccountStore>,
    clock: Arc<dyn Clock>,
    hasher: Arc<dyn Hasher>,
    config: Config,
    limiter: RateLimiter,
    setup_token: Mutex<Option<String>>,
    /// A hash that no password matches, checked when the username is unknown so that the
    /// answer costs the same as for a wrong password.
    dummy_hash: String,
    mounts: Vec<(String, Handler)>,
}

impl Api {
    /// Starts the API over a store. When the store holds no account, a setup token is made
    /// and written, alone on one line, to `startup_log` (standard error in the binary).
    pub fn start(
        store: Arc<dyn AccountStore>,
        clock: Arc<dyn Clock>,
        hasher: Arc<dyn Hasher>,
        config: Config,
        startup_log: &mut dyn Write,
    ) -> Result<Api, StoreError> {
        let setup_token = if store.account_count()? == 0 {
            let token = new_token()?;
            writeln!(startup_log, "setup token: {token}").map_err(|e| StoreError(format!("cannot write the setup token: {e}")))?;
            Some(token)
        } else {
            None
        };
        let dummy_hash = hasher.hash(&new_token()?)?;
        Ok(Api {
            store,
            clock,
            hasher,
            config,
            limiter: RateLimiter::new(),
            setup_token: Mutex::new(setup_token),
            dummy_hash,
            mounts: Vec::new(),
        })
    }

    /// Registers a handler for every path that starts with `prefix`, which must start with
    /// `/api/v1/` and end with `/`. The handler is called only for a request that carries a
    /// valid session and has passed the request checks.
    pub fn mount(
        &mut self,
        prefix: &str,
        handler: impl Fn(&str, &str, &[u8], &str) -> HandlerResponse + Send + Sync + 'static,
    ) -> Result<(), &'static str> {
        if !prefix.starts_with("/api/v1/") || !prefix.ends_with('/') {
            return Err("a mounted prefix must start with /api/v1/ and end with /");
        }
        if ["setup", "session", "accounts"].iter().any(|own| prefix[8..].starts_with(own)) {
            return Err("a mounted prefix must not overlap the login routes");
        }
        self.mounts.push((prefix.to_owned(), Box::new(handler)));
        Ok(())
    }

    /// The cookie name: the `__Host-` prefix requires `Secure` (Q10).
    pub fn cookie_name(&self) -> &'static str {
        if self.config.insecure_http { "portulan-session" } else { "__Host-portulan-session" }
    }

    fn transport(&self) -> &'static str {
        if self.config.insecure_http { "insecure" } else { "secure" }
    }

    /// Answers a request.
    pub fn handle(&self, req: &Request) -> Response {
        match self.route(req) {
            Ok(response) => response,
            Err(problem) => problem_response(&problem),
        }
    }

    fn now(&self) -> Moment {
        self.clock.now()
    }

    // ---- routing ----

    fn route(&self, req: &Request) -> Outcome<Response> {
        let Some(rest) = req.path.strip_prefix("/api/v1/") else { return Err(Problem::plain(404)) };
        if state_changing(&req.method) {
            self.check_origin(req)?;
        }
        match (req.method.as_str(), rest) {
            ("GET", "setup") => return self.get_setup(),
            ("POST", "setup") => return self.post_setup(req),
            (_, "setup") => return Err(Problem::method_not_allowed("GET, POST")),
            ("POST", "session") => return self.login(req),
            _ => {}
        }
        let session = self.authenticate(req)?;
        match rest {
            "session" => match req.method.as_str() {
                "GET" => self.get_session(&session),
                "DELETE" => self.logout(&session),
                _ => Err(Problem::method_not_allowed("GET, POST, DELETE")),
            },
            "session/password" => match req.method.as_str() {
                "POST" => self.change_password(req, &session),
                _ => Err(Problem::method_not_allowed("POST")),
            },
            "accounts" => match req.method.as_str() {
                "GET" => self.list_accounts(),
                "POST" => self.create_account(req),
                _ => Err(Problem::method_not_allowed("GET, POST")),
            },
            other => match other.strip_prefix("accounts/").filter(|name| !name.is_empty() && !name.contains('/')) {
                Some(name) => match req.method.as_str() {
                    "DELETE" => self.delete_account(name, &session),
                    _ => Err(Problem::method_not_allowed("DELETE")),
                },
                None => self.mounted(req, &session),
            },
        }
    }

    fn mounted(&self, req: &Request, session: &Authed) -> Outcome<Response> {
        let Some((_, handler)) = self.mounts.iter().find(|(prefix, _)| req.path.starts_with(prefix.as_str())) else {
            return Err(Problem::plain(404));
        };
        if req.body.len() > MAX_BODY_BYTES {
            return Err(Problem::of(Code::RequestTooLarge));
        }
        if state_changing(&req.method) && (!req.body.is_empty() || req.header("content-type").is_some()) {
            require_json_content_type(req)?;
        }
        let answer = handler(&req.method, &req.path, &req.body, &session.username);
        Ok(Response {
            status: answer.status,
            headers: vec![("Content-Type".to_owned(), answer.content_type)],
            body: answer.body,
        })
    }

    // ---- request checks ----

    /// An `Origin` header that is present must be the request's own scheme, host and port
    /// (Q15). The scheme is the one the core's transport mode implies.
    fn check_origin(&self, req: &Request) -> Outcome<()> {
        let Some(origin) = req.header("origin") else { return Ok(()) };
        let scheme = if self.config.insecure_http { "http" } else { "https" };
        let ours = req.header("host").map(|host| format!("{scheme}://{host}"));
        match ours {
            Some(ours) if ours.eq_ignore_ascii_case(origin) => Ok(()),
            _ => Err(Problem::of(Code::RequestForbiddenOrigin)),
        }
    }

    /// Reads a strict JSON body: content type, then size, then syntax and fields.
    fn body<T: DeserializeOwned>(&self, req: &Request) -> Outcome<T> {
        require_json_content_type(req)?;
        if req.body.len() > MAX_BODY_BYTES {
            return Err(Problem::of(Code::RequestTooLarge));
        }
        let text = std::str::from_utf8(&req.body).map_err(|_| Problem::of(Code::RequestMalformed))?;
        crate::strict::from_str(text).map_err(|_| Problem::of(Code::RequestMalformed))
    }

    // ---- sessions ----

    fn expiry(session: &SessionRecord) -> Moment {
        let idle = session.last_used_at.plus(Duration::from_secs(IDLE_TIMEOUT_SECS.unsigned_abs()));
        let absolute = session.created_at.plus(Duration::from_secs(ABSOLUTE_LIFETIME_SECS.unsigned_abs()));
        idle.min(absolute)
    }

    fn cookie_value<'a>(&self, req: &'a Request) -> Option<&'a str> {
        let name = self.cookie_name();
        req.headers_named("cookie")
            .flat_map(|line| line.split(';'))
            .filter_map(|pair| pair.trim().split_once('='))
            .find(|(n, _)| *n == name)
            .map(|(_, v)| v)
    }

    fn authenticate(&self, req: &Request) -> Outcome<Authed> {
        let required = || Problem::of(Code::AuthRequired);
        let token = self.cookie_value(req).filter(|v| is_token_form(v)).ok_or_else(required)?;
        let token_hash = hash_token(token);
        let session = self.store.session(&token_hash)?.ok_or_else(required)?;
        let now = self.now();
        if now > Api::expiry(&session) {
            self.store.delete_session(&token_hash)?;
            return Err(required());
        }
        self.store.touch_session(&token_hash, now)?;
        Ok(Authed { username: session.username, token_hash })
    }

    fn open_session(&self, username: &str) -> Outcome<(String, Moment)> {
        let token = new_token()?;
        let now = self.now();
        let record = SessionRecord {
            token_hash: hash_token(&token),
            username: username.to_owned(),
            created_at: now,
            last_used_at: now,
        };
        self.store.create_session(&record)?;
        Ok((token, Api::expiry(&record)))
    }

    fn set_cookie(&self, token: &str) -> String {
        format!(
            "{}={token}; HttpOnly{}; SameSite=Strict; Path=/; Max-Age={ABSOLUTE_LIFETIME_SECS}",
            self.cookie_name(),
            if self.config.insecure_http { "" } else { "; Secure" }
        )
    }

    fn clear_cookie(&self) -> String {
        format!("{}=; HttpOnly{}; SameSite=Strict; Path=/; Max-Age=0", self.cookie_name(), if self.config.insecure_http { "" } else { "; Secure" })
    }

    fn session_view(&self, username: &str, expires: Moment) -> SessionView {
        SessionView { username: username.to_owned(), expires_at: expires.to_rfc3339(), transport: self.transport() }
    }

    // ---- rate limiting ----

    fn guard_rate(&self, username: Option<&str>, remote: &str) -> Outcome<()> {
        match self.limiter.retry_after(username, remote, self.now()) {
            Some(seconds) => Err(Problem { retry_after: Some(seconds), ..Problem::of(Code::AuthRateLimited) }),
            None => Ok(()),
        }
    }

    // ---- routes ----

    fn get_setup(&self) -> Outcome<Response> {
        let required = self.store.account_count()? == 0;
        json(200, &SetupStatus { setup_required: required, transport: self.transport() }, None)
    }

    fn post_setup(&self, req: &Request) -> Outcome<Response> {
        let body: SetupBody = self.body(req)?;
        self.guard_rate(None, &req.remote)?;
        if self.store.account_count()? > 0 {
            return Err(Problem::of(Code::SetupAlreadyDone));
        }
        let token_ok = {
            let expected = self.setup_token.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            expected.as_deref().is_some_and(|t| constant_time_eq(t, &body.setup_token))
        };
        if !token_ok {
            self.limiter.record_failure(None, &req.remote, self.now());
            return Err(Problem::of(Code::SetupInvalidToken));
        }
        let username = normalize_username(&body.username)?;
        check_password(&body.password)?;
        let record =
            AccountRecord { username: username.clone(), password_hash: self.hasher.hash(&body.password)?, created_at: self.now() };
        if !self.store.create_first_account(&record)? {
            return Err(Problem::of(Code::SetupAlreadyDone));
        }
        *self.setup_token.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
        let (token, expires) = self.open_session(&username)?;
        json(201, &self.session_view(&username, expires), Some(self.set_cookie(&token)))
    }

    fn login(&self, req: &Request) -> Outcome<Response> {
        let body: LoginBody = self.body(req)?;
        let key: String = body.username.chars().take(65).collect::<String>().to_lowercase();
        self.guard_rate(Some(&key), &req.remote)?;
        let account = match normalize_username(&body.username) {
            Ok(name) => self.store.account(&name)?,
            Err(_) => None,
        };
        let matched = match &account {
            Some(a) => self.hasher.verify(&body.password, &a.password_hash),
            None => {
                self.hasher.verify(&body.password, &self.dummy_hash);
                false
            }
        };
        let Some(account) = account.filter(|_| matched) else {
            self.limiter.record_failure(Some(&key), &req.remote, self.now());
            return Err(Problem::of(Code::AuthInvalidCredentials));
        };
        self.limiter.record_success(&key);
        let (token, expires) = self.open_session(&account.username)?;
        json(201, &self.session_view(&account.username, expires), Some(self.set_cookie(&token)))
    }

    fn get_session(&self, session: &Authed) -> Outcome<Response> {
        let record = self.store.session(&session.token_hash)?.ok_or_else(|| Problem::of(Code::AuthRequired))?;
        json(200, &self.session_view(&session.username, Api::expiry(&record)), None)
    }

    fn logout(&self, session: &Authed) -> Outcome<Response> {
        self.store.delete_session(&session.token_hash)?;
        Ok(no_content(Some(self.clear_cookie())))
    }

    fn change_password(&self, req: &Request, session: &Authed) -> Outcome<Response> {
        let body: PasswordChangeBody = self.body(req)?;
        self.guard_rate(Some(&session.username), &req.remote)?;
        let account = self.store.account(&session.username)?.ok_or_else(|| Problem::of(Code::AuthRequired))?;
        if !self.hasher.verify(&body.current_password, &account.password_hash) {
            self.limiter.record_failure(Some(&session.username), &req.remote, self.now());
            return Err(Problem::of(Code::AuthInvalidCredentials));
        }
        check_password(&body.new_password)?;
        let hash = self.hasher.hash(&body.new_password)?;
        if !self.store.set_password_hash(&session.username, &hash)? {
            return Err(Problem::of(Code::AuthRequired));
        }
        self.store.delete_sessions_of(&session.username, Some(&session.token_hash))?;
        self.limiter.record_success(&session.username);
        Ok(no_content(None))
    }

    fn list_accounts(&self) -> Outcome<Response> {
        let accounts = self
            .store
            .accounts()?
            .into_iter()
            .map(|a| AccountView { username: a.username, created_at: a.created_at.to_rfc3339() })
            .collect();
        json(200, &AccountList { accounts }, None)
    }

    fn create_account(&self, req: &Request) -> Outcome<Response> {
        let body: NewAccountBody = self.body(req)?;
        let username = normalize_username(&body.username)?;
        check_password(&body.password)?;
        if self.store.account(&username)?.is_some() {
            return Err(Problem::of(Code::AccountExists));
        }
        let record =
            AccountRecord { username: username.clone(), password_hash: self.hasher.hash(&body.password)?, created_at: self.now() };
        match self.store.create_account(&record)? {
            CreateOutcome::Created => json(
                201,
                &AccountView { username, created_at: record.created_at.to_rfc3339() },
                None,
            ),
            CreateOutcome::Exists => Err(Problem::of(Code::AccountExists)),
        }
    }

    fn delete_account(&self, name: &str, session: &Authed) -> Outcome<Response> {
        let username = normalize_username(name).map_err(|_| Problem::of(Code::AccountNotFound))?;
        match self.store.delete_account(&username)? {
            DeleteOutcome::Deleted => Ok(no_content((username == session.username).then(|| self.clear_cookie()))),
            DeleteOutcome::NotFound => Err(Problem::of(Code::AccountNotFound)),
            DeleteOutcome::Last => Err(Problem::of(Code::AccountLast)),
        }
    }
}

/// The media type of the request must be `application/json`, with parameters allowed.
fn require_json_content_type(req: &Request) -> Outcome<()> {
    let media = req.header("content-type").and_then(|v| v.split(';').next()).map(str::trim);
    match media {
        Some(m) if m.eq_ignore_ascii_case("application/json") => Ok(()),
        _ => Err(Problem::of(Code::RequestUnsupportedMediaType)),
    }
}
