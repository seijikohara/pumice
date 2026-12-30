//! The documents that support the catalogs of this crate.

/// A document that proves a statement of a catalog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Source {
    /// The name, such as "man mdutil" or the title of an article.
    pub title: &'static str,
    /// The address of the document. The manual pages of macOS have none.
    pub url: Option<&'static str>,
}

/// Describes a manual page or another part of macOS.
pub(crate) const fn local(title: &'static str) -> Source {
    Source { title, url: None }
}

/// Describes a document on the web.
pub(crate) const fn web(title: &'static str, url: &'static str) -> Source {
    Source {
        title,
        url: Some(url),
    }
}
