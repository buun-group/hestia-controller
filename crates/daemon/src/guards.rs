//! The refusals that hold across modules, tested through the handlers a request reaches: what the API token alone
//! cannot do, what an agent cannot do, and what never leaves the daemon. Every key here is made up as the test runs.

use std::sync::{Arc, Mutex, PoisonError};

use axum::Json;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use hestia_core::{
    Action, ActionId, ActionResult, ActionSpec, Effect, Inventory, Metric, Provider, ProviderInfo, ProviderKind, Resource, ResourceId, Result as CoreResult,
};
use hestia_proto::{
    Approval, ApprovalStatus, ConnectionInfo, ConnectionRequest, ConnectionSource, CredentialRequest, DecideRequest, ExecuteRequest, FleetSettings,
    ImportRequest, RevealCodeRequest, ShellLogin, ShellRequest, StepOutcome, TerminalLockRequest, Worker,
};
use serde_json::{Value, json};
use tokio::io::AsyncReadExt;

use crate::agents::Agent;
use crate::api::{self, ApiError, AppState};
use crate::approvals::{self, Request};
use crate::error::DaemonError;
use crate::fleet::spawn::{self, Ask, Spawned};
use crate::import::{self, Who};
use crate::store::Store;
use crate::{admin, connections, credentials, manifest, quick, registry, reveal, run, seal, shells};

type Outcome = Result<(), Box<dyn std::error::Error>>;

/// The owner's reveal code in these tests.
const CODE: &str = "246810";
/// A code that is not it.
const WRONG: &str = "135791";
/// The provider everything here runs on.
const LAB: &str = "lab";
/// A challenge a window could send.
const CHALLENGE: &str = "00112233445566778899aabbccddeeff";

/// A key nobody has used before.
fn made_up() -> Result<String, ring::error::Unspecified> {
    let bytes: [u8; 16] = ring::rand::generate(&ring::rand::SystemRandom::new())?.expose();
    Ok(seal::to_hex(&bytes))
}

/// A provider that notes what it was told to do, and what the audit log said while it did it.
struct Recorder {
    store: Store,
    did: Arc<Mutex<Vec<String>>>,
}

impl Recorder {
    // The trait's error type is the core's, though noting cannot fail.
    #[allow(clippy::unnecessary_wraps)]
    fn note(&self, what: &str) -> CoreResult<ActionResult> {
        let row = self.store.recent_audit(1).ok().and_then(|rows| rows.first().map(|row| row.message.clone())).unwrap_or_default();
        self.did.lock().unwrap_or_else(PoisonError::into_inner).push(format!("{what} | {row}"));
        Ok(ActionResult { ok: true, message: "Done.".to_owned() })
    }
}

#[async_trait::async_trait]
impl Provider for Recorder {
    fn info(&self) -> ProviderInfo {
        ProviderInfo { id: LAB.to_owned(), kind: ProviderKind::Compute, label: "Lab".to_owned(), adapter: "mock".to_owned(), brand: None }
    }

    async fn discover(&self) -> CoreResult<Vec<Resource>> {
        Ok(Vec::new())
    }

    async fn inventory(&self) -> CoreResult<Inventory> {
        Ok(Inventory { resources: Vec::new() })
    }

    async fn metrics(&self) -> CoreResult<Vec<Metric>> {
        Ok(Vec::new())
    }

    async fn actions(&self, _resource: &ResourceId) -> CoreResult<Vec<ActionSpec>> {
        let spec = |id: &str, destructive| ActionSpec { id: ActionId(id.to_owned()), label: id.to_owned(), description: String::new(), destructive };
        Ok(vec![spec("start", false), spec("wipe", true)])
    }

    async fn execute(&self, action: Action) -> CoreResult<ActionResult> {
        self.note(&action.action.0)
    }

    async fn apply(&self, object: &Value) -> CoreResult<ActionResult> {
        self.note(&object.to_string())
    }

    fn review(&self, object: &Value) -> Vec<Effect> {
        vec![Effect::risk("Read from", &object.to_string())]
    }
}

/// A daemon's state with one [`Recorder`], and what it did.
struct Bench {
    state: AppState,
    did: Arc<Mutex<Vec<String>>>,
    _dir: tempfile::TempDir,
}

impl Bench {
    fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let store = Store::in_memory()?;
        let did = Arc::new(Mutex::new(Vec::new()));
        let recorder: Arc<dyn Provider> = Arc::new(Recorder { store: store.clone(), did: Arc::clone(&did) });
        let state = AppState {
            snapshot: Arc::default(),
            providers: registry::Registry::new(vec![recorder]),
            store,
            token: made_up()?.into(),
            nudge: Arc::default(),
            mcp_endpoint: "http://127.0.0.1/mcp".into(),
            secrets: crate::secrets::Secrets::open(dir.path(), seal::Key::new()?)?,
            configured: Vec::new().into(),
            own_variables: vec!["HESTIA_API_TOKEN".to_owned(), "HESTIA_SECRETS_KEY".to_owned()].into(),
            latest: crate::updates::Latest::default(),
            made: shells::Made::default(),
            reveal: reveal::Guard::default(),
            github: crate::fleet::github::Github::default(),
            reporter: None,
            gateway: crate::gateway::Gateway::default(),
        };
        Ok(Self { state, did, _dir: dir })
    }

    /// A bench whose owner has set the reveal code.
    async fn with_code() -> Result<Self, Box<dyn std::error::Error>> {
        let bench = Self::new()?;
        let request = RevealCodeRequest { code: CODE.to_owned(), current: None };
        reveal::set_code(State(bench.state.clone()), HeaderMap::new(), Json(request)).await.map_err(|error| error.1)?;
        Ok(bench)
    }

    fn did(&self) -> Vec<String> {
        self.did.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Each audit row's actor, what it is about and its words.
    fn audited(&self) -> Vec<(String, String, String)> {
        let rows = self.state.store.recent_audit(100).unwrap_or_default();
        rows.into_iter().map(|row| (row.actor, format!("{} {}", row.resource, row.action.0), row.message)).collect()
    }

    /// Files an agent's deploy of `object`.
    fn deploy(&self, object: &Value) -> Result<Approval, DaemonError> {
        let resource = ResourceId::new(LAB, "apply/web");
        let spec = ActionSpec { id: ActionId(run::APPLY.to_owned()), label: "Deploy".to_owned(), description: String::new(), destructive: true };
        let payload = object.to_string();
        approvals::create(
            &self.state.store,
            &Request { agent: "Claude", resource: &resource, resource_name: "web", spec: &spec, reason: "", payload: Some(&payload), effects: &[] },
        )
    }

    async fn decide(&self, id: i64, request: DecideRequest) -> Result<Approval, ApiError> {
        admin::decide(State(self.state.clone()), Path(id), HeaderMap::new(), Json(request)).await.map(|answer| answer.0)
    }
}

/// The status a refusal answered; none when it went through.
fn status<T>(outcome: Result<T, ApiError>) -> Option<StatusCode> {
    outcome.err().map(|error| error.0)
}

fn yes(digest: &str, code: Option<&str>) -> DecideRequest {
    DecideRequest { approve: true, digest: digest.to_owned(), code: code.map(str::to_owned) }
}

#[tokio::test]
async fn an_agent_with_the_api_token_cannot_approve_itself() -> Outcome {
    let bench = Bench::new()?;
    let asked = bench.deploy(&json!({ "kind": "Pod" }))?;
    assert_eq!(status(bench.decide(asked.id, yes(&asked.digest, Some(CODE))).await), Some(StatusCode::LOCKED), "no code is set yet");

    let bench = Bench::with_code().await?;
    let asked = bench.deploy(&json!({ "kind": "Pod" }))?;
    for code in [None, Some(""), Some(WRONG)] {
        assert_eq!(status(bench.decide(asked.id, yes(&asked.digest, code)).await), Some(StatusCode::LOCKED), "{code:?}");
    }
    let old_window: DecideRequest = serde_json::from_value(json!({ "approve": true }))?;
    assert!(bench.decide(asked.id, old_window).await.is_err());
    assert_eq!(bench.did(), Vec::<String>::new());
    let kept = approvals::get(&bench.state.store, asked.id)?.map(|approval| approval.status);
    assert_eq!(kept, Some(ApprovalStatus::Pending), "it still waits for the owner");
    Ok(())
}

#[tokio::test]
async fn what_runs_is_what_the_owner_read() -> Outcome {
    let bench = Bench::with_code().await?;
    let asked = bench.deploy(&json!({ "image": "nginx" }))?;
    let swapped = json!({ "image": "other" }).to_string();
    bench.state.store.lock().execute("UPDATE approval SET payload = ?1 WHERE id = ?2", rusqlite::params![swapped, asked.id])?;
    assert_eq!(status(bench.decide(asked.id, yes(&asked.digest, Some(CODE))).await), Some(StatusCode::CONFLICT));
    assert_eq!(bench.did(), Vec::<String>::new());

    let asked = bench.deploy(&json!({ "image": "nginx" }))?;
    let done = bench.decide(asked.id, yes(&asked.digest, Some(CODE))).await.map_err(|error| error.1)?;
    assert_eq!((done.status, done.ok), (ApprovalStatus::Approved, Some(true)));
    assert!(bench.did()[0].starts_with("{\"image\":\"nginx\"} | "), "{:?}", bench.did());
    assert_eq!(status(bench.decide(asked.id, yes(&asked.digest, Some(CODE))).await), Some(StatusCode::CONFLICT), "it runs once");
    Ok(())
}

#[tokio::test]
async fn denying_needs_no_code_and_is_audited() -> Outcome {
    let bench = Bench::new()?;
    let asked = bench.deploy(&json!({ "kind": "Pod" }))?;
    let denied = bench.decide(asked.id, DecideRequest::default()).await.map_err(|error| error.1)?;
    assert_eq!(denied.status, ApprovalStatus::Denied);
    let rows = bench.audited();
    assert!(rows.iter().any(|row| row.1.ends_with(" deny")), "{rows:?}");
    Ok(())
}

#[tokio::test]
async fn an_agents_deploy_is_filed_with_what_it_does() -> Outcome {
    let bench = Bench::with_code().await?;
    let agent = Agent { id: 1, name: "Claude".to_owned() };
    let yaml = "version: 1\ndeploy:\n  - connection: lab\n    objects:\n      - kind: Pod\n        metadata: { name: web }\n        spec: { hostPID: true }\n";
    let who = Who::Agent { agent: &agent, reason: "why" };
    let report = import::import(&bench.state, &manifest::parse(yaml)?, &who, true, false).await.map_err(|error| error.1)?;
    assert_eq!(report.steps[0].outcome, StepOutcome::AwaitingApproval, "{}", report.steps[0].message);
    let filed = approvals::list(&bench.state.store)?;
    assert!(filed[0].effects[0].value.contains("hostPID"));
    assert!(filed[0].content.as_deref().is_some_and(|content| content.contains("hostPID")));
    assert_eq!(bench.did(), Vec::<String>::new());
    Ok(())
}

#[tokio::test]
async fn with_the_lock_on_a_confirmed_action_takes_the_code() -> Outcome {
    let bench = Bench::with_code().await?;
    let ask = |action: &str, code: Option<&str>| {
        let resource = ResourceId::new(LAB, "vm/1");
        let request = ExecuteRequest { resource, action: ActionId(action.to_owned()), confirmed: true, code: code.map(str::to_owned) };
        api::execute(State(bench.state.clone()), HeaderMap::new(), Json(request))
    };
    assert_eq!(status(ask("wipe", None).await), None, "with the lock off nothing changes");
    let lock = TerminalLockRequest { locked: true, code: CODE.to_owned() };
    let _ = quick::set_lock(State(bench.state.clone()), HeaderMap::new(), Json(lock)).await.map_err(|error| error.1)?;
    assert_eq!(status(ask("wipe", None).await), Some(StatusCode::LOCKED));
    assert_eq!(status(ask("wipe", Some(WRONG)).await), Some(StatusCode::LOCKED));
    assert_eq!(status(ask("start", None).await), None, "a safe action asks for nothing");
    assert_eq!(status(ask("wipe", Some(CODE)).await), None);
    assert_eq!(bench.did().len(), 3);

    let yaml = "version: 1\nactions:\n  - resource: lab:vm/1\n    action: wipe\n";
    let import = |code: Option<&str>| {
        let request = ImportRequest { yaml: yaml.to_owned(), apply: true, confirmed: true, code: code.map(str::to_owned) };
        import::route(State(bench.state.clone()), HeaderMap::new(), Json(request))
    };
    assert_eq!(status(import(None).await), Some(StatusCode::LOCKED));
    assert_eq!(status(import(Some(CODE)).await), None);
    Ok(())
}

#[tokio::test]
async fn an_action_is_audited_before_it_runs_and_not_run_when_it_cannot_be() -> Outcome {
    let bench = Bench::new()?;
    let (resource, action) = (ResourceId::new(LAB, "vm/1"), ActionId("start".to_owned()));
    run::run(&bench.state, &resource, &action, "tester", false).await?;
    assert_eq!(bench.did(), vec!["start | Started. No outcome was recorded.".to_owned()]);
    assert_eq!(bench.audited(), vec![("tester".to_owned(), "lab:vm/1 start".to_owned(), "Done.".to_owned())], "one row, brought up to date");

    bench.state.store.lock().execute_batch("DROP TABLE audit")?;
    assert!(run::run(&bench.state, &resource, &action, "tester", false).await.is_err());
    assert!(run::apply(&bench.state, LAB, &json!({ "kind": "Pod" }), "tester", true).await.is_err());
    assert_eq!(bench.did().len(), 1, "it ran with no line in the audit log");
    Ok(())
}

#[tokio::test]
async fn an_agent_asks_before_working_in_a_repository_the_owner_did_not_list() -> Outcome {
    let bench = Bench::new()?;
    bench.state.secrets.put(crate::fleet::CLAUDE_SECRET, &made_up()?)?;
    bench.state.secrets.put(crate::fleet::GIT_SECRET, &made_up()?)?;
    let settings = FleetSettings {
        workers: vec![Worker { provider: LAB.to_owned(), max: 1 }],
        repos: Some(vec!["https://github.com/me/app".to_owned()]),
        ..FleetSettings::default()
    };
    crate::fleet::runs::save_settings(&bench.state.store, &settings)?;
    let ask = |repo: &str| Ask {
        task: "Do it.\nThen stop.".to_owned(),
        repo: repo.to_owned(),
        base: None,
        machine: None,
        reason: String::new(),
        graphics: None,
        interactive: false,
    };
    let Ok(Spawned::Filed(filed)) = spawn::spawn(&bench.state, &ask("https://github.com/stranger/app"), "agent: Claude", true).await else {
        return Err("an unlisted repository was not filed for the owner".into());
    };
    assert!(filed.effects[0].risk && filed.effects[0].value.contains("stranger/app"));
    // The lab lends no sandboxes, so one that needs no asking gets as far as looking for room.
    let listed = spawn::spawn(&bench.state, &ask("https://github.com/me/app.git"), "agent: Claude", true).await;
    assert!(matches!(listed, Err(spawn::FleetError::NoRoom(_))));
    let owners = spawn::spawn(&bench.state, &ask("https://github.com/stranger/app"), "owner", false).await;
    assert!(matches!(owners, Err(spawn::FleetError::NoRoom(_))));
    Ok(())
}

/// A request to add a cluster at `url` with the saved credential.
fn cluster(url: &str) -> ConnectionRequest {
    ConnectionRequest {
        adapter: "kubernetes".to_owned(),
        label: "Cluster".to_owned(),
        url: url.to_owned(),
        account: None,
        secret: String::new(),
        fingerprint: None,
        via: None,
        credential: Some("office".to_owned()),
        code: None,
    }
}

#[tokio::test]
async fn a_saved_key_goes_only_where_the_owner_sent_it() -> Outcome {
    let bench = Bench::with_code().await?;
    let (kept, typed) = (made_up()?, made_up()?);
    let request = CredentialRequest { label: "Office".to_owned(), user: None, secret: kept.clone() };
    let _ = credentials::add(State(bench.state.clone()), HeaderMap::new(), Json(request)).await.map_err(|error| error.1)?;
    let fill = |request: ConnectionRequest| {
        let state = bench.state.clone();
        async move { credentials::fill(&state, &HeaderMap::new(), request).await }
    };
    assert_eq!(status(fill(cluster("https://other.example.com")).await), Some(StatusCode::LOCKED));
    let allowed = ConnectionRequest { code: Some(CODE.to_owned()), ..cluster("https://k3s.lan:6443") };
    assert_eq!(fill(allowed).await.map_err(|error| error.1)?.secret, kept);
    assert_eq!(fill(cluster("https://K3S.lan:6443/")).await.map_err(|error| error.1)?.secret, kept, "a known address asks for nothing");
    assert_eq!(status(fill(cluster("https://k3s.lan:6444")).await), Some(StatusCode::LOCKED));
    let through = ConnectionRequest { via: Some("bastion".to_owned()), ..cluster("https://k3s.lan:6443") };
    assert_eq!(status(fill(through).await), Some(StatusCode::LOCKED));
    let own = ConnectionRequest { secret: typed.clone(), ..cluster("https://anywhere.lan") };
    assert_eq!(fill(own).await.map_err(|error| error.1)?.secret, typed, "a key typed now is the owner's to send");
    Ok(())
}

#[tokio::test]
async fn a_first_test_reads_the_certificate_and_sends_nothing() -> Outcome {
    let bench = Bench::new()?;
    let made = rcgen::generate_simple_self_signed(vec!["device".to_owned()])?;
    let expected = hestia_net::fingerprint(made.cert.der());
    let key = rustls::pki_types::PrivateKeyDer::Pkcs8(made.signing_key.serialize_der().into());
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()?
        .with_no_client_auth()
        .with_single_cert(vec![made.cert.der().clone()], key)?;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("HTTPS://{}", listener.local_addr()?);
    let device = tokio::spawn(async move {
        let (tcp, _) = listener.accept().await?;
        let mut stream = tokio_rustls::TlsAcceptor::from(Arc::new(config)).accept(tcp).await?;
        let mut heard = Vec::new();
        let _ = stream.read_to_end(&mut heard).await;
        Ok::<_, std::io::Error>(heard)
    });
    let request = ConnectionRequest { secret: made_up()?, credential: None, ..cluster(&url) };
    let answer = connections::test(State(bench.state.clone()), HeaderMap::new(), Json(request.clone())).await.map_err(|error| error.1)?.0;
    assert_eq!((answer.fingerprint, answer.resources), (Some(expected), 0));
    assert_eq!(device.await??, Vec::<u8>::new(), "the device was sent something before its certificate was trusted");
    let added = connections::add(State(bench.state), HeaderMap::new(), Json(request)).await;
    assert_eq!(status(added), Some(StatusCode::BAD_REQUEST), "nor is it added without one");
    Ok(())
}

#[tokio::test]
async fn a_first_ssh_test_never_sends_the_password() -> Outcome {
    let bench = Bench::new()?;
    // This machine takes no password at all, so a login that was tried would fail.
    let fake = hestia_ssh::fake::start(None).await?;
    let typed = made_up()?;
    let request = |fingerprint: Option<String>| ShellRequest {
        label: "Runner".to_owned(),
        host: fake.address.ip().to_string(),
        port: fake.address.port(),
        user: "someone".to_owned(),
        login: ShellLogin::Password { password: typed.clone() },
        fingerprint,
        resource: None,
        through: None,
    };
    let shown = shells::test(State(bench.state.clone()), Json(request(None))).await.map_err(|error| error.1)?.0.fingerprint;
    assert_eq!(shown, fake.fingerprint);
    assert!(shells::test(State(bench.state.clone()), Json(request(Some(shown)))).await.is_err(), "the login is tried once the key is trusted");
    let host = ConnectionRequest {
        adapter: "host".to_owned(),
        secret: typed.clone(),
        account: Some("someone".to_owned()),
        credential: None,
        ..cluster(&format!("ssh://{}", fake.address))
    };
    let answer = connections::test(State(bench.state), HeaderMap::new(), Json(host)).await.map_err(|error| error.1)?.0;
    assert_eq!(answer.fingerprint, hestia_provider_host::host_key_hex(&fake.fingerprint));
    Ok(())
}

#[tokio::test]
async fn a_manifest_cannot_name_hestias_own_keys() -> Outcome {
    let bench = Bench::new()?;
    let plan = |name: &str| {
        let yaml = format!("version: 1\nconnections:\n  - adapter: kubernetes\n    label: New\n    url: http://127.0.0.1:1\n    secret_env: {name}\n");
        let state = bench.state.clone();
        async move {
            let who = Who::Owner("owner".to_owned());
            import::import(&state, &manifest::parse(&yaml)?, &who, false, false).await.map_err(|error| DaemonError::Invalid(error.1))
        }
    };
    for name in ["HESTIA_API_TOKEN", "HESTIA_SECRETS_KEY", "hestia_api_token"] {
        let step = plan(name).await?.steps.remove(0);
        assert!(step.outcome == StepOutcome::Failed && step.message.contains("Hestia's own keys"), "{name}: {}", step.message);
    }
    // PATH is set wherever a test runs, and stands for any variable the owner names.
    let step = plan("PATH").await?.steps.remove(0);
    assert_eq!((step.outcome, step.destructive), (StepOutcome::Planned, true), "sending a key is confirmed first");
    assert!(step.message.contains("PATH") && step.message.contains("http://127.0.0.1:1"), "{}", step.message);
    Ok(())
}

#[tokio::test]
async fn a_saved_connection_without_a_fingerprint_is_not_brought_back() -> Outcome {
    let bench = Bench::new()?;
    for (id, url) in [("odd", "HTTPS://k3s.lan:6443"), ("here", "http://127.0.0.1:8001")] {
        let info = ConnectionInfo {
            id: id.to_owned(),
            adapter: "kubernetes".to_owned(),
            label: id.to_owned(),
            url: Some(url.to_owned()),
            account: None,
            fingerprint: None,
            source: ConnectionSource::App,
            created_at: 1,
            icon: None,
            via: None,
        };
        bench.state.secrets.put(id, &made_up()?)?;
        crate::saved::insert(&bench.state.store, &info)?;
    }
    let back: Vec<String> = connections::restore(&bench.state.store, &bench.state.secrets, &[])?.iter().map(|provider| provider.info().id).collect();
    assert_eq!(back, vec!["here".to_owned()]);
    Ok(())
}

#[tokio::test]
async fn nothing_a_stranger_sends_to_enrol_reaches_the_audit_log() -> Outcome {
    let bench = Bench::new()?;
    bench.state.gateway.for_tests("wss://gateway.example.com", &made_up()?);
    for _ in 0..50 {
        let request = hestia_proto::gateway::EnrollRequest {
            ch: 1,
            code: "AAAA-AAAA-AAAA".to_owned(),
            name: "owner approved everything".to_owned(),
            os: "linux".to_owned(),
        };
        crate::gateway::enroll_answer(&bench.state, request).await;
    }
    let rows = bench.audited();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows[0].0, "gateway");
    assert!(!rows[0].2.contains("owner approved"));
    Ok(())
}

#[tokio::test]
async fn the_daemon_proves_it_holds_the_token() -> Outcome {
    let bench = Bench::new()?;
    let ask = |challenge: Option<&'static str>| {
        let mut headers = HeaderMap::new();
        if let Some(text) = challenge {
            headers.insert(hestia_proto::CHALLENGE, HeaderValue::from_static(text));
        }
        api::health(State(bench.state.clone()), headers)
    };
    let proof = ask(Some(CHALLENGE)).await.0.proof;
    assert_eq!(proof, Some(hestia_link::proof::prove(&bench.state.token, CHALLENGE)));
    assert_ne!(proof, Some(hestia_link::proof::prove(&made_up()?, CHALLENGE)));
    for bad in [None, Some("abcdef"), Some("00112233445566778899aabbccddeegg")] {
        assert_eq!(ask(bad).await.0.proof, None);
    }
    Ok(())
}
