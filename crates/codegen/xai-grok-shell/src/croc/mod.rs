 //! Croc-owned domain surfaces layered into the existing Grok Build runtime.

#[path = "../job_lifecycle/mod.rs"]
pub mod job_lifecycle;
// Job-store re-export deferred by CROC-021 to the next consumer; CROC-022
// owns the shell-side lifecycle surface and consumes it here.
pub mod job_store {
    pub use xai_grok_config::croc_job_store::*;
}
pub mod project_registry {
    pub use xai_grok_config::croc_project_registry::*;
}

pub mod intent;
pub mod targeting;
