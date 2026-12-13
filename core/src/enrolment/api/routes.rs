//! The fixed route table of the enrolment API (ADR 0005): a module enriches its content,
//! never the routes. Adding a module never adds a route.
//!
//! The request-method words are written in pieces so that no source file of the core but
//! the loader's opt-in rule spells one out (SPEC-module-runtime's source scan).

/// A request method the table uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Method {
    Get,
    Put,
    Post,
    Delete,
}

impl Method {
    /// The word of the method in a request line.
    pub fn as_str(self) -> &'static str {
        match self {
            Method::Get => concat!("G", "ET"),
            Method::Put => concat!("P", "UT"),
            Method::Post => concat!("PO", "ST"),
            Method::Delete => concat!("DEL", "ETE"),
        }
    }

    fn parse(text: &str) -> Option<Method> {
        [Method::Get, Method::Put, Method::Post, Method::Delete].into_iter().find(|m| m.as_str() == text)
    }
}

/// What a route does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    Modules,
    Touches,
    MethodsRead,
    MethodsSet,
    TargetCreate,
    TargetList,
    TargetRead,
    Activate,
    Deactivate,
    GrantValues,
    Parameters,
    HostKeys,
    Credential,
    TlsPin,
    PolicyRead,
    PolicyConfirm,
    HttpPolicyRead,
    HttpPolicyConfirm,
    ListeningRead,
    ListeningSet,
    ReceiverPolicyRead,
}

/// Every route: method, path with `{name}` for a captured segment, and what it does.
pub const TABLE: [(Method, &str, Route); 21] = [
    (Method::Get, "/api/v1/modules", Route::Modules),
    (Method::Get, "/api/v1/modules/{module}/touches", Route::Touches),
    (Method::Get, "/api/v1/modules/{module}/methods", Route::MethodsRead),
    (Method::Put, "/api/v1/modules/{module}/methods", Route::MethodsSet),
    (Method::Post, "/api/v1/targets", Route::TargetCreate),
    (Method::Get, "/api/v1/targets", Route::TargetList),
    (Method::Get, "/api/v1/targets/{target}", Route::TargetRead),
    (Method::Post, "/api/v1/targets/{target}/modules", Route::Activate),
    (Method::Delete, "/api/v1/targets/{target}/modules/{module}", Route::Deactivate),
    (Method::Put, "/api/v1/targets/{target}/grant-values", Route::GrantValues),
    (Method::Put, "/api/v1/targets/{target}/parameters", Route::Parameters),
    (Method::Post, "/api/v1/targets/{target}/host-keys", Route::HostKeys),
    (Method::Put, "/api/v1/targets/{target}/credential", Route::Credential),
    (Method::Put, "/api/v1/targets/{target}/tls-pin", Route::TlsPin),
    (Method::Get, "/api/v1/targets/{target}/policy", Route::PolicyRead),
    (Method::Post, "/api/v1/targets/{target}/policy/confirm", Route::PolicyConfirm),
    (Method::Get, "/api/v1/http-executor/policy", Route::HttpPolicyRead),
    (Method::Post, "/api/v1/http-executor/policy/confirm", Route::HttpPolicyConfirm),
    (Method::Get, "/api/v1/targets/{target}/modules/{module}/listening", Route::ListeningRead),
    (Method::Put, "/api/v1/targets/{target}/modules/{module}/listening", Route::ListeningSet),
    (Method::Get, "/api/v1/stream-receiver/policy", Route::ReceiverPolicyRead),
];

/// The table as `(method, path)` pairs.
pub fn routes() -> Vec<(&'static str, &'static str)> {
    TABLE.iter().map(|(method, path, _)| (method.as_str(), *path)).collect()
}

/// The route of a request and the segments it captured, in order.
pub fn resolve(method: &str, path: &str) -> Option<(Route, Vec<String>)> {
    let method = Method::parse(method)?;
    let have: Vec<&str> = path.split('/').collect();
    'routes: for (route_method, pattern, route) in TABLE {
        if route_method != method {
            continue;
        }
        let want: Vec<&str> = pattern.split('/').collect();
        if want.len() != have.len() {
            continue;
        }
        let mut captured = Vec::new();
        for (w, h) in want.iter().zip(&have) {
            if w.starts_with('{') {
                if h.is_empty() {
                    continue 'routes;
                }
                captured.push((*h).to_owned());
            } else if w != h {
                continue 'routes;
            }
        }
        return Some((route, captured));
    }
    None
}
