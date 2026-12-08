use super::{http, Preset};
pub(super) const PROVIDER: Preset = Preset {
    transport: http::bearer,
    catalog: http::models,
    id: "responses",
    name: "Custom Responses",
    base: None,
    api: "openai-responses",
    path: "/responses",
};
