//! Controller trait for RESTful resource routing.

use std::future::Future;

use axum::Router;
use axum::extract::{Path, State};
use axum::response::Response;
use axum::routing::{delete, get, post, put};

use crate::Error;
use crate::app::AppState;

/// A controller exposes RESTful actions for a resource.
///
/// Implement this trait on a `Clone + Send + Sync + 'static` type and mount it
/// with `Application::resource::<MyController>()`.
///
/// Unimplemented actions default to returning [`Error::NotFound`].
pub trait Controller: Clone + Send + Sync + 'static {
    /// Base path for the resource, e.g. `"/posts"`.
    fn base_path() -> &'static str;

    /// List all resources.
    fn index(_state: AppState) -> impl Future<Output = Result<Response, Error>> + Send {
        std::future::ready(Err(Error::NotFound))
    }

    /// Show the form for creating a new resource.
    fn new(_state: AppState) -> impl Future<Output = Result<Response, Error>> + Send {
        std::future::ready(Err(Error::NotFound))
    }

    /// Create a new resource.
    fn create(_state: AppState) -> impl Future<Output = Result<Response, Error>> + Send {
        std::future::ready(Err(Error::NotFound))
    }

    /// Show a single resource.
    fn show(_state: AppState, _id: i64) -> impl Future<Output = Result<Response, Error>> + Send {
        std::future::ready(Err(Error::NotFound))
    }

    /// Show the form for editing a resource.
    fn edit(_state: AppState, _id: i64) -> impl Future<Output = Result<Response, Error>> + Send {
        std::future::ready(Err(Error::NotFound))
    }

    /// Update a resource.
    fn update(_state: AppState, _id: i64) -> impl Future<Output = Result<Response, Error>> + Send {
        std::future::ready(Err(Error::NotFound))
    }

    /// Delete a resource.
    fn destroy(_state: AppState, _id: i64) -> impl Future<Output = Result<Response, Error>> + Send {
        std::future::ready(Err(Error::NotFound))
    }

    /// Build the Axum router for this controller.
    fn routes(router: Router<AppState>) -> Router<AppState> {
        let base = Self::base_path();

        router
            .route(base, get(index_handler::<Self>))
            .route(&format!("{base}/new"), get(new_handler::<Self>))
            .route(base, post(create_handler::<Self>))
            .route(&format!("{base}/{{id}}"), get(show_handler::<Self>))
            .route(&format!("{base}/{{id}}/edit"), get(edit_handler::<Self>))
            .route(&format!("{base}/{{id}}"), put(update_handler::<Self>))
            .route(&format!("{base}/{{id}}"), delete(destroy_handler::<Self>))
    }
}

async fn index_handler<C: Controller>(state: State<AppState>) -> Result<Response, Error> {
    C::index(state.0).await
}

async fn new_handler<C: Controller>(state: State<AppState>) -> Result<Response, Error> {
    C::new(state.0).await
}

async fn create_handler<C: Controller>(state: State<AppState>) -> Result<Response, Error> {
    C::create(state.0).await
}

async fn show_handler<C: Controller>(
    state: State<AppState>,
    Path(id): Path<i64>,
) -> Result<Response, Error> {
    C::show(state.0, id).await
}

async fn edit_handler<C: Controller>(
    state: State<AppState>,
    Path(id): Path<i64>,
) -> Result<Response, Error> {
    C::edit(state.0, id).await
}

async fn update_handler<C: Controller>(
    state: State<AppState>,
    Path(id): Path<i64>,
) -> Result<Response, Error> {
    C::update(state.0, id).await
}

async fn destroy_handler<C: Controller>(
    state: State<AppState>,
    Path(id): Path<i64>,
) -> Result<Response, Error> {
    C::destroy(state.0, id).await
}
