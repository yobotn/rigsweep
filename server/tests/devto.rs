//! dev.to cross-posting end to end: a real PostgreSQL (postgresql_embedded) and a fake dev.to API
//! on localhost that keeps articles in memory.

use std::path::Path;
use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::extract::{Path as UrlPath, State};
use axum::http::{header, HeaderMap, Request, StatusCode};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tower::ServiceExt;

use rigsweep_stats::devto::{sync, Synced, MAX_CREATES_PER_SYNC};
use rigsweep_stats::{router, Config, DevTo, Geo, MIGRATOR};

const KEY: &str = "test-key";

#[derive(Clone, Default)]
struct Fake(Arc<Mutex<Vec<Value>>>);

fn authorized(h: &HeaderMap) -> bool {
    h.get("api-key").is_some_and(|v| v == KEY) && h.get(header::ACCEPT).is_some_and(|v| v == "application/vnd.forem.api-v1+json")
}

async fn fake_dev_to() -> (String, Fake) {
    let fake = Fake::default();
    let app = Router::new()
        .route(
            "/api/articles/me/all",
            get(|State(f): State<Fake>, h: HeaderMap| async move {
                if !authorized(&h) {
                    return (StatusCode::UNAUTHORIZED, Json(json!({"error": "unauthorized"})));
                }
                (StatusCode::OK, Json(Value::Array(f.0.lock().unwrap().clone())))
            }),
        )
        .route(
            "/api/articles",
            post(|State(f): State<Fake>, h: HeaderMap, Json(b): Json<Value>| async move {
                if !authorized(&h) {
                    return (StatusCode::UNAUTHORIZED, Json(json!({})));
                }
                let mut v = f.0.lock().unwrap();
                let id = 1000 + v.len() as i64;
                let mut a = b["article"].clone();
                a["id"] = json!(id);
                a["url"] = json!(format!("https://dev.to/yobotn/draft-{id}"));
                v.push(a.clone());
                (StatusCode::CREATED, Json(a))
            }),
        )
        .route(
            "/api/articles/{id}",
            put(|State(f): State<Fake>, h: HeaderMap, UrlPath(id): UrlPath<i64>, Json(b): Json<Value>| async move {
                if !authorized(&h) {
                    return (StatusCode::UNAUTHORIZED, Json(json!({})));
                }
                let mut v = f.0.lock().unwrap();
                let Some(a) = v.iter_mut().find(|a| a["id"] == json!(id)) else { return (StatusCode::NOT_FOUND, Json(json!({}))) };
                for (k, val) in b["article"].as_object().unwrap() {
                    a[k] = val.clone();
                }
                if a["published"] == json!(true) {
                    a["url"] = json!(format!("https://dev.to/yobotn/post-{id}"));
                }
                (StatusCode::OK, Json(a.clone()))
            }),
        )
        .with_state(fake.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{addr}/api"), fake)
}

fn guide(dir: &Path, slug: &str, title: &str, body: &str) {
    let d = dir.join("guides").join(slug);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("index.md"), format!("# {title}\r\n\r\n> About {title}.\r\n\r\n8 December 2026\r\n\r\n{body}\r\n")).unwrap();
    std::fs::write(d.join("index.html"), r#"<meta name="keywords" content="windows, webdev">"#).unwrap();
}

fn names(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

async fn call(app: &Router, method: &str, path: &str, admin_header: bool) -> (StatusCode, Value) {
    use base64::Engine;
    let mut r = Request::builder()
        .method(method)
        .uri(path)
        .header(header::AUTHORIZATION, format!("Basic {}", base64::engine::general_purpose::STANDARD.encode("admin:s3cret")));
    if admin_header {
        r = r.header("x-rigsweep-admin", "1");
    }
    let res = app.clone().oneshot(r.body(Body::empty()).unwrap()).await.unwrap();
    let status = res.status();
    let body = res.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

#[tokio::test]
async fn drafts_adopt_and_publish() {
    let mut pg = postgresql_embedded::PostgreSQL::default();
    pg.setup().await.unwrap();
    pg.start().await.unwrap();
    pg.create_database("devto").await.unwrap();
    let pool = sqlx::PgPool::connect(&pg.settings().url("devto")).await.unwrap();
    MIGRATOR.run(&pool).await.unwrap();

    let (api, fake) = fake_dev_to().await;
    let site = "https://rigsweep.example";
    let dir = std::env::temp_dir().join(format!("rigsweep-devto-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    guide(&dir, "old-post", "Old post", "Published by hand.");
    guide(&dir, "hand-draft", "Hand draft", "A draft made by hand.");
    guide(&dir, "new-guide", "New guide", "Fresh. See [the FAQ](#faq).");
    // not guides: the list page itself and a folder without Markdown
    std::fs::write(dir.join("guides/index.md"), "# Guides\n\nlist").unwrap();
    std::fs::create_dir_all(dir.join("guides/no-md")).unwrap();
    {
        let mut v = fake.0.lock().unwrap();
        v.push(json!({"id": 1, "title": "Old post", "published": true, "url": "https://dev.to/yobotn/old-post",
                      "canonical_url": format!("{site}/guides/old-post/"), "body_markdown": "hand-written"}));
        v.push(json!({"id": 2, "title": "Hand draft", "published": false, "url": "https://dev.to/yobotn/hand-draft-temp",
                      "canonical_url": null, "body_markdown": "hand-written draft"}));
    }

    // a wrong key fails and changes nothing
    let bad = DevTo::new(&api, "wrong", site).unwrap();
    assert!(sync(&pool, &bad, &dir).await.unwrap_err().to_string().contains("401"));

    let dt = DevTo::new(&api, KEY, site).unwrap();
    let s = sync(&pool, &dt, &dir).await.unwrap();
    assert_eq!(s, Synced { adopted: names(&["hand-draft", "old-post"]), created: names(&["new-guide"]), updated: vec![] });
    {
        let v = fake.0.lock().unwrap();
        assert_eq!(v.len(), 3, "the hand-made posts are adopted, not duplicated");
        assert_eq!(v[0]["body_markdown"], "hand-written", "an adopted post is left as it is");
        assert_eq!(v[1]["body_markdown"], "hand-written draft");
        let n = &v[2];
        assert_eq!(n["published"], false);
        assert_eq!(n["title"], "New guide");
        assert_eq!(n["description"], "About New guide.");
        assert_eq!(n["canonical_url"], format!("{site}/guides/new-guide/"));
        assert_eq!(n["tags"], json!(["windows", "webdev"]));
        assert_eq!(n["main_image"], format!("{site}/social.png"));
        assert!(n["body_markdown"].as_str().unwrap().starts_with(&format!("Fresh. See [the FAQ]({site}/guides/new-guide/#faq).")));
    }

    // nothing changed: nothing sent
    assert_eq!(sync(&pool, &dt, &dir).await.unwrap(), Synced::default());

    // a changed draft is updated; a changed published post is not, until Update is clicked
    guide(&dir, "new-guide", "New guide", "Fresh, now fixed.");
    guide(&dir, "old-post", "Old post", "Published by hand, with a fix.");
    assert_eq!(sync(&pool, &dt, &dir).await.unwrap(), Synced { updated: names(&["new-guide"]), ..Default::default() });
    {
        let v = fake.0.lock().unwrap();
        assert!(v[2]["body_markdown"].as_str().unwrap().starts_with("Fresh, now fixed."));
        assert_eq!(v[2]["published"], false);
        assert_eq!(v[0]["body_markdown"], "hand-written");
    }

    // the dashboard
    let app = router(
        pool.clone(),
        Config { admin_user: "admin".into(), admin_password: "s3cret".into(), geo: Geo::none(), rate_max: 5, site_dir: Some(dir.clone()), devto: Some(dt.clone()) },
    );
    let (st, list) = call(&app, "GET", "/admin/api/devto", false).await;
    assert_eq!(st, StatusCode::OK);
    let g = list["guides"].as_array().unwrap();
    assert_eq!(g.iter().map(|x| x["slug"].as_str().unwrap()).collect::<Vec<_>>(), ["hand-draft", "new-guide", "old-post"]);
    assert_eq!((g[1]["published"].clone(), g[1]["changed"].clone()), (json!(false), json!(false)));
    assert_eq!((g[2]["published"].clone(), g[2]["changed"].clone()), (json!(true), json!(true)));
    assert!(list["last_result"].as_str().unwrap().starts_with("ok"));

    // without the header (a cross-site form post) nothing happens
    assert_eq!(call(&app, "POST", "/admin/api/devto/new-guide/publish", false).await.0, StatusCode::FORBIDDEN);
    assert_eq!(fake.0.lock().unwrap()[2]["published"], false);
    // without credentials neither
    let res = app.clone().oneshot(Request::post("/admin/api/devto/new-guide/publish").header("x-rigsweep-admin", "1").body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(res.status(), StatusCode::UNAUTHORIZED);

    let (st, v) = call(&app, "POST", "/admin/api/devto/new-guide/publish", true).await;
    assert_eq!((st, v["published"].clone()), (StatusCode::OK, json!(true)));
    assert_eq!(fake.0.lock().unwrap()[2]["published"], true);

    // Update sends the fixed guide and keeps the post public
    let (st, v) = call(&app, "POST", "/admin/api/devto/old-post/update", true).await;
    assert_eq!((st, v["published"].clone()), (StatusCode::OK, json!(true)));
    assert!(fake.0.lock().unwrap()[0]["body_markdown"].as_str().unwrap().starts_with("Published by hand, with a fix."));
    let (_, list) = call(&app, "GET", "/admin/api/devto", false).await;
    assert_eq!(list["guides"][2]["changed"], false);

    assert_eq!(call(&app, "POST", "/admin/api/devto/nope/publish", true).await.0, StatusCode::NOT_FOUND);
    assert_eq!(call(&app, "POST", "/admin/api/devto/new-guide/delete", true).await.0, StatusCode::NOT_FOUND);
    assert_eq!(call(&app, "POST", "/admin/api/devto/sync", true).await.0, StatusCode::OK);

    // a flood of new guides is capped per sync
    for i in 0..MAX_CREATES_PER_SYNC + 2 {
        guide(&dir, &format!("bulk-{i}"), &format!("Bulk {i}"), "Bulk.");
    }
    assert_eq!(sync(&pool, &dt, &dir).await.unwrap().created.len(), MAX_CREATES_PER_SYNC);
    assert_eq!(sync(&pool, &dt, &dir).await.unwrap().created.len(), 2);

    // off without a key: the endpoints say so
    let off = router(pool.clone(), Config { admin_user: "admin".into(), admin_password: "s3cret".into(), geo: Geo::none(), rate_max: 5, site_dir: Some(dir.clone()), devto: None });
    let (st, v) = call(&off, "GET", "/admin/api/devto", false).await;
    assert_eq!((st, v["code"].as_str()), (StatusCode::NOT_FOUND, Some("devto_off")));

    let _ = std::fs::remove_dir_all(&dir);
    pg.stop().await.unwrap();
}

/// Every guide on the site builds into a dev.to post with tags and no links that only work on the site.
#[test]
fn real_guides_build() {
    let docs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs");
    let guides = rigsweep_stats::devto::local_guides(&docs, "https://rigsweep.com");
    let dirs = std::fs::read_dir(docs.join("guides")).unwrap().flatten().filter(|e| e.path().join("index.md").is_file()).count();
    assert!(guides.len() >= 5);
    assert_eq!(guides.len(), dirs, "a guide folder didn't build");
    for (slug, a) in guides {
        assert!(!a.tags.is_empty(), "{slug}: add <meta name=\"keywords\"> with its dev.to tags");
        assert!(!a.description.is_empty() && !a.title.is_empty(), "{slug}");
        assert!(!a.body_markdown.contains("](/") && !a.body_markdown.contains("](#"), "{slug}: relative link left");
        assert!(a.main_image.starts_with("https://rigsweep.com/"), "{slug}");
    }
}
