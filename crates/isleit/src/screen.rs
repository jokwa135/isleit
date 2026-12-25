//! What the Screen section shows.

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

/// An app on the Screen section's home: name, address and tile color.
pub const APPS: [(&str, &str, [f32; 3]); 10] = [
    ("YouTube", "https://www.youtube.com/", [0.90, 0.13, 0.13]),
    ("Netflix", "https://www.netflix.com/", [0.70, 0.04, 0.08]),
    ("TikTok", "https://www.tiktok.com/", [0.08, 0.62, 0.62]),
    ("Twitch", "https://www.twitch.tv/", [0.48, 0.27, 0.90]),
    ("Spotify", "https://open.spotify.com/", [0.09, 0.62, 0.30]),
    ("Prime", "https://www.primevideo.com/", [0.07, 0.42, 0.80]),
    ("Disney+", "https://www.disneyplus.com/", [0.12, 0.19, 0.55]),
    ("Instagram", "https://www.instagram.com/", [0.80, 0.22, 0.48]),
    ("Reddit", "https://www.reddit.com/", [0.90, 0.32, 0.08]),
    ("X", "https://x.com/", [0.24, 0.25, 0.28]),
];

/// Short name for a pinned page, such as "Github" for github.com.
pub fn site_name(url: &str) -> String {
    let host = url.split("://").last().unwrap_or(url).split(['/', '?', '#']).next().unwrap_or(url);
    let host = host.trim_start_matches("www.");
    let name = host.rsplit_once('.').map_or(host, |(n, _)| n);
    let mut letters = name.chars();
    letters.next().map(|f| f.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    #[test]
    fn pinned_pages_get_short_names() {
        assert_eq!(super::site_name("https://www.github.com/a/b?c=1"), "Github");
        assert_eq!(super::site_name("https://mail.google.com"), "Mail.google");
        assert_eq!(super::site_name("http://localhost:3000/"), "Localhost:3000");
    }
}
