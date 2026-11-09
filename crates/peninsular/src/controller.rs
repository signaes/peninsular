//! Controller trait for RESTful resource routing.

use std::future::Future;

use axum::Router;
use axum::extract::{Extension, Path, State};
use axum::response::Response;
use axum::routing::{delete, get, post, put};

use crate::Error;
use crate::app::{AppState, ControllerContext};
use crate::session::Session;

/// A controller exposes RESTful actions for a resource.
///
/// Implement this trait on a `Clone + Send + Sync + 'static` type and mount it
/// with `Application::resource::<MyController>()`. Actions receive a
/// [`ControllerContext`] instead of raw [`AppState`] so they interact with
/// persistence through repositories.
///
/// Unimplemented actions default to returning [`Error::NotFound`].
pub trait Controller: Clone + Send + Sync + 'static {
    /// Base path for the resource, e.g. `"/posts"`.
    fn base_path() -> &'static str;

    /// List all resources.
    fn index(_ctx: ControllerContext) -> impl Future<Output = Result<Response, Error>> + Send {
        std::future::ready(Err(Error::NotFound))
    }

    /// Show the form for creating a new resource.
    fn new(_ctx: ControllerContext) -> impl Future<Output = Result<Response, Error>> + Send {
        std::future::ready(Err(Error::NotFound))
    }

    /// Create a new resource.
    fn create(_ctx: ControllerContext) -> impl Future<Output = Result<Response, Error>> + Send {
        std::future::ready(Err(Error::NotFound))
    }

    /// Show a single resource.
    fn show(
        _ctx: ControllerContext,
        _id: i64,
    ) -> impl Future<Output = Result<Response, Error>> + Send {
        std::future::ready(Err(Error::NotFound))
    }

    /// Show the form for editing a resource.
    fn edit(
        _ctx: ControllerContext,
        _id: i64,
    ) -> impl Future<Output = Result<Response, Error>> + Send {
        std::future::ready(Err(Error::NotFound))
    }

    /// Update a resource.
    fn update(
        _ctx: ControllerContext,
        _id: i64,
    ) -> impl Future<Output = Result<Response, Error>> + Send {
        std::future::ready(Err(Error::NotFound))
    }

    /// Delete a resource.
    fn destroy(
        _ctx: ControllerContext,
        _id: i64,
    ) -> impl Future<Output = Result<Response, Error>> + Send {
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

async fn index_handler<C: Controller>(
    state: State<AppState>,
    Extension(session): Extension<Session>,
) -> Result<Response, Error> {
    C::index(ControllerContext::new(state.0, session)).await
}

async fn new_handler<C: Controller>(
    state: State<AppState>,
    Extension(session): Extension<Session>,
) -> Result<Response, Error> {
    C::new(ControllerContext::new(state.0, session)).await
}

async fn create_handler<C: Controller>(
    state: State<AppState>,
    Extension(session): Extension<Session>,
) -> Result<Response, Error> {
    C::create(ControllerContext::new(state.0, session)).await
}

async fn show_handler<C: Controller>(
    state: State<AppState>,
    Extension(session): Extension<Session>,
    Path(id): Path<i64>,
) -> Result<Response, Error> {
    C::show(ControllerContext::new(state.0, session), id).await
}

async fn edit_handler<C: Controller>(
    state: State<AppState>,
    Extension(session): Extension<Session>,
    Path(id): Path<i64>,
) -> Result<Response, Error> {
    C::edit(ControllerContext::new(state.0, session), id).await
}

async fn update_handler<C: Controller>(
    state: State<AppState>,
    Extension(session): Extension<Session>,
    Path(id): Path<i64>,
) -> Result<Response, Error> {
    C::update(ControllerContext::new(state.0, session), id).await
}

async fn destroy_handler<C: Controller>(
    state: State<AppState>,
    Extension(session): Extension<Session>,
    Path(id): Path<i64>,
) -> Result<Response, Error> {
    C::destroy(ControllerContext::new(state.0, session), id).await
}
