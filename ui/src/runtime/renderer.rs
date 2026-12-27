//! Choose the same graphics backend at startup and on a live switch.

use iced::{Backend, Task, backend};

pub use iced::backend::Error;

/// Leave automatic selection (including any environment override) intact
/// unless the user explicitly asks for software rendering.
pub fn backend(uses_software: bool) -> Backend {
    if uses_software {
        Backend::Software
    } else {
        Backend::default()
    }
}

/// The runtime keeps the previous renderer if the switch fails.
pub fn configure(uses_software: bool) -> Task<Result<(), Error>> {
    backend::configure(backend::Settings {
        backend: backend(uses_software),
        ..backend::Settings::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_explicit_preference_forces_software_rendering() {
        assert_eq!(backend(false), Backend::default());
        assert_eq!(backend(true), Backend::Software);
    }
}
