mod pitchfork;

use extism_pdk::*;
use serde::{Deserialize, Serialize};

// --- Shared types matching riff-core EditorialResult/EditorialReview ---

#[derive(Serialize)]
struct EditorialResult {
    reviews: Vec<EditorialReview>,
}

#[derive(Serialize)]
struct EditorialReview {
    source: String,
    source_url: String,
    excerpt: Option<String>,
    rating: Option<f64>,
    rating_count: Option<u32>,
    reviewer: Option<String>,
    review_date: Option<String>,
}

#[derive(Deserialize)]
#[allow(dead_code)]
struct AlbumReviewInput {
    title: String,
    artist: String,
    #[serde(default)]
    year: Option<i32>,
}

// --- Exported WASM functions ---

#[plugin_fn]
pub fn riff_health_check(_input: String) -> FnResult<String> {
    Ok("ok".to_string())
}

#[plugin_fn]
pub fn riff_get_album_reviews(input: String) -> FnResult<String> {
    let params: AlbumReviewInput = serde_json::from_str(&input)?;
    let mut reviews = Vec::new();

    // Fetch from Pitchfork
    if let Some(pf) = pitchfork::fetch_review(&params.artist, &params.title) {
        reviews.push(EditorialReview {
            source: "pitchfork".to_string(),
            source_url: pf.source_url,
            excerpt: pf.excerpt,
            rating: pf.rating,
            rating_count: None,
            reviewer: pf.reviewer,
            review_date: pf.review_date,
        });
    }

    let result = EditorialResult { reviews };
    let output = serde_json::to_string(&result)?;
    Ok(output)
}
