//! Format selection and sorting logic (placeholder for Phase 3).

use crate::types::Format;

pub fn select_best_formats(formats: &[Format], _extract_audio: bool) -> (Format, Option<Format>) {
    // Simplified: find best video-only + best audio-only
    let mut best_video: Option<&Format> = None;
    let mut best_audio: Option<&Format> = None;
    let mut best_video_score = -1;
    let mut best_audio_score = -1;

    for fmt in formats {
        let has_video = fmt.vcodec.as_ref().map(|v| v != "none").unwrap_or(false);
        let has_audio = fmt.acodec.as_ref().map(|a| a != "none").unwrap_or(false);

        if has_video && !has_audio {
            let score = fmt.quality;
            if score > best_video_score {
                best_video_score = score;
                best_video = Some(fmt);
            }
        } else if has_audio && !has_video {
            let score = fmt.tbr.unwrap_or(0.0) as i32;
            if score > best_audio_score {
                best_audio_score = score;
                best_audio = Some(fmt);
            }
        }
    }

    let video = best_video.cloned().expect("No video-only format found");
    let audio = best_audio.cloned();

    (video, audio)
}