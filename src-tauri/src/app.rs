use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HealthCheck {
    pub app: String,
    pub rust_core: bool,
}

pub fn health_check() -> HealthCheck {
    HealthCheck {
        app: "Seren".to_string(),
        rust_core: true,
    }
}
