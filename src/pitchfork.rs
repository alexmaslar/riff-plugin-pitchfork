use extism_pdk::*;
use serde::Deserialize;

/// Result from a Pitchfork scrape attempt.
pub struct PitchforkResult {
    pub source_url: String,
    pub excerpt: Option<String>,
    pub rating: Option<f64>,
    pub reviewer: Option<String>,
    pub review_date: Option<String>,
}

/// Attempt to fetch a Pitchfork review for the given album.
pub fn fetch_review(artist: &str, title: &str) -> Option<PitchforkResult> {
    // Step 1: Search for the album
    let review_url = search_for_review(artist, title)?;

    // Step 2: Fetch the review page
    let req = HttpRequest::new(&review_url).with_header("Accept", "text/html");
    let resp = http::request::<()>(&req, None).ok()?;
    if resp.status_code() != 200 {
        return None;
    }

    let body = String::from_utf8(resp.body().to_vec()).ok()?;
    parse_review_page(&review_url, &body)
}

/// Strip trailing parenthetical suffixes like "(Deluxe Edition)", "(Dolby Atmos)", etc.
fn clean_title(title: &str) -> &str {
    match title.rfind('(') {
        Some(pos) if pos > 0 => title[..pos].trim_end(),
        _ => title,
    }
}

/// Convert a title into a Pitchfork-style URL slug for matching.
/// "good kid, m.A.A.d city" → "good-kid-maad-city"
fn slugify(s: &str) -> String {
    let mut result = String::with_capacity(s.len());
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() {
            result.push(ch.to_ascii_lowercase());
        } else if ch == ' ' || ch == '-' {
            result.push('-');
        }
        // All other characters (periods, commas, etc.) are dropped
    }
    // Collapse consecutive hyphens
    let mut collapsed = String::with_capacity(result.len());
    let mut prev_hyphen = false;
    for ch in result.chars() {
        if ch == '-' {
            if !prev_hyphen {
                collapsed.push('-');
            }
            prev_hyphen = true;
        } else {
            collapsed.push(ch);
            prev_hyphen = false;
        }
    }
    collapsed.trim_matches('-').to_string()
}

/// Search Pitchfork to find the review URL for an album.
/// Tries artist+title first, then falls back to artist-only with slug matching.
fn search_for_review(artist: &str, title: &str) -> Option<String> {
    let cleaned = clean_title(title);
    let title_slug = slugify(cleaned);

    // Try artist+title first (works for most albums)
    let query = format!("{} {}", artist, cleaned);
    if let Some(url) = search_and_match(&query, &title_slug) {
        return Some(url);
    }

    // Fall back to artist-only (Pitchfork search chokes on some album titles)
    search_and_match(artist, &title_slug)
}

/// Search Pitchfork and return the review URL whose slug best matches title_slug.
fn search_and_match(query: &str, title_slug: &str) -> Option<String> {
    let encoded = url_encode(query);
    let search_url = format!("https://pitchfork.com/search/?q={}", encoded);

    let req = HttpRequest::new(&search_url).with_header("Accept", "text/html");
    let resp = http::request::<()>(&req, None).ok()?;
    if resp.status_code() != 200 {
        return None;
    }

    let html = String::from_utf8(resp.body().to_vec()).ok()?;
    let urls = extract_review_urls(&html);

    // Find the URL whose slug contains the title slug
    urls.into_iter().find(|url| {
        // Extract slug part after the numeric prefix: "/reviews/albums/17253-good-kid-maad-city/"
        if let Some(slug_part) = url.split("/reviews/albums/").nth(1) {
            let slug = slug_part.trim_end_matches('/');
            // Strip optional numeric prefix (e.g. "17253-")
            let slug = if let Some(pos) = slug.find('-') {
                if slug[..pos].chars().all(|c| c.is_ascii_digit()) {
                    &slug[pos + 1..]
                } else {
                    slug
                }
            } else {
                slug
            };
            slug.contains(title_slug)
        } else {
            false
        }
    })
}

/// Extract all review album URLs from Pitchfork search HTML.
fn extract_review_urls(html: &str) -> Vec<String> {
    let pattern = "href=\"/reviews/albums/";
    let mut urls = Vec::new();
    let mut search_from = 0;

    loop {
        let Some(pos) = html[search_from..].find(pattern) else {
            break;
        };
        let abs_pos = search_from + pos;
        let path_start = abs_pos + "href=\"".len();
        let Some(end_offset) = html[path_start..].find('"') else {
            break;
        };
        let path_end = path_start + end_offset;
        let path = &html[path_start..path_end];

        if path != "/reviews/albums/" && path.len() > "/reviews/albums/".len() {
            let full_url = format!("https://pitchfork.com{}", path);
            if !urls.contains(&full_url) {
                urls.push(full_url);
            }
        }

        search_from = path_end;
        if search_from >= html.len().saturating_sub(50) {
            break;
        }
    }

    urls
}

/// JSON-LD schema for Pitchfork review pages.
#[derive(Deserialize)]
struct JsonLdReview {
    #[serde(rename = "reviewBody")]
    review_body: Option<String>,
    author: Option<serde_json::Value>,
    #[serde(rename = "datePublished")]
    date_published: Option<String>,
}

/// Parse a Pitchfork review page for rating (from __PRELOADED_STATE__) and
/// review text/author/date (from JSON-LD).
fn parse_review_page(url: &str, html: &str) -> Option<PitchforkResult> {
    // Extract rating from __PRELOADED_STATE__ (e.g., "rating":9.3)
    let rating = extract_rating_from_preloaded(html);

    // Extract review body, author, date from JSON-LD
    let json_ld = extract_json_ld(html);
    let (excerpt, reviewer, review_date) = if let Some(ref ld_str) = json_ld {
        if let Ok(review) = serde_json::from_str::<JsonLdReview>(ld_str) {
            let excerpt = review.review_body;

            let reviewer = review.author.and_then(|a| match a {
                serde_json::Value::Array(arr) => arr
                    .first()
                    .and_then(|v| v.get("name"))
                    .and_then(|n| n.as_str())
                    .map(|s| s.to_string()),
                serde_json::Value::Object(obj) => {
                    obj.get("name").and_then(|n| n.as_str()).map(|s| s.to_string())
                }
                _ => None,
            });

            let review_date = review.date_published;

            (excerpt, reviewer, review_date)
        } else {
            (None, None, None)
        }
    } else {
        (None, None, None)
    };

    // We need at least a rating or excerpt to be useful
    if rating.is_none() && excerpt.is_none() {
        return None;
    }

    Some(PitchforkResult {
        source_url: url.to_string(),
        excerpt,
        rating,
        reviewer,
        review_date,
    })
}

/// Extract the numeric rating from Pitchfork's __PRELOADED_STATE__ JSON.
/// Looks for `"rating":N.N` pattern. The first match with a bare "rating" key
/// (not "ratingValue" or "bestRating") is the Pitchfork score.
fn extract_rating_from_preloaded(html: &str) -> Option<f64> {
    // Find __PRELOADED_STATE__
    let state_marker = "__PRELOADED_STATE__";
    let state_pos = html.find(state_marker)?;
    let state_region = &html[state_pos..];

    // Look for "rating":VALUE pattern (not reviewRating, bestRating, ratingValue, etc.)
    // We need the score from the review data, which appears as "rating":10 or "rating":8.7
    let pattern = "\"rating\":";
    let mut search_from = 0;

    while let Some(pos) = state_region[search_from..].find(pattern) {
        let abs_pos = search_from + pos;
        let value_start = abs_pos + pattern.len();

        // Check what's before "rating" — skip if preceded by another letter (like "bestRating")
        if abs_pos > 0 {
            let before = state_region.as_bytes().get(abs_pos - 1).copied().unwrap_or(b'"');
            if before.is_ascii_alphabetic() {
                search_from = value_start;
                continue;
            }
        }

        // Extract the numeric value
        let rest = &state_region[value_start..];
        let end = rest
            .find(|c: char| !c.is_ascii_digit() && c != '.')
            .unwrap_or(rest.len());
        let num_str = &rest[..end];

        if let Ok(val) = num_str.parse::<f64>() {
            if (0.0..=10.0).contains(&val) {
                return Some(val);
            }
        }

        search_from = value_start;
    }

    None
}

/// Extract the first JSON-LD block that contains a Review from HTML.
fn extract_json_ld(html: &str) -> Option<String> {
    let marker = "application/ld+json";
    let mut search_from = 0;

    loop {
        let tag_pos = html[search_from..].find(marker)?;
        let abs_pos = search_from + tag_pos;

        let content_start = html[abs_pos..].find('>')? + abs_pos + 1;
        let content_end = html[content_start..].find("</script>")? + content_start;
        let json_str = html[content_start..content_end].trim();

        if json_str.contains("\"Review\"") || json_str.contains("\"reviewBody\"") {
            // Handle JSON arrays
            if json_str.starts_with('[') {
                if let Ok(arr) = serde_json::from_str::<Vec<serde_json::Value>>(json_str) {
                    for item in &arr {
                        let s = item.to_string();
                        if s.contains("\"Review\"") || s.contains("\"reviewBody\"") {
                            return Some(s);
                        }
                    }
                }
            }
            return Some(json_str.to_string());
        }

        search_from = content_end;
        if search_from >= html.len().saturating_sub(50) {
            break;
        }
    }

    None
}

/// Simple URL encoding for query parameters.
fn url_encode(s: &str) -> String {
    let mut result = String::with_capacity(s.len() * 3);
    for ch in s.bytes() {
        match ch {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                result.push(ch as char);
            }
            b' ' => result.push('+'),
            _ => {
                result.push('%');
                result.push_str(&format!("{:02X}", ch));
            }
        }
    }
    result
}
