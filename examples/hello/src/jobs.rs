//! Background job registry.

use peninsular::JobRegistry;

/// Build the registry of background jobs for this application.
pub fn registry() -> JobRegistry {
    let mut registry = JobRegistry::new();
    register_all(&mut registry);
    registry
}

fn register_all(_registry: &mut JobRegistry) {}
