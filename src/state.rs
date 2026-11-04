/// Application state shared by all handlers.
#[derive(Clone)]
pub struct AppState {
    pub pool: sqlx::PgPool,
}
