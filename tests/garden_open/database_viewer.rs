use super::*;
use mother::{
    access::ClientAccess,
    service::{LocalClient, ServiceClientConfig},
};
use serde_json::json;

fn launch(fixture: &Fixture, custom: bool) -> Output {
    let mut cli = Command::new(env!("CARGO_BIN_EXE_mother"));
    cli.env("MOTHER_HOME", fixture.home.path())
        .args(["db", "--no-open"])
        .stdin(Stdio::null());
    if custom {
        cli.arg("--endpoint").arg(&fixture.endpoint);
    }
    fixture.run(&mut cli)
}

fn viewer(fixture: &Fixture, custom: bool) -> url::Url {
    let result = launch(fixture, custom);
    assert!(
        result.status.success(),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    let value: Value = serde_json::from_slice(&result.stdout).unwrap();
    assert_eq!(value["readOnly"], true);
    assert_eq!(value["live"], true);
    assert_eq!(value["expiresInSeconds"], 120);
    let url = url::Url::parse(value["url"].as_str().unwrap()).unwrap();
    assert_eq!(url.host_str(), Some("127.0.0.1"));
    assert_eq!(url.path(), "/");
    assert!(url.query().is_none());
    url
}

fn fetch(
    url: &url::Url,
    method: &str,
    path: &str,
    token: &str,
    body: &str,
    origin: Option<&str>,
) -> (u16, String) {
    let port = url.port().unwrap();
    let address = format!("127.0.0.1:{port}");
    let local = format!("http://{address}");
    let mut stream = TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), WAIT).unwrap();
    stream.set_read_timeout(Some(WAIT)).unwrap();
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: {address}\r\nOrigin: {}\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        origin.unwrap_or(&local),
        body.len()
    );
    stream.write_all(request.as_bytes()).unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    let (headers, body) = response.split_once("\r\n\r\n").unwrap();
    assert!(headers.contains("Cache-Control: no-store"));
    assert!(headers.contains("Referrer-Policy: no-referrer"));
    assert!(headers.contains("frame-ancestors 'none'"));
    assert!(!headers.contains("Access-Control-Allow-Origin"));
    (
        headers.split_whitespace().nth(1).unwrap().parse().unwrap(),
        body.to_owned(),
    )
}

fn sign_in(url: &url::Url) -> String {
    let (status, body) = fetch(
        url,
        "POST",
        "/api/session",
        url.fragment().unwrap(),
        "",
        None,
    );
    assert_eq!(status, 200);
    serde_json::from_str::<Value>(&body).unwrap()["session"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[test]
fn browser_sessions_are_separate_and_viewer_reads_the_running_store() {
    let fixture = Fixture::new();
    fixture.provision(true);
    let auth = GardenStore::open_active(&fixture.db)
        .unwrap()
        .v1_grant(
            "demo",
            &["read".into(), "checkpoint:write".into()],
            &ClientAccess::default(),
            None,
        )
        .unwrap();
    let mut owner = fixture.start_interfaces(true, true);
    let descriptor = fixture.descriptor();
    let db = viewer(&fixture, false);
    let reader = live_url(fixture.launch());
    assert_ne!(db.port(), reader.port());
    let (status, shell) = fetch(&db, "GET", "/", "", "", None);
    assert_eq!(status, 200);
    assert!(shell.contains("Database viewer"));
    assert!(!shell.contains(&fixture.workspace));
    assert!(!shell.contains("Synthetic launcher owner"));
    assert!(!shell.contains(db.fragment().unwrap()));
    let (status, _) = fetch(
        &db,
        "POST",
        "/api/session",
        db.fragment().unwrap(),
        "",
        Some("https://outside.invalid"),
    );
    assert_eq!(status, 403);
    let session = sign_in(&db);
    let garden = sign_in(&reader);
    assert_eq!(
        fetch(
            &db,
            "POST",
            "/api/session",
            db.fragment().unwrap(),
            "",
            None
        )
        .0,
        401
    );
    assert_eq!(
        fetch(
            &db,
            "POST",
            "/api/session",
            reader.fragment().unwrap(),
            "",
            None
        )
        .0,
        401
    );
    let inspect = |token: &str, body: &str| fetch(&db, "POST", "/api/inspect", token, body, None);
    let catalog = json!({"op":"catalog"}).to_string();
    for token in ["", &garden, db.fragment().unwrap()] {
        assert_eq!(inspect(token, &catalog).0, 401);
    }
    let (status, body) = inspect(&session, &catalog);
    assert_eq!(status, 200);
    let response: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(response["workspace"]["id"], fixture.workspace);
    assert_eq!(response["workspace"]["generation"], fixture.generation);
    assert!(!body.contains("Synthetic launcher owner"));
    let list = json!({"op":"rows","table":"garden_v1_records","kind":"checkpoint"}).to_string();
    let rows = || serde_json::from_str::<Value>(&inspect(&session, &list).1).unwrap();
    assert_eq!(rows()["total"], 0);
    let client = LocalClient::new(ServiceClientConfig {
        version: 3,
        backend: "garden_service".into(),
        endpoint_path: fixture.endpoint.clone(),
        workspace_id: fixture.workspace.clone(),
        generation: fixture.generation.clone(),
        client_id: auth.client_id,
        token: auth.token,
        conversation_id: None,
    })
    .unwrap();
    let receipt = client.call("mother_write_record", &json!({
        "workspaceId":fixture.workspace,"generation":fixture.generation,"operationId":Uuid::new_v4().to_string(),
        "expectedRevision":0,"record":{"kind":"checkpoint","title":"Only in the viewer",
        "content":"Synthetic operational note","status":"active","completed":[],
        "openQuestions":[],"references":[],"nextStep":"Check the two views"}
    })).unwrap();
    assert_eq!(rows()["rows"][0]["id"], receipt["record"]["id"]);
    let (status, garden_body) = fetch(&reader, "GET", "/api/garden", &garden, "", None);
    assert_eq!(status, 200);
    assert!(!garden_body.contains("Only in the viewer"));
    assert!(!garden_body.contains(receipt["record"]["id"].as_str().unwrap()));
    for input in [
        json!({"op":"delete","table":"garden_v1_records"}),
        json!({"op":"rows","table":"garden_principals"}),
        json!({"op":"rows","table":"garden_v1_meta"}),
        json!({"op":"rows","table":"garden_page_tokens"}),
    ] {
        assert_eq!(inspect(&session, &input.to_string()).0, 400);
    }
    assert_eq!(
        fetch(
            &db,
            "POST",
            "/api/inspect",
            &session,
            &catalog,
            Some("http://localhost:8080")
        )
        .0,
        403
    );
    assert_eq!(
        fetch(&db, "POST", "/api/garden/curation", &session, "", None).0,
        404
    );
    assert_eq!(fetch(&db, "GET", "/api/inspect", &session, "", None).0, 404);
    assert_eq!(
        fetch(&db, "DELETE", "/api/inspect", &session, "", None).0,
        405
    );
    assert_eq!(
        fetch(&reader, "POST", "/api/inspect", &garden, "", None).0,
        404
    );
    assert_eq!(fetch(&db, "POST", "/api/lock", &session, "", None).0, 200);
    assert_eq!(inspect(&session, &catalog).0, 401);
    let another = viewer(&fixture, true);
    assert_ne!(db.fragment(), another.fragment());
    assert_eq!(db.port(), another.port());
    assert_eq!(inspect(&sign_in(&another), &catalog).0, 200);
    assert_eq!(fixture.descriptor(), descriptor);
    assert!(owner.0.try_wait().unwrap().is_none());
}

#[test]
fn opening_the_viewer_never_creates_an_owner_or_enables_it_in_the_garden() {
    let fixture = Fixture::new();
    fixture.provision(true);
    assert!(!launch(&fixture, false).status.success());
    assert!(!fixture.endpoint.exists());
    let mut owner = fixture.start_owner(true);
    let result = launch(&fixture, false);
    assert!(!result.status.success());
    assert!(String::from_utf8_lossy(&result.stderr).contains("VIEWER_DISABLED"));
    assert!(owner.0.try_wait().unwrap().is_none());
}

#[test]
fn graph_only_owner_serves_viewer_without_explorer_or_compat_init() {
    let fixture = Fixture::new();
    fixture.provision(false);
    let owner = fixture.start_interfaces(false, true);
    let db = viewer(&fixture, true);
    let session = sign_in(&db);
    let query = json!({"op":"rows","table":"garden_current"}).to_string();
    let (status, body) = fetch(&db, "POST", "/api/inspect", &session, &query, None);
    assert_eq!(status, 200);
    assert_eq!(serde_json::from_str::<Value>(&body).unwrap()["total"], 0);
    assert!(!fixture.launch().status.success());
    drop(owner);
    assert!(!launch(&fixture, true).status.success());
}
