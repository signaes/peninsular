//! Integration test for models with transparent newtype primary keys.

use peninsular::{Database, Filter, Query, Repository, TestApp};

#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(transparent)]
struct OrderId(i64);

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow, peninsular::CrudModel)]
#[table = "orders"]
struct Order {
    #[primary_key]
    id: OrderId,
    label: String,
}

#[tokio::test]
async fn test_app_repository_round_trip_with_newtype_id() {
    let app = TestApp::new_in(std::env::current_dir().unwrap())
        .await
        .unwrap();

    let Database::Sqlite(pool) = app.db();
    sqlx::query("CREATE TABLE orders (id INTEGER PRIMARY KEY AUTOINCREMENT, label TEXT NOT NULL)")
        .execute(pool)
        .await
        .unwrap();

    app.seed(|repo| {
        Box::pin(async move {
            let mut order = Order {
                id: OrderId(0),
                label: "First".to_string(),
            };
            repo.insert(&mut order).await?;
            assert_eq!(order.id, OrderId(1));
            Ok(())
        })
    })
    .await
    .unwrap();

    let mut repo = app.repository::<Order>();
    let mut second = Order {
        id: OrderId(0),
        label: "Second".to_string(),
    };
    repo.insert(&mut second).await.unwrap();
    assert_eq!(second.id, OrderId(2));

    let found = repo.find_by_id(OrderId(1)).await.unwrap().unwrap();
    assert_eq!(found.label, "First");

    let page = repo
        .find_all(Query::all().filter(Filter::eq("id", OrderId(2).0)))
        .await
        .unwrap();
    assert_eq!(page.items, vec![second.clone()]);

    let updated = Order {
        id: found.id,
        label: "Updated".to_string(),
    };
    repo.update(&updated).await.unwrap();
    assert_eq!(
        repo.find_by_id(OrderId(1)).await.unwrap().unwrap().label,
        "Updated"
    );

    repo.delete(&updated).await.unwrap();
    assert_eq!(repo.count().await.unwrap(), 1);
}
