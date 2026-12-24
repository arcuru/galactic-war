use super::router;
use axum::{
    Router,
    body::{Body, to_bytes},
    http::{Request, StatusCode, header},
    response::Response,
};
use galactic_war::{app::AppState, db::Database};
use std::{sync::Arc, time::Duration};
use tower::ServiceExt;

#[tokio::test]
async fn player_journey() {
    tokio::time::timeout(Duration::from_secs(20), play())
        .await
        .expect("player journey timed out");
}

async fn play() {
    let db = Database::new_test().await.unwrap();
    let app = router(Arc::new(
        AppState::with_database(db, Default::default())
            .await
            .unwrap(),
    ));

    let home = get(&app, "/", "").await;
    assert!(home.contains("Create a New Galaxy"));
    assert!(home.contains("href=\"/register\""));
    assert_eq!(
        get(&app, "/smoke/create", "").await.trim(),
        "Galaxy smoke created"
    );

    let registration = get(&app, "/register", "").await;
    assert!(registration.contains(r#"<form method="post" action="/register">"#));
    let response = request(
        &app,
        "/register",
        "",
        Some("username=SmokePlayer&email=smoke%40example.invalid&password=smoke-only&confirm_password=smoke-only"),
        StatusCode::SEE_OTHER,
    )
    .await;
    assert_eq!(response.headers()[header::LOCATION], "/dashboard");
    let cookie = response.headers()[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap();
    assert!(cookie.starts_with("galactic_war_session="));

    let dashboard = get(&app, "/dashboard", cookie).await;
    assert!(dashboard.contains("Welcome, SmokePlayer"));
    assert!(dashboard.contains(r#"<form method="post" action="/join-galaxy">"#));
    assert!(dashboard.contains(r#"<option value="smoke">smoke</option>"#));
    let response = request(
        &app,
        "/join-galaxy",
        cookie,
        Some("galaxy_name=smoke&account_name=SmokePilot"),
        StatusCode::SEE_OTHER,
    )
    .await;
    assert_eq!(
        response.headers()[header::LOCATION],
        "/galaxy/smoke/dashboard"
    );

    let joined = get(&app, "/galaxy/smoke/dashboard", cookie).await;
    assert!(joined.contains("<h1>smoke Galaxy - SmokePilot</h1>"));
    let (before_button, _) = joined
        .split_once("\"><button>Manage System</button>")
        .expect("new colony must have a Manage System link");
    let (_, system) = before_button.rsplit_once("href=\"").unwrap();
    let colony = get(&app, system, cookie).await;
    let build = format!("{system}/build");
    assert!(colony.contains(&format!("href={build}>Build/Upgrade Structures")));
    let structures = get(&app, &build, cookie).await;
    assert!(structures.contains("AsteroidMine (level 0)"));
    let upgrade = format!("{build}/asteroidmine");
    assert!(structures.contains(&format!("href={upgrade}>Upgrade to level 1")));

    let before = get(&app, "/smoke/stats", cookie).await;
    assert!(!activity_row(&before, system).contains("🏗️"));
    get(&app, &upgrade, cookie).await;
    let after = get(&app, "/smoke/stats", cookie).await;
    let activity = activity_row(&after, system);
    assert!(
        activity.contains("🏗️") && activity.contains("Structure AsteroidMine:"),
        "expected a queued Asteroid Mine on the player's system: {activity}"
    );
}

fn activity_row<'a>(stats: &'a str, system: &str) -> &'a str {
    let (_, row) = stats
        .split_once(&format!("href={system}>System ("))
        .expect("galaxy stats must show the player's system");
    row.split_once("</tr>").unwrap().0
}

async fn get(app: &Router, path: &str, cookie: &str) -> String {
    let response = request(app, path, cookie, None, StatusCode::OK).await;
    String::from_utf8(
        to_bytes(response.into_body(), 1024 * 1024)
            .await
            .unwrap()
            .to_vec(),
    )
    .unwrap()
}

async fn request(
    app: &Router,
    path: &str,
    cookie: &str,
    form: Option<&str>,
    expected_status: StatusCode,
) -> Response {
    let mut request = Request::builder().uri(path);
    if !cookie.is_empty() {
        request = request.header(header::COOKIE, cookie);
    }
    let body = match form {
        Some(form) => {
            request = request
                .method("POST")
                .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
            Body::from(form.to_owned())
        }
        None => Body::empty(),
    };
    let response = app
        .clone()
        .oneshot(request.body(body).unwrap())
        .await
        .unwrap();
    assert_eq!(response.status(), expected_status, "{path}");
    response
}
