use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use rackbar_core::http::{Response, Transport, TransportError};
use rackbar_core::{Credential, FetchFailure, ProjectData, ProviderKind, Providers};

#[derive(Clone)]
enum Answer {
    Json(String, u16),
    Timeout,
}

fn json(body: &str) -> Answer {
    Answer::Json(body.into(), 200)
}

/// Answers for Hetzner from a table of path + page → response. Each entry is
/// served in turn on each call; the last one repeats.
#[derive(Default)]
struct FakeTransport {
    answers: HashMap<String, Vec<Answer>>,
    state: Mutex<(Vec<String>, HashMap<String, usize>)>,
}

impl FakeTransport {
    fn new(answers: &[(&str, Vec<Answer>)]) -> Arc<Self> {
        Arc::new(Self {
            answers: answers.iter().map(|(k, v)| (k.to_string(), v.clone())).collect(),
            ..Default::default()
        })
    }

    fn calls(&self, key: &str) -> usize {
        self.state.lock().unwrap().0.iter().filter(|c| *c == key).count()
    }
}

impl Transport for FakeTransport {
    async fn get(
        &self,
        url: &str,
        _token: &str,
        _timeout: Duration,
        _limit: usize,
    ) -> Result<Response, TransportError> {
        let after_scheme = &url[url.find("://").unwrap() + 3..];
        let (path, query) = after_scheme[after_scheme.find('/').unwrap()..].split_once('?').unwrap();
        let page = query.split('&').find_map(|p| p.strip_prefix("page=")).unwrap_or("1");
        let key = format!("{path}?page={page}");
        let answer = {
            let mut state = self.state.lock().unwrap();
            state.0.push(key.clone());
            self.answers.get(&key).filter(|list| !list.is_empty()).map(|list| {
                let served = state.1.entry(key.clone()).or_default();
                let index = (*served).min(list.len() - 1);
                *served += 1;
                list[index].clone()
            })
        };
        match answer {
            Some(Answer::Json(body, status)) => Ok(Response { status, body: body.into_bytes() }),
            Some(Answer::Timeout) => Err(TransportError::Timeout),
            None => Ok(Response { status: 404, body: br#"{"error":{"message":"not found"}}"#.to_vec() }),
        }
    }
}

fn servers(names: &[&str], first_id: u64, next_page: Option<u32>) -> Answer {
    let list: Vec<String> = names
        .iter()
        .enumerate()
        .map(|(index, name)| {
            format!(
                r#"{{"id":{},"name":"{name}","status":"running","public_net":{{"ipv4":{{"ip":"203.0.113.{}"}}}},"labels":{{"env_name":"prod"}},"volumes":[7]}}"#,
                first_id + index as u64,
                index + 1
            )
        })
        .collect();
    let next = next_page.map_or("null".to_string(), |n| n.to_string());
    json(&format!(r#"{{"servers":[{}],"meta":{{"pagination":{{"page":1,"next_page":{next}}}}}}}"#, list.join(",")))
}

fn volumes() -> Answer {
    json(
        r#"{"volumes":[{"id":7,"server":1,"name":"data","size":50,"linux_device":"/dev/sdb"}],"meta":{"pagination":{"next_page":null}}}"#,
    )
}

fn no_boxes() -> Answer {
    json(r#"{"storage_boxes":[],"meta":{"pagination":{"next_page":null}}}"#)
}

async fn fetch(transport: &Arc<FakeTransport>) -> Result<ProjectData, FetchFailure> {
    Providers::with_transport(transport.clone()).project(ProviderKind::Hetzner, "t").await
}

fn names(data: &ProjectData) -> Vec<&str> {
    data.servers.iter().map(|s| s.name.as_str()).collect()
}

#[tokio::test]
async fn follows_pages_and_joins_volumes() {
    let transport = FakeTransport::new(&[
        ("/v1/servers?page=1", vec![servers(&["web-1", "web-2"], 1, Some(2))]),
        ("/v1/servers?page=2", vec![servers(&["db-1"], 101, None)]),
        ("/v1/volumes?page=1", vec![volumes()]),
        ("/v1/storage_boxes?page=1", vec![no_boxes()]),
    ]);
    let data = fetch(&transport).await.unwrap();
    assert_eq!(names(&data), ["web-1", "web-2", "db-1"]);
    assert_eq!(data.servers[0].volumes[0].device, "/dev/sdb");
    assert_eq!(data.servers[0].id, "1");
    // Label keys arrive as Hetzner wrote them.
    assert_eq!(data.servers[0].labels.get("env_name").map(String::as_str), Some("prod"));
    assert_eq!(data.storage_error, None);
}

/// A server as the API sends it today: the location at the top, no
/// datacenter, and the IPv6 network's reverse names as a list.
#[tokio::test]
async fn reads_the_server_as_hetzner_sends_it_today() {
    let server = r#"
        {"id":1,"name":"web-1","status":"running","locked":false,
         "location":{"id":1,"name":"fsn1","city":"Falkenstein","country":"DE","network_zone":"eu-central"},
         "server_type":{"id":1,"name":"cx22","cores":2,"memory":4,"disk":40},
         "public_net":{"firewalls":[],"floating_ips":[],
           "ipv4":{"id":1,"ip":"203.0.113.10","blocked":false,"dns_ptr":"static.example.com"},
           "ipv6":{"id":2,"ip":"2001:db8::/64","blocked":false,
                   "dns_ptr":[{"ip":"2001:db8::1","dns_ptr":"web-1.example.com"}]}},
         "private_net":[{"ip":"10.0.0.2","alias_ips":[],"mac_address":"86:00:00:00:00:01","network":1}],
         "labels":{},"volumes":[]}"#;
    let transport = FakeTransport::new(&[
        (
            "/v1/servers?page=1",
            vec![json(&format!(r#"{{"servers":[{server}],"meta":{{"pagination":{{"next_page":null}}}}}}"#))],
        ),
        ("/v1/volumes?page=1", vec![volumes()]),
        ("/v1/storage_boxes?page=1", vec![no_boxes()]),
    ]);
    let data = fetch(&transport).await.unwrap();
    let web = &data.servers[0];
    assert_eq!(web.ipv4.as_deref(), Some("203.0.113.10"));
    assert_eq!(web.reverse_dns.as_deref(), Some("static.example.com"));
    assert_eq!(web.ipv6.as_deref(), Some("2001:db8::/64"));
    assert_eq!(web.private_ips, ["10.0.0.2"]);
    assert_eq!(web.location, "Falkenstein, DE");
    assert_eq!(web.plan, "cx22");
    assert_eq!(web.memory_gb, Some(4.0));
}

#[tokio::test]
async fn a_runaway_next_page_stops() {
    let transport = FakeTransport::new(&[
        ("/v1/servers?page=1", vec![servers(&["web-1"], 1, Some(1))]),
        ("/v1/volumes?page=1", vec![volumes()]),
        ("/v1/storage_boxes?page=1", vec![no_boxes()]),
    ]);
    assert_eq!(fetch(&transport).await.unwrap().servers.len(), 1);
}

#[tokio::test]
async fn a_timeout_is_retried_once() {
    let transport = FakeTransport::new(&[
        ("/v1/servers?page=1", vec![Answer::Timeout, servers(&["web-1"], 1, None)]),
        ("/v1/volumes?page=1", vec![volumes()]),
        ("/v1/storage_boxes?page=1", vec![no_boxes()]),
    ]);
    assert_eq!(names(&fetch(&transport).await.unwrap()), ["web-1"]);
    assert_eq!(transport.calls("/v1/servers?page=1"), 2);
}

#[tokio::test]
async fn two_timeouts_fail_the_project() {
    let transport = FakeTransport::new(&[
        ("/v1/servers?page=1", vec![Answer::Timeout]),
        ("/v1/volumes?page=1", vec![volumes()]),
        ("/v1/storage_boxes?page=1", vec![no_boxes()]),
    ]);
    assert_eq!(fetch(&transport).await, Err(FetchFailure::new(0, "Hetzner did not answer in time")));
}

#[tokio::test]
async fn a_revoked_token_says_so() {
    let transport = FakeTransport::new(&[
        (
            "/v1/servers?page=1",
            vec![Answer::Json(r#"{"error":{"code":"unauthorized","message":"unable to authenticate"}}"#.into(), 401)],
        ),
        ("/v1/volumes?page=1", vec![Answer::Json("{}".into(), 401)]),
        ("/v1/storage_boxes?page=1", vec![Answer::Json("{}".into(), 401)]),
    ]);
    assert_eq!(fetch(&transport).await, Err(FetchFailure::new(401, "unable to authenticate")));
}

#[tokio::test]
async fn failed_volumes_and_boxes_do_not_take_the_list_down() {
    let transport = FakeTransport::new(&[
        ("/v1/servers?page=1", vec![servers(&["web-1"], 1, None)]),
        ("/v1/volumes?page=1", vec![Answer::Json("oops".into(), 500)]),
        ("/v1/storage_boxes?page=1", vec![Answer::Timeout]),
    ]);
    let data = fetch(&transport).await.unwrap();
    assert_eq!(names(&data), ["web-1"]);
    assert!(data.servers[0].volumes.is_empty());
    assert_eq!(data.storage_error.as_deref(), Some("Hetzner did not answer in time"));
    // Boxes get one try, not two.
    assert_eq!(transport.calls("/v1/storage_boxes?page=1"), 1);
}

#[tokio::test]
async fn an_unexpected_shape_is_an_error_not_a_crash() {
    let transport = FakeTransport::new(&[
        ("/v1/servers?page=1", vec![json(r#"{"servers":[{"id":"not a number"}]}"#)]),
        ("/v1/volumes?page=1", vec![volumes()]),
        ("/v1/storage_boxes?page=1", vec![no_boxes()]),
    ]);
    assert_eq!(
        fetch(&transport).await,
        Err(FetchFailure::new(0, "Hetzner answered in a shape Rackbar does not understand"))
    );
}

#[tokio::test]
async fn the_fleet_keeps_the_order_of_credentials_and_reports_a_missing_token() {
    let transport = FakeTransport::new(&[
        ("/v1/servers?page=1", vec![servers(&["web-1"], 1, None)]),
        ("/v1/volumes?page=1", vec![volumes()]),
        ("/v1/storage_boxes?page=1", vec![no_boxes()]),
    ]);
    let credentials = ["a", "b", "c", "d", "e", "gone"]
        .into_iter()
        .map(|key| (Credential::new(key, ProviderKind::Hetzner), (key != "gone").then(|| format!("token-{key}"))))
        .collect();
    let fetches = Providers::with_transport(transport).fleet(credentials).await;
    let keys: Vec<&str> = fetches.iter().map(|f| f.key.as_str()).collect();
    assert_eq!(keys, ["a", "b", "c", "d", "e", "gone"]);
    assert_eq!(fetches[5].result, Err(FetchFailure::new(0, "No token in the keyring for \"gone\"")));
}

/// `RACKBAR_LIVE=1 cargo test` — no token needed, an invalid one is the point.
#[tokio::test]
async fn live_an_invalid_token_is_refused_with_hetzners_own_words() {
    if std::env::var_os("RACKBAR_LIVE").is_none() {
        return;
    }
    let failure = Providers::new().unwrap().project(ProviderKind::Hetzner, "rackbar-invalid-token").await.unwrap_err();
    assert_eq!(failure.status, 401);
    assert!(!failure.message.is_empty());
}
