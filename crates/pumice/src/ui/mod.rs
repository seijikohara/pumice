//! The window and its parts.

mod commands;
mod dialogs;
mod elements;
mod notices;
mod pages;
mod palette;
pub mod shell;
mod sidebar;
mod system;
#[cfg(test)]
mod tests;
mod title_bar;

pub use shell::Shell;
