//! t4 integration suite for contract §5.6–§5.8 (+ §5.9 catalogs) over
//! `api::root_router`: hermetic validation/FR-3 half (unreachable DSN, green
//! without PG, NFR-13) plus a `PTRACK_DB_TESTING=1`-gated live half on a
//! scratch DB — A3/A4 proof via fixture-inserted `ballots` rows (never t5/t6 data).

use axum::body::Body;
use axum::http::{HeaderMap, Method, Request, StatusCode, header::CONTENT_TYPE};
use ptrack_backend::api::{content_type, envelope};
use ptrack_backend::state::{AppState, SchemaState};
use serde_json::{Value, json};
use tower::ServiceExt;
async fn send(state: AppState, uri: &str) -> (StatusCode, HeaderMap, Value) {
    let response = ptrack_backend::api::root_router(state).oneshot(Request::builder().uri(uri).body(Body::empty()).expect("request")).await.expect("service");
    let (status, headers) = (response.status(), response.headers().clone());
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.expect("body");
    (status, headers, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

async fn data(state: &AppState, uri: &str) -> Value {
    let (status, _, json) = send(state.clone(), uri).await;
    assert_eq!(status, StatusCode::OK, "{uri}");
    envelope::assert_envelope(&json);
    json["data"].clone()
}

async fn empty_list(state: &AppState, uri: &str) {
    let (_, _, json) = send(state.clone(), uri).await;
    envelope::assert_envelope(&json);
    assert_eq!(json["data"], json!([]), "{uri}");
}

fn code(json: &Value) -> &str {
    json["error"]["code"].as_str().unwrap_or("<missing>")
}

fn key_join(row: &Value) -> String {
    row.as_object().expect("row object").keys().cloned().collect::<Vec<_>>().join(",")
}

fn strs(data: &Value, key: &str) -> String {
    data.as_array().expect("list").iter().map(|r| r[key].as_str().expect(key).to_owned()).collect::<Vec<_>>().join(",")
}

// ---- hermetic: validation + FR-3 mapping, no DB required ----
#[tokio::test]
async fn bad_pagination_and_malformed_escapes_are_400_before_any_db_call() {
    let s = AppState::test_state_ready(); // unreachable pool: a 400 proves validation-first
    for (query, field) in [("page_size=101", "page_size"), ("page=0", "page"), ("q=a%ZZb", "q"), ("q=%", "q")] {
        let (status, _, json) = send(s.clone(), &format!("/api/v1/iniciativas?{query}")).await;
        assert_eq!((status, code(&json)), (StatusCode::BAD_REQUEST, "invalid_parameter"), "{query}");
        assert_eq!(json["error"]["details"][0]["field"], field, "{query}");
    }
    assert_eq!(send(s, "/api/v1/iniciativas?q=%25").await.0, StatusCode::SERVICE_UNAVAILABLE, "well-formed escapes are valid input");
}
#[tokio::test]
async fn t4_mounts_answer_503_fr3_json_when_db_is_down() {
    for uri in ["/api/v1/iniciativas", "/api/v1/iniciativas/1", "/api/v1/iniciativas/1/votos"] {
        let (status, headers, json) = send(AppState::test_state_ready(), uri).await;
        assert_eq!((status, code(&json)), (StatusCode::SERVICE_UNAVAILABLE, "service_unavailable"), "{uri}");
        assert!(json["error"].get("details").is_none(), "no details on 503 (§3)");
        assert_eq!(headers[CONTENT_TYPE], content_type::JSON_UTF8, "{uri}");
    }
    let response = ptrack_backend::api::root_router(AppState::test_state_ready())
        .oneshot(Request::builder().method(Method::POST).uri("/api/v1/iniciativas").body(Body::empty()).expect("request")).await.expect("service");
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.expect("body");
    assert_eq!((status, code(&serde_json::from_slice::<Value>(&bytes).expect("json"))), (StatusCode::METHOD_NOT_ALLOWED, "invalid_parameter"), "405 pattern (QA-accepted)");
}

// ---- live DB: fixture-backed acceptance (gated, skipped without PG) ----
const FIXTURE: &[&str] = &[
    "INSERT INTO legislatures VALUES ('l-17',17,'2025-06-05',NULL), ('l-16',16,'2023-04-12','2025-06-04')",
    "INSERT INTO parties VALUES ('psd','PSD','Partido Social Democrata'), ('ps','PS','Partido Socialista'), ('cdu','CDU','Coligação Democrática Unitária')",
    "INSERT INTO deputies (id,name,name_norm,source_url) VALUES ('1001','Ana Silva','ana silva','https://x/1001'), ('1002','Beatriz Costa','beatriz costa',NULL), ('1003','Carlos Nunes','carlos nunes',NULL), ('1004','Ana Duarte','ana duarte',NULL)",
    "INSERT INTO mandates VALUES ('1001','l-17','psd','Lisboa'), ('1002','l-17','ps','Porto'), ('1003','l-17','cdu','Setúbal'), ('1004','l-17','psd','Faro')",
    "INSERT INTO initiatives (id,legislature_id,title,title_norm,number,number_norm,tipo,estado,last_event_date,source_url) VALUES ('i-1','l-17','Projeto de Lei n.º 12/XVII','projeto de lei n.º 12/xvii','12/XVII','12/xvii','Projeto de Lei','Em votação','2026-03-10','https://parlamento.pt/i-1'), ('i-2','l-17','Resolução sobre a Unanimidade','resolucao sobre a unanimidade',NULL,NULL,'Resolução',NULL,'2026-04-02',NULL), ('i-3','l-16','Lei de Autorização Legislativa','lei de autorizacao legislativa','88/XVI','88/xvi','Proposta de Lei','Promulgada','2024-01-20','https://parlamento.pt/i-3'), ('i-4','l-17','Criação da Zona Única de Leitura','criacao da zona unica de leitura',NULL,NULL,'Veto','Arquivada','2026-01-05',NULL), ('i-5','l-17','Moção sem Atividade','mocao sem atividade',NULL,NULL,'Moção',NULL,NULL,NULL), ('i-6','l-16','Resolução Anterior','resolucao anterior',NULL,NULL,'Resolução','Arquivada','2024-01-20',NULL)",
    "INSERT INTO author (initiative_id,position,name,party_acronym) VALUES ('i-1',0,'Ana Silva','PSD'), ('i-1',1,'Carlos Nunes',NULL), ('i-3',0,'Maria Antiga','PS')",
    "INSERT INTO initiative_events (id,initiative_id,event_date,tipo,descricao,ordinal) VALUES ('e-1','i-1','2026-01-15','Submissão na Mesa','Entregue na Mesa',0), ('e-2','i-1','2026-03-10','Votação plenária','Aprovado por unanimidade.',1), ('e-3','i-2',NULL,'Publicação',NULL,0), ('e-4','i-2','2026-04-02','Discussão na especialidade','Em apreciação',1)",
    "INSERT INTO roll_calls (id,initiative_id,legislature_id,vote_date) VALUES ('v-1','i-1','l-17','2026-03-10'), ('v-2','i-1','l-17','2026-03-05'), ('v-3','i-3','l-16','2024-01-20'), ('v-4','i-4','l-17','2026-01-05'), ('v-5','i-6','l-16','2024-01-12'), ('v-6','i-6','l-16','2024-01-15')",
    "INSERT INTO ballots (roll_call_id,deputy_id,vote,raw_vote,party_acronym,vote_source) VALUES ('v-1','1001','favorable',NULL,'PSD','roll_call'), ('v-1','1002','against',NULL,'PS','roll_call'), ('v-1','1003','other','«Abstencão»',NULL,'roll_call'), ('v-1','1004','absent',NULL,'CDU','roll_call'), ('v-2','1001','abstention',NULL,'PSD','roll_call'), ('v-4','1002','against',NULL,'PS','recorded_divergence'), ('v-4','1003','favorable',NULL,'PCP','recorded_divergence'), ('v-4','1004','abstention',NULL,'PSD','recorded_divergence'), ('v-5','1001','favorable',NULL,'PSD','roll_call'), ('v-5','1002','favorable',NULL,'PS','roll_call'), ('v-5','1003','against',NULL,'CDU','roll_call'), ('v-6','1002','abstention',NULL,'PS','recorded_divergence'), ('v-6','1004','against',NULL,'PSD','recorded_divergence')",
    "INSERT INTO ingestion_freshness VALUES ('iniciativas','l-17','2026-11-20T03:12:44Z','https://parlamento.pt/Cidadania/Paginas/DadosAbertos.aspx',4), ('iniciativas','l-16','2025-01-01T00:00:00Z','https://parlamento.pt/Cidadania/Paginas/DadosAbertos.aspx',2)",
];

#[tokio::test]
async fn live_initiatives_suite() {
    let Some(state) = live_state().await else { return };
    list_fields_and_order(&state).await;
    search(&state).await;
    filters_and_pages(&state).await;
    detail(&state).await;
    votos(&state).await;
    catalogs(&state).await;
}

/// AC1/AC2: fields, decision-2 order, `id DESC` tie-break, authors, freshness.
async fn list_fields_and_order(state: &AppState) {
    let all = data(state, "/api/v1/iniciativas").await;
    assert_eq!(key_join(&all[0]), "authors,estado,id,last_event_date,legislatura_id,source_url,tipo,title");
    assert_eq!(strs(&all, "id"), "i-2,i-1,i-4,i-5,i-6,i-3", "number DESC, last_event DESC NULLS LAST, id DESC");
    assert_eq!(key_join(&all[1]["authors"][0]), "name,party_acronym", "author object fields (§5.6)");
    assert_eq!((all[0]["authors"].as_array().expect("a").len(), all[1]["authors"][1]["party_acronym"].clone()), (0, Value::Null), "authors [] present; null party_acronym (§5.6)");
    let (_, _, json) = send(state.clone(), "/api/v1/iniciativas").await;
    assert_eq!(json["meta"]["attribution"]["data_as_of"], "2026-11-20T03:12:44Z", "global MAX freshness (§7.3)");
    assert_eq!(json["meta"]["pagination"]["total_items"].as_i64(), Some(6));
    assert_eq!(all[3]["last_event_date"], Value::Null, "NULLS LAST serializes null, never 500");
}

/// AC3: q over title AND number, diacritics, escaped wildcards.
async fn search(state: &AppState) {
    assert_eq!(strs(&data(state, "/api/v1/iniciativas?q=12%2Fxvii").await, "id"), "i-1", "number search: 12/XVII");
    assert_eq!(strs(&data(state, "/api/v1/iniciativas?q=12").await, "id"), "i-1", "partial number");
    assert_eq!(strs(&data(state, "/api/v1/iniciativas?q=unanimidade").await, "id"), "i-2", "title hit");
    assert_eq!(strs(&data(state, "/api/v1/iniciativas?q=ZONA%20UNICA").await, "id"), "i-4", "diacritic-free matches accented title");
    empty_list(state, "/api/v1/iniciativas?q=%25").await;
    empty_list(state, "/api/v1/iniciativas?q=%5C").await;
    empty_list(state, "/api/v1/iniciativas?q=a_b").await;
}

/// AND-combination, unknown-value filters (200 [] never 404), pages.
async fn filters_and_pages(state: &AppState) {
    assert_eq!(strs(&data(state, "/api/v1/iniciativas?q=lei&legislatura_id=l-17&tipo=Projeto%20de%20Lei&estado=Em%20vota%C3%A7%C3%A3o").await, "id"), "i-1", "q AND tipo AND estado AND legislatura");
    assert_eq!(strs(&data(state, "/api/v1/iniciativas?legislatura_id=l-16").await, "id"), "i-6,i-3", "historical filter only");
    assert_eq!(strs(&data(state, "/api/v1/iniciativas?q=lei").await, "id"), "i-1,i-4,i-3", "multi-page match set (3 rows)");
    let mut seen = String::new();
    for page in 1..=3 {
        let (_, _, json) = send(state.clone(), &format!("/api/v1/iniciativas?q=lei&page={page}&page_size=1")).await;
        assert_eq!(json["meta"]["pagination"]["total_items"].as_i64(), Some(3), "page {page}");
        seen.push_str(&strs(&json["data"], "id").replace(',', ""));
        seen.push(',');
    }
    assert_eq!(seen.trim_end_matches(','), "i-1,i-4,i-3", "pages disjoint and complete");
    empty_list(state, "/api/v1/iniciativas?tipo=%25").await;
    empty_list(state, "/api/v1/iniciativas?estado=nada&legislatura_id=zz-9").await;
    let (_, _, json) = send(state.clone(), "/api/v1/iniciativas?page=99999").await;
    assert_eq!((json["data"].as_array().expect("empty").len(), json["meta"]["pagination"]["page"].as_u64(), json["meta"]["pagination"]["total_items"].as_i64(), json["meta"]["pagination"]["total_pages"].as_i64()), (0, Some(99999), Some(6), Some(1)), "out-of-range: 200 [] + valid meta.pagination");
}

/// AC1/AC6/§5.7: fields, chronological events, votes_summary null rule.
async fn detail(state: &AppState) {    let (status, _, json) = send(state.clone(), "/api/v1/iniciativas/nope").await;
    assert_eq!((status, code(&json)), (StatusCode::NOT_FOUND, "not_found"));
    let d = data(state, "/api/v1/iniciativas/i-1").await;
    assert_eq!(key_join(&d), "authors,estado,events,id,last_event_date,legislatura_id,source_url,tipo,title,votes_summary");
    assert_eq!(strs(&d["events"], "tipo"), "Submissão na Mesa,Votação plenária", "date ASC");
    assert_eq!(key_join(&d["events"][0]), "date,descricao,tipo");
    assert_eq!(d["votes_summary"], json!({"favorable":1,"against":1,"abstention":1,"absent":1,"other":1}), "AC6: equals the FR-6 grouping of the initiative's vote_source='roll_call' rows (A4 §6)");
    let (_, _, json) = send(state.clone(), "/api/v1/iniciativas/i-1").await; assert!(json["meta"].get("pagination").is_none(), "no pagination on §5.7");
    let d2 = data(state, "/api/v1/iniciativas/i-2").await;
    assert_eq!((strs(&d2["events"], "tipo"), d2["events"][1]["date"].clone(), d2["events"][1]["descricao"].clone(), d2["votes_summary"].clone()), ("Discussão na especialidade,Publicação".to_owned(), Value::Null, Value::Null, Value::Null), "dated events first (ASC NULLS LAST default), null date/descricao serialized as null; votes_summary null (A3)");
    assert_eq!(data(state, "/api/v1/iniciativas/i-5").await["authors"], json!([]), "authors key present as []");
    assert_eq!((data(state, "/api/v1/iniciativas/i-3").await["votes_summary"].clone(), data(state, "/api/v1/iniciativas/i-4").await["votes_summary"].clone(), data(state, "/api/v1/iniciativas/i-6").await["votes_summary"].clone()), (Value::Null, Value::Null, json!({"favorable":2,"against":1,"abstention":0,"absent":0,"other":0})), "A3: a roll_call without stated ballots → null; A4 §6/decision 13: divergence-only ballots also null (a 3-diverger partial must not read like a plenary tally), and a mixed initiative's tally is the FR-6 grouping of its vote_source='roll_call' rows only — member_count is never summed in");
    for id in ["i-2", "i-3", "i-4"] { assert!(key_join(&data(state, &format!("/api/v1/iniciativas/{id}")).await).contains("votes_summary"), "§5.7 (t4b): a null summary is a present wire key, never an absent field ({id})"); } }

/// AC4 + §5.8: name order, party nullable, other+raw_vote, 404/200[], pages.
async fn votos(state: &AppState) {
    let (status, _, json) = send(state.clone(), "/api/v1/iniciativas/nope/votos").await;
    assert_eq!((status, code(&json)), (StatusCode::NOT_FOUND, "not_found"));
    empty_list(state, "/api/v1/iniciativas/i-3/votos").await; // roll_call, no ballots: 200 [] (A3)
    assert_eq!((strs(&data(state, "/api/v1/iniciativas/i-4/votos").await, "vote"), strs(&data(state, "/api/v1/iniciativas/i-6/votos").await, "vote")), ("abstention,against,favorable".to_owned(), "against,favorable,abstention,favorable,against".to_owned()), "A4 §6: §5.8 still lists the recorded individuals — 3 divergers whose roll call publishes no summary, and a mixed roll call lists every stated ballot (only the tally is gated)");
    let v = data(state, "/api/v1/iniciativas/i-1/votos").await;
    assert_eq!(key_join(&v[0]), "deputado_id,deputado_name,party_acronym,raw_vote,vote,vote_date");
    assert_eq!(strs(&v, "deputado_name"), "Ana Duarte,Ana Silva,Ana Silva,Beatriz Costa,Carlos Nunes", "name ASC, vote_date DESC tie-break");
    assert_eq!(strs(&v, "vote"), "absent,favorable,abstention,against,other");
    assert_eq!((v[4]["raw_vote"].as_str(), v[4]["party_acronym"].clone()), (Some("«Abstencão»"), Value::Null), "raw_vote only with other (§4); party null (§5.8)");
    assert_eq!(v[0]["raw_vote"], Value::Null);
    assert_eq!(v[0]["vote_date"], "2026-03-10", "vote_date always present (NOT NULL schema)");
    let (_, _, json) = send(state.clone(), "/api/v1/iniciativas/i-1/votos?page=2&page_size=2").await;
    assert_eq!((json["meta"]["pagination"]["total_items"].as_i64(), json["meta"]["pagination"]["total_pages"].as_i64(), strs(&json["data"], "vote")), (Some(5), Some(3), "abstention,against".to_owned()), "§5.8 pagination");
}

/// AC5: /meta catalogs = exact distinct fixture values; additive growth.
async fn catalogs(state: &AppState) {    let m = data(state, "/api/v1/meta").await;
    assert_eq!(m["filters"]["iniciativas"]["tipo"], json!(["Moção", "Projeto de Lei", "Proposta de Lei", "Resolução", "Veto"]));
    assert_eq!(m["filters"]["iniciativas"]["estado"], json!(["Arquivada","Em votação","Promulgada"]));
    assert_eq!(m["filters"]["iniciativas_searchable_fields"], json!(["title","number"]));
    assert_eq!(m["datasets"][0]["name"], "iniciativas");
    assert_eq!(m["datasets"][0]["last_updated"], "2026-11-20T03:12:44Z", "per-dataset MAX (§5.9, FR-31)");
    let pool = &state.pool;
    sqlx::query("INSERT INTO initiatives (id,legislature_id,title,title_norm,tipo,estado) VALUES ('i-9','l-16','Simulada Backfill','simulada backfill','Proposta de Resolução','Caducada')").execute(pool).await.expect("seed");
    let m2 = data(state, "/api/v1/meta").await;
    assert_eq!(m2["filters"]["iniciativas"]["estado"], json!(["Arquivada","Caducada","Em votação","Promulgada"]), "catalog grows without code change (AC5)");
    assert_eq!(m2["filters"]["iniciativas"]["tipo"].as_array().expect("t").len(), 6);
}

async fn live_state() -> Option<AppState> {
    if std::env::var("PTRACK_DB_TESTING").ok().as_deref() != Some("1") {
        eprintln!("skipping live iniciativas suite (set PTRACK_DB_TESTING=1)");
        return None;
    }
    let admin = sqlx::PgPool::connect("postgres://localhost/postgres").await.expect("admin");
    sqlx::query("DROP DATABASE IF EXISTS ptrack_t4_test WITH (FORCE)").execute(&admin).await.expect("drop");
    sqlx::query("CREATE DATABASE ptrack_t4_test").execute(&admin).await.expect("create");
    admin.close().await;
    let pool = sqlx::PgPool::connect("postgres://localhost/ptrack_t4_test").await.expect("scratch");
    ptrack_backend::db::run_migrations(&pool).await.expect("migrations"); // 0051 (t5) provides ballots.vote_source
    for sql in FIXTURE { sqlx::query(sql).execute(&pool).await.expect("fixture"); }
    let state = AppState { pool, schema: SchemaState::new() };
    state.schema.set_ready();
    Some(state)
}
