use super::*;
use crate::queries::events::Cursor;

pub(super) async fn events(
    State(app): State<Arc<App>>,
    Query(cursor): Query<Cursor>,
) -> Result<Response, ApiError> {
    // Validate large raw tool payloads outside both SQLite and the async worker.
    Ok(report(app, move |db| {
        Ok(Json(db.event_page(cursor)?).into_response())
    })
    .await?)
}
