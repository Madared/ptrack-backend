//! t3 integration suite for contract §5.1–§5.5 over `api::root_router`:
//! hermetic validation/FR-3 half (unreachable DSN, green without PG,
//! NFR-13) plus a `PTRACK_DB_TESTING=1`-gated live half on a scratch DB
//! (t1's `tests/db_live.rs` pattern) seeded by the committed fixture
//! below — A3 behaviour proof via fixture-inserted `ballots` rows.

use axum::body::Body;
use axum::http::{HeaderMap, Method, Request, StatusCode, header::CONTENT_TYPE};
use ptrack_backend::api::{content_type, envelope};
use ptrack_backend::state::{AppState, SchemaState};
use serde_json::{Value, json};
use tower::ServiceExt;

async fn send(state: AppState, method: Method, uri: &str) -> (StatusCode, HeaderMap, Value) {
    let response = ptrack_backend::api::root_router(state)
        .oneshot(Request::builder().method(method).uri(uri).body(Body::empty()).expect("request")).await.expect("service");
    let (status, headers) = (response.status(), response.headers().clone());
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.expect("body");
    (status, headers, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

async fn data(state: &AppState, uri: &str) -> Value {
    let (status, _, json) = send(state.clone(), Method::GET, uri).await;
    assert_eq!(status, StatusCode::OK, "{uri}");
    envelope::assert_envelope(&json);
    json["data"].clone()
}

async fn empty_list(state: &AppState, uri: &str) {
    let (_, _, json) = send(state.clone(), Method::GET, uri).await;
    envelope::assert_envelope(&json);
    assert_eq!(json["data"], json!([]), "{uri}");
}

fn code(json: &Value) -> &str {
    json["error"]["code"].as_str().unwrap_or("<missing>")
}

// field-set check: serde_json maps sort keys alphabetically.
fn key_join(row: &Value) -> String {
    row.as_object().expect("row object").keys().cloned().collect::<Vec<_>>().join(",")
}

fn strs(data: &Value, key: &str) -> String {
    data.as_array().expect("list").iter().map(|r| r[key].as_str().expect(key).to_owned()).collect::<Vec<_>>().join(",")
}

/// Mandates: `id@legislatura_id` — rows, not person ids, paginate.
fn mandates(data: &Value) -> String {
    data.as_array().expect("list").iter()
        .map(|r| format!("{}@{}", r["id"].as_str().expect("id"), r["legislatura_id"].as_str().expect("legislatura_id")))
        .collect::<Vec<_>>().join(",")
}

// ---- hermetic: validation + FR-3 mapping, no DB required -------------------

#[tokio::test]
async fn bad_pagination_and_malformed_escapes_are_400_before_any_db_call() {
    let s = AppState::test_state_ready(); // unreachable pool: a 400 proves validation-first
    for (query, field) in [("page_size=101", "page_size"), ("page=0", "page"), ("q=a%ZZb", "q"), ("q=%", "q")] {
        let (status, _, json) = send(s.clone(), Method::GET, &format!("/api/v1/deputados?{query}")).await;
        assert_eq!((status, code(&json)), (StatusCode::BAD_REQUEST, "invalid_parameter"), "{query}");
        assert_eq!(json["error"]["details"][0]["field"], field, "{query}");
    }
    assert_eq!(send(s, Method::GET, "/api/v1/deputados?q=%25a%5Cb").await.0, StatusCode::SERVICE_UNAVAILABLE, "well-formed escapes are valid input");
}

#[tokio::test]
async fn t3_mounts_answer_503_fr3_json_when_db_is_down() {
    for uri in ["/api/v1/legislaturas", "/api/v1/partidos", "/api/v1/deputados", "/api/v1/deputados/1", "/api/v1/deputados/1/votos"] {
        let (status, headers, json) = send(AppState::test_state_ready(), Method::GET, uri).await;
        assert_eq!((status, code(&json)), (StatusCode::SERVICE_UNAVAILABLE, "service_unavailable"), "{uri}");
        assert!(json["error"].get("details").is_none(), "no details on 503 (§3)");
        assert_eq!(headers[CONTENT_TYPE], content_type::JSON_UTF8, "{uri}");
    }
    let (status, _, json) = send(AppState::test_state_ready(), Method::POST, "/api/v1/deputados").await;
    assert_eq!((status, code(&json)), (StatusCode::METHOD_NOT_ALLOWED, "invalid_parameter"), "405 pattern (QA-accepted)");
}

// ---- live DB: fixture-backed acceptance (gated, skipped without PG) --------

const FIXTURE: &[&str] = &[
    "INSERT INTO legislatures VALUES ('l-17',17,'2025-06-05',NULL), ('l-16',16,'2023-04-12','2025-06-04')",
    "INSERT INTO parties VALUES ('psd','PSD','Partido Social Democrata'), ('ps','PS','Partido Socialista'), ('cdu','CDU','Coligação Democrática Unitária')",
    "INSERT INTO deputies (id,name,name_norm,source_url) VALUES ('1001','Ana Silva','ana silva','https://parlamento.pt/1001'), ('1002','João Cruz','joao cruz',NULL), ('1003','Maria de Lourdes Fernandes','maria de lourdes fernandes','https://x/1003'), ('1004','Cruzeiro da Silva','cruzeiro da silva','https://x/1004'), ('1005','SILVA Costa','silva costa','https://x/1005'), ('1006','Beatriz Nula','beatriz nula','https://x/1006')",
    "INSERT INTO mandates VALUES ('1001','l-17','psd','Lisboa'), ('1001','l-16','psd','Lisboa'), ('1002','l-17','ps','Porto'), ('1003','l-17','psd','Faro'), ('1004','l-16','cdu','Setúbal'), ('1005','l-17',NULL,'Évora'), ('1006','l-17','ps','Braga')",
    "INSERT INTO initiatives (id,legislature_id,title,title_norm,tipo) VALUES ('i-1','l-17','Projeto de Lei n.º 12/XVII','projeto de lei n.o 12/xvii','PJL'), ('i-2','l-17','Resolução A','resolucao a','RP'), ('i-3','l-16','Lei B','lei b','RL')",
    "INSERT INTO roll_calls (id,initiative_id,legislature_id,vote_date) VALUES ('v-1','i-1','l-17','2026-03-10'), ('v-2','i-2','l-17','2026-03-11'), ('v-3','i-3','l-16','2024-01-20')",
    "INSERT INTO ballots (roll_call_id,deputy_id,vote,raw_vote,party_acronym) VALUES ('v-1','1002','favorable',NULL,'PS'), ('v-2','1002','other','n/v',NULL), ('v-3','1002','abstention',NULL,'PS'), ('v-1','1001','against',NULL,'PSD')",
    "INSERT INTO ingestion_freshness VALUES ('deputados','l-17','2026-11-20T03:12:44Z','https://parlamento.pt/Cidadania/Paginas/DadosAbertos.aspx',7)",
];

#[tokio::test]
async fn live_deputies_suite() {
    let Some(state) = live_state().await else { return };
    reference_lists(&state).await;
    ordering_and_pagination(&state).await;
    search(&state).await;
    filters(&state).await;
    detail(&state).await;
    votes(&state).await;
}

async fn reference_lists(state: &AppState) {
    let l = data(state, "/api/v1/legislaturas").await;
    assert_eq!(key_join(&l[0]), "end_date,id,number,start_date");
    assert_eq!((strs(&l, "id"), l[0]["end_date"].clone()), ("l-17,l-16".to_owned(), Value::Null), "number DESC, open → null");
    let p = data(state, "/api/v1/partidos").await;
    assert_eq!(key_join(&p[0]), "acronym,id,name");
    assert_eq!(strs(&p, "acronym"), "CDU,PS,PSD", "acronym ASC");
    let (_, _, json) = send(state.clone(), Method::GET, "/api/v1/legislaturas").await;
    assert_eq!(json["meta"]["attribution"]["data_as_of"], "2026-11-20T03:12:44Z", "ingestion time, never now (§7.3)");
    assert!(json["meta"].get("pagination").is_none(), "no pagination on §5.1/§5.2");
}

/// Decision-2 ordering + the pagination rules t2 deferred to t3.
async fn ordering_and_pagination(state: &AppState) {
    let all = data(state, "/api/v1/deputados").await;
    assert_eq!(key_join(&all[0]), "constituency,id,legislatura_id,name,party");
    assert_eq!(mandates(&all), "1001@l-17,1006@l-17,1002@l-17,1003@l-17,1005@l-17,1001@l-16,1004@l-16", "number DESC, name ASC, id ASC");
    let mut seen = String::new();
    for page in 1..=3 {
        let (_, _, json) = send(state.clone(), Method::GET, &format!("/api/v1/deputados?page={page}&page_size=3")).await;
        assert_eq!((json["meta"]["pagination"]["total_items"].as_i64(), json["meta"]["pagination"]["total_pages"].as_i64()), (Some(7), Some(3)), "page {page}");
        seen.push_str(&format!("{},", mandates(&json["data"])));
    }
    seen.pop();
    assert_eq!(seen, mandates(&all), "page_size=3 over 7 rows: no repeats, no gaps");
    let (_, _, json) = send(state.clone(), Method::GET, "/api/v1/deputados?page=99&page_size=3").await;
    assert_eq!((json["data"].as_array().expect("empty").len(), json["meta"]["pagination"]["page"].as_u64(), json["meta"]["pagination"]["total_items"].as_i64(), json["meta"]["pagination"]["total_pages"].as_i64()), (0, Some(99), Some(7), Some(3)), "out-of-range page: 200 [] + valid meta.pagination (t2 deferral)");
}

/// §2/FR-29 search semantics (AC3–AC6; bare `%` = malformed, 400 above).
async fn search(state: &AppState) {
    assert_eq!(strs(&data(state, "/api/v1/deputados?q=silva").await, "id"), "1001,1005,1001,1004", "substring across legislatures");
    assert_eq!(strs(&data(state, "/api/v1/deputados?q=cruz").await, "id"), "1002,1004", "q=cruz matches Cruzeiro too (substring, not word)");
    assert_eq!(strs(&data(state, "/api/v1/deputados?q=joao").await, "id"), "1002", "diacritic-insensitive: joao matches João");
    assert_eq!(strs(&data(state, "/api/v1/deputados?q=maria%20de%20lourdes").await, "id"), "1003");
    for q in ["%25", "a_b", "%5C"] {
        empty_list(state, &format!("/api/v1/deputados?q={q}")).await;
    }
}

/// AND-combination (AC5) + filter failure paths (QA list).
async fn filters(state: &AppState) {
    assert_eq!(strs(&data(state, "/api/v1/deputados?legislatura_id=l-17&partido_id=psd&q=silva").await, "id"), "1001");
    assert_eq!(strs(&data(state, "/api/v1/deputados?legislatura_id=l-17&q=silva").await, "id"), "1001,1005", "dropping partido_id adds the party-null mandate");
    empty_list(state, "/api/v1/deputados?legislatura_id=zz-99").await; // filter, not existence check: never 404
    assert_eq!(data(state, "/api/v1/deputados?partido_id=").await.as_array().expect("list").len(), 7, "empty value = absent");
    assert_eq!(data(state, "/api/v1/deputados?q=%20%20").await.as_array().expect("list").len(), 7, "whitespace q = absent, never 500");
}

/// §5.4: most-recent mandate, exact fields, nullability, 404 shape.
async fn detail(state: &AppState) {
    let (status, headers, json) = send(state.clone(), Method::GET, "/api/v1/deputados/9999").await;
    assert_eq!((status, code(&json)), (StatusCode::NOT_FOUND, "not_found"));
    assert!(json["error"].get("details").is_none(), "no details on 404 (§3)");
    assert_eq!(headers[CONTENT_TYPE], content_type::JSON_UTF8, "404 error model (§3)");
    let d = data(state, "/api/v1/deputados/1001").await;
    assert_eq!((d["legislatura_id"].as_str(), d["source_url"].as_str()), (Some("l-17"), Some("https://www.parlamento.pt/DeputadoGP/Paginas/Biografia.aspx?BID=1001")), "most recent mandate; source_url derived from the cad id, not the stated column");
    assert_eq!(key_join(&d), "constituency,id,legislatura_id,name,party,source_url");
    assert_eq!(d["party"]["acronym"], "PSD", "party embed");
    assert_eq!(data(state, "/api/v1/deputados/1002").await["source_url"], "https://www.parlamento.pt/DeputadoGP/Paginas/Biografia.aspx?BID=1002", "source_url is a non-null derived string for every id (§5.4, §1)");
    assert_eq!(data(state, "/api/v1/deputados/1005").await["party"], Value::Null);
}

/// §5.5: order, FR-6 vocabulary + raw_vote rule, 404/200[] split (A3).
async fn votes(state: &AppState) {
    let (status, _, json) = send(state.clone(), Method::GET, "/api/v1/deputados/9999/votos").await;
    assert_eq!((status, code(&json)), (StatusCode::NOT_FOUND, "not_found"), "unknown deputy id");
    empty_list(state, "/api/v1/deputados/1003/votos").await; // known, no ballots: 200 [] (A3)
    let v = data(state, "/api/v1/deputados/1002/votos").await;
    assert_eq!(key_join(&v[0]), "iniciativa_id,iniciativa_title,raw_vote,vote,vote_date");
    assert_eq!(strs(&v, "vote"), "other,favorable,abstention", "vote_date DESC across all mandates");
    assert_eq!((v[0]["raw_vote"].as_str(), v[0]["iniciativa_id"].as_str()), (Some("n/v"), Some("i-2")), "raw_vote only with other (§4)");
    assert_eq!(v[1]["raw_vote"], Value::Null);
    assert_eq!(v[1]["iniciativa_title"], "Projeto de Lei n.º 12/XVII", "denormalized title");
    let (_, _, json) = send(state.clone(), Method::GET, "/api/v1/deputados/1002/votos?page=2&page_size=2").await;
    assert_eq!((json["meta"]["pagination"]["total_pages"].as_i64(), json["data"].as_array().expect("p2").len()), (Some(2), 1));
    assert_eq!(strs(&data(state, "/api/v1/deputados/1001/votos").await, "vote"), "against");
}

async fn live_state() -> Option<AppState> {
    if std::env::var("PTRACK_DB_TESTING").ok().as_deref() != Some("1") {
        eprintln!("skipping live deputados suite (set PTRACK_DB_TESTING=1)");
        return None;
    }
    let admin = sqlx::PgPool::connect("postgres://localhost/postgres").await.expect("admin");
    sqlx::query("DROP DATABASE IF EXISTS ptrack_t3_test WITH (FORCE)").execute(&admin).await.expect("drop");
    sqlx::query("CREATE DATABASE ptrack_t3_test").execute(&admin).await.expect("create");
    admin.close().await;
    let pool = sqlx::PgPool::connect("postgres://localhost/ptrack_t3_test").await.expect("scratch");
    ptrack_backend::db::run_migrations(&pool).await.expect("migrations");
    for sql in FIXTURE { sqlx::query(sql).execute(&pool).await.expect("fixture"); }
    let state = AppState { pool, schema: SchemaState::new() };
    state.schema.set_ready();
    Some(state)
}
