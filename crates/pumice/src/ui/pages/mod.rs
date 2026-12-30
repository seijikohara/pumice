//! The pages of the window.

mod disk;
mod health;
mod history;
mod settings;
mod startup;
mod symptoms;

pub use disk::DiskPage;
pub use health::HealthPage;
pub use history::HistoryPage;
pub use settings::SettingsPage;
pub use startup::StartupPage;
pub use symptoms::SymptomsPage;
