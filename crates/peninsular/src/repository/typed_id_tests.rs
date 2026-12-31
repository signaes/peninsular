//! Tests for models whose primary key is a transparent newtype.

use serial_test::serial;

use super::*;
use crate::db::{Database, DbError};

#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(transparent)]
struct AccountId(i64);

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow, peninsular_macros::CrudModel)]
#[table = "accounts"]
struct Account {
    #[primary_key]
    id: AccountId,
    name: String,
}

impl From<AccountId> for FilterValue {
    fn from(id: AccountId) -> Self {
        FilterValue::Integer(id.0)
    }
}

fn temp_db_path(dir: &tempfile::TempDir) -> String {
    format!("sqlite:{}", dir.path().join("test.db").display())
}

async fn accounts_database(dir: &tempfile::TempDir) -> Database {
    let db = Database::connect(&temp_db_path(dir)).await.unwrap();

    let Database::Sqlite(pool) = &db;
    sqlx::query("CREATE TABLE accounts (id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL)")
        .execute(pool)
        .await
        .unwrap();

    db
}

#[tokio::test]
#[serial]
async fn typed_id_repository_supports_crud_count_and_filter() {
    let dir = tempfile::tempdir().unwrap();
    let db = accounts_database(&dir).await;
    let mut repo = SqlxRepository::<Account>::new(&db);

    let mut ada = Account {
        id: AccountId(0),
        name: "Ada".to_string(),
    };
    repo.insert(&mut ada).await.unwrap();
    assert_eq!(ada.id, AccountId(1));

    let mut grace = Account {
        id: AccountId(0),
        name: "Grace".to_string(),
    };
    repo.insert(&mut grace).await.unwrap();
    assert_eq!(grace.id, AccountId(2));
    assert_eq!(repo.count().await.unwrap(), 2);

    let found = repo.find_by_id(AccountId(1)).await.unwrap();
    assert_eq!(found, Some(ada.clone()));

    let filtered = repo
        .find_all(Query::all().filter(Filter::eq("id", grace.id)))
        .await
        .unwrap();
    assert_eq!(filtered.items, vec![grace.clone()]);
    assert_eq!(filtered.total, 1);

    let by_raw_id = repo
        .find_all(Query::all().filter(Filter::eq("id", ada.id.0)))
        .await
        .unwrap();
    assert_eq!(by_raw_id.items, vec![ada.clone()]);

    let updated = Account {
        id: ada.id,
        name: "Ada Lovelace".to_string(),
    };
    repo.update(&updated).await.unwrap();
    assert_eq!(
        repo.find_by_id(ada.id).await.unwrap().unwrap().name,
        "Ada Lovelace"
    );

    repo.delete(&grace).await.unwrap();
    assert!(repo.find_by_id(grace.id).await.unwrap().is_none());
    assert_eq!(repo.count().await.unwrap(), 1);
}

#[tokio::test]
#[serial]
async fn typed_id_single_model_transaction_assigns_id_and_finds() {
    let dir = tempfile::tempdir().unwrap();
    let db = accounts_database(&dir).await;
    let mut repo = SqlxRepository::<Account>::new(&db);

    repo.transaction(|tx| {
        Box::pin(async move {
            let mut account = Account {
                id: AccountId(0),
                name: "Lin".to_string(),
            };
            tx.insert(&mut account).await?;
            assert_eq!(account.id, AccountId(1));

            let found = tx.find_by_id(AccountId(1)).await?;
            assert_eq!(found, Some(account));

            Ok(())
        })
    })
    .await
    .unwrap();

    assert_eq!(repo.count().await.unwrap(), 1);
}

#[tokio::test]
#[serial]
async fn typed_id_repository_rolls_back_failed_transaction() {
    let dir = tempfile::tempdir().unwrap();
    let db = accounts_database(&dir).await;
    let mut repo = SqlxRepository::<Account>::new(&db);

    let result: Result<(), DbError> = repo
        .transaction(|tx| {
            Box::pin(async move {
                let mut account = Account {
                    id: AccountId(0),
                    name: "Rolled back".to_string(),
                };
                tx.insert(&mut account).await?;
                Err(DbError::UnsupportedOperation)
            })
        })
        .await;

    assert!(result.is_err());
    assert_eq!(repo.count().await.unwrap(), 0);
}
