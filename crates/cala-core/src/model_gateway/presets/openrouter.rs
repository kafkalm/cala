use super::{http, Preset};
pub(super) const PROVIDER: Preset = Preset {
    transport: http::bearer,
    catalog: http::models,
    id: "openrouter",
    name: "OpenRouter",
    base: Some("https://openrouter.ai/api/v1"),
    api: "openai-completions",
    path: "/chat/completions",
};
