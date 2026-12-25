//! What the island shows while it is a screen.

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// Another window, mirrored live.
    Window { hwnd: isize, title: String },
    /// A web page or a video file.
    Page { url: String, title: String },
}

impl Source {
    pub fn title(&self) -> &str {
        match self {
            Self::Window { title, .. } | Self::Page { title, .. } => title,
        }
    }

    pub fn page(url: String) -> Self {
        // Until the page tells its own title
        let short = url.trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("www.");
        let title = if url.starts_with("file:") { url.rsplit('/').next().unwrap_or(short).replace("%20", " ") } else { short.split('/').next().unwrap_or(short).to_string() };
        Self::Page { url, title }
    }
}
