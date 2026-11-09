//! Background job registry.

use peninsular::JobRegistry;

/// Build the registry of background jobs for this application.
pub fn registry() -> JobRegistry {
    JobRegistry::new()
}
