//! Lights in Home Assistant (LT4): its REST API, reached at the server set
//! up in Settings (F31), from threads of their own so the UI never waits
//! for the network.

use std::collections::BTreeMap;
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use brick_project::{Color, Entity, Look};

/// The longest a request to the server may take.
const TIMEOUT: Duration = Duration::from_secs(4);

/// How long a light that could not be set is left before it is tried again.
const RETRY: Duration = Duration::from_secs(3);

/// The most of the server's answer read, enough for the states of a large
/// home.
const MAX_ANSWER: u64 = 64 * 1024 * 1024;

/// The Home Assistant server picked in Settings (F31).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HomeAssistantSettings {
    /// Its address, such as `http://homeassistant.local:8123`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub url: String,
    /// A long-lived access token made on the user's profile in Home
    /// Assistant.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub token: String,
}

impl HomeAssistantSettings {
    /// Whether a server is set up.
    pub fn is_set(&self) -> bool {
        !self.url.trim().is_empty()
    }
}

/// The server's address as requests are made to it: `http://` or
/// `https://` and the host, with no slash at the end. An address without a
/// scheme is taken as `http://` (F31).
pub fn base_url(url: &str) -> Result<String, String> {
    let url = url.trim();
    if url.is_empty() {
        return Err(t!("error-ha-no-server"));
    }
    let lower = url.to_ascii_lowercase();
    let (scheme, host) = if let Some(scheme) = ["http://", "https://"]
        .into_iter()
        .find(|scheme| lower.starts_with(scheme))
    {
        (scheme, &url[scheme.len()..])
    } else if url.contains("://") {
        return Err(t!("error-ha-address", address = url));
    } else {
        ("http://", url)
    };
    let host = host.trim_end_matches('/');
    if host.is_empty() || host.contains(char::is_whitespace) {
        return Err(t!("error-ha-address", address = url));
    }
    Ok(format!("{scheme}{host}"))
}

/// Whether the processor has what Graviola, which does the cryptography
/// for HTTPS, needs; without it Graviola would panic.
fn tls_supported() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        std::arch::is_x86_feature_detected!("aes")
            && std::arch::is_x86_feature_detected!("pclmulqdq")
            && std::arch::is_x86_feature_detected!("ssse3")
            && std::arch::is_x86_feature_detected!("avx")
            && std::arch::is_x86_feature_detected!("avx2")
            && std::arch::is_x86_feature_detected!("bmi1")
            && std::arch::is_x86_feature_detected!("bmi2")
            && std::arch::is_x86_feature_detected!("adx")
    }
    #[cfg(target_arch = "aarch64")]
    {
        std::arch::is_aarch64_feature_detected!("neon")
            && std::arch::is_aarch64_feature_detected!("aes")
            && std::arch::is_aarch64_feature_detected!("pmull")
            && std::arch::is_aarch64_feature_detected!("sha2")
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    {
        false
    }
}

/// A light the server has, as it is offered when adding one (LT4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Its name in Home Assistant.
    pub name: String,
    pub entity: Entity,
}

/// The Home Assistant server lights are set on.
#[derive(Clone)]
pub struct Server {
    base: String,
    token: String,
    agent: ureq::Agent,
}

impl Server {
    pub fn new(settings: &HomeAssistantSettings) -> Result<Self, String> {
        let base = base_url(&settings.url)?;
        if base.starts_with("https://") && !tls_supported() {
            return Err(t!("error-ha-https"));
        }
        // Certificates are checked against the operating system's, so a
        // server with a certificate of the user's own authority is trusted
        // once the system trusts it.
        let tls = ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::Rustls)
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .unversioned_rustls_crypto_provider(Arc::new(rustls_graviola::default_provider()))
            .build();
        let agent = ureq::Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .tls_config(tls)
            .http_status_as_error(false)
            // Only the server is ever reached (R12).
            .proxy(None)
            .max_redirects(0)
            .build()
            .into();
        Ok(Self {
            base,
            token: settings.token.trim().to_owned(),
            agent,
        })
    }

    /// The server's lights, by name (LT4).
    pub fn lights(&self) -> Result<Vec<Found>, String> {
        let mut response = self
            .agent
            .get(format!("{}/api/states", self.base))
            .header("Authorization", format!("Bearer {}", self.token))
            .call()
            .map_err(|e| self.unreachable(&e))?;
        self.check(response.status().as_u16(), None)?;
        let states: Value = response
            .body_mut()
            .with_config()
            .limit(MAX_ANSWER)
            .read_json()
            .map_err(|e| t!("error-ha-answer", error = e.to_string()))?;
        let mut found: Vec<Found> = states
            .as_array()
            .map(|states| states.iter().filter_map(found).collect())
            .unwrap_or_default();
        found.sort_by_key(|light| light.name.to_lowercase());
        Ok(found)
    }

    /// Calls a `light` service, such as `turn_on`, with `body`.
    fn call(&self, service: &str, body: &Value) -> Result<(), String> {
        let entity = body["entity_id"].as_str();
        let response = self
            .agent
            .post(format!("{}/api/services/light/{service}", self.base))
            .header("Authorization", format!("Bearer {}", self.token))
            .send_json(body)
            .map_err(|e| self.unreachable(&e))?;
        self.check(response.status().as_u16(), entity)
    }

    /// Why a request failed, from the status the server answered with.
    fn check(&self, status: u16, entity: Option<&str>) -> Result<(), String> {
        match status {
            200..=299 => Ok(()),
            401 | 403 => Err(t!("error-ha-token")),
            400 | 404 if entity.is_some() => Err(t!(
                "error-ha-light",
                entity = entity.unwrap_or_default(),
                status = status
            )),
            _ => Err(t!("error-ha-status", status = status)),
        }
    }

    fn unreachable(&self, error: &ureq::Error) -> String {
        t!(
            "error-ha-unreachable",
            address = self.base.as_str(),
            error = error.to_string()
        )
    }
}

/// A light of the server's states, with what it can do read from the color
/// modes it supports (LT4).
fn found(state: &Value) -> Option<Found> {
    let entity = state["entity_id"].as_str()?;
    if !entity.starts_with("light.") {
        return None;
    }
    let attributes = &state["attributes"];
    let modes: Vec<&str> = attributes["supported_color_modes"]
        .as_array()
        .map(|modes| modes.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    // A light that says nothing, as one unavailable may not, is taken to
    // dim.
    let dims = modes.is_empty() || modes.iter().any(|mode| *mode != "onoff");
    let color = modes
        .iter()
        .any(|mode| matches!(*mode, "hs" | "xy" | "rgb" | "rgbw" | "rgbww"));
    let kelvin = modes.contains(&"color_temp").then(|| {
        let kelvin = |name: &str, mireds: &str, default: u32| {
            attributes[name]
                .as_u64()
                .map(|k| k as u32)
                .or_else(|| {
                    attributes[mireds]
                        .as_f64()
                        .filter(|m| *m > 0.0)
                        .map(|m| (1_000_000.0 / m).round() as u32)
                })
                .unwrap_or(default)
        };
        // The warmest is the most mireds.
        let warm = kelvin("min_color_temp_kelvin", "max_mireds", 2_000);
        let cool = kelvin("max_color_temp_kelvin", "min_mireds", 6_500);
        [warm.min(cool), warm.max(cool)]
    });
    let name = attributes["friendly_name"]
        .as_str()
        .filter(|name| !name.trim().is_empty())
        .unwrap_or(entity);
    Some(Found {
        name: name.to_owned(),
        entity: Entity {
            entity: entity.to_owned(),
            dims,
            color,
            kelvin,
        },
    })
}

/// A request to set a light: the service called and what it is sent.
#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    service: &'static str,
    body: Value,
}

/// The request that sets `entity` to `look` at once: off at 0%, and
/// otherwise on at its intensity and, as it takes them, its color or color
/// temperature (LT4). A color temperature it cannot take is mixed from red,
/// green, and blue where it takes a color.
pub fn call(entity: &Entity, look: &Look) -> Call {
    if look.intensity <= 0.0 {
        return Call {
            service: "turn_off",
            body: json!({ "entity_id": entity.entity, "transition": 0 }),
        };
    }
    let mut body = json!({ "entity_id": entity.entity, "transition": 0 });
    if entity.dims {
        body["brightness"] = json!(((look.level() * 255.0).round() as u8).max(1));
    }
    match look.color {
        Some(Color::Kelvin(kelvin)) if entity.kelvin.is_some() => {
            let [warm, cool] = entity.kelvin.unwrap_or_default();
            body["color_temp_kelvin"] = json!(kelvin.clamp(warm, cool));
        }
        Some(color) if entity.color => {
            body["rgb_color"] = json!(color.rgb().map(|c| (c * 255.0).round() as u8));
        }
        _ => {}
    }
    Call {
        service: "turn_on",
        body,
    }
}

/// What the sending thread shares with the program.
#[derive(Default)]
struct Shared {
    /// The latest request for each light, by entity ID, not sent yet.
    pending: BTreeMap<String, Call>,
    /// Requests that failed, tried again once their time comes unless a
    /// later one replaces them.
    retry: BTreeMap<String, (Call, Instant)>,
    /// Whether a request is on its way.
    busy: bool,
    stop: bool,
}

/// Sets lights in the background, one request at a time. A light asked for
/// again before its request went is sent only the latest, so lights never
/// fall behind (LT4).
pub struct HomeAssistantSender {
    shared: Arc<(Mutex<Shared>, Condvar)>,
    errors: mpsc::Receiver<String>,
}

impl HomeAssistantSender {
    pub fn start(server: Server) -> Option<Self> {
        let shared = Arc::new((Mutex::new(Shared::default()), Condvar::new()));
        let (report, errors) = mpsc::channel();
        let worker = Arc::clone(&shared);
        // The thread is left to finish the request it is making when the
        // sender is dropped, rather than kept waiting for.
        thread::Builder::new()
            .name("home-assistant".into())
            .spawn(move || run(&worker, &server, &report))
            .ok()?;
        Some(Self { shared, errors })
    }

    /// Sets `entity` as `call` asks, in place of a request for it not sent
    /// yet.
    pub fn send(&self, entity: &str, call: Call) {
        let (lock, wake) = &*self.shared;
        let mut shared = lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        shared.retry.remove(entity);
        shared.pending.insert(entity.to_owned(), call);
        wake.notify_one();
    }

    /// Whether every request asked for has been made, or failed.
    pub fn settled(&self) -> bool {
        let shared = self
            .shared
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        shared.pending.is_empty() && !shared.busy
    }

    /// Why requests failed, once for each time they start failing.
    pub fn errors(&self) -> Vec<String> {
        self.errors.try_iter().collect()
    }
}

impl Drop for HomeAssistantSender {
    fn drop(&mut self) {
        let (lock, wake) = &*self.shared;
        lock.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .stop = true;
        wake.notify_one();
    }
}

fn run(shared: &(Mutex<Shared>, Condvar), server: &Server, report: &mpsc::Sender<String>) {
    let (lock, wake) = shared;
    // Why each light failing does, so one is told of again only once it has
    // worked, and a server out of reach once for all of them (LT12).
    let mut failing: BTreeMap<String, String> = BTreeMap::new();
    loop {
        let (entity, call) = {
            let mut state = lock
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            loop {
                if state.stop {
                    return;
                }
                // Marked busy as it is taken, so the sender never seems
                // settled while a request is on its way.
                if let Some(next) = state.pending.pop_first() {
                    state.busy = true;
                    break next;
                }
                let now = Instant::now();
                let due = state
                    .retry
                    .iter()
                    .find(|(_, (_, at))| *at <= now)
                    .map(|(entity, _)| entity.clone())
                    .and_then(|entity| state.retry.remove_entry(&entity));
                if let Some((entity, (call, _))) = due {
                    state.busy = true;
                    break (entity, call);
                }
                let wait = state
                    .retry
                    .values()
                    .map(|(_, at)| at.saturating_duration_since(now))
                    .min()
                    .unwrap_or(Duration::from_secs(60));
                state = wake
                    .wait_timeout(state, wait)
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .0;
            }
        };
        let result = server.call(call.service, &call.body);
        let mut state = lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.busy = false;
        match result {
            Ok(()) => {
                failing.remove(&entity);
            }
            Err(error) => {
                let told = failing.contains_key(&entity) || failing.values().any(|e| *e == error);
                failing.insert(entity.clone(), error.clone());
                if !told {
                    let _ = report.send(error);
                }
                if !state.pending.contains_key(&entity) {
                    state.retry.insert(entity, (call, Instant::now() + RETRY));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;

    use super::*;
    use brick_project::Rgb;

    #[test]
    fn addresses_are_http_or_https() {
        assert_eq!(
            base_url(" http://homeassistant.local:8123/ "),
            Ok("http://homeassistant.local:8123".into())
        );
        assert_eq!(
            base_url("192.168.1.20:8123"),
            Ok("http://192.168.1.20:8123".into())
        );
        assert_eq!(
            base_url("HTTPS://ha.example.com/"),
            Ok("https://ha.example.com".into())
        );
        assert!(base_url("").is_err());
        assert!(base_url("ftp://ha").is_err());
        assert!(base_url("http://").is_err());
    }

    fn entity(dims: bool, color: bool, kelvin: Option<[u32; 2]>) -> Entity {
        Entity {
            entity: "light.key".into(),
            dims,
            color,
            kelvin,
        }
    }

    #[test]
    fn looks_become_service_calls() {
        let off = call(
            &entity(true, true, None),
            &Look {
                intensity: 0.0,
                color: None,
            },
        );
        assert_eq!(off.service, "turn_off");
        assert_eq!(off.body["transition"], 0);

        let warm = Look {
            intensity: 50.0,
            color: Some(Color::Kelvin(1_500)),
        };
        let bicolor = call(&entity(true, false, Some([2_000, 6_500])), &warm);
        assert_eq!(bicolor.service, "turn_on");
        assert_eq!(bicolor.body["brightness"], 128);
        assert_eq!(bicolor.body["color_temp_kelvin"], 2_000);
        assert!(bicolor.body.get("rgb_color").is_none());

        // A color light without whites of its own mixes them.
        let mixed = call(&entity(true, true, None), &warm);
        assert!(mixed.body.get("rgb_color").is_some());

        let orange = Look {
            intensity: 0.1,
            color: Some(Color::Rgb(Rgb([255, 128, 0]))),
        };
        let switch = call(&entity(false, false, None), &orange);
        assert_eq!(switch.service, "turn_on");
        assert!(switch.body.get("brightness").is_none());
        let color = call(&entity(true, true, Some([2_000, 6_500])), &orange);
        assert_eq!(color.body["brightness"], 1);
        assert_eq!(color.body["rgb_color"], json!([255, 128, 0]));
    }

    #[test]
    fn lights_are_read_from_the_states() {
        let states = json!([
            { "entity_id": "switch.fan", "attributes": {} },
            {
                "entity_id": "light.lamp",
                "attributes": {
                    "friendly_name": "Lamp",
                    "supported_color_modes": ["color_temp", "hs"],
                    "min_color_temp_kelvin": 2202,
                    "max_color_temp_kelvin": 6535
                }
            },
            {
                "entity_id": "light.old",
                "attributes": {
                    "supported_color_modes": ["color_temp"],
                    "min_mireds": 153,
                    "max_mireds": 500
                }
            },
            {
                "entity_id": "light.plug",
                "attributes": { "friendly_name": "Plug", "supported_color_modes": ["onoff"] }
            }
        ]);
        let lights: Vec<Found> = states
            .as_array()
            .unwrap()
            .iter()
            .filter_map(found)
            .collect();
        assert_eq!(lights.len(), 3);
        assert_eq!(lights[0].name, "Lamp");
        assert_eq!(
            lights[0].entity,
            entity_named("light.lamp", true, true, Some([2_202, 6_535]))
        );
        assert_eq!(lights[1].name, "light.old");
        assert_eq!(lights[1].entity.kelvin, Some([2_000, 6_536]));
        assert!(!lights[2].entity.dims && !lights[2].entity.color);
    }

    fn entity_named(name: &str, dims: bool, color: bool, kelvin: Option<[u32; 2]>) -> Entity {
        Entity {
            entity: name.into(),
            ..entity(dims, color, kelvin)
        }
    }

    /// A server that answers one request with `status` and `body`, and
    /// gives back the request it read.
    fn serve_once(status: u16, body: &'static str) -> (String, thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let thread = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut request = String::new();
            let mut length = 0;
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = value.trim().parse().unwrap();
                }
                request.push_str(&line);
                if line == "\r\n" {
                    break;
                }
            }
            let mut content = vec![0; length];
            reader.read_exact(&mut content).unwrap();
            request.push_str(&String::from_utf8(content).unwrap());
            let mut stream = stream;
            write!(
                stream,
                "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
            request
        });
        (address, thread)
    }

    #[test]
    fn lights_are_set_with_the_token() {
        let (url, thread) = serve_once(200, "[]");
        let server = Server::new(&HomeAssistantSettings {
            url,
            token: "secret".into(),
        })
        .unwrap();
        let look = Look {
            intensity: 100.0,
            color: Some(Color::Kelvin(3_200)),
        };
        let request = call(&entity(true, false, Some([2_000, 6_500])), &look);
        server.call(request.service, &request.body).unwrap();
        let request = thread.join().unwrap();
        assert!(request.starts_with("POST /api/services/light/turn_on HTTP/1.1"));
        assert!(
            request
                .to_ascii_lowercase()
                .contains("authorization: bearer secret"),
            "{request}"
        );
        let (_, body) = request.split_once("\r\n\r\n").unwrap();
        let body: Value = serde_json::from_str(body).unwrap();
        assert_eq!(body["color_temp_kelvin"], 3_200);
        assert_eq!(body["entity_id"], "light.key");
    }

    #[test]
    fn lights_are_listed_with_the_token() {
        let (url, thread) = serve_once(
            200,
            r#"[{"entity_id": "light.lamp", "attributes": {"friendly_name": "Lamp"}}]"#,
        );
        let server = Server::new(&HomeAssistantSettings {
            url,
            token: "secret".into(),
        })
        .unwrap();
        let lights = server.lights().unwrap();
        assert_eq!(lights.len(), 1);
        assert_eq!(lights[0].name, "Lamp");
        let request = thread.join().unwrap();
        assert!(request.starts_with("GET /api/states HTTP/1.1"), "{request}");
        assert!(
            request
                .to_ascii_lowercase()
                .contains("authorization: bearer secret"),
            "{request}"
        );
    }

    #[test]
    fn a_refused_token_is_said_so() {
        let (url, thread) = serve_once(401, "{}");
        let server = Server::new(&HomeAssistantSettings {
            url,
            token: "wrong".into(),
        })
        .unwrap();
        assert_eq!(server.lights(), Err(t!("error-ha-token")));
        thread.join().unwrap();
    }

    #[test]
    fn an_unreachable_server_is_reported_once_and_holds_nothing_up() {
        // A port nothing listens on any more refuses at once.
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let server = Server::new(&HomeAssistantSettings {
            url: format!("http://127.0.0.1:{port}"),
            token: String::new(),
        })
        .unwrap();
        let sender = HomeAssistantSender::start(server).unwrap();
        let look = Look {
            intensity: 50.0,
            color: None,
        };
        for name in ["light.key", "light.fill"] {
            sender.send(name, call(&entity_named(name, true, false, None), &look));
        }
        let started = Instant::now();
        while !sender.settled() {
            assert!(started.elapsed() < Duration::from_secs(10));
            thread::sleep(Duration::from_millis(5));
        }
        let errors = sender.errors();
        assert_eq!(errors.len(), 1, "{errors:?}");
    }

    /// LT12: a light that keeps failing is told of once, however often the
    /// lights beside it are set meanwhile.
    #[test]
    fn a_light_that_keeps_failing_is_reported_once() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        thread::spawn(move || {
            while let Ok((stream, _)) = listener.accept() {
                let mut reader = BufReader::new(&stream);
                let mut length = 0;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = value.trim().parse().unwrap();
                    }
                    if line.trim().is_empty() {
                        break;
                    }
                }
                let mut body = vec![0; length];
                reader.read_exact(&mut body).unwrap();
                let body = String::from_utf8(body).unwrap();
                let status = if body.contains("light.bad") { 500 } else { 200 };
                write!(
                    &stream,
                    "HTTP/1.1 {status} X\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                )
                .unwrap();
            }
        });
        let token = String::new();
        let server = Server::new(&HomeAssistantSettings { url, token }).unwrap();
        let sender = HomeAssistantSender::start(server).unwrap();
        let look = Look {
            intensity: 50.0,
            color: None,
        };
        for name in [
            "light.bad",
            "light.good",
            "light.bad",
            "light.good",
            "light.bad",
        ] {
            sender.send(name, call(&entity_named(name, true, false, None), &look));
            let started = Instant::now();
            while !sender.settled() {
                assert!(started.elapsed() < Duration::from_secs(10));
                thread::sleep(Duration::from_millis(2));
            }
        }
        assert_eq!(sender.errors(), [t!("error-ha-status", status = 500)]);
    }

    /// R12: nothing but the server set up is ever reached, even when it
    /// sends the program elsewhere, and the token never leaves it.
    #[test]
    fn a_redirect_is_an_error_and_never_followed() {
        let elsewhere = TcpListener::bind("127.0.0.1:0").unwrap();
        elsewhere.set_nonblocking(true).unwrap();
        let target = elsewhere.local_addr().unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let thread = thread::spawn(move || {
            for _ in 0..2 {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = [0; 4096];
                let _ = stream.read(&mut request).unwrap();
                write!(
                    stream,
                    "HTTP/1.1 302 Found\r\nLocation: http://{target}/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                )
                .unwrap();
            }
        });
        let server = Server::new(&HomeAssistantSettings {
            url,
            token: "secret".into(),
        })
        .unwrap();
        assert_eq!(server.lights(), Err(t!("error-ha-status", status = 302)));
        let look = Look {
            intensity: 100.0,
            color: None,
        };
        let request = call(&entity(true, false, None), &look);
        assert_eq!(
            server.call(request.service, &request.body),
            Err(t!("error-ha-status", status = 302))
        );
        thread.join().unwrap();
        assert!(elsewhere.accept().is_err(), "the redirect was followed");
    }
}
