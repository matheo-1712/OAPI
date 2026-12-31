//! Yearly results of a member in the Pokémon games of the Discord bot.

use crate::models::retrospective::{
    GuessYear, SilhouetteYear, StoredGuess, StoredScore, StoredSilhouette,
};

fn average(values: &[f64]) -> Option<f64> {
    (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64)
}

/// Positive counter, or `None` when it is absent or unusable.
fn positive(value: Option<f64>) -> Option<f64> {
    value.filter(|value| value.is_finite() && *value > 0.0)
}

pub fn guess_year(rows: &[StoredGuess]) -> GuessYear {
    let found: Vec<_> = rows
        .iter()
        .filter(|row| {
            row.success_at
                .as_deref()
                .is_some_and(|date| !date.trim().is_empty())
        })
        .collect();
    let tries: Vec<_> = found
        .iter()
        .filter_map(|row| positive(row.nb_try))
        .collect();
    // The first one wins a tie.
    let best = found
        .iter()
        .filter_map(|row| Some((row.pokemon_name.clone()?, positive(row.nb_try)?)))
        .filter(|(name, _)| !name.trim().is_empty())
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(name, tries)| (name, tries as i64));
    GuessYear {
        played: rows.len(),
        found: found.len(),
        average_tries: average(&tries),
        best,
    }
}

/// `best` holds the game ID: the caller replaces it with the Pokémon.
pub fn silhouette_year(hosted: &[StoredSilhouette], scores: &[StoredScore]) -> SilhouetteYear {
    let times: Vec<_> = scores
        .iter()
        .filter_map(|score| positive(score.elapsed_ms))
        .collect();
    SilhouetteYear {
        found: scores.len(),
        first_places: scores
            .iter()
            .filter(|score| score.rank == Some(1.0))
            .count(),
        average_ms: average(&times),
        best: scores
            .iter()
            .filter_map(|score| Some((score.game.clone(), positive(score.elapsed_ms)?)))
            .min_by(|a, b| a.1.total_cmp(&b.1)),
        hosted: hosted.len(),
        hosted_found: hosted
            .iter()
            .filter(|game| game.found == Some(true))
            .count(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{from_value, json};

    #[test]
    fn guesses_only_average_the_pokemon_found() {
        let rows: Vec<StoredGuess> = from_value(json!([
            {"success_at":"2026-03-01 10:00:00.000Z","nb_try":6,"pokemon_name":"Luxray"},
            {"success_at":"2026-03-02 10:00:00.000Z","nb_try":2,"pokemon_name":"Moustillon"},
            {"success_at":"2026-03-03 10:00:00.000Z","nb_try":0,"pokemon_name":"Inconnu"},
            {"success_at":"","nb_try":1,"pokemon_name":"Raté","is_expired":true},
            {"success_at":null,"nb_try":null,"pokemon_name":null}
        ]))
        .unwrap();
        let year = guess_year(&rows);
        assert_eq!((year.played, year.found), (5, 3));
        assert_eq!(year.average_tries, Some(4.0));
        assert_eq!(year.best, Some(("Moustillon".into(), 2)));
        let none = guess_year(&[]);
        assert!(none.average_tries.is_none() && none.best.is_none());
    }

    #[test]
    fn silhouettes_count_first_places_times_and_hosted_games() {
        let hosted: Vec<StoredSilhouette> =
            from_value(json!([{"found":true},{"found":false},{"found":null}])).unwrap();
        let scores: Vec<StoredScore> = from_value(json!([
            {"game":"a","rank":1,"elapsed_ms":3000},
            {"game":"b","rank":2,"elapsed_ms":1500},
            {"game":"c","rank":1,"elapsed_ms":null}
        ]))
        .unwrap();
        let year = silhouette_year(&hosted, &scores);
        assert_eq!((year.found, year.first_places), (3, 2));
        assert_eq!(year.average_ms, Some(2250.0));
        assert_eq!(year.best, Some(("b".into(), 1500.0)));
        assert_eq!((year.hosted, year.hosted_found), (3, 1));
    }
}
