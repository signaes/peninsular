//! Application builder and shared state.

mod application;
mod context;
mod method_override;
mod state;

pub use application::Application;
pub use context::ControllerContext;
pub use state::AppState;

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::{Request, StatusCode};
    use serial_test::serial;
    use tower::ServiceExt;

    use super::*;
    use crate::controller::Controller;
    use crate::repository::{Repository, SqlxRepository};

    #[derive(Clone)]
    struct ThingsController;

    impl Controller for ThingsController {
        fn base_path() -> &'static str {
            "/things"
        }
    }

    #[tokio::test]
    async fn boots_and_serves_controller_routes() {
        let root = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(root.path().join("app/views")).unwrap();

        let mut config = crate::config::Config::load_from(root.path()).unwrap();
        config.database_url = format!("sqlite:{}", root.path().join("test.db").display());

        let app = Application::new(config)
            .await
            .unwrap()
            .resource::<ThingsController>();
        let router = app.router();
        let request = Request::builder()
            .uri("/things")
            .body(Body::empty())
            .unwrap();

        let response = router.oneshot(request).await.unwrap();

        assert_eq!(response.status(), StatusCode::NOT_FOUND);
    }

    #[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow, crate::CrudModel)]
    #[table = "users"]
    struct TxUser {
        #[primary_key]
        id: i64,
        name: String,
    }

    #[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow, crate::CrudModel)]
    #[table = "profiles"]
    struct TxProfile {
        #[primary_key]
        id: i64,
        user_id: i64,
        bio: String,
    }

    async fn context_with_db(dir: &tempfile::TempDir) -> ControllerContext {
        let mut config = crate::config::Config::load_from(dir.path()).unwrap();
        config.database_url = format!("sqlite:{}", dir.path().join("test.db").display());

        let app = Application::new(config).await.unwrap();
        ControllerContext::new(app.state(), crate::session::Session::default())
    }

    async fn create_tables(db: &crate::db::Database) {
        let crate::db::Database::Sqlite(pool) = db else {
            panic!("expected sqlite database");
        };

        sqlx::query(
            "CREATE TABLE users (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL);
             CREATE TABLE profiles (id INTEGER PRIMARY KEY AUTOINCREMENT, user_id INTEGER NOT NULL, bio TEXT NOT NULL);",
        )
        .execute(pool)
        .await
        .unwrap();
    }

    #[tokio::test]
    #[serial]
    async fn transaction_commits_both_models_on_ok() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = context_with_db(&dir).await;
        let db = ctx.db();
        create_tables(&db).await;

        let user_id: i64 = ctx
            .transaction(async |tx| {
                let mut user = TxUser {
                    id: 0,
                    name: "Ada".to_string(),
                };
                tx.insert(&mut user).await?;

                let mut profile = TxProfile {
                    id: 0,
                    user_id: user.id,
                    bio: "Hello".to_string(),
                };
                tx.insert(&mut profile).await?;

                Ok(user.id)
            })
            .await
            .unwrap();

        assert_eq!(user_id, 1);

        let mut users = SqlxRepository::<TxUser>::new(&db);
        let mut profiles = SqlxRepository::<TxProfile>::new(&db);
        assert_eq!(users.count().await.unwrap(), 1);
        assert_eq!(profiles.count().await.unwrap(), 1);
    }

    #[tokio::test]
    #[serial]
    async fn transaction_rolls_back_both_models_on_err() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = context_with_db(&dir).await;
        let db = ctx.db();
        create_tables(&db).await;

        let result: Result<(), crate::db::DbError> = ctx
            .transaction(async |tx| {
                let mut user = TxUser {
                    id: 0,
                    name: "Ada".to_string(),
                };
                tx.insert(&mut user).await?;

                let mut profile = TxProfile {
                    id: 0,
                    user_id: user.id,
                    bio: "Hello".to_string(),
                };
                tx.insert(&mut profile).await?;

                Err(crate::db::DbError::UnsupportedOperation)
            })
            .await;

        assert!(result.is_err());

        let mut users = SqlxRepository::<TxUser>::new(&db);
        let mut profiles = SqlxRepository::<TxProfile>::new(&db);
        assert_eq!(users.count().await.unwrap(), 0);
        assert_eq!(profiles.count().await.unwrap(), 0);
    }
}
