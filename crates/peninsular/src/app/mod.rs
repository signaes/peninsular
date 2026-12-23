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
    use crate::repository::{Filter, Query, Repository, SqlxRepository};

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
        config.jobs_database_url = format!("sqlite:{}", dir.path().join("jobs.db").display());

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

    #[tokio::test]
    #[serial]
    async fn transaction_context_supports_all_repository_methods() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = context_with_db(&dir).await;
        let db = ctx.db();
        create_tables(&db).await;

        ctx.transaction(async |tx| {
            let mut user = TxUser {
                id: 0,
                name: "Ada".to_string(),
            };
            tx.insert(&mut user).await?;

            let found = tx.find_by_id::<TxUser>(user.id).await?.unwrap();
            assert_eq!(found.name, "Ada");

            let all = tx.find_all::<TxUser>(Query::all()).await?;
            assert_eq!(all.items.len(), 1);

            let page = tx
                .find_all::<TxUser>(Query::paginated(1, 1).filter(Filter::eq("name", "Ada")))
                .await?;
            assert_eq!(page.items.len(), 1);
            assert_eq!(tx.count_with_query::<TxUser>(&Query::all()).await?, 1);
            assert_eq!(tx.count::<TxUser>().await?, 1);

            let updated = TxUser {
                id: user.id,
                name: "Grace".to_string(),
            };
            tx.update(&updated).await?;
            assert_eq!(
                tx.find_by_id::<TxUser>(user.id).await?.unwrap().name,
                "Grace"
            );

            let mut profile = TxProfile {
                id: 0,
                user_id: user.id,
                bio: "Hello".to_string(),
            };
            let mut profile_repo = tx.repository::<TxProfile>();
            profile_repo.insert(&mut profile).await?;
            profile_repo.delete(&profile).await?;
            assert_eq!(profile_repo.count().await?, 0);
            tx.insert(&mut profile).await?;
            tx.delete::<TxProfile>(&profile).await?;
            assert_eq!(tx.count::<TxProfile>().await?, 0);

            Ok(())
        })
        .await
        .unwrap();
    }

    #[tokio::test]
    #[serial]
    async fn context_exposes_config_view_session_i18n_and_csrf() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = context_with_db(&dir).await;
        create_tables(&ctx.db()).await;

        assert_eq!(ctx.config().name, "peninsular_app");
        assert_eq!(ctx.view().root(), dir.path().join("app/views"));
        assert_eq!(ctx.i18n().t("missing"), "missing");
        assert!(ctx.session().get("user_id").is_none());
        assert_eq!(ctx.repository::<TxUser>().count().await.unwrap(), 0);

        let token = ctx.csrf_token();
        assert!(ctx.verify_csrf(&token, &axum::http::Method::POST).is_ok());
        assert!(ctx.verify_csrf("wrong", &axum::http::Method::POST).is_err());
        assert!(ctx.verify_csrf(&token, &axum::http::Method::GET).is_err());
    }

    #[derive(Debug, Clone, serde::Serialize, serde::Deserialize, peninsular_macros::Job)]
    struct TestJob {
        value: i32,
    }

    #[tokio::test]
    #[serial]
    async fn context_enqueues_jobs_on_default_and_named_queues() {
        let dir = tempfile::tempdir().unwrap();
        let ctx = context_with_db(&dir).await;

        let first = ctx.enqueue(TestJob { value: 1 }).await.unwrap();
        let second = ctx.enqueue_on("mail", TestJob { value: 2 }).await.unwrap();

        assert_eq!(first, 1);
        assert_eq!(second, 2);
    }

    #[tokio::test]
    #[serial]
    async fn application_run_rejects_invalid_bind_and_boots_with_valid_bind() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("app/views")).unwrap();
        let mut config = crate::config::Config::load_from(dir.path()).unwrap();
        config.database_url = format!("sqlite:{}", dir.path().join("test.db").display());
        config.jobs_database_url = format!("sqlite:{}", dir.path().join("jobs.db").display());
        config.auto_migrate = false;
        config.bind = "not-an-address".to_string();

        let app = Application::new(config.clone()).await.unwrap();
        let err = app.run().await.unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);

        config.bind = "127.0.0.1:0".to_string();
        let app = Application::new(config).await.unwrap();
        let handle = tokio::spawn(app.run());
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        handle.abort();
        let _ = handle.await;
    }

    #[tokio::test]
    #[serial]
    async fn application_falls_back_when_locale_catalogs_are_invalid() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("app/views")).unwrap();
        std::fs::create_dir_all(dir.path().join("config/locales")).unwrap();
        std::fs::write(dir.path().join("config/locales/en.toml"), "broken = {").unwrap();
        let mut config = crate::config::Config::load_from(dir.path()).unwrap();
        config.database_url = format!("sqlite:{}", dir.path().join("test.db").display());
        config.jobs_database_url = format!("sqlite:{}", dir.path().join("jobs.db").display());
        config.auto_migrate = false;

        let app = Application::new(config).await.unwrap();

        assert_eq!(app.state().i18n.t("missing"), "missing");
    }

    #[tokio::test]
    #[serial]
    async fn context_transaction_returns_unsupported_for_postgres() {
        let dir = tempfile::tempdir().unwrap();
        let mut config = crate::config::Config::load_from(dir.path()).unwrap();
        config.database_url = format!("sqlite:{}", dir.path().join("test.db").display());
        config.jobs_database_url = format!("sqlite:{}", dir.path().join("jobs.db").display());
        let app = Application::new(config).await.unwrap();
        let mut state = app.state();
        state.db = crate::db::Database::Postgres(
            sqlx::postgres::PgPoolOptions::new()
                .connect_lazy("postgres://localhost/test")
                .unwrap(),
        );
        let ctx = ControllerContext::new(state, crate::session::Session::default());

        let result: Result<(), crate::db::DbError> = ctx.transaction(async |_| Ok(())).await;

        assert!(matches!(
            result,
            Err(crate::db::DbError::UnsupportedOperation)
        ));

        let mut state = app.state();
        let pg_jobs = crate::db::Database::Postgres(
            sqlx::postgres::PgPoolOptions::new()
                .connect_lazy("postgres://localhost/test")
                .unwrap(),
        );
        state.jobs_db = pg_jobs;
        let ctx = ControllerContext::new(state, crate::session::Session::default());
        assert!(matches!(
            ctx.enqueue(TestJob { value: 1 }).await,
            Err(crate::Error::Job(_))
        ));
        assert!(matches!(
            ctx.enqueue_on("mail", TestJob { value: 1 }).await,
            Err(crate::Error::Job(_))
        ));
    }
}
