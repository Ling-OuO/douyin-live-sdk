use reqwest::header::SET_COOKIE;
use std::fmt;
use std::time::Duration;
use thiserror::Error;

pub const DEFAULT_LIVE_HOMEPAGE: &str = "https://live.douyin.com/";
pub const DEFAULT_USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";

#[derive(Debug, Error)]
pub enum CredentialError {
    #[error("ttwid request failed: {0}")]
    Transport(String),
    #[error("ttwid endpoint returned HTTP {0}")]
    HttpStatus(u16),
    #[error("ttwid endpoint did not return a ttwid cookie")]
    MissingTtwid,
}

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Credentials {
    pub ttwid: Option<String>,
    pub cookies: Vec<(String, String)>,
    pub user_agent: Option<String>,
    pub origin: Option<String>,
    pub referer: Option<String>,
}

impl fmt::Debug for Credentials {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Credentials")
            .field("ttwid", &self.ttwid.as_ref().map(|_| "<redacted>"))
            .field("cookie_names", &self.cookie_names())
            .field("user_agent", &self.user_agent)
            .field("origin", &self.origin)
            .field("referer", &self.referer)
            .finish()
    }
}

impl Credentials {
    pub fn with_ttwid(mut self, ttwid: impl Into<String>) -> Self {
        let ttwid = ttwid.into();
        self.ttwid = (!ttwid.trim().is_empty()).then_some(ttwid);
        self
    }

    pub fn with_cookie(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.cookies.push((name.into(), value.into()));
        self
    }

    pub fn has_ttwid(&self) -> bool {
        self.effective_ttwid().is_some()
    }

    fn effective_ttwid(&self) -> Option<&str> {
        self.ttwid
            .as_deref()
            .filter(|value| !value.trim().is_empty())
            .or_else(|| {
                self.cookies.iter().find_map(|(name, value)| {
                    (name.eq_ignore_ascii_case("ttwid") && !value.trim().is_empty())
                        .then_some(value.as_str())
                })
            })
    }

    pub async fn ensure_ttwid(
        &mut self,
        homepage: &str,
        timeout: Duration,
    ) -> Result<(), CredentialError> {
        self.ensure_ttwid_with_proxy(homepage, timeout, None).await
    }

    pub async fn ensure_ttwid_with_proxy(
        &mut self,
        homepage: &str,
        timeout: Duration,
        proxy: Option<&str>,
    ) -> Result<(), CredentialError> {
        if self.has_ttwid() {
            return Ok(());
        }
        let ttwid =
            fetch_ttwid_with_proxy(homepage, self.user_agent.as_deref(), timeout, proxy).await?;
        self.ttwid = Some(ttwid);
        Ok(())
    }

    pub fn cookie_header(&self) -> Option<String> {
        let mut values = Vec::new();
        if let Some(ttwid) = self.effective_ttwid() {
            values.push(format!("ttwid={ttwid}"));
        }
        for (name, value) in &self.cookies {
            if name.eq_ignore_ascii_case("ttwid") {
                continue;
            }
            values.push(format!("{name}={value}"));
        }
        (!values.is_empty()).then(|| values.join("; "))
    }

    fn cookie_names(&self) -> Vec<&str> {
        let mut names = self
            .cookies
            .iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>();
        if self.ttwid.is_some() {
            names.push("ttwid");
        }
        names
    }
}

pub async fn fetch_ttwid(
    homepage: &str,
    user_agent: Option<&str>,
    timeout: Duration,
) -> Result<String, CredentialError> {
    fetch_ttwid_with_proxy(homepage, user_agent, timeout, None).await
}

pub async fn fetch_ttwid_with_proxy(
    homepage: &str,
    user_agent: Option<&str>,
    timeout: Duration,
    proxy: Option<&str>,
) -> Result<String, CredentialError> {
    let mut builder = reqwest::Client::builder()
        .timeout(timeout)
        .user_agent(user_agent.unwrap_or(DEFAULT_USER_AGENT));
    if let Some(proxy) = proxy.filter(|value| !value.trim().is_empty()) {
        let proxy = if proxy.contains("://") {
            proxy.to_string()
        } else {
            format!("http://{proxy}")
        };
        builder = builder.proxy(
            reqwest::Proxy::all(proxy)
                .map_err(|error| CredentialError::Transport(error.to_string()))?,
        );
    } else {
        builder = builder.no_proxy();
    }
    let client = builder
        .build()
        .map_err(|error| CredentialError::Transport(error.to_string()))?;
    let response = client
        .get(homepage)
        .send()
        .await
        .map_err(|error| CredentialError::Transport(transport_kind(&error)))?;
    if !response.status().is_success() {
        return Err(CredentialError::HttpStatus(response.status().as_u16()));
    }
    for value in response.headers().get_all(SET_COOKIE).iter() {
        let Ok(cookie) = value.to_str() else {
            continue;
        };
        let Some((name, content)) = cookie
            .split(';')
            .next()
            .and_then(|pair| pair.split_once('='))
        else {
            continue;
        };
        if name.trim().eq_ignore_ascii_case("ttwid") && !content.trim().is_empty() {
            return Ok(content.trim().to_string());
        }
    }
    Err(CredentialError::MissingTtwid)
}

fn transport_kind(error: &reqwest::Error) -> String {
    if error.is_timeout() {
        "timeout".to_string()
    } else if error.is_connect() {
        "connect".to_string()
    } else {
        "request".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_output_redacts_cookie_values() {
        let credentials = Credentials::default()
            .with_ttwid("secret-ttwid")
            .with_cookie("sessionid", "secret-session");
        let debug = format!("{credentials:?}");
        assert!(!debug.contains("secret-ttwid"));
        assert!(!debug.contains("secret-session"));
        assert!(debug.contains("ttwid"));
    }

    #[test]
    fn cookie_header_does_not_duplicate_ttwid() {
        let credentials = Credentials::default()
            .with_ttwid("one")
            .with_cookie("ttwid", "two")
            .with_cookie("sid", "three");
        assert_eq!(
            credentials.cookie_header().as_deref(),
            Some("ttwid=one; sid=three")
        );
    }

    #[test]
    fn cookie_only_ttwid_survives_header_normalization() {
        let credentials = Credentials::default()
            .with_cookie("ttwid", " ")
            .with_cookie("TTWID", "first")
            .with_cookie("ttwid", "second")
            .with_cookie("other", "valid");
        assert_eq!(
            credentials.cookie_header().as_deref(),
            Some("ttwid=first; other=valid")
        );
        assert_eq!(
            Credentials::default()
                .with_cookie("ttwid", "")
                .cookie_header(),
            None
        );
    }

    #[test]
    fn has_ttwid_accepts_explicit_cookie_entries() {
        assert!(!Credentials::default().has_ttwid());
        assert!(!Credentials::default().with_ttwid("  ").has_ttwid());
        assert!(!Credentials::default().with_cookie("ttwid", "").has_ttwid());
        assert!(Credentials::default().with_ttwid("value").has_ttwid());
        assert!(Credentials::default()
            .with_cookie("TTWID", "value")
            .has_ttwid());
    }

    #[tokio::test]
    async fn fetch_ttwid_reads_only_server_set_cookie() {
        use axum::http::header::SET_COOKIE;
        use axum::http::HeaderValue;
        use axum::routing::get;
        use axum::Router;

        let app = Router::new().route(
            "/",
            get(|| async {
                let mut response = axum::response::Response::new(axum::body::Body::empty());
                response.headers_mut().append(
                    SET_COOKIE,
                    HeaderValue::from_static("ttwid=server-value; Path=/"),
                );
                response
            }),
        );
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let ttwid = fetch_ttwid(&format!("http://{address}/"), None, Duration::from_secs(2))
            .await
            .unwrap();
        assert_eq!(ttwid, "server-value");
        server.abort();
    }

    #[tokio::test]
    async fn fetch_ttwid_reports_missing_server_cookie() {
        use axum::routing::get;
        use axum::Router;

        let app = Router::new().route("/", get(|| async { axum::http::StatusCode::OK }));
        let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .unwrap();
        let address = listener.local_addr().unwrap();
        let server = tokio::spawn(async move {
            let _ = axum::serve(listener, app).await;
        });

        let error = fetch_ttwid(&format!("http://{address}/"), None, Duration::from_secs(2))
            .await
            .unwrap_err();
        assert!(matches!(error, CredentialError::MissingTtwid));
        server.abort();
    }
}
