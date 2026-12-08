use super::{http, Preset};
pub(super) const PROVIDER: Preset = Preset {
    transport: http::bearer,
    catalog: http::models,
    id: "openai",
    name: "OpenAI API",
    base: Some("https://api.openai.com/v1"),
    api: "openai-responses",
    path: "/responses",
};
